//! The mix maps (item 38, research note O3 W1 and W7,
//! `tools/research-open/OPEN.md`): `SOUND/MIXMAPS/*.mxb`, the graph every
//! sound's channel levels come out of.
//!
//! A map holds nine families, one a pool (0 the game's global sounds, 1 the
//! player's car, 2 the opponents, 3 traffic, 4 the fountains, 5 the
//! collisions, 6 the wooshes, 7 the planes, 8 the train). A family has
//! **controls** (`[code, config, scale]`: a game value through a private
//! shape and an outer curve, `0x477B60`, `0x477BD0`), **externals** (fades
//! a watched value starts and stops, `0x468D40` and its modes `0x468960`,
//! `0x468A70`, `0x468BD0`), **spatial** records (a source's level by its
//! distance and side from the listener, one profile a camera view,
//! `0x468580`), **subchannels** and **masters** (`-k` and their inputs held
//! to `[-k - 10,000, k]`, `0x467460`), and each master's **outputs** (an
//! offset, a slot and a spatial input, `0x477AA0`): the packed gain and pan
//! a sound object reads its channel by (`0x45E390`, `0x45E3B0`).
//!
//! A connection word names its input: the top nibble the kind (0 a
//! control's output, 3 a subchannel, 9 a spatial record, `B` an external),
//! bits 16 to 19 the family and the low twelve the record. A record of
//! another family is the sum of that family's instances (`0x4789B8`); the
//! families are evaluated in order each tick, so what one reads of a later
//! family is that family's last tick (`0x478FE0`).
//!
//! The arithmetic is the research's (`w1_spec.py`, `w5_sputter.py`), its
//! kernels `sound_mix`'s. The instances, what each reads and which sound
//! reads which channel are `mix_wiring`'s (research note N1).

use crate::sound_mix::{gain_from_level, log_level, shape, SILENT};

/// `0x78A6C8`: 1 / 32,767.
const SCALE: f64 = 3.051_850_944_757_461_5e-5;
/// `0x78A72C`: 1 / 32,768.
const RAMP: f64 = 1.0 / 32_768.0;
/// `0x78A728`: a fade's tick, milliseconds (60 a second).
const TICK_MS: f32 = 16.666_67;
/// The value a missing source reads (`0x7EDE80`).
pub const MISSING: i32 = 32_767;

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn s16(word: u32) -> i32 {
    i32::from(word as u16 as i16)
}

/// A spatial profile: its id (the second nibble its camera view), its four
/// quadrants' shapes and near and far distances.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub id: u32,
    pub shapes: u32,
    pub quadrants: [u32; 4],
}

impl Profile {
    /// The camera view the profile answers (`0x46D7E0`).
    pub fn view(&self) -> u32 {
        (self.id >> 24) & 15
    }

    /// `0x4685D0`: bits 12 to 15 pick the distance, 1 the car's, 0 the
    /// camera's.
    pub fn car_distance(&self) -> bool {
        (self.id >> 12) & 15 == 1
    }

    /// Bits 8 to 11 pick the angle, 1 the car's, 0 the camera's.
    pub fn car_angle(&self) -> bool {
        (self.id >> 8) & 15 == 1
    }

    /// The four quadrants' shapes and distances. The shape nibbles lie at
    /// bits 28, 16, 24 and 20 in quadrant order (`0x46869C`, `0x468701`,
    /// `0x468768`, `0x4687CA`): `0x66440000` is 6, 4, 6, 4.
    pub fn quadrants(&self) -> [crate::sound_mix::Quadrant; 4] {
        const SHIFTS: [u32; 4] = [28, 16, 24, 20];
        std::array::from_fn(|q| {
            let word = self.quadrants[q];
            crate::sound_mix::Quadrant::new(
                ((self.shapes >> SHIFTS[q]) & 15) as u8,
                (word & 0x7FFF) as i32,
                ((word >> 16) & 0x7FFF) as i32,
            )
        })
    }
}

/// A spatial record: the position controller it reads (`head` low byte, its
/// sound subtype) and its profiles.
#[derive(Clone, Debug, PartialEq)]
pub struct Spatial {
    pub head: u32,
    pub profiles: Vec<Profile>,
}

