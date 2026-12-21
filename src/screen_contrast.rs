//! Enhanced Contrast (`0x870D00`), the screen effects' layer 3: N60's
//! `SCREENFILTER` draw (`n60_join_spec.json`, `n60_screen_lut_spec.json`,
//! `n60_screen_*_spec.json`) and N89's zone tints that feed it
//! (`N89_ZONES.md`, `n89_*_spec.json`), both in `tools/research-next/`.
//! Addresses are virtual addresses in `SPEED2.EXE`.
//!
//! **The zones** (`0x5D77F0`, layer 3's callback): each region's bundle
//! (`TRACKS/L4R?.BUN`) holds two spatial tables in its `0x8003B600`
//! collection, *Sunrise Screen Tint* and *Night Screen Tint*: rows of seven
//! floats (the tint's red, green and blue, the intensity and the three
//! FilterBlend words) found by the camera's X and Y down a quadtree
//! ([`TintSource::sample`], `0x5FA4E0`), each smoothed by the distance the
//! camera moved (`0x5FA660`, `0x5FA570`) and the two mixed by the sky's
//! weight (`0x60FA80`). The port keeps the sky's transitions off
//! (`0x870D14`, `rain::Settings::sky_morph`), so the original's weight
//! stays 1 and the Sunrise rows are what it draws.
//!
//! **The controls** (`0x5CB899`..`0x5CB9FC`, [`caller`]): in the world the
//! layer's intensity and colour (`+0x188`, `+0x178..+0x180` over 255), out
//! of it fixed ones; then `0x5C68D0` lerps the curves' biases and the tint's
//! gain by that input ([`parameters`]) and rebuilds the two lookup textures
//! when they change ([`lut`], `0x5BBE80`).
//!
//! **The draw** (technique 0's three passes, each replacing its target, no
//! blending): pass 0 maps each channel through its curve and the luminance
//! through the fourth (the 32 x 32 gain texture, two dependent reads), pass
//! 1 adds the tint where the pixel is not blue-dominant (SaturationScale
//! 0.4), pass 2 runs blue through the ramp (256 texels) and mixes towards
//! pass 0's luminance curve by the input. Ours: the three in one program
//! with the 8-bit rounding between them kept (`shaders/contrast_f.cg`);
//! [`pixel`] is its reference. Technique 1, the original's fallback for
//! older hardware, is not drawn.

/// `0x7FF12C`: the curves' biases at an input of 0.
const BIAS_LOW: [f32; 4] = [0.5; 4];
/// `0x7FF13C`: at an input of 1.
const BIAS_HIGH: [f32; 4] = [f32::from_bits(0x3E4C_CCCD); 4];
/// `0x7FF128`: the tint's gain at an input of 1 (0 at 0).
const GAIN_HIGH: f32 = 0.25;
/// `0x7FF7AC`: the gain texture's curve split.
pub const LUT_GAIN: f32 = f32::from_bits(0x3ECC_CCCD);
/// `0x7FF18C`: the ramp's bias.
pub const RAMP_BIAS: f32 = f32::from_bits(0x3EE6_6666);
/// `0x784358`: a split at or under this is taken as 0.1.
const GAIN_FLOOR: f32 = f32::from_bits(0x3DCC_CCCD);
/// `0x7FF180`, `0x7FF184`: the input's range.
const INPUT_LOW: f32 = f32::from_bits(0x3E4C_CCCD);
const INPUT_HIGH: f32 = 1.0;
/// `0x784548`: a colour byte's scale, 1/255.
const BYTE: f32 = f32::from_bits(0x3B80_8081);
/// `0x784260`, `0x7844D8`: technique 1's scales of the intensity and the
/// FilterBlend.
const TECH_INTENSITY: f32 = 0.5;
const TECH_BLEND: f32 = f32::from_bits(0x3F33_3333);
/// `0x7A27D4`: pass 1's SaturationScale.
pub const SATURATION_SCALE: f32 = f32::from_bits(0x3ECC_CCCD);

/// The luminance's weights in passes 0 and 1 (the shaders' constants).
const LUMA: [f32; 3] = [0.3, 0.59, 0.11];

/// A wide (x87) value stored to an `f32`.
fn st(x: f64) -> f32 {
    x as f32
}

/// `0x5CB899`..`0x5CB9FC`'s results.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// The layer's intensity as taken.
    pub raw: f32,
    /// `0x86EC98`: the input, from 0.2 to 1.
    pub input: f32,
    /// `0x7FF15C`: the tint's colour, 0 to 1.
    pub colour: [f32; 3],
    /// FilterBlend, bound and unused by every pass.
    pub filter_blend: f32,
}

