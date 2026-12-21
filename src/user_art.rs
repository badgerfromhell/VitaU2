//! The player's own pictures (ours, a request of 2026-11-09): an
//! image in [`IMAGE_DIR`] takes the place of the loading screen's art, and
//! without one the game shows its own (a widescreen art, then
//! the original's `PC_LOAD`).
//!
//! - **Where**: the data folder's `image/` (`ux0:data/NFSU2VITA/` or a public
//!   build's `NFSU2PORT/`), the port's own folder beside
//!   `save/` and `cooked/`. The loading screen reads `loadingscreen.png`,
//!   then `loadingscreen.bmp`, then `loadingscreen.rgb`; the first that
//!   reads is used.
//! - **What reads**: PNG (8 or 16 bits a channel, or 1, 2, 4 or 8 bits of
//!   palette; grey, grey and alpha, RGB, RGBA or palette; not interlaced),
//!   BMP (24 or 32 bits, uncompressed) and the raw `.rgb` the app carries
//!   (960 x 544, three bytes a pixel). Up to [`MAX_SIDE`] pixels a side.
//! - **How it is placed**: scaled to fit 960 x 544 whole, centred, with
//!   black bars where the shapes differ; 960 x 544 is shown pixel for pixel.
//!   Alpha is dropped (the screen has nothing under it).
//! - A file that will not read is passed over with its reason, for the
//!   runlog; the game never stops for one.
//!
//! No crate: the inflate (RFC 1951) and the PNG reader (RFC 2083) are here.

/// The player's pictures.
pub const IMAGE_DIR: &str = concat!(env!("NFSU2_DATA_ROOT"), "/image");
/// The loading screen's names, in the order tried.
pub const LOADING_SCREEN: [&str; 3] = [
    "loadingscreen.png",
    "loadingscreen.bmp",
    "loadingscreen.rgb",
];
/// The screen.
pub const SCREEN: [u32; 2] = [960, 544];
/// The largest side read (a 4096 square is 64 MiB of RGBA; this keeps a
/// picture under 16 MiB).
pub const MAX_SIDE: u32 = 2048;

/// A picture as RGBA, row by row from the top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The first of `names` in `dir` that reads, fitted to the screen, and its
/// name; or every reason the ones there did not.
pub fn load_fitted(dir: &str, names: &[&str]) -> Result<(String, Vec<u8>), Vec<String>> {
    let mut reasons = Vec::new();
    for name in names {
        let path = format!("{dir}/{name}");
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                reasons.push(format!("{name}: {error}"));
                continue;
            }
        };
        match decode(name, &bytes).and_then(|image| fit(&image, SCREEN[0], SCREEN[1])) {
            Ok(rgba) => return Ok((path, rgba)),
            Err(reason) => reasons.push(format!("{name}: {reason}")),
        }
    }
    Err(reasons)
}

/// A picture by its name's ending.
pub fn decode(name: &str, bytes: &[u8]) -> Result<Image, String> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".png") {
        png(bytes)
    } else if lower.ends_with(".bmp") {
        bmp(bytes)
    } else if lower.ends_with(".rgb") {
        raw_rgb(bytes, SCREEN[0], SCREEN[1])
    } else {
        Err("not a .png, .bmp or .rgb".into())
    }
}