impl Spatial {
    /// The position controller's subtype (`0x80` the car, `0xB0` and `0xC0`
    /// the right and left wheels, `0xA0` the tunnel's).
    pub fn controller(&self) -> u32 {
        (self.head & 0xFF) >> 4
    }

    /// `0x46D7E0`, `0x468580` to `0x4684B0`: the profile for a camera view,
    /// the first that names it, else the record's first row (N79).
    pub fn profile(&self, view: u32) -> Option<&Profile> {
        self.profiles
            .iter()
            .find(|profile| profile.view() == view)
            .or_else(|| self.profiles.first())
    }
}

/// A subchannel or a master: its bound `k` and its inputs; a master also
/// its object and its outputs.
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    pub k: i32,
    pub target: u32,
    pub inputs: Vec<u32>,
    pub mappings: Vec<u32>,
}

/// One family's records.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Family {
    pub controls: Vec<[u32; 3]>,
    pub spatial: Vec<Spatial>,
    pub subs: Vec<Channel>,
    pub masters: Vec<Channel>,
    pub externals: Vec<[u32; 7]>,
}

/// A mix map.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MixMap {
    pub families: Vec<Family>,
}

impl MixMap {
    /// `0x4802xx`'s loader: `+4` the family count, `+8` the offsets; each
    /// family's header gives its blocks' offsets (controls `+4`, spatial
    /// `+8`, subchannels `+C`, masters `+10`, outputs `+14`, externals
    /// `+18`), each block a count and records from `+16`.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let count = u32_at(bytes, 4)? as usize;
        let table = u32_at(bytes, 8)? as usize;
        let offsets: Vec<usize> = (0..count)
            .map(|i| u32_at(bytes, table + 4 * i).map(|o| o as usize))
            .collect::<Option<_>>()?;
        let mut families = Vec::with_capacity(count);
        for (index, &base) in offsets.iter().enumerate() {
            let end = offsets.get(index + 1).copied().unwrap_or(bytes.len());
            let header: Vec<i32> = (0..7)
                .map(|i| u32_at(bytes, base + 4 * i).map(|w| w as i32))
                .collect::<Option<_>>()?;
            let block = |lane: usize| -> Option<(usize, usize)> {
                let relative = header[lane];
                if relative < 0 {
                    return None;
                }
                let at = base + relative as usize;
                let stop = header
                    .iter()
                    .filter(|&&x| x > relative)
                    .map(|&x| base + x as usize)
                    .min()
                    .unwrap_or(end)
                    .min(end);
                Some((at, stop))
            };
            let records = |lane: usize, size: &dyn Fn(u32) -> usize| -> Vec<Vec<u32>> {
                let Some((at, stop)) = block(lane) else {
                    return Vec::new();
                };
                let n = u32_at(bytes, at).unwrap_or(0) as usize;
                let mut out = Vec::with_capacity(n);
                let mut pos = at + 16;
                for _ in 0..n {
                    let Some(word) = u32_at(bytes, pos) else {
                        break;
                    };
                    let length = size(word);
                    if pos + length > stop {
                        break;
                    }
                    out.push(
                        (0..length / 4)
                            .filter_map(|k| u32_at(bytes, pos + 4 * k))
                            .collect(),
                    );
                    pos += length;
                }
                out
            };
            let controls = records(1, &|_| 12)
                .into_iter()
                .map(|w| [w[0], w[1], w[2]])
                .collect();
            let spatial = records(2, &|w| 4 + 24 * ((w >> 24) & 15) as usize)
                .into_iter()
                .map(|w| Spatial {
                    head: w[0],
                    profiles: w[1..]
                        .chunks_exact(6)
                        .map(|p| Profile {
                            id: p[0],
                            shapes: p[1],
                            quadrants: [p[2], p[3], p[4], p[5]],
                        })
                        .collect(),
                })
                .collect();
            let channel_size = |w: u32| {
                8 + if w & 0x1000_0000 != 0 { 0 } else { 4 } + 4 * ((w >> 16) & 255) as usize
            };
            let channel = |w: Vec<u32>| {
                let special = w[0] & 0x1000_0000 != 0;
                let first = if special { 2 } else { 3 };
                Channel {
                    k: s16(w[1] >> 16),
                    target: if special { 0 } else { w[2] },
                    inputs: w[first..].to_vec(),
                    mappings: Vec::new(),
                }
            };
            let subs = records(3, &channel_size).into_iter().map(channel).collect();
            let mut masters: Vec<Channel> =
                records(4, &channel_size).into_iter().map(channel).collect();
            // The outputs, one run a master in master order (`0x48050E`):
            // a tag whose low nibble counts the words after it.
            if let Some((at, stop)) = block(5) {
                let mut pos = at;
                for master in &mut masters {
                    let Some(tag) = u32_at(bytes, pos) else {
                        break;
                    };
                    let n = (tag & 15) as usize;
                    if pos + 4 * (n + 1) > stop {
                        break;
                    }
                    master.mappings = (0..n)
                        .filter_map(|k| u32_at(bytes, pos + 4 + 4 * k))
                        .collect();
                    pos += 4 * (n + 1);
                }
            }
            let externals = records(6, &|_| 28)
                .into_iter()
                .map(|w| [w[0], w[1], w[2], w[3], w[4], w[5], w[6]])
                .collect();
            families.push(Family {
                controls,
                spatial,
                subs,
                masters,
                externals,
            });
        }
        Some(MixMap { families })
    }
}