/// The caller's colour and FilterBlend, which it keeps while the layer is
/// off in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kept {
    pub colour: [f32; 3],
    pub filter_blend: f32,
}

/// The layer as the caller reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub active: bool,
    /// `+0x188`.
    pub intensity: f32,
    /// `+0x178..+0x180`, 0 to 255.
    pub rgb: [f32; 3],
    /// `+0x1CC`.
    pub filter_blend: f32,
}

/// `0x5CB899`..`0x5CB9FC`: `world` is the game's mode 6 (in the world, not
/// the front end); `debug` the developer's override (`0x8707D8`,
/// `0x8707D4`), which the port never sets.
pub fn caller(
    world: bool,
    layer: Layer,
    technique: u32,
    debug: Option<f32>,
    kept: &mut Kept,
) -> Controls {
    let mut q = 0.0f32;
    if let Some(value) = debug {
        q = value;
    } else {
        if !world {
            kept.colour = [0.5; 3];
            kept.filter_blend = st(0.2);
            q = st(0.8);
            if technique > 0 {
                q = st(0.4);
                kept.filter_blend = st(0.14);
            }
        } else if layer.active {
            q = layer.intensity;
            kept.filter_blend = layer.filter_blend;
            kept.colour = layer.rgb.map(|c| st(f64::from(c) * f64::from(BYTE)));
        }
        if technique > 0 {
            q = st(f64::from(q) * f64::from(TECH_INTENSITY));
            kept.filter_blend = st(f64::from(kept.filter_blend) * f64::from(TECH_BLEND));
        }
    }
    Controls {
        raw: q,
        input: lerp(INPUT_LOW, INPUT_HIGH, q),
        colour: kept.colour,
        filter_blend: kept.filter_blend,
    }
}

fn lerp(low: f32, high: f32, q: f32) -> f32 {
    st((f64::from(high) - f64::from(low)) * f64::from(q) + f64::from(low))
}

/// `0x5C68D0`'s parameters from the input: the four curves' biases and the
/// tint's gain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parameters {
    pub curves: [f32; 4],
    pub gain: f32,
}

pub fn parameters(input: f32) -> Parameters {
    Parameters {
        curves: std::array::from_fn(|k| lerp(BIAS_LOW[k], BIAS_HIGH[k], input)),
        gain: lerp(0.0, GAIN_HIGH, input),
    }
}

/// The tint (`TintColor`): the colour by the gain, the input in alpha.
pub fn tint(controls: &Controls, parameters: &Parameters) -> [f32; 4] {
    let c = controls.colour;
    [
        st(f64::from(parameters.gain) * f64::from(c[0])),
        st(f64::from(parameters.gain) * f64::from(c[1])),
        st(f64::from(parameters.gain) * f64::from(c[2])),
        controls.input,
    ]
}

/// `0x5BBDB0`: a bias curve of `x` split at `gain`, with the split it took.
fn curve(x: f32, bias: f32, gain: f32) -> (f64, f32) {
    if x <= 0.0 {
        return (0.0, gain);
    }
    if x >= 1.0 {
        return (1.0, gain);
    }
    let gain = if gain <= GAIN_FLOOR { st(0.1) } else { gain };
    let (x, b, g) = (f64::from(x), f64::from(bias), f64::from(gain));
    let q = st((1.0 - (1.0 / g) * x) * (1.0 / b - 2.0));
    let q = f64::from(q);
    let value = if x <= g {
        x / (q + 1.0)
    } else {
        (q - x) / (q - 1.0)
    };
    (value, gain)
}

/// The ramp's curve.
fn ramp(x: f64, bias: f32) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    x / ((1.0 / f64::from(bias) - 2.0) * (1.0 - x) + 1.0)
}