/// `image` scaled to fit `width` x `height` whole, centred on black, as
/// RGBA with alpha 255; each pixel the box of source pixels under it when
/// shrinking, the nearest when growing.
pub fn fit(image: &Image, width: u32, height: u32) -> Result<Vec<u8>, String> {
    if image.width == 0 || image.height == 0 {
        return Err("an empty picture".into());
    }
    let mut out = Vec::new();
    out.try_reserve_exact((width * height * 4) as usize)
        .map_err(|_| "no memory for the picture".to_string())?;
    out.resize((width * height * 4) as usize, 0);
    for pixel in out.chunks_exact_mut(4) {
        pixel[3] = 255;
    }
    // The screen's own size: as it is, alpha dropped.
    if image.width == width && image.height == height {
        for (out, pixel) in out.chunks_exact_mut(4).zip(image.rgba.chunks_exact(4)) {
            out[..3].copy_from_slice(&pixel[..3]);
        }
        return Ok(out);
    }
    // The scale that fits both sides.
    let scale = (f64::from(width) / f64::from(image.width))
        .min(f64::from(height) / f64::from(image.height));
    let (w, h) = (
        ((f64::from(image.width) * scale).round() as u32).clamp(1, width),
        ((f64::from(image.height) * scale).round() as u32).clamp(1, height),
    );
    let (x0, y0) = ((width - w) / 2, (height - h) / 2);
    for y in 0..h {
        let sy0 = (u64::from(y) * u64::from(image.height) / u64::from(h)) as u32;
        let sy1 = ((u64::from(y + 1) * u64::from(image.height) / u64::from(h)) as u32)
            .max(sy0 + 1)
            .min(image.height);
        for x in 0..w {
            let sx0 = (u64::from(x) * u64::from(image.width) / u64::from(w)) as u32;
            let sx1 = ((u64::from(x + 1) * u64::from(image.width) / u64::from(w)) as u32)
                .max(sx0 + 1)
                .min(image.width);
            let mut sum = [0u64; 3];
            let mut count = 0u64;
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let at = ((sy * image.width + sx) * 4) as usize;
                    for (lane, total) in sum.iter_mut().enumerate() {
                        *total += u64::from(image.rgba[at + lane]);
                    }
                    count += 1;
                }
            }
            let at = (((y0 + y) * width + x0 + x) * 4) as usize;
            for lane in 0..3 {
                out[at + lane] = (sum[lane] / count.max(1)) as u8;
            }
        }
    }
    Ok(out)
}

fn reserve(width: u32, height: u32) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(format!(
            "{width} x {height}: each side from 1 to {MAX_SIDE} pixels"
        ));
    }
    let mut rgba = Vec::new();
    rgba.try_reserve_exact((width * height * 4) as usize)
        .map_err(|_| "no memory for the picture".to_string())?;
    Ok(rgba)
}

/// The app's own raw form: `width` x `height`, three bytes a pixel.
pub fn raw_rgb(bytes: &[u8], width: u32, height: u32) -> Result<Image, String> {
    if bytes.len() != (width * height * 3) as usize {
        return Err(format!(
            "{} bytes, a {width} x {height} .rgb is {}",
            bytes.len(),
            width * height * 3
        ));
    }
    let mut rgba = reserve(width, height)?;
    for pixel in bytes.chunks_exact(3) {
        rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
    }
    Ok(Image {
        width,
        height,
        rgba,
    })
}