/// `0x477B60`, `0x477BD0`: a control's level from its source through its
/// private shape, its config and its scale.
pub fn control(source: i32, config: i32, scale: i32, curve: u8) -> i32 {
    let private = shape(curve, source.clamp(0, 32_767));
    let base = if config < 0 { 0 } else { config & 0x7FFF };
    let difference = 32_767 - gain_from_level(if config < 0 { config } else { -base });
    let amplitude = 32_767 - ((i64::from(32_767 - private) * i64::from(difference)) >> 15) as i32;
    ((i64::from(log_level(amplitude) + base) * i64::from(scale)) >> 15) as i32
}

/// An external fade's state (`0x468900`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fade {
    pub output: i32,
    elapsed: f32,
    release: f32,
    old: i32,
    active: bool,
    ramp: i32,
}

/// `0x468D40`: one tick of an external `record` watching `watched`, scaled
/// by `scale`, `dt` seconds on: mode 0 a shape run once a start, 1 the
/// same held `record[5]` ticks, 2 held while watched and released after.
pub fn fade_step(state: &mut Fade, record: &[u32; 7], watched: i32, scale: i32, dt: f32) {
    let target = s16(record[1]);
    if state.elapsed == 0.0 && watched == 0 {
        state.output = 0;
        state.release = 0.0;
        state.active = false;
        return;
    }
    state.elapsed += dt * 1000.0;
    let rise = (record[4] & 4095) as f32 * TICK_MS;
    let hold = (record[5] & 4095) as f32 * TICK_MS;
    let fall = (record[6] & 4095) as f32 * TICK_MS;
    let rise_shape = ((record[4] >> 12) & 15) as u8;
    let fall_shape = ((record[6] >> 12) & 15) as u8;
    let toward = |value: i32| if target < 0 { value } else { 32_767 - value };
    let point = |t: f32, span: f32| (t * 32_767.0 / span) as i32;
    match (record[0] >> 24) & 15 {
        2 => {
            if rise > state.elapsed {
                if watched == 0 {
                    state.elapsed = rise;
                    state.ramp = 0;
                    state.active = true;
                    state.old = state.output;
                } else {
                    state.ramp = toward(shape(rise_shape, point(state.elapsed, rise)));
                }
            } else if watched == 0 {
                if state.release == 0.0 {
                    state.release = state.elapsed;
                }
                let delta = state.elapsed - state.release;
                if delta >= fall {
                    state.active = false;
                    state.old = 0;
                    state.elapsed = 0.0;
                    state.release = 0.0;
                    state.ramp = 32_767;
                } else {
                    let p = (32_767.0 - delta * 32_767.0 / fall) as i32;
                    state.ramp = toward(shape(fall_shape, p));
                }
            } else if watched == 1 && state.release != 0.0 {
                state.elapsed = 0.0;
                state.release = 0.0;
                state.active = true;
                state.old = state.output;
                state.ramp = 32_767;
            } else {
                state.elapsed = rise;
                state.active = false;
                state.old = 0;
                state.release = 0.0;
                state.ramp = 0;
            }
        }
        mode => {
            let hold = if mode == 1 { hold } else { 0.0 };
            if rise > state.elapsed {
                state.ramp = toward(shape(rise_shape, point(state.elapsed, rise)));
            } else if mode == 1 && state.elapsed - rise <= hold {
                state.ramp = 0;
            } else if state.elapsed - (rise + hold) >= fall {
                state.elapsed = 0.0;
                state.ramp = 32_767;
            } else {
                let p = ((32_767.0 - (state.elapsed - (rise + hold)) * 32_767.0 / fall) as i32)
                    .clamp(0, 32_767);
                state.ramp = toward(shape(fall_shape, p));
            }
        }
    }
    let fraction = f64::from(32_767 - state.ramp) * RAMP;
    let level = if !state.active {
        (fraction * f64::from(target)) as i32
    } else if watched == 0 {
        (fraction * f64::from(state.old)) as i32
    } else {
        (fraction * f64::from(target.wrapping_sub(state.old))) as i32 + state.old
    };
    state.output = (f64::from(scale) * SCALE * f64::from(level)) as i32;
}

