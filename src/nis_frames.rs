//! The intros' frame tracks (item 157, research note O7, `o7_frames.py` and
//! `o7_frames_spec.json`): the animation nodes a scene's car tracks are
//! made of, `ZPM_Car<n>_t` and `ZPM_Car<n>_q`.
//!
//! A track is a compound (type `0x0F`, `0x6E6910`) of delta leaves: type
//! `0x0A` writes one scalar at each of its output indices (the car's
//! translation) and type `0x0B` four contiguous scalars at each (its
//! quaternion). The leaf holds `N` components of 8- or 16-bit steps and, per
//! component, `[bias, scale, initial]`. The runtime keeps an integer cache
//! per leaf (`0x6EFA20`) and the fraction is taken off the cached row
//! (`0x6EFE40`), so the value is not an interpolation of two rounded keys:
//!
//! - the integer frame is `0x6E4900`'s biased nearest integer (`t - K` for
//!   `t >= 0`, `t + K` below, `K = 0.4999989867210388`, stored as `f32`);
//! - the cache steps forward row by row, resetting to the initials when the
//!   frame goes back, is 0 or is the first; every row and component stores
//!   an `f32`, in groups of four as `(q * scale + current) + bias` for the
//!   first of each and `(q * scale + bias) + current` for the other three
//!   (the tail beyond whole groups takes the first order);
//! - a fraction adds `(q * scale + bias) * fraction` of the next row to the
//!   cached value.
//!
//! The skinned actors' leaves (item 157, research note N68 over O7) are packed:
//! type 20 writes three scalars a channel (a bone's scale or translation),
//! 21 one, 17 a quaternion (its channel a bone index). A packed leaf keeps
//! `keys` rows in blocks of `1 << shift`: a block's first row is absolute
//! (16-bit words), the rest 8-bit deltas on the row before, each channel
//! with a bias and a range for the absolute rows and a delta bias and
//! range for the steps (`0x6E82D0`, `0x6E9780`, `0x6E78F0`, `0x6E89C0`);
//! a run of constant channels follows the rows. The runtime caches the
//! current row and, for 20 and 21, the next row it interpolated towards;
//! a fraction interpolates between the two rows. The quaternion leaf
//! (`0x6ECE60`) keeps x, y, z, a sign bit in the first word's low bit
//! recovers w (`0x6ECAD0`), a delta step keeps the old w until a row at a
//! block's start or a fractional step repairs it, and a fraction blends
//! and renormalises (`0x6ECC80`).

use crate::world_anim::Bank;

/// `0x7C1DA0`, `0x7C1D18`: an absolute word's unit, 1 / 65,535.
const K16: f32 = f32::from_bits(0x3780_0080);
/// `0x7C1D98`, `0x7C1D10`: a delta byte's unit, 1 / 255.
const K8: f32 = f32::from_bits(0x3B80_8081);
/// `0x7C1F3C`: a quaternion delta's first component unit, 1 / 127.
const KQ_X: f32 = f32::from_bits(0x3C01_0204);
/// `0x7C1F40`: its other components' unit, 1 / 255.
const KQ_YZ: f32 = f32::from_bits(0x3B80_8081);
/// `0x7C1F44`: an absolute quaternion's first word unit, 1 / 32,767.
const KQ_ABS_X: f32 = f32::from_bits(0x3800_0100);
/// `0x7C1F48`: its other words' unit, 1 / 65,535.
const KQ_ABS_YZ: f32 = f32::from_bits(0x3780_0080);

/// `0x7C1A3C`: `0x6E4900`'s bias, 0.4999989867210388.
pub const CONVERT_BIAS: f32 = f32::from_bits(0x3EFF_FFDE);

/// `x` as an `f32` stores it, held wide.
fn f(x: f64) -> f64 {
    f64::from(x as f32)
}

/// `0x6E4900`: the integer frame of `t`.
pub fn frame_int(t: f32) -> i32 {
    let bias = f64::from(CONVERT_BIAS);
    let wide = if t >= 0.0 {
        f64::from(t) - bias
    } else {
        f64::from(t) + bias
    };
    f(wide).round_ties_even() as i32
}