fn u16_le(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_le(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u32_be(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// A BMP: `BITMAPINFOHEADER` or later, 24 or 32 bits, no compression (or
/// bit fields in the usual order), bottom-up or top-down.
pub fn bmp(bytes: &[u8]) -> Result<Image, String> {
    let short = || "a short BMP".to_string();
    if bytes.get(0..2) != Some(b"BM") {
        return Err("not a BMP".into());
    }
    let offset = u32_le(bytes, 10).ok_or_else(short)? as usize;
    let header = u32_le(bytes, 14).ok_or_else(short)?;
    if header < 40 {
        return Err("an old BMP header (OS/2)".into());
    }
    let width = u32_le(bytes, 18).ok_or_else(short)? as i32;
    let height = u32_le(bytes, 22).ok_or_else(short)? as i32;
    let bits = u16_le(bytes, 28).ok_or_else(short)?;
    let compression = u32_le(bytes, 30).ok_or_else(short)?;
    if !(bits == 24 || bits == 32) || !(compression == 0 || (compression == 3 && bits == 32)) {
        return Err(format!(
            "{bits} bits, compression {compression}: only 24 or 32 bits, uncompressed"
        ));
    }
    let top_down = height < 0;
    let (width, height) = (width.unsigned_abs(), height.unsigned_abs());
    let mut rgba = reserve(width, height)?;
    let step = usize::from(bits / 8);
    let stride = (width as usize * step).div_ceil(4) * 4;
    for row in 0..height as usize {
        let source = if top_down {
            row
        } else {
            height as usize - 1 - row
        };
        let at = offset + source * stride;
        let line = bytes
            .get(at..at + width as usize * step)
            .ok_or_else(short)?;
        for pixel in line.chunks_exact(step) {
            rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
        }
    }
    Ok(Image {
        width,
        height,
        rgba,
    })
}

/// A PNG, not interlaced.
pub fn png(bytes: &[u8]) -> Result<Image, String> {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if bytes.get(0..8) != Some(&SIGNATURE[..]) {
        return Err("not a PNG".into());
    }
    let short = || "a short PNG".to_string();
    let mut at = 8;
    let mut header = None;
    let mut palette: Vec<[u8; 4]> = Vec::new();
    let mut data = Vec::new();
    while at + 8 <= bytes.len() {
        let length = u32_be(bytes, at).ok_or_else(short)? as usize;
        let kind = &bytes[at + 4..at + 8];
        let body = bytes.get(at + 8..at + 8 + length).ok_or_else(short)?;
        match kind {
            b"IHDR" => {
                if body.len() < 13 {
                    return Err(short());
                }
                header = Some((
                    u32_be(body, 0).ok_or_else(short)?,
                    u32_be(body, 4).ok_or_else(short)?,
                    body[8],
                    body[9],
                    body[12],
                ));
            }
            b"PLTE" => {
                palette = body
                    .chunks_exact(3)
                    .map(|c| [c[0], c[1], c[2], 255])
                    .collect();
            }
            b"tRNS" => {
                for (entry, alpha) in palette.iter_mut().zip(body) {
                    entry[3] = *alpha;
                }
            }
            b"IDAT" => {
                data.try_reserve(body.len())
                    .map_err(|_| "no memory for the picture".to_string())?;
                data.extend_from_slice(body);
            }
            b"IEND" => break,
            _ => {}
        }
        at += 12 + length;
    }
    let (width, height, depth, colour, interlace) = header.ok_or("no IHDR")?;
    if interlace != 0 {
        return Err("interlaced: save it without interlacing".into());
    }
    let channels: usize = match colour {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => return Err(format!("colour type {colour}")),
    };
    let depth_ok = match colour {
        3 => matches!(depth, 1 | 2 | 4 | 8),
        0 => matches!(depth, 1 | 2 | 4 | 8 | 16),
        _ => matches!(depth, 8 | 16),
    };
    if !depth_ok {
        return Err(format!("colour type {colour} at {depth} bits"));
    }
    if colour == 3 && palette.is_empty() {
        return Err("a palette picture with no palette".into());
    }
    let mut rgba = reserve(width, height)?;
    if data.len() < 2 || data[0] & 0x0F != 8 {
        return Err("not zlib's deflate".into());
    }
    let bits_per_pixel = channels * usize::from(depth);
    let row_bytes = (width as usize * bits_per_pixel).div_ceil(8);
    let expected = (row_bytes + 1) * height as usize;
    let raw = inflate(&data[2..], expected)?;
    if raw.len() < expected {
        return Err(format!("{} of {expected} bytes of pixels", raw.len()));
    }
    let bpp = bits_per_pixel.div_ceil(8).max(1);
    let mut previous = vec![0u8; row_bytes];
    let mut row = vec![0u8; row_bytes];
    for y in 0..height as usize {
        let line = &raw[y * (row_bytes + 1)..(y + 1) * (row_bytes + 1)];
        let filter = line[0];
        row.copy_from_slice(&line[1..]);
        // Each filter's own loop (the byte `bpp` back is the pixel to the
        // left, 0 off the row's start).
        match filter {
            0 => {}
            1 => {
                for i in bpp..row_bytes {
                    row[i] = row[i].wrapping_add(row[i - bpp]);
                }
            }
            2 => {
                for i in 0..row_bytes {
                    row[i] = row[i].wrapping_add(previous[i]);
                }
            }
            3 => {
                for i in 0..row_bytes {
                    let a = if i >= bpp { u16::from(row[i - bpp]) } else { 0 };
                    row[i] = row[i].wrapping_add(((a + u16::from(previous[i])) / 2) as u8);
                }
            }
            4 => {
                for i in 0..row_bytes {
                    let (a, c) = if i >= bpp {
                        (i16::from(row[i - bpp]), i16::from(previous[i - bpp]))
                    } else {
                        (0, 0)
                    };
                    let b = i16::from(previous[i]);
                    let p = a + b - c;
                    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                    let add = if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    };
                    row[i] = row[i].wrapping_add(add as u8);
                }
            }
            _ => return Err(format!("filter {filter} on row {y}")),
        }
        if depth == 8 && colour != 3 {
            // Whole bytes: copied as they are.
            match colour {
                2 => {
                    for pixel in row.chunks_exact(3) {
                        rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
                    }
                }
                6 => rgba.extend_from_slice(&row),
                0 => {
                    for &g in &row {
                        rgba.extend_from_slice(&[g, g, g, 255]);
                    }
                }
                _ => {
                    for pair in row.chunks_exact(2) {
                        rgba.extend_from_slice(&[pair[0], pair[0], pair[0], pair[1]]);
                    }
                }
            }
            std::mem::swap(&mut previous, &mut row);
            continue;
        }
        for x in 0..width as usize {
            // Each channel's value at 8 bits.
            let sample = |channel: usize| -> u8 {
                let index = x * channels + channel;
                match depth {
                    16 => row[index * 2],
                    8 => row[index],
                    _ => {
                        let bit = index * usize::from(depth);
                        let byte = row[bit / 8];
                        let shift = 8 - usize::from(depth) - bit % 8;
                        let value = (byte >> shift) & ((1u8 << depth) - 1);
                        if colour == 3 {
                            value
                        } else {
                            (u16::from(value) * 255 / ((1u16 << depth) - 1)) as u8
                        }
                    }
                }
            };
            let pixel = match colour {
                0 => {
                    let g = sample(0);
                    [g, g, g, 255]
                }
                2 => [sample(0), sample(1), sample(2), 255],
                3 => *palette
                    .get(usize::from(sample(0)))
                    .unwrap_or(&[0, 0, 0, 255]),
                4 => {
                    let g = sample(0);
                    [g, g, g, sample(1)]
                }
                _ => [sample(0), sample(1), sample(2), sample(3)],
            };
            rgba.extend_from_slice(&pixel);
        }
        std::mem::swap(&mut previous, &mut row);
    }
    Ok(Image {
        width,
        height,
        rgba,
    })
}

/// Bits from the least significant first, as deflate packs them.
struct Bits<'a> {
    data: &'a [u8],
    /// The next byte not yet in `buffer`.
    at: usize,
    /// Bits read ahead, the next in bit 0.
    buffer: u64,
    count: u32,
}

impl Bits<'_> {
    fn new(data: &[u8]) -> Bits<'_> {
        Bits {
            data,
            at: 0,
            buffer: 0,
            count: 0,
        }
    }

    fn refill(&mut self) {
        while self.count <= 56 {
            let Some(&byte) = self.data.get(self.at) else {
                return;
            };
            self.buffer |= u64::from(byte) << self.count;
            self.count += 8;
            self.at += 1;
        }
    }

    fn take(&mut self, count: u32) -> Result<u32, String> {
        if count == 0 {
            return Ok(0);
        }
        if self.count < count {
            self.refill();
            if self.count < count {
                return Err("the deflate stream ends early".into());
            }
        }
        let value = (self.buffer & ((1u64 << count) - 1)) as u32;
        self.buffer >>= count;
        self.count -= count;
        Ok(value)
    }

    /// To the next whole byte, and the bytes read ahead given back, so
    /// `at` is the stream's next byte (a stored block reads from there).
    fn align(&mut self) {
        let drop = self.count % 8;
        self.buffer >>= drop;
        self.count -= drop;
        self.at -= (self.count / 8) as usize;
        self.buffer = 0;
        self.count = 0;
    }
}