/// `0x5BBE80`: the gain texture (32 x 32, `0xAARRGGBB` words, row `u`'s
/// column `v` at `u * 32 + v`: red the first curve of `u / 31`, green the
/// second of `v / 31`, blue the third of `u / 31`, alpha the fourth of
/// `v / 31`) and the ramp (256 words: gray in red, green and alpha, the ramp
/// in blue).
pub fn lut(biases: [f32; 4], gain: f32, ramp_bias: f32) -> ([u32; 1024], [u32; 256]) {
    let mut pixels = [0u32; 1024];
    let mut gain = gain;
    for v in 0..32 {
        for u in 0..32 {
            let x = st(f64::from(u) / 31.0);
            let y = st(f64::from(v) / 31.0);
            let mut bytes = [0u32; 4];
            for (k, z) in [x, y, x, y].into_iter().enumerate() {
                let (a, taken) = curve(z, biases[k], gain);
                gain = taken;
                let a = if k < 3 { f64::from(st(a)) } else { a };
                bytes[k] = ((a * 255.0) as i64 & 255) as u32;
            }
            pixels[(u * 32 + v) as usize] =
                (bytes[3] << 24) | (bytes[0] << 16) | (bytes[1] << 8) | bytes[2];
        }
    }
    let mut strip = [0u32; 256];
    for (i, word) in strip.iter_mut().enumerate() {
        let x = i as f64 / 255.0;
        let gray = ((x * 255.0) as i64 & 255) as u32;
        let low = ((ramp(x, ramp_bias) * 255.0) as i64 & 255) as u32;
        *word = (gray << 24) | (gray << 16) | (gray << 8) | low;
    }
    (pixels, strip)
}

/// A texel's channels, red, green, blue and alpha, from an `0xAARRGGBB`
/// word.
fn texel(word: u32) -> [f32; 4] {
    [16, 8, 0, 24].map(|s| ((word >> s) & 255) as f32 / 255.0)
}

/// Bilinear, clamped, texel centres at `(i + 0.5) / n` (the samplers'
/// LINEAR, CLAMP).
fn sample(words: &[u32], width: usize, height: usize, uv: [f32; 2]) -> [f32; 4] {
    let x = uv[0] as f64 * width as f64 - 0.5;
    let y = uv[1] as f64 * height as f64 - 0.5;
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let at = |a: f64, b: f64| {
        let a = (a.max(0.0) as usize).min(width - 1);
        let b = (b.max(0.0) as usize).min(height - 1);
        texel(words[b * width + a])
    };
    let (a, b, c, d) = (
        at(ix, iy),
        at(ix + 1.0, iy),
        at(ix, iy + 1.0),
        at(ix + 1.0, iy + 1.0),
    );
    std::array::from_fn(|k| {
        let (a, b, c, d) = (
            f64::from(a[k]),
            f64::from(b[k]),
            f64::from(c[k]),
            f64::from(d[k]),
        );
        ((1.0 - fy) * ((1.0 - fx) * a + fx * b) + fy * ((1.0 - fx) * c + fx * d)) as f32
    })
}

/// A target's store: `floor(x 255 + 0.5)` of the clamped value.
fn unorm8(x: f32) -> f32 {
    (x.clamp(0.0, 1.0) * 255.0 + 0.5).floor() / 255.0
}

/// Technique 0's three passes over one pixel, each stored to 8 bits: the
/// reference `shaders/contrast_f.cg` follows. The ramp is read along its
/// length (`n60_screen_sample_spec.json`: it does not vary across).
pub fn pixel(source: [f32; 4], tint: [f32; 4], gain: &[u32; 1024], ramp: &[u32; 256]) -> [f32; 4] {
    let s = source.map(unorm8);
    // Pass 0: each channel and the luminance through their curves.
    let lum = s[0] * LUMA[0] + s[1] * LUMA[1] + s[2] * LUMA[2];
    let a = sample(gain, 32, 32, [lum, s[0]]);
    let b = sample(gain, 32, 32, [s[1], s[2]]);
    let w = (1.0 - a[3]).clamp(0.0, 1.0);
    let iw = 1.0 - w;
    let p0 = [
        s[0] * iw + a[0] * w,
        s[1] * iw + b[1] * w,
        s[2] * iw + b[2] * w,
        a[0] * iw + a[3] * w,
    ]
    .map(unorm8);
    // Pass 1: the tint where red or green leads blue.
    let m = if p0[0] - p0[1] >= 0.0 { p0[0] } else { p0[1] };
    let w1 = (1.0 - (m - p0[2])).clamp(0.0, 1.0) * SATURATION_SCALE;
    let p1 = [
        w1 * tint[0] + p0[0],
        w1 * tint[1] + p0[1],
        w1 * tint[2] + p0[2],
        p0[3],
    ]
    .map(unorm8);
    // Pass 2: blue through the ramp, towards the luminance curve.
    let q = sample(ramp, 256, 1, [p1[2], 0.5]);
    let w2 = 1.0 - tint[3];
    let base = p1[3] * tint[3];
    [
        base + p1[0] * w2,
        base + p1[1] * w2,
        base + q[2] * w2,
        tint[3] + w2 * w2,
    ]
    .map(unorm8)
}

/// The caller's lookup cache (`0x876858`, `0x87685C`, `0x8708F0` and the
/// biases): the textures rebuilt only when what they are made of changes.
#[derive(Clone, Debug, Default)]
pub struct Cache {
    made: Option<([f32; 4], f32, f32)>,
}