/// A delta leaf (types `0x0A` and `0x0B`).
#[derive(Clone, Debug, PartialEq)]
pub struct Delta {
    /// 10 scalars, 11 quaternions.
    pub kind: u16,
    pub frames: usize,
    /// The pose indices written: one a component for 10, the first of
    /// four a quaternion for 11.
    pub outputs: Vec<u16>,
    /// Per component: bias, scale, initial.
    pub params: Vec<[f32; 3]>,
    /// 8 or 16.
    pub bits: u8,
    /// `(frames - 1)` rows of `N` steps.
    pub data: Vec<u8>,
}

impl Delta {
    fn width(&self) -> usize {
        self.params.len()
    }

    /// Row `row`'s steps.
    fn row(&self, row: usize) -> Vec<f32> {
        let n = self.width();
        (0..n)
            .map(|j| {
                if self.bits == 16 {
                    let at = (row * n + j) * 2;
                    self.data
                        .get(at..at + 2)
                        .map_or(0.0, |b| f32::from(u16::from_le_bytes([b[0], b[1]])))
                } else {
                    self.data.get(row * n + j).map_or(0.0, |&b| f32::from(b))
                }
            })
            .collect()
    }

    fn per(&self) -> usize {
        if self.kind == 11 {
            4
        } else {
            1
        }
    }
}

/// A packed leaf's channel: the absolute rows' bias and range, the delta
/// rows' bias and range words (`0x6E78F0`, `0x6E89C0`).
#[derive(Clone, Debug, PartialEq)]
pub struct PackedChannel {
    pub bias: Vec<f32>,
    pub range: Vec<f32>,
    pub delta_bias: Vec<u16>,
    pub delta_range: Vec<u16>,
}

/// A packed leaf (types 20, three values a channel, and 21, one).
#[derive(Clone, Debug, PartialEq)]
pub struct Packed {
    pub kind: u16,
    pub keys: usize,
    pub shift: u8,
    pub channels: Vec<PackedChannel>,
    /// The pose index each channel writes (its first value).
    pub outputs: Vec<u16>,
    /// The rows, blocks of `1 << shift`.
    pub data: Vec<u8>,
    /// The constant channels: pose index and values.
    pub constants: Vec<(u16, Vec<f32>)>,
}

/// A quaternion leaf (type 17): each channel a bone, written at the
/// bone's quaternion slot `12 bone + 4`.
#[derive(Clone, Debug, PartialEq)]
pub struct Quat {
    pub keys: usize,
    pub shift: u8,
    /// Per channel: the delta bias and range words, three each.
    pub channels: Vec<([u16; 3], [u16; 3])>,
    pub outputs: Vec<u16>,
    pub data: Vec<u8>,
    /// The constant channels: pose index and the absolute row's words.
    pub constants: Vec<(u16, [u16; 3])>,
}

/// A node of a track.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Compound { frames: usize, children: Vec<Node> },
    Delta(Delta),
    Packed(Packed),
    Quat(Quat),
}

fn align(x: usize, n: usize) -> usize {
    (x + n - 1) & !(n - 1)
}

impl Node {
    /// The node at `at` in the bank's `.data` (`0x6E2950`'s factory types
    /// 10, 11 and 15; any other type is an error).
    pub fn parse(bank: &Bank, at: usize) -> Result<Node, String> {
        Self::parse_at(bank, at, 0)
    }