/// A canonical Huffman code: the count of codes at each length and the
/// symbols in code order.
struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
    /// The codes of up to [`FAST_BITS`] bits by the next bits as the stream
    /// holds them: the symbol and its length, length 0 for a longer code.
    fast: Vec<(u16, u8)>,
}

/// The lookup's width: most codes of a picture's stream fit.
const FAST_BITS: u32 = 9;

impl Huffman {
    fn new(lengths: &[u8]) -> Result<Huffman, String> {
        let mut counts = [0u16; 16];
        for &length in lengths {
            counts[usize::from(length)] += 1;
        }
        counts[0] = 0;
        let mut offsets = [0u16; 16];
        for length in 1..16 {
            offsets[length] = offsets[length - 1] + counts[length - 1];
        }
        let mut symbols = vec![0u16; lengths.len()];
        for (symbol, &length) in lengths.iter().enumerate() {
            if length != 0 {
                symbols[usize::from(offsets[usize::from(length)])] = symbol as u16;
                offsets[usize::from(length)] += 1;
            }
        }
        // Each short code, bit-reversed as the stream sends it (its first
        // bit the code's top), at every index whose low bits it is.
        let mut fast = vec![(0u16, 0u8); 1 << FAST_BITS];
        let mut code = 0u32;
        let mut next = [0u32; 16];
        for length in 1..16 {
            code = (code + u32::from(counts[length - 1])) << 1;
            next[length] = code;
        }
        for (symbol, &length) in lengths.iter().enumerate() {
            let length = u32::from(length);
            if length == 0 {
                continue;
            }
            let code = next[length as usize];
            next[length as usize] += 1;
            if length > FAST_BITS {
                continue;
            }
            let reversed = (0..length).fold(0u32, |acc, bit| {
                acc | (((code >> bit) & 1) << (length - 1 - bit))
            });
            let mut index = reversed;
            while index < (1 << FAST_BITS) {
                fast[index as usize] = (symbol as u16, length as u8);
                index += 1 << length;
            }
        }
        Ok(Huffman {
            counts,
            symbols,
            fast,
        })
    }