/// A position controller's view of a source (`0x45DF00`): whole metres
/// from the camera and from the car, and the angle round each.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub camera_distance: i32,
    pub car_distance: i32,
    pub camera_angle: u16,
    pub car_angle: u16,
}

/// One instance's live state.
#[derive(Clone, Debug, Default)]
pub struct Instance {
    pub family: usize,
    controls: Vec<i32>,
    fades: Vec<Fade>,
    spatial: Vec<(i32, u16)>,
    subs: Vec<i32>,
    /// Each output group's sixteen packed slots (`gain | pan << 16`), by
    /// the group's object id masked `!0xF`, in master order (`0x480420`:
    /// masters aiming at one object share one array).
    pub outputs: Vec<(u32, [u32; 16])>,
}

impl Instance {
    pub fn new(map: &MixMap, family: usize) -> Self {
        let f = map.families.get(family).cloned().unwrap_or_default();
        let mut outputs: Vec<(u32, [u32; 16])> = Vec::new();
        for master in &f.masters {
            let group = master.target & !0xF;
            if !outputs.iter().any(|(id, _)| *id == group) {
                outputs.push((group, [0; 16]));
            }
        }
        Instance {
            family,
            controls: vec![0; f.controls.len()],
            fades: vec![Fade::default(); f.externals.len()],
            spatial: vec![(SILENT, 0); f.spatial.len()],
            subs: vec![0; f.subs.len()],
            outputs,
        }
    }

    /// A group's sixteen slots, `None` for a group no master aims at.
    pub fn slots(&self, group: u32) -> Option<&[u32; 16]> {
        self.outputs
            .iter()
            .find(|(id, _)| *id == group & !0xF)
            .map(|(_, slots)| slots)
    }

    /// A record's value as another record reads it (`0x4789B8`): a
    /// control's level, a subchannel's, a spatial record's or an external's
    /// output by a connection word's kind and index.
    fn record(&self, word: u32) -> i32 {
        let index = (word & 0xFFF) as usize;
        match word >> 28 {
            0 => self.controls.get(index).copied().unwrap_or(0),
            3 => self.subs.get(index).copied().unwrap_or(0),
            9 => self.spatial.get(index).map_or(0, |s| s.0),
            0xB => self.fades.get(index).map_or(0, |f| f.output),
            _ => 0,
        }
    }

    /// An external's fade output, for the run log.
    pub fn fade(&self, index: usize) -> Option<i32> {
        self.fades.get(index).map(|fade| fade.output)
    }

    /// A subchannel's level, for the run log.
    pub fn sub(&self, index: usize) -> Option<i32> {
        self.subs.get(index).copied()
    }
}

/// One object channel's attachment (`0x480687`..`0x480698`): a mapping's
/// bits 16 to 19 name the object's channel, bits 24 to 27 the slot of the
/// group's array it points at. A later mapping of the same channel moves
/// the pointer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    /// The group, a master's object id masked `!0xF`.
    pub group: u32,
    pub slots: [Option<u8>; 16],
}