impl Cache {
    /// The textures for `parameters` if they differ from the last made.
    pub fn refresh(&mut self, parameters: &Parameters) -> Option<([u32; 1024], [u32; 256])> {
        let key = (parameters.curves, LUT_GAIN, RAMP_BIAS);
        if self.made == Some(key) {
            return None;
        }
        self.made = Some(key);
        Some(lut(parameters.curves, LUT_GAIN, RAMP_BIAS))
    }
}

// ------------------------------------------------------------------ zones

/// `bStringHash` as `0x43DB50` takes the tables' names.
fn name_hash(name: &str) -> u32 {
    name.bytes().fold(0xFFFF_FFFFu32, |h, b| {
        h.wrapping_mul(33).wrapping_add(u32::from(b))
    })
}

pub const SUNRISE: &str = "Sunrise Screen Tint";
pub const NIGHT: &str = "Night Screen Tint";

/// A spatial table (`0x8003B601`): its bounds (min X, min Y, max X, max Y,
/// `0x3B602 + 4`), its quadtree's nodes (`0x3B607` bytes or `0x3B608`
/// words, four lanes each) and its rows (`0x3B605`, seven floats).
#[derive(Clone, Debug, PartialEq)]
pub struct TintSource {
    pub bounds: [f32; 4],
    pub nodes: Vec<[u16; 4]>,
    pub rows: Vec<[f32; 7]>,
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// The chunks directly in `bytes[start..end]`: `(id, payload, size)`.
fn chunks(bytes: &[u8], start: usize, end: usize) -> Vec<(u32, usize, usize)> {
    let mut out = Vec::new();
    let mut at = start;
    let end = end.min(bytes.len());
    while at + 8 <= end {
        let (Some(id), Some(size)) = (u32_at(bytes, at), u32_at(bytes, at + 4)) else {
            break;
        };
        let size = size as usize;
        if size > end - at - 8 {
            break;
        }
        out.push((id, at + 8, size));
        at += 8 + size;
    }
    out
}

/// The region bundle's Sunrise and Night tables (`0x60B810`), either absent
/// where the bundle has none.
pub fn read_tint_sources(bundle: &[u8]) -> (Option<TintSource>, Option<TintSource>) {
    let (sunrise, night) = (name_hash(SUNRISE), name_hash(NIGHT));
    let mut found = (None, None);
    let mut stack = vec![(0usize, bundle.len())];
    while let Some((start, end)) = stack.pop() {
        for (id, payload, size) in chunks(bundle, start, end) {
            if id == 0x8003_B601 {
                if let Some((hash, source)) = parse_source(bundle, payload, size) {
                    if hash == sunrise {
                        found.0 = Some(source);
                    } else if hash == night {
                        found.1 = Some(source);
                    }
                }
            } else if id & 0x8000_0000 != 0 {
                stack.push((payload, payload + size));
            }
        }
    }
    found
}

fn parse_source(bytes: &[u8], payload: usize, size: usize) -> Option<(u32, TintSource)> {
    let mut parts = std::collections::BTreeMap::new();
    for (id, at, length) in chunks(bytes, payload, payload + size) {
        parts.insert(id, &bytes[at..at + length]);
    }
    let header = parts.get(&0x3B602)?;
    let word = |k: usize| u32_at(header, 4 * k);
    let hash = word(0)?;
    let bounds = [1, 2, 3, 4].map(|k| f32::from_bits(word(k).unwrap_or(0)));
    let (nodes, values, stride, fields) = (word(5)?, word(6)?, word(7)?, word(8)?);
    if stride != 28 || fields != 7 {
        return None;
    }
    let rows_bytes = parts.get(&0x3B605)?;
    let rows = (0..values as usize)
        .map(|i| {
            std::array::from_fn(|k| f32::from_bits(u32_at(rows_bytes, i * 28 + 4 * k).unwrap_or(0)))
        })
        .collect();
    let nodes = if let Some(tree) = parts.get(&0x3B607) {
        (0..nodes as usize)
            .map(|i| std::array::from_fn(|k| u16::from(tree[i * 4 + k])))
            .collect()
    } else if let Some(tree) = parts.get(&0x3B608) {
        (0..nodes as usize)
            .map(|i| {
                std::array::from_fn(|k| {
                    u16::from_le_bytes([tree[i * 8 + 2 * k], tree[i * 8 + 2 * k + 1]])
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    Some((
        hash,
        TintSource {
            bounds,
            nodes,
            rows,
        },
    ))
}

impl TintSource {
    /// `0x5FA4E0`: the row under `(x, y)`, row 0 with no tree. The split is
    /// each box's midpoint, a coordinate on it taking the high side; no
    /// blend between rows. The literal guard (`x < minX && x > maxX ...`)
    /// can never hold, so a camera outside the bounds walks to an edge leaf.
    pub fn sample(&self, x: f32, y: f32) -> usize {
        if self.nodes.is_empty() {
            return 0;
        }
        let [mut low_x, mut low_y, mut high_x, mut high_y] = self.bounds;
        let mut index = 0usize;
        for _ in 0..64 {
            let Some(node) = self.nodes.get(index) else {
                return 0;
            };
            if node[0] == 0 {
                return usize::from(node[1]);
            }
            let mid_x = (f64::from(low_x) + f64::from(high_x)) * 0.5;
            let mid_y = st((f64::from(low_y) + f64::from(high_y)) * 0.5);
            let right = f64::from(x) >= mid_x;
            let top = y >= mid_y;
            index = usize::from(node[2 * usize::from(right) + usize::from(top)]);
            if right {
                low_x = st(mid_x);
            } else {
                high_x = st(mid_x);
            }
            if top {
                low_y = mid_y;
            } else {
                high_y = mid_y;
            }
        }
        0
    }

    /// The row's seven floats.
    pub fn row(&self, index: usize) -> [f32; 7] {
        self.rows.get(index).copied().unwrap_or([0.0; 7])
    }
}

/// `0x7A47F4`: the distance over which a new row is reached.
const SMOOTH_RANGE: f32 = 50.0;

/// One table's evaluator for one view (`+0x18..+0x2C`): its smoothed row
/// and the camera's last position.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Evaluator {
    pub value: Option<[f32; 7]>,
    pub previous: Option<[f32; 2]>,
}

/// `0x5FA660`'s share of the way to the new row: 1 on the first call or a
/// range of 0, else the distance moved over the range, at most 1.
pub fn movement(previous: Option<[f32; 2]>, x: f32, y: f32, range: f32) -> f32 {
    match previous {
        Some([px, py]) if range != 0.0 => {
            let (dx, dy) = (f64::from(x) - f64::from(px), f64::from(y) - f64::from(py));
            let delta = (dx * dx + dy * dy).sqrt();
            if delta < f64::from(range) {
                st(delta / f64::from(range))
            } else {
                1.0
            }
        }
        _ => 1.0,
    }
}

impl Evaluator {
    /// `0x5FA660` -> `0x5FA570` at the camera's `(x, y)`: the first call takes
    /// the row, later ones move each float `alpha` of the way, stationary
    /// none.
    pub fn update(&mut self, source: Option<&TintSource>, x: f32, y: f32) -> [f32; 7] {
        let alpha = movement(self.previous, x, y, SMOOTH_RANGE);
        self.previous = Some([x, y]);
        let Some(source) = source else {
            self.value = Some([0.0; 7]);
            return [0.0; 7];
        };
        let target = source.row(source.sample(x, y));
        let value = match self.value {
            None => target,
            Some(old) => std::array::from_fn(|k| {
                let a = f64::from(alpha);
                st(a * f64::from(target[k]) + (1.0 - a) * f64::from(old[k]))
            }),
        };
        self.value = Some(value);
        value
    }
}

/// `0x5D77F0`'s mix of the two rows by the Sunrise weight `w`, each float
/// stored once.
pub fn blend(sunrise: [f32; 7], night: [f32; 7], w: f64) -> [f32; 7] {
    std::array::from_fn(|k| st(f64::from(sunrise[k]) * w + f64::from(night[k]) * (1.0 - w)))
}

/// A region's two tables and the player's view's evaluators.
#[derive(Clone, Debug, Default)]
pub struct Zones {
    pub sunrise: Option<TintSource>,
    pub night: Option<TintSource>,
    pub views: [Evaluator; 2],
}

impl Zones {
    pub fn new(bundle: &[u8]) -> Zones {
        let (sunrise, night) = read_tint_sources(bundle);
        Zones {
            sunrise,
            night,
            views: Default::default(),
        }
    }

    /// Layer 3's seven floats at the camera's `(x, y)` with the sky's Sunrise
    /// weight `w` (1 while the sky's transitions are off).
    pub fn update(&mut self, x: f32, y: f32, w: f64) -> [f32; 7] {
        let s = self.views[0].update(self.sunrise.as_ref(), x, y);
        let n = self.views[1].update(self.night.as_ref(), x, y);
        blend(s, n, w)
    }
}