    fn decode(&self, bits: &mut Bits) -> Result<u16, String> {
        if bits.count < FAST_BITS {
            bits.refill();
        }
        let (symbol, length) = self.fast[(bits.buffer & ((1 << FAST_BITS) - 1)) as usize];
        if length != 0 && u32::from(length) <= bits.count {
            bits.buffer >>= length;
            bits.count -= u32::from(length);
            return Ok(symbol);
        }
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for length in 1..16 {
            code |= bits.take(1)? as i32;
            let count = i32::from(self.counts[length]);
            if code - count < first {
                return self
                    .symbols
                    .get((index + (code - first)) as usize)
                    .copied()
                    .ok_or_else(|| "a bad Huffman code".to_string());
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err("a bad Huffman code".into())
    }
}

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DISTANCE_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DISTANCE_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

/// A raw deflate stream (RFC 1951), at most `limit` bytes out.
pub fn inflate(data: &[u8], limit: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    out.try_reserve(limit)
        .map_err(|_| "no memory for the picture".to_string())?;
    let mut bits = Bits::new(data);
    loop {
        let last = bits.take(1)? == 1;
        match bits.take(2)? {
            0 => {
                bits.align();
                let length = u16_le(data, bits.at).ok_or("a short stored block")?;
                bits.at += 4;
                let block = data
                    .get(bits.at..bits.at + usize::from(length))
                    .ok_or("a short stored block")?;
                // Every write is tested against the limit before it is made:
                // past the reserved capacity the Vec would grow by an
                // infallible doubling, which a full heap aborts on.
                if out.len() + block.len() > limit {
                    return Err("more pixels than the header says".into());
                }
                out.extend_from_slice(block);
                bits.at += usize::from(length);
            }
            kind @ (1 | 2) => {
                let (lengths, distances) = if kind == 1 {
                    let mut lengths = [0u8; 288];
                    lengths[..144].fill(8);
                    lengths[144..256].fill(9);
                    lengths[256..280].fill(7);
                    lengths[280..].fill(8);
                    (Huffman::new(&lengths)?, Huffman::new(&[5u8; 30])?)
                } else {
                    let literals = bits.take(5)? as usize + 257;
                    let distances = bits.take(5)? as usize + 1;
                    let codes = bits.take(4)? as usize + 4;
                    const ORDER: [usize; 19] = [
                        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
                    ];
                    let mut code_lengths = [0u8; 19];
                    for &slot in &ORDER[..codes] {
                        code_lengths[slot] = bits.take(3)? as u8;
                    }
                    let code = Huffman::new(&code_lengths)?;
                    let mut lengths = Vec::with_capacity(literals + distances);
                    while lengths.len() < literals + distances {
                        let symbol = code.decode(&mut bits)?;
                        match symbol {
                            0..=15 => lengths.push(symbol as u8),
                            16 => {
                                let previous = *lengths.last().ok_or("a repeat with nothing")?;
                                for _ in 0..3 + bits.take(2)? {
                                    lengths.push(previous);
                                }
                            }
                            17 => {
                                lengths.extend(std::iter::repeat_n(0, 3 + bits.take(3)? as usize))
                            }
                            _ => {
                                lengths.extend(std::iter::repeat_n(0, 11 + bits.take(7)? as usize))
                            }
                        }
                    }
                    if lengths.len() > literals + distances {
                        return Err("code lengths run over".into());
                    }
                    (
                        Huffman::new(&lengths[..literals])?,
                        Huffman::new(&lengths[literals..])?,
                    )
                };
                loop {
                    let symbol = lengths.decode(&mut bits)?;
                    if symbol < 256 {
                        if out.len() >= limit {
                            return Err("more pixels than the header says".into());
                        }
                        out.push(symbol as u8);
                    } else if symbol == 256 {
                        break;
                    } else {
                        let index = usize::from(symbol - 257);
                        let length = usize::from(*LENGTH_BASE.get(index).ok_or("a bad length")?)
                            + bits.take(u32::from(LENGTH_EXTRA[index]))? as usize;
                        let index = usize::from(distances.decode(&mut bits)?);
                        let distance =
                            usize::from(*DISTANCE_BASE.get(index).ok_or("a bad distance")?)
                                + bits.take(u32::from(DISTANCE_EXTRA[index]))? as usize;
                        if distance > out.len() {
                            return Err("a distance past the start".into());
                        }
                        if out.len() + length > limit {
                            return Err("more pixels than the header says".into());
                        }
                        let from = out.len() - distance;
                        for k in 0..length {
                            let byte = out[from + k];
                            out.push(byte);
                        }
                    }
                    if out.len() > limit {
                        return Err("more pixels than the header says".into());
                    }
                }
            }
            _ => return Err("a reserved block type".into()),
        }
        if out.len() > limit {
            return Err("more pixels than the header says".into());
        }
        if last {
            return Ok(out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stream longer than the header's picture is refused before any byte
    /// past the limit is written (a write past the reserve would grow the
    /// buffer by an infallible doubling).
    #[test]
    fn a_stream_past_its_limit_is_refused_first() {
        // A final stored block of 100 bytes against a limit of 10.
        let mut stored = vec![0x01, 100, 0, !100u8, 0xFF];
        stored.extend(std::iter::repeat_n(7u8, 100));
        assert!(inflate(&stored, 10).is_err());
        assert_eq!(inflate(&stored, 100).map(|out| out.len()), Ok(100));
    }

    /// The app's own LiveArea pictures, palette PNGs compressed with
    /// dynamic codes, read to their size and a pixel Python's zlib reads.
    #[test]
    fn the_apps_own_pngs_read() {
        let icon = png(include_bytes!("../static/sce_sys/icon0.png")).unwrap();
        assert_eq!((icon.width, icon.height), (128, 128));
        assert_eq!(icon.rgba.len(), 128 * 128 * 4);
        let bg = png(include_bytes!("../static/sce_sys/livearea/contents/bg.png")).unwrap();
        assert_eq!((bg.width, bg.height), (840, 500));
        let startup = png(include_bytes!(
            "../static/sce_sys/livearea/contents/startup.png"
        ))
        .unwrap();
        assert_eq!((startup.width, startup.height), (280, 158));
        assert_eq!(&icon.rgba[..4], &ICON_FIRST_PIXEL);
        let at = ((64 * 128 + 64) * 4) as usize;
        assert_eq!(&icon.rgba[at..at + 4], &ICON_CENTRE_PIXEL);
    }

    /// Every row filter, at 8 bits RGB and 16 bits RGBA (`testdata/user_art`,
    /// written by Python's `zlib` at level 9, a row's filter its index
    /// modulo 5), back to the pixels they were made from.
    #[test]
    fn every_filter_reads_back() {
        let rgb = png(include_bytes!("../testdata/user_art/filters_rgb8.png")).unwrap();
        assert_eq!((rgb.width, rgb.height), (37, 23));
        for y in 0..23u32 {
            for x in 0..37u32 {
                let at = ((y * 37 + x) * 4) as usize;
                let want = [
                    ((x * 7 + y * 3) % 256) as u8,
                    ((x * x + y) % 256) as u8,
                    (255i64 - i64::from(x) * 5 - i64::from(y) * 11).rem_euclid(256) as u8,
                    255,
                ];
                assert_eq!(rgb.rgba[at..at + 4], want, "{x},{y}");
            }
        }
        let rgba = png(include_bytes!("../testdata/user_art/filters_rgba16.png")).unwrap();
        assert_eq!((rgba.width, rgba.height), (19, 11));
        for y in 0..11u32 {
            for x in 0..19u32 {
                let at = ((y * 19 + x) * 4) as usize;
                let want = [
                    ((x * 13) % 256) as u8,
                    ((y * 17) % 256) as u8,
                    ((x * y) % 256) as u8,
                    ((200 + x) % 256) as u8,
                ];
                assert_eq!(rgba.rgba[at..at + 4], want, "{x},{y}");
            }
        }
    }

    /// Pillow's read of icon0.png's (the 2026-12-11 art) first and centre
    /// pixels (palette index through PLTE, alpha 255 without tRNS). The
    /// public tree ships its own icon (`publish/root/static`): the same first
    /// pixel, its own centre (a Python zlib read, the filters undone by hand).
    const ICON_FIRST_PIXEL: [u8; 4] = [0, 0, 0, 255];
    #[cfg(not(feature = "public"))]
    const ICON_CENTRE_PIXEL: [u8; 4] = [5, 8, 19, 255];
    #[cfg(feature = "public")]
    const ICON_CENTRE_PIXEL: [u8; 4] = [6, 9, 24, 255];

    /// A stored block and a fixed-code block, and RGB at 8 bits with each
    /// filter.
    #[test]
    fn stored_and_fixed_blocks_inflate() {
        // "abc" stored, then "abcabcabc" as fixed codes (zlib level 1's).
        let stored = [0x01, 0x03, 0x00, 0xFC, 0xFF, b'a', b'b', b'c'];
        assert_eq!(inflate(&stored, 16).unwrap(), b"abc");
        let fixed = [0x4B, 0x4C, 0x4A, 0x86, 0x20, 0x00];
        assert_eq!(inflate(&fixed, 16).unwrap(), b"abcabcabc");
        assert!(inflate(&fixed, 4).is_err(), "a limit holds");
        assert!(inflate(&[0x07], 16).is_err(), "a reserved block refused");
    }

    /// A 2 x 2 BMP, bottom-up with its rows padded, reads top first.
    #[test]
    fn a_bmp_reads_top_first() {
        let mut bmp_bytes = vec![0u8; 54];
        bmp_bytes[0..2].copy_from_slice(b"BM");
        bmp_bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
        bmp_bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
        bmp_bytes[18..22].copy_from_slice(&2u32.to_le_bytes());
        bmp_bytes[22..26].copy_from_slice(&2u32.to_le_bytes());
        bmp_bytes[28..30].copy_from_slice(&24u16.to_le_bytes());
        // The bottom row, blue then green, padded to 8; then the top row,
        // red then white.
        bmp_bytes.extend_from_slice(&[255, 0, 0, 0, 255, 0, 0, 0]);
        bmp_bytes.extend_from_slice(&[0, 0, 255, 255, 255, 255, 0, 0]);
        let image = bmp(&bmp_bytes).unwrap();
        assert_eq!(
            image.rgba,
            [255, 0, 0, 255, 255, 255, 255, 255, 0, 0, 255, 255, 0, 255, 0, 255]
        );
    }

    /// A probe, not a test: `$USER_ART_FILE` decoded and fitted, timed
    /// (`USER_ART_FILE=... cargo +nightly test --release --bin pcdrive --
    /// --ignored user_art_timing --nocapture`).
    #[test]
    #[ignore]
    fn user_art_timing() {
        let Ok(path) = std::env::var("USER_ART_FILE") else {
            return;
        };
        let bytes = std::fs::read(&path).unwrap();
        let started = std::time::Instant::now();
        let image = decode(&path, &bytes).unwrap();
        let decoded = started.elapsed();
        let fitted = fit(&image, SCREEN[0], SCREEN[1]).unwrap();
        println!(
            "{} x {}: decoded in {:?}, fitted in {:?} ({} bytes)",
            image.width,
            image.height,
            decoded,
            started.elapsed() - decoded,
            fitted.len()
        );
    }

    /// A picture of another shape fits whole and centred, on black.
    #[test]
    fn a_square_fits_with_bars() {
        let image = Image {
            width: 2,
            height: 2,
            rgba: [200u8, 100, 50, 255].repeat(4),
        };
        let out = fit(&image, 8, 4).unwrap();
        let pixel = |x: usize, y: usize| &out[(y * 8 + x) * 4..(y * 8 + x) * 4 + 4];
        assert_eq!(pixel(0, 0), [0, 0, 0, 255]);
        assert_eq!(pixel(1, 3), [0, 0, 0, 255]);
        assert_eq!(pixel(2, 0), [200, 100, 50, 255]);
        assert_eq!(pixel(5, 3), [200, 100, 50, 255]);
        assert_eq!(pixel(6, 2), [0, 0, 0, 255]);
        // Too big, empty or the wrong format is a reason, not a stop.
        assert!(raw_rgb(&[0; 10], 960, 544).is_err());
        assert!(decode("x.jpg", &[]).is_err());
        assert!(png(b"\x89PNG\r\n\x1a\nnope").is_err());
    }
}