/// A family's attachments, in the masters' order.
pub fn attachments(family: &Family) -> Vec<Attachment> {
    let mut out: Vec<Attachment> = Vec::new();
    for master in &family.masters {
        let group = master.target & !0xF;
        let at = match out.iter().position(|a| a.group == group) {
            Some(at) => at,
            None => {
                out.push(Attachment {
                    group,
                    slots: [None; 16],
                });
                out.len() - 1
            }
        };
        for &mapping in &master.mappings {
            let channel = ((mapping >> 16) & 15) as usize;
            out[at].slots[channel] = Some(((mapping >> 24) & 15) as u8);
        }
    }
    out
}

/// `0x477AA0`: a master's outputs, each mapping's slot and packed word, from
/// the master's level and its spatial inputs (a level and a pan each). A
/// master with no spatial input writes pan 0 (`0x82BC7C`, zero-filled).
pub fn master_outputs<'a>(
    level: i32,
    spatial: &'a [(i32, u16)],
    mappings: &'a [u32],
) -> impl Iterator<Item = (usize, u32)> + 'a {
    mappings.iter().map(move |&mapping| {
        let offset = s16(mapping);
        let slot = ((mapping >> 24) & 15) as usize;
        let (spatial_level, pan) = if spatial.is_empty() {
            (0, 0u16)
        } else {
            spatial
                .get(((mapping >> 20) & 15) as usize)
                .copied()
                .unwrap_or((SILENT, 0))
        };
        let total = level.wrapping_add(offset).wrapping_add(spatial_level);
        let gain = if total < SILENT {
            0
        } else if total > 0 {
            32_767
        } else {
            gain_from_level(total)
        };
        (slot, (gain as u32) | (u32::from(pan) << 16))
    })
}

/// What one instance's evaluation reads of its receiver, bound to the map's
/// records (`0x4809E0`, `0x480910`, `0x468430`): each control's source and
/// scale, each external's scale and watched source, each spatial record's
/// place, and the camera view's profile request (`0x46D7E0`).
#[derive(Clone, Copy, Debug)]
pub struct Bound<'a> {
    pub controls: &'a [(i32, i32)],
    pub externals: &'a [(i32, i32)],
    pub places: &'a [Place],
    pub view: u32,
}

/// A connection's value (`0x4789B8`): a record of the instance's own family
/// is the instance's; another family's is the sum of that family's
/// instances, as they stand (the families before this one already this
/// tick, the ones after it still last tick's).
fn input(word: u32, this: &Instance, families: &[Vec<Instance>]) -> i32 {
    let family = ((word >> 16) & 15) as usize;
    if family == this.family {
        return this.record(word);
    }
    families.get(family).map_or(0, |instances| {
        instances.iter().fold(0i32, |acc, instance| {
            acc.wrapping_add(instance.record(word))
        })
    })
}