    fn parse_at(bank: &Bank, at: usize, depth: usize) -> Result<Node, String> {
        if depth > 4 {
            return Err("frame nodes nest too deep".to_string());
        }
        match bank.u16(at)? {
            0x0F => {
                let count = bank.u16(at + 8)? as usize;
                let frames = bank.u16(at + 10)? as usize;
                let children = (0..count)
                    .map(|child| {
                        Self::parse_at(bank, bank.u32(at + 12 + 4 * child)? as usize, depth + 1)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Node::Compound { frames, children })
            }
            kind @ (0x0A | 0x0B) => {
                let block = bank.u32(at + 4)? as usize;
                let frames = bank.u16(at + 8)? as usize;
                let n = bank.u16(block)? as usize;
                let bits = bank.u8(block + 2)?;
                if bits != 8 && bits != 16 {
                    return Err(format!("a delta leaf of {bits} bits at {at:#x}"));
                }
                let per = if kind == 0x0B { 4 } else { 1 };
                let outputs = (0..n / per)
                    .map(|j| bank.u16(at + 10 + 2 * j))
                    .collect::<Result<Vec<_>, _>>()?;
                let params = (0..n)
                    .map(|j| {
                        let p = block + 4 + 12 * j;
                        Ok([bank.f32(p)?, bank.f32(p + 4)?, bank.f32(p + 8)?])
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let start = block + 4 + 12 * n;
                let size = frames.saturating_sub(1) * n * usize::from(bits) / 8;
                let data = bank
                    .data
                    .get(start..start + size)
                    .ok_or_else(|| format!("a delta leaf's rows past the bank at {at:#x}"))?
                    .to_vec();
                Ok(Node::Delta(Delta {
                    kind,
                    frames,
                    outputs,
                    params,
                    bits,
                    data,
                }))
            }
            kind @ (20 | 21) => {
                let per = if kind == 20 { 3 } else { 1 };
                let keys = bank.u16(at + 12)? as usize;
                let count = bank.u16(at + 14)? as usize;
                let shift = bank.u8(at + 16)?;
                let constant_count = bank.u8(at + 17)? as usize;
                let output_ptr = bank.pointer(at + 4)?;
                let ps = 12 * per;
                let channels = (0..count)
                    .map(|j| {
                        let p = at + 20 + ps * j;
                        let floats = |base: usize| {
                            (0..per)
                                .map(|k| bank.f32(base + 4 * k))
                                .collect::<Result<Vec<_>, _>>()
                        };
                        let words = |base: usize| {
                            (0..per)
                                .map(|k| bank.u16(base + 2 * k))
                                .collect::<Result<Vec<_>, _>>()
                        };
                        Ok(PackedChannel {
                            bias: floats(p)?,
                            range: floats(p + per * 4)?,
                            delta_bias: words(p + per * 8)?,
                            delta_range: words(p + per * 10)?,
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let bs = 1usize << shift;
                let start = at + 20 + ps * count;
                let stride = align(per * count * (bs + 1), 2);
                let mut end = start + (keys / bs) * stride;
                if keys % bs != 0 {
                    end = align(end + per * count * ((keys % bs) + 1), 2);
                }
                if count == 0 {
                    end = align(end + 1, 2);
                }
                let values_at = align(end + 2 * constant_count, 4);
                let outputs = match output_ptr {
                    Some(ptr) if count > 0 => (0..count)
                        .map(|j| bank.u16(ptr + 2 * j))
                        .collect::<Result<Vec<_>, _>>()?,
                    _ => Vec::new(),
                };
                let constants = (0..constant_count)
                    .map(|j| {
                        let values = (0..per)
                            .map(|k| bank.f32(values_at + per * 4 * j + 4 * k))
                            .collect::<Result<Vec<_>, _>>()?;
                        Ok((bank.u16(end + 2 * j)?, values))
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let data = bank
                    .data
                    .get(start..end)
                    .ok_or_else(|| format!("a packed leaf's rows past the bank at {at:#x}"))?
                    .to_vec();
                Ok(Node::Packed(Packed {
                    kind,
                    keys,
                    shift,
                    channels,
                    outputs,
                    data,
                    constants,
                }))
            }
            17 => {
                let keys = bank.u16(at + 4)? as usize;
                let count = bank.u8(at + 6)? as usize;
                let constant_count = bank.u8(at + 7)? as usize;
                let shift = bank.u8(at + 16)?;
                let output_ptr = bank.u32(at + 12)? as usize;
                let bs = 1usize << shift;
                let start = at + 18 + 12 * count;
                let stride = align(3 * count * (bs + 1), 2);
                let mut end = start + (keys / bs) * stride;
                if keys % bs != 0 {
                    end += 3 * count * ((keys % bs) + 1);
                }
                let values_at = align(end + constant_count, 2);
                let channels = (0..count)
                    .map(|j| {
                        let p = at + 18 + 12 * j;
                        let words = |base: usize| -> Result<[u16; 3], String> {
                            Ok([bank.u16(base)?, bank.u16(base + 2)?, bank.u16(base + 4)?])
                        };
                        Ok((words(p)?, words(p + 6)?))
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let outputs = (0..count)
                    .map(|j| Ok(12 * u16::from(bank.u8(output_ptr + j)?) + 4))
                    .collect::<Result<Vec<_>, String>>()?;
                let constants = (0..constant_count)
                    .map(|j| {
                        let slot = 12 * u16::from(bank.u8(end + j)?) + 4;
                        let p = values_at + 6 * j;
                        Ok((slot, [bank.u16(p)?, bank.u16(p + 2)?, bank.u16(p + 4)?]))
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let data = bank
                    .data
                    .get(start..end)
                    .ok_or_else(|| format!("a quaternion leaf's rows past the bank at {at:#x}"))?
                    .to_vec();
                Ok(Node::Quat(Quat {
                    keys,
                    shift,
                    channels,
                    outputs,
                    data,
                    constants,
                }))
            }
            other => Err(format!("frame node type {other:#x} at {at:#x}")),
        }
    }

    /// The node's frame count: a track's length.
    pub fn length(&self) -> f32 {
        match self {
            Node::Compound { frames, .. } => *frames as f32,
            Node::Delta(delta) => delta.frames as f32,
            Node::Packed(packed) => packed.keys as f32,
            Node::Quat(quat) => quat.keys as f32,
        }
    }

    fn leaves(&self) -> usize {
        match self {
            Node::Compound { children, .. } => children.len(),
            _ => 1,
        }
    }
}

// ---------------------------------------------------------------- packed rows

/// Row `index` of a packed leaf's data: `per` values a channel, 16-bit
/// at a block's start and 8-bit after.
fn packed_row(
    data: &[u8],
    per: usize,
    channels: usize,
    shift: u8,
    stride: usize,
    index: usize,
) -> Vec<Vec<u32>> {
    let bs = 1usize << shift;
    let (block, within) = (index / bs, index % bs);
    let absolute = within == 0;
    let mut p = block * stride;
    if !absolute {
        p += per * channels * (within + 1);
    }
    let unit = if absolute { 2 } else { 1 };
    (0..channels)
        .map(|j| {
            (0..per)
                .map(|k| {
                    let at = p + per * unit * j + unit * k;
                    if absolute {
                        data.get(at..at + 2)
                            .map_or(0, |b| u32::from(u16::from_le_bytes([b[0], b[1]])))
                    } else {
                        data.get(at).map_or(0, |&b| u32::from(b))
                    }
                })
                .collect()
        })
        .collect()
}

impl Packed {
    fn per(&self) -> usize {
        if self.kind == 20 {
            3
        } else {
            1
        }
    }

    fn stride(&self) -> usize {
        align(
            self.per() * self.channels.len() * ((1usize << self.shift) + 1),
            2,
        )
    }

    fn row(&self, index: usize) -> Vec<Vec<u32>> {
        packed_row(
            &self.data,
            self.per(),
            self.channels.len(),
            self.shift,
            self.stride(),
            index,
        )
    }

    /// `0x6E78F0`, `0x6E89C0`: the channel's coefficients: the absolute
    /// scale, the delta bias and the delta scale.
    fn coefficients(&self) -> Vec<(Vec<f32>, Vec<f32>, Vec<f32>)> {
        self.channels
            .iter()
            .map(|channel| {
                let absolute = channel
                    .range
                    .iter()
                    .map(|&r| f(f64::from(K16) * f64::from(r)) as f32)
                    .collect();
                let delta_bias = channel
                    .delta_bias
                    .iter()
                    .zip(&channel.range)
                    .map(|(&q, &r)| {
                        ((f64::from(q) * f64::from(r) * f64::from(K16)) * 2.0 - f64::from(r)) as f32
                    })
                    .collect();
                let delta_scale = channel
                    .delta_range
                    .iter()
                    .zip(&channel.range)
                    .map(|(&q, &r)| {
                        let inner = f(f64::from(q) * f64::from(r) * f64::from(K16) * 2.0);
                        (f64::from(K8) * inner) as f32
                    })
                    .collect();
                (absolute, delta_bias, delta_scale)
            })
            .collect()
    }

    /// The absolute row at `index` (a block's start).
    fn absolute(
        &self,
        index: usize,
        coefficients: &[(Vec<f32>, Vec<f32>, Vec<f32>)],
    ) -> Vec<Vec<f32>> {
        self.row(index)
            .iter()
            .zip(coefficients)
            .zip(&self.channels)
            .map(|((row, (scale, _, _)), channel)| {
                row.iter()
                    .zip(scale)
                    .zip(&channel.bias)
                    .map(|((&q, &s), &b)| (f64::from(q) * f64::from(s) + f64::from(b)) as f32)
                    .collect()
            })
            .collect()
    }

    /// A delta row stepped onto `values`, forward or back.
    fn step(
        &self,
        values: &[Vec<f32>],
        rows: &[Vec<u32>],
        coefficients: &[(Vec<f32>, Vec<f32>, Vec<f32>)],
        forward: bool,
    ) -> Vec<Vec<f32>> {
        let per = self.per();
        values
            .iter()
            .zip(rows)
            .zip(coefficients)
            .map(|((value, row), (_, delta_bias, delta_scale))| {
                value
                    .iter()
                    .enumerate()
                    .map(|(j, &current)| {
                        let mut d = f64::from(row[j]) * f64::from(delta_scale[j])
                            + f64::from(delta_bias[j]);
                        if per == 3 && j == 2 {
                            d = f(d);
                        }
                        (if forward {
                            f64::from(current) + d
                        } else {
                            f64::from(current) - d
                        }) as f32
                    })
                    .collect()
            })
            .collect()
    }
}

/// A packed leaf's cache: the current row, its values, and the next row
/// interpolated towards (`-1` for none).
#[derive(Clone, Debug, PartialEq)]
struct PackedCache {
    current: i32,
    values: Vec<Vec<f32>>,
    next: i32,
    next_values: Vec<Vec<f32>>,
}

/// `0x6E82D0`, `0x6E9780`: one packed leaf at `t`.
fn evaluate_packed(
    packed: &Packed,
    cache: &mut PackedCache,
    t: f32,
    backward: bool,
    pose: &mut [f32],
) {
    let per = packed.per();
    let channels = packed.channels.len();
    if channels > 0 {
        let original = frame_int(t);
        let last = packed.keys.saturating_sub(1) as i32;
        let cur = original.clamp(0, last.max(0));
        let bs = 1i32 << packed.shift;
        let coefficients = packed.coefficients();
        let mut old = cache.current;
        let mut values = std::mem::take(&mut cache.values);
        if cur == cache.next {
            values = std::mem::take(&mut cache.next_values);
            old = cur;
            cache.next = -1;
        } else if old == -1 || old / bs != cur / bs || cur % bs == 0 || (cur < old && !backward) {
            let start = cur / bs * bs;
            values = packed.absolute(start as usize, &coefficients);
            old = start;
        }
        if cur > old {
            for k in old + 1..=cur {
                values = packed.step(&values, &packed.row(k as usize), &coefficients, true);
            }
        } else if cur < old {
            for k in (cur + 1..=old).rev() {
                values = packed.step(&values, &packed.row(k as usize), &coefficients, false);
            }
        }
        cache.current = cur;
        cache.values = values.clone();
        let mut out = values;
        let stored = f64::from(original as f32);
        if f64::from(t) != stored && cur < last {
            let next = cur + 1;
            let next_values = if next == cache.next {
                cache.next_values.clone()
            } else if next % bs == 0 {
                packed.absolute(next as usize, &coefficients)
            } else {
                packed.step(
                    &cache.values,
                    &packed.row(next as usize),
                    &coefficients,
                    true,
                )
            };
            cache.next = next;
            cache.next_values = next_values.clone();
            let fraction = f(f64::from(t) - stored);
            out = cache
                .values
                .iter()
                .zip(&next_values)
                .map(|(a, b)| {
                    a.iter()
                        .zip(b)
                        .map(|(&a, &b)| {
                            ((f64::from(b) - f64::from(a)) * fraction + f64::from(a)) as f32
                        })
                        .collect()
                })
                .collect();
        }
        for (channel, &output) in packed.outputs.iter().enumerate() {
            for k in 0..per {
                if let Some(slot) = pose.get_mut(usize::from(output) + k) {
                    *slot = out[channel][k];
                }
            }
        }
    }
    for (index, values) in &packed.constants {
        for (k, &value) in values.iter().enumerate() {
            if let Some(slot) = pose.get_mut(usize::from(*index) + k) {
                *slot = value;
            }
        }
    }
}

// ---------------------------------------------------------------- quaternions

/// `0x6ECAD0`: x, y and z made a unit quaternion: past unit length they are
/// scaled down and w is 0, else w is the remainder with the row's sign.
fn quat_repair(v: [f32; 3], negative: bool, norm: Option<f64>) -> [f32; 4] {
    let n = norm.unwrap_or_else(|| {
        (f64::from(v[0]) * f64::from(v[0]) + f64::from(v[1]) * f64::from(v[1]))
            + f64::from(v[2]) * f64::from(v[2])
    });
    if n > 1.0 {
        let inv = 1.0 / n.sqrt();
        [
            (f64::from(v[0]) * inv) as f32,
            (f64::from(v[1]) * inv) as f32,
            (f64::from(v[2]) * inv) as f32,
            0.0,
        ]
    } else {
        let w = (1.0 - n).sqrt();
        [v[0], v[1], v[2], (if negative { -w } else { w }) as f32]
    }
}

/// `0x6ECB40`: an absolute row's three words as a quaternion.
fn quat_absolute(words: &[u32]) -> [f32; 4] {
    let v = [
        (f64::from(words[0] >> 1) * (2.0 * f64::from(KQ_ABS_X)) - 1.0) as f32,
        (f64::from(words[1]) * (2.0 * f64::from(KQ_ABS_YZ)) - 1.0) as f32,
        (f64::from(words[2]) * (2.0 * f64::from(KQ_ABS_YZ)) - 1.0) as f32,
    ];
    quat_repair(v, words[0] & 1 == 1, None)
}

impl Quat {
    fn stride(&self) -> usize {
        align(3 * self.channels.len() * ((1usize << self.shift) + 1), 2)
    }

    fn row(&self, index: usize) -> Vec<Vec<u32>> {
        packed_row(
            &self.data,
            3,
            self.channels.len(),
            self.shift,
            self.stride(),
            index,
        )
    }

    /// `0x6ECA40`: each channel's delta bias and range.
    fn coefficients(&self) -> Vec<([f32; 3], [f32; 3])> {
        self.channels
            .iter()
            .map(|(bias, range)| {
                (
                    bias.map(|q| (f64::from(q) * (2.0 * f64::from(KQ_ABS_YZ)) - 1.0) as f32),
                    range.map(|q| (f64::from(q) * (2.0 * f64::from(KQ_ABS_YZ))) as f32),
                )
            })
            .collect()
    }

    /// A delta row stepped onto `values`; `repair` (the fractional next
    /// key) recovers w from the stepped x, y, z with the z sum kept wide.
    fn step(
        &self,
        values: &[[f32; 4]],
        rows: &[Vec<u32>],
        coefficients: &[([f32; 3], [f32; 3])],
        forward: bool,
        repair: bool,
    ) -> Vec<[f32; 4]> {
        values
            .iter()
            .zip(rows)
            .zip(coefficients)
            .map(|((v, row), (bias, range))| {
                let ds = [
                    f64::from(row[0] >> 1) * f64::from(range[0]) * f64::from(KQ_X)
                        + f64::from(bias[0]),
                    f64::from(row[1]) * f64::from(range[1]) * f64::from(KQ_YZ) + f64::from(bias[1]),
                    f(f64::from(row[2]) * f64::from(range[2]) * f64::from(KQ_YZ)
                        + f64::from(bias[2])),
                ];
                let direction = if forward { 1.0 } else { -1.0 };
                let wide = [
                    f64::from(v[0]) + direction * ds[0],
                    f64::from(v[1]) + direction * ds[1],
                    f64::from(v[2]) + direction * ds[2],
                ];
                let xyz = [wide[0] as f32, wide[1] as f32, wide[2] as f32];
                if repair {
                    let norm = (wide[2] * f64::from(xyz[2])
                        + f64::from(xyz[1]) * f64::from(xyz[1]))
                        + f64::from(xyz[0]) * f64::from(xyz[0]);
                    quat_repair(xyz, row[0] & 1 == 1, Some(norm))
                } else {
                    [xyz[0], xyz[1], xyz[2], v[3]]
                }
            })
            .collect()
    }
}

/// `0x6ECC80`: two quaternions blended by `fraction` and renormalised.
fn quat_blend(a: [f32; 4], b: [f32; 4], fraction: f64) -> [f32; 4] {
    let x = (f64::from(b[0]) - f64::from(a[0])) * fraction + f64::from(a[0]);
    let y = (f64::from(b[1]) - f64::from(a[1])) * fraction + f64::from(a[1]);
    let z = f((f64::from(b[2]) - f64::from(a[2])) * fraction + f64::from(a[2]));
    let w = (f64::from(b[3]) - f64::from(a[3])) * fraction + f64::from(a[3]);
    let wf = f(w);
    let n = ((w * wf + z * z) + y * y) + x * x;
    let inv = 1.0 / n.sqrt();
    let ivf = f(inv);
    [
        (x * inv) as f32,
        (y * ivf) as f32,
        (z * ivf) as f32,
        (wf * ivf) as f32,
    ]
}

/// A quaternion leaf's cache.
#[derive(Clone, Debug, PartialEq)]
struct QuatCache {
    current: i32,
    values: Vec<[f32; 4]>,
}

/// `0x6ECE60`: one quaternion leaf at `t`.
fn evaluate_quat(quat: &Quat, cache: &mut QuatCache, t: f32, backward: bool, pose: &mut [f32]) {
    let original = frame_int(t);
    let last = quat.keys.saturating_sub(1) as i32;
    let cur = original.clamp(0, last.max(0));
    let bs = 1i32 << quat.shift;
    let coefficients = quat.coefficients();
    let mut old = cache.current;
    let mut values = std::mem::take(&mut cache.values);
    let changed = cur != old;
    if old == -1 || old / bs != cur / bs || cur % bs == 0 || (cur < old && !backward) {
        let start = cur / bs * bs;
        values = quat
            .row(start as usize)
            .iter()
            .map(|row| quat_absolute(row))
            .collect();
        old = start;
    }
    if cur > old {
        for k in old + 1..=cur {
            values = quat.step(&values, &quat.row(k as usize), &coefficients, true, false);
        }
    } else if cur < old {
        for k in (cur + 1..=old).rev() {
            values = quat.step(&values, &quat.row(k as usize), &coefficients, false, false);
        }
    }
    if changed && cur % bs != 0 {
        let signs = quat.row(cur as usize);
        values = values
            .iter()
            .zip(&signs)
            .map(|(v, row)| quat_repair([v[0], v[1], v[2]], row[0] & 1 == 1, None))
            .collect();
    }
    cache.current = cur;
    cache.values = values.clone();
    let mut out = values;
    let stored = f64::from(original as f32);
    if f64::from(t) != stored && cur < last {
        let next = cur + 1;
        let next_values: Vec<[f32; 4]> = if next % bs == 0 {
            quat.row(next as usize)
                .iter()
                .map(|row| quat_absolute(row))
                .collect()
        } else {
            quat.step(
                &cache.values,
                &quat.row(next as usize),
                &coefficients,
                true,
                true,
            )
        };
        let fraction = f(f64::from(t) - stored);
        out = cache
            .values
            .iter()
            .zip(&next_values)
            .map(|(&a, &b)| quat_blend(a, b, fraction))
            .collect();
    }
    for (channel, &output) in quat.outputs.iter().enumerate() {
        for k in 0..4 {
            if let Some(slot) = pose.get_mut(usize::from(output) + k) {
                *slot = out[channel][k];
            }
        }
    }
    for (index, words) in &quat.constants {
        let value = quat_absolute(&[
            u32::from(words[0]),
            u32::from(words[1]),
            u32::from(words[2]),
        ]);
        for k in 0..4 {
            if let Some(slot) = pose.get_mut(usize::from(*index) + k) {
                *slot = value[k];
            }
        }
    }
}

/// One leaf's integer cache (`+0x10` and `+0x14` of the leaf).
#[derive(Clone, Debug, PartialEq)]
struct Cache {
    current: i32,
    values: Vec<f32>,
}

/// A leaf's cache, by its kind.
#[derive(Clone, Debug, PartialEq)]
enum LeafCache {
    Delta(Cache),
    Packed(PackedCache),
    Quat(QuatCache),
}

impl LeafCache {
    fn fresh(node: &Node) -> LeafCache {
        match node {
            Node::Packed(_) => LeafCache::Packed(PackedCache {
                current: -1,
                values: Vec::new(),
                next: -1,
                next_values: Vec::new(),
            }),
            Node::Quat(_) => LeafCache::Quat(QuatCache {
                current: -1,
                values: Vec::new(),
            }),
            _ => LeafCache::Delta(Cache {
                current: -1,
                values: Vec::new(),
            }),
        }
    }
}

/// A track with its caches.
#[derive(Clone, Debug)]
pub struct Track {
    pub node: Node,
    /// One for each leaf, in child order.
    caches: Vec<LeafCache>,
    /// The evaluator's backward flag (none of the installed actors').
    pub backward: bool,
}

impl Track {
    pub fn new(node: Node) -> Track {
        let caches = match &node {
            Node::Compound { children, .. } => children.iter().map(LeafCache::fresh).collect(),
            leaf => vec![LeafCache::fresh(leaf)],
        };
        Track {
            node,
            caches,
            backward: false,
        }
    }

    pub fn length(&self) -> f32 {
        self.node.length()
    }

    /// The caches forgotten, as a fresh leaf's.
    pub fn reset(&mut self) {
        let _ = self.node.leaves();
        for (cache, node) in self.caches.iter_mut().zip(match &self.node {
            Node::Compound { children, .. } => children.iter().collect::<Vec<_>>(),
            leaf => vec![leaf],
        }) {
            *cache = LeafCache::fresh(node);
        }
    }

    /// Writes frame `t`'s components into `pose` (`0x6E6910` visits the
    /// children last to first; a component a track does not write keeps the
    /// caller's value).
    pub fn evaluate(&mut self, t: f32, pose: &mut [f32]) {
        let backward = self.backward;
        match &self.node {
            Node::Compound { children, .. } => {
                for (index, child) in children.iter().enumerate().rev() {
                    evaluate_leaf(child, &mut self.caches[index], t, backward, pose);
                }
            }
            leaf => evaluate_leaf(leaf, &mut self.caches[0], t, backward, pose),
        }
    }
}

fn evaluate_leaf(node: &Node, cache: &mut LeafCache, t: f32, backward: bool, pose: &mut [f32]) {
    match (node, cache) {
        (Node::Delta(delta), LeafCache::Delta(cache)) => evaluate_delta(delta, cache, t, pose),
        (Node::Packed(packed), LeafCache::Packed(cache)) => {
            evaluate_packed(packed, cache, t, backward, pose)
        }
        (Node::Quat(quat), LeafCache::Quat(cache)) => evaluate_quat(quat, cache, t, backward, pose),
        _ => {}
    }
}

/// `0x6EFA20` and `0x6EFE40`: one delta leaf at `t`.
fn evaluate_delta(delta: &Delta, cache: &mut Cache, t: f32, pose: &mut [f32]) {
    let n = delta.width();
    let original = frame_int(t);
    let last = delta.frames.saturating_sub(1) as i32;
    let target = original.clamp(0, last.max(0));
    let mut old = cache.current;
    let mut values = std::mem::take(&mut cache.values);
    if values.len() != n {
        values = delta.params.iter().map(|p| p[2]).collect();
    }
    if target != old {
        if target < old || target == 0 || old == -1 {
            values = delta.params.iter().map(|p| p[2]).collect();
            old = 0;
        }
        let whole = n / 4 * 4;
        for row in old..target {
            let steps = delta.row(row as usize);
            for (j, &[bias, scale, _]) in delta.params.iter().enumerate() {
                let product = f64::from(steps[j]) * f64::from(scale);
                let sum = if j < whole && j % 4 != 0 {
                    (product + f64::from(bias)) + f64::from(values[j])
                } else {
                    (product + f64::from(values[j])) + f64::from(bias)
                };
                values[j] = sum as f32;
            }
        }
    }
    cache.current = target;
    cache.values = values.clone();
    let stored = f64::from(original as f32);
    let mut out = values;
    if f64::from(t) != stored && original + 1 < delta.frames as i32 {
        // A negative integer before the data is outside the installed
        // tracks' domain (the research excludes it).
        if original >= -1 {
            if original == -1 {
                out = delta.params.iter().map(|p| p[2]).collect();
            }
            if original + 1 > 0 {
                let fraction = f(f64::from(t) - stored);
                let steps = delta.row(original as usize);
                for (j, &[bias, scale, _]) in delta.params.iter().enumerate() {
                    out[j] = f((f64::from(steps[j]) * f64::from(scale) + f64::from(bias))
                        * fraction
                        + f64::from(out[j])) as f32;
                }
            }
        }
    }
    let per = delta.per();
    for (index, &output) in delta.outputs.iter().enumerate() {
        for k in 0..per {
            if let Some(slot) = pose.get_mut(usize::from(output) + k) {
                *slot = out[index * per + k];
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn the_integer_frame_is_the_biased_nearest() {
        // `conversion_vectors` of `o7_frames_spec.json`, from the model.
        let cases = [
            (-2.25f32, -2),
            (-1.25, -1),
            (-0.25, 0),
            (0.0, 0),
            (0.25, 0),
            (0.999_999_9, 1),
            (1.0, 1),
            (1.000_000_1, 1),
            (7.5, 7),
            (65_535.0, 65_534),
            (65_536.0, 65_536),
        ];
        for (t, want) in cases {
            assert_eq!(frame_int(t), want, "frame_int({t})");
        }
    }
}