/// `0x467E70`: one instance a tick, in the six stages: the controls (their
/// private shape and the outer curve), the externals, the spatial records,
/// the subchannels, then the masters into their groups' slots. `families`
/// is every family's instances; the one being evaluated is read as `this`.
pub fn evaluate(
    map: &MixMap,
    families: &[Vec<Instance>],
    instance: &mut Instance,
    bound: &Bound,
    dt: f32,
    muted: bool,
) {
    let Some(family) = map.families.get(instance.family) else {
        return;
    };
    for (i, [code, config, _]) in family.controls.iter().enumerate() {
        let (source, scale) = bound.controls.get(i).copied().unwrap_or((0, MISSING));
        instance.controls[i] = control(source, s16(*config), scale, ((code >> 24) & 31) as u8);
    }
    for (i, record) in family.externals.iter().enumerate() {
        let (scale, watched) = bound
            .externals
            .get(i)
            .copied()
            .unwrap_or((MISSING, MISSING));
        fade_step(&mut instance.fades[i], record, watched, scale, dt);
    }
    for (i, spatial) in family.spatial.iter().enumerate() {
        instance.spatial[i] = match (spatial.profile(bound.view), bound.places.get(i)) {
            (Some(profile), Some(place)) => {
                let distance = if profile.car_distance() {
                    place.car_distance
                } else {
                    place.camera_distance
                };
                let angle = if profile.car_angle() {
                    place.car_angle
                } else {
                    place.camera_angle
                };
                (
                    crate::sound_mix::spatial_level(&profile.quadrants(), distance, angle),
                    angle,
                )
            }
            _ => (SILENT, 0),
        };
    }
    for i in 0..family.subs.len() {
        let sub = &family.subs[i];
        let sum = sub.inputs.iter().fold(0i32, |acc, &word| {
            acc.wrapping_add(input(word, instance, families))
        });
        instance.subs[i] = crate::sound_mix::master_level(sub.k, sum, muted);
    }
    let mut spatial: Vec<(i32, u16)> = Vec::with_capacity(4);
    for master in &family.masters {
        spatial.clear();
        let mut sum = 0i32;
        for &word in &master.inputs {
            if word >> 28 == 9 {
                let index = (word & 0xFFF) as usize;
                spatial.push(instance.spatial.get(index).copied().unwrap_or((SILENT, 0)));
            } else {
                sum = sum.wrapping_add(input(word, instance, families));
            }
        }
        let level = crate::sound_mix::master_level(master.k, sum, muted);
        let group = master.target & !0xF;
        let Some(at) = instance.outputs.iter().position(|(id, _)| *id == group) else {
            continue;
        };
        for (slot, packed) in master_outputs(level, &spatial, &master.mappings) {
            instance.outputs[at].1[slot] = packed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAPOUTPUT: &str = "../nfsu2/SOUND/MIXMAPS/MAPOUTPUT.mxb";

    #[test]
    fn the_map_reads_its_nine_families() {
        let Ok(bytes) = std::fs::read(MAPOUTPUT) else {
            return;
        };
        let map = MixMap::parse(&bytes).unwrap();
        assert_eq!(map.families.len(), 9);
        // The research decode: the player's family has 10 controls, 5 spatial
        // records, 9 subchannels, 16 masters and 25 externals.
        let player = &map.families[1];
        assert_eq!(
            (
                player.controls.len(),
                player.spatial.len(),
                player.subs.len(),
                player.masters.len(),
                player.externals.len()
            ),
            (10, 5, 9, 16, 25)
        );
        // The engine's master: k 300, object 0x40010000, one output.
        assert_eq!(player.masters[0].k, 300);
        assert_eq!(player.masters[0].target, 0x4001_0000);
        assert_eq!(player.masters[0].mappings, vec![0xE000_0000]);
        // The fountain: k 900, outputs -1075 and -850 (W1).
        let fountain = &map.families[4].masters[0];
        assert_eq!(fountain.k, 900);
        assert_eq!(fountain.mappings, vec![0xE000_FBCD, 0xE101_FCAE]);
        // The global sub 1's special bound and its eleven inputs.
        assert_eq!(map.families[0].subs[1].inputs.len(), 11);
        assert_eq!(map.families[0].subs[1].k, 0);
        // The player's sub 5: k 240 (W5).
        assert_eq!(player.subs[5].k, 240);
        assert_eq!(player.subs[5].inputs.len(), 12);
    }

    #[test]
    fn controls_are_the_researchs() {
        // `w1_spec.py`'s `w1_volume_control`: shape 8, config -10,000.
        assert_eq!(control(1, -10_000, 32_767, 8), -1);
        assert_eq!(control(32_767, -10_000, 32_767, 8), -8_429);
        // `ambience_player_control9`: Physics 1 at 16,384, config -900.
        assert_eq!(control(16_384, -900, 32_767, 8), -340);
        assert_eq!(control(0, -900, 32_767, 8), -1);
    }

    #[test]
    fn a_held_fade_rises_holds_and_releases() {
        // The global pause external (`[A2003000, D8F0, 0, ..., 11, 0,
        // 8011]`): rise 17 ticks, shape 0; fall 17, shape 8.
        let record = [0xA200_3000, 0xD8F0, 0, 0x6000_0006, 0x11, 0, 0x8011];
        let mut fade = Fade::default();
        fade_step(&mut fade, &record, 0, 32_767, 1.0 / 60.0);
        assert_eq!(fade.output, 0);
        // Held: it falls toward the target over the rise.
        for _ in 0..40 {
            fade_step(&mut fade, &record, 1, 32_767, 1.0 / 60.0);
        }
        assert!(fade.output <= -9_990, "{}", fade.output);
        // Let go: back to 0 over the fall.
        for _ in 0..40 {
            fade_step(&mut fade, &record, 0, 32_767, 1.0 / 60.0);
        }
        assert_eq!(fade.output, 0);
    }
}
