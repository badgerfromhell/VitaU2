//! World animation (item 31): the jumbo planes, the train graffiti, the tower
//! cranes, the spotlights and the pub's sails.
//!
//! Bayview's is in `TRACKS/L4RA.BUN` and Region B's subway trams in
//! `TRACKS/L4RB.BUN`, and all of it is the original's:
//!
//! - **`0x37110`**, one per animated object ("tree"): its hash.
//! - **`0x37080`**, one per node (`0x70` bytes): its own hash, its parent, the
//!   hash of the solid it draws, its tree, its animation hash
//!   (`bStringHash("<group>_<part>")`), the channels it has, and its rest
//!   matrix. The loader never builds a model for a tree's root, whose own hash
//!   is the tree's (`0x438860`), which is why `ANM_DoorAnim_RB_00`'s solid is
//!   defined nowhere.
//! - **`0x37090`**, one per placement (`0xA0` bytes): the tree, the
//!   controller flags, the speed, a start delay and a delay per cycle, the
//!   shop cutscene's door triggers, and the placement matrix.
//! - **`0x00E34010`**, the banks: each payload is an ELF relocatable object
//!   whose `.data` holds an EAGL `AnimationBank` (`0x6D80B0`, `0x6E2BE0`), and
//!   whose relocations are all `R_MIPS_32` against the section symbol, so
//!   every pointer in it is already a `.data` offset.
//!
//! A track is named `<group>_<part>_<channel>`, found by continuing the
//! node's animation hash with `_t`, `_q` or `_s` (`0x43DB80`), and is one of
//! the node types of the factory `0x6E2950`: a compound of children; a delta
//! quaternion of 4-, 8- or 16-bit steps (`0x6EFA20`); vec3 and scalar
//! channels in blocks of an absolute `u16` key and seven `u8` deltas
//! (`0x6E89C0`, `0x6E78F0`); type 0, raw frames laid out by a signature of
//! channels (`0x6E7790`, the trams' `_t` and `_q`); and type 2, raw floats
//! to pose indices (`0x6E2500`, the trams' `_s`). Each writes components of a
//! two-bone pose of
//! twelve floats a bone, `s.xyz, 1, q.xyzw, t.xyz, 1`, bone 1 the child of
//! bone 0 (the `ROOT` skeleton in `GLOBALB.BUN`).
//!
//! Playback is `0x435140`'s: 30 frames a second times the placement's speed,
//! a start delay and a delay each cycle, a wrap at the frame count, and
//! linear interpolation of every component, quaternions included, which
//! nothing renormalises (`0x6EFE40`), but for a type-0 node's quaternions,
//! which blend the short way and are normalised (`0x6E4450`). A part's
//! matrix is `S * R * T` of its
//! pose (`0x435980`), and its world matrix that times the placement's.
//! Frame 0 of every track is the part's rest matrix.
//!
//! **Everything that is not a door runs.** The 23 `DoorAnim` placements are
//! the shops' roll-up doors, which only the shop-entry cutscene moves
//! (`WAM_NIS_DOOR_CONTROL_MSG`), so in free roam they stand at frame 0.
//! L4RA's other 22 start at creation (`0x43A4A0`); L4RB's trams, whose `+0x3C`
//! is set, start through the mode-3 handler `0x435880` (`0x43A880`), and run
//! from their end down when the race runs backward (`0x89E7A4`).

use std::collections::HashMap;

/// A row-vector matrix: `v' = v * M`, the translation in the last row. The
/// original's convention.
pub type Matrix = [[f32; 4]; 4];

pub const IDENTITY: Matrix = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// `0x785BD8`: the controller's frames a second at speed 1.
pub const FRAMES_PER_SECOND: f32 = 30.0;

const CHUNK_BANK: u32 = 0x00E3_4010;
const CHUNK_TREE: u32 = 0x0003_7110;
const CHUNK_NODE: u32 = 0x0003_7080;
const CHUNK_PLACEMENT: u32 = 0x0003_7090;

/// Floats in one bone's pose, and bones in the pose.
const BONE: usize = 12;
const POSE: usize = 2 * BONE;

/// One node of an animated object.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub hash: u32,
    pub parent: u32,
    /// `bStringHash` of the solid it draws, upper case.
    pub solid: u32,
    pub tree: u32,
    /// `bStringHash("<group>_<part>")`, which its tracks' names continue.
    pub anim: u32,
    /// Bit 0 `_t`, bit 1 `_q`, bit 2 `_s`.
    pub channels: u8,
    pub rest: Matrix,
}

impl Node {
    /// The root is the controller, never drawn.
    pub fn is_root(&self) -> bool {
        self.hash == self.tree
    }
}

/// One placement of an animated object.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub id: u32,
    pub tree: u32,
    /// `0x28` or `0x2028`: forward, loop, and whether it is always evaluated.
    pub flags: u32,
    /// Frames advance at 30 times this a second; 0 means 1.
    pub speed: f32,
    /// In frames of speed 1: `value / speed` seconds of real time.
    pub start_delay: f32,
    pub cycle_delay: f32,
    /// Non-zero on the shop doors, which only a cutscene moves.
    pub door_trigger: u32,
    /// `+0x3C`, the forward/reverse control: zero everywhere in L4RA, 1 on
    /// L4RB's trams, which then run backward in a backward race.
    pub direction_control: u16,
    pub matrix: Matrix,
}

impl Placement {
    /// Whether it starts by itself: state 1 at creation, which `0x43A4A0`
    /// sets when `+0x20` and `+0x3C` are both zero; with `+0x20` zero and
    /// `+0x3C` set it marks the instance mode 3, and `0x43A880` sends that
    /// to `0x435880`, which sets state 1 too. Only a door waits.
    pub fn runs(&self) -> bool {
        self.door_trigger == 0
    }

    /// Whether it runs from its end down: `0x435880`'s flag `0x1000`, for a
    /// `+0x3C` placement in a backward race.
    pub fn runs_backward(&self, race_backward: bool) -> bool {
        race_backward && self.direction_control != 0
    }

    pub fn speed(&self) -> f32 {
        if self.speed == 0.0 {
            1.0
        } else {
            self.speed
        }
    }
}

/// One component's values over the keys, or a constant.
#[derive(Clone, Debug, PartialEq)]
pub enum Series {
    Keys(Vec<f32>),
    Constant(f32),
}

impl Series {
    /// `0x6EFE40`: the key at the whole frame, plus the fraction of the step
    /// to the next; the last key holds.
    fn at(&self, frame: f32) -> f32 {
        match self {
            Series::Constant(value) => *value,
            Series::Keys(keys) => {
                let Some(&first) = keys.first() else {
                    return 0.0;
                };
                if !(frame > 0.0) {
                    return first;
                }
                let index = frame.floor() as usize;
                if index + 1 >= keys.len() {
                    return keys[keys.len() - 1];
                }
                keys[index] + (frame - index as f32) * (keys[index + 1] - keys[index])
            }
        }
    }

    /// The two keys about `frame` and the fraction between them, as `at`
    /// reads them; held ends give the one key twice.
    fn pair(&self, frame: f32) -> (f32, f32, f32) {
        match self {
            Series::Constant(value) => (*value, *value, 0.0),
            Series::Keys(keys) => {
                let Some(&first) = keys.first() else {
                    return (0.0, 0.0, 0.0);
                };
                if !(frame > 0.0) {
                    return (first, first, 0.0);
                }
                let index = frame.floor() as usize;
                if index + 1 >= keys.len() {
                    let last = keys[keys.len() - 1];
                    return (last, last, 0.0);
                }
                (keys[index], keys[index + 1], frame - index as f32)
            }
        }
    }
}

/// `0x6E4450`: `b` negated when `a . b <= 0`, lerped, then normalised.
fn blend_quaternion(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    let sign = if dot <= 0.0 { -1.0 } else { 1.0 };
    let q: [f32; 4] = std::array::from_fn(|k| a[k] + (sign * b[k] - a[k]) * t);
    let norm = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if norm > 0.0 {
        q.map(|c| c / norm)
    } else {
        q
    }
}

/// One decoded track: the pose components it writes.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Track {
    /// The compound's frame count, the length of a cycle.
    pub frames: usize,
    pub components: Vec<(usize, Series)>,
    /// A type-0 node's quaternions, each by its first component: blended
    /// together as `0x6E4450`, not component by component.
    pub quaternions: Vec<usize>,
}

impl Track {
    /// Pose component `index` at `frame`, if the track writes it: the shop
    /// scenes read their car's this way (`shop_scene`).
    pub fn value(&self, index: usize, frame: f32) -> Option<f32> {
        self.components
            .iter()
            .find(|(component, _)| *component == index)
            .map(|(_, series)| series.at(frame))
    }

    /// How many keys its first keyed component has.
    pub fn keys(&self) -> usize {
        self.components
            .iter()
            .find_map(|(_, series)| match series {
                Series::Keys(keys) => Some(keys.len()),
                Series::Constant(_) => None,
            })
            .unwrap_or(0)
    }

    fn write(&self, frame: f32, pose: &mut [f32; POSE]) {
        for (index, series) in &self.components {
            if let Some(slot) = pose.get_mut(*index) {
                *slot = series.at(frame);
            }
        }
        for &first in &self.quaternions {
            if first + 4 > POSE {
                continue;
            }
            let mut a = [0.0f32; 4];
            let mut b = [0.0f32; 4];
            let mut t = 0.0;
            for (k, (slot_a, slot_b)) in a.iter_mut().zip(b.iter_mut()).enumerate() {
                let Some((_, series)) = self
                    .components
                    .iter()
                    .find(|(index, _)| *index == first + k)
                else {
                    continue;
                };
                (*slot_a, *slot_b, t) = series.pair(frame);
            }
            // A held end, or a whole frame, is the key as filed (`0x6E7790`).
            if t > 0.0 {
                pose[first..first + 4].copy_from_slice(&blend_quaternion(a, b, t));
            }
        }
    }
}

/// Everything animated in one bundle.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub trees: Vec<u32>,
    pub nodes: Vec<Node>,
    pub placements: Vec<Placement>,
    /// By `bStringHash` of the full track name.
    pub tracks: HashMap<u32, Track>,
    /// The names behind `tracks`' keys, for probes and logs.
    pub track_names: HashMap<u32, String>,
    /// Banks decoded, and tracks that were key-timed (none in L4RA; read as
    /// one key a frame, and counted so a probe can say so).
    pub banks: usize,
    pub timed_tracks: usize,
    /// Anims whose nodes did not decode, and the first's name and error.
    /// Ours: the original reads every node, so a count here is a node type
    /// still to decode, kept from costing the rest of the region's scene.
    pub unread: usize,
    pub first_unread: Option<String>,
}

/// `bStringHash`, carried on from `hash`.
pub fn hash_continue(mut hash: u32, text: &str) -> u32 {
    for byte in text.as_bytes() {
        hash = hash.wrapping_mul(33).wrapping_add(u32::from(*byte));
    }
    hash
}

pub fn bstring_hash(text: &str) -> u32 {
    hash_continue(0xFFFF_FFFF, text)
}

impl Scene {
    /// Reads the scene out of a track bundle's bytes.
    pub fn parse(bundle: &[u8]) -> Result<Scene, String> {
        let mut scene = Scene::default();
        let mut chunks = Vec::new();
        walk(bundle, 0, bundle.len(), &mut |id, at, size| {
            if matches!(id, CHUNK_BANK | CHUNK_TREE | CHUNK_NODE | CHUNK_PLACEMENT) {
                chunks.push((id, at, size));
            }
        });
        for (id, at, size) in chunks {
            let end = at + 8 + size;
            match id {
                CHUNK_BANK => {
                    let bank = Bank::read(&bundle[at + 8..end])?;
                    scene.banks += 1;
                    for (name, node) in bank.anims()? {
                        let (track, timed) = match bank.decode(node, 0) {
                            Ok(decoded) => decoded,
                            Err(error) => {
                                scene.unread += 1;
                                scene.first_unread.get_or_insert(format!("{name}: {error}"));
                                continue;
                            }
                        };
                        scene.timed_tracks += usize::from(timed);
                        let key = bstring_hash(&name);
                        scene.tracks.insert(key, track);
                        scene.track_names.insert(key, name);
                    }
                }
                _ => {
                    let start = (at + 0x17) & !0xF;
                    let payload = bundle
                        .get(start..end)
                        .ok_or_else(|| format!("scene chunk {id:#x} at {at:#x} runs out"))?;
                    match id {
                        CHUNK_TREE => scene.trees.push(u32at(payload, 0)?),
                        CHUNK_NODE => scene.nodes.push(Node {
                            hash: u32at(payload, 0x04)?,
                            parent: u32at(payload, 0x08)?,
                            solid: u32at(payload, 0x0C)?,
                            tree: u32at(payload, 0x20)?,
                            anim: u32at(payload, 0x24)?,
                            channels: *payload.get(0x28).ok_or("node too short")?,
                            rest: matrix_at(payload, 0x30)?,
                        }),
                        _ => scene.placements.push(Placement {
                            id: u32at(payload, 0x00)?,
                            tree: u32at(payload, 0x04)?,
                            flags: u32at(payload, 0x0C)?,
                            speed: f32at(payload, 0x10)?,
                            start_delay: f32at(payload, 0x14)?,
                            cycle_delay: f32at(payload, 0x18)?,
                            door_trigger: u32at(payload, 0x20)?,
                            direction_control: u16at(payload, 0x3C)?,
                            matrix: matrix_at(payload, 0x40)?,
                        }),
                    }
                }
            }
        }
        Ok(scene)
    }

    /// Every track of a bundle's animation banks, by name, decoding what it
    /// can: an NIS scene's spotlights use a node type (`0x11`) not read
    /// here, and are left out and counted rather than failing the scene.
    pub fn bank_tracks(bundle: &[u8]) -> Result<(HashMap<String, Track>, usize), String> {
        let mut banks = Vec::new();
        walk(bundle, 0, bundle.len(), &mut |id, at, size| {
            if id == CHUNK_BANK {
                banks.push((at, size));
            }
        });
        let mut tracks = HashMap::new();
        let mut skipped = 0;
        for (at, size) in banks {
            let bank = Bank::read(&bundle[at + 8..at + 8 + size])?;
            for (name, node) in bank.anims()? {
                match bank.decode(node, 0) {
                    Ok((track, _)) => {
                        tracks.insert(name, track);
                    }
                    Err(_) => skipped += 1,
                }
            }
        }
        Ok((tracks, skipped))
    }

    /// The drawn nodes of a placement's tree, as indices into `nodes`.
    pub fn parts(&self, placement: usize) -> Vec<usize> {
        let Some(placement) = self.placements.get(placement) else {
            return Vec::new();
        };
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.tree == placement.tree && !node.is_root())
            .map(|(index, _)| index)
            .collect()
    }

    /// The tracks of a node, in `_t`, `_q`, `_s` order, those it has.
    pub fn node_tracks(&self, node: usize) -> Vec<&Track> {
        let Some(node) = self.nodes.get(node) else {
            return Vec::new();
        };
        ["_t", "_q", "_s"]
            .iter()
            .filter_map(|suffix| self.tracks.get(&hash_continue(node.anim, suffix)))
            .collect()
    }

    /// How many frames a tree's cycle runs: its longest track.
    pub fn tree_frames(&self, tree: u32) -> usize {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.tree == tree && !node.is_root())
            .flat_map(|(index, _)| self.node_tracks(index))
            .map(|track| track.frames)
            .max()
            .unwrap_or(0)
    }

    /// The keys of the raw track `name` in a bundle's banks, each frame's
    /// components (a car part's `_q`: `x, y, z, w`), when its compound
    /// holds one raw node (`CARS/<CAR>/PARTS_ANIMATIONS.bin`, `car_hood`).
    pub fn raw_track(bundle: &[u8], name: &str) -> Option<Vec<Vec<f32>>> {
        let mut banks = Vec::new();
        walk(bundle, 0, bundle.len(), &mut |id, at, size| {
            if id == CHUNK_BANK {
                banks.push((at, size));
            }
        });
        banks.into_iter().find_map(|(at, size)| {
            let bank = Bank::read(bundle.get(at + 8..at + 8 + size)?).ok()?;
            let (_, node) = bank.anims().ok()?.into_iter().find(|(n, _)| n == name)?;
            // A compound (0x0F) of one child, or the raw node itself.
            let raw = if bank.u16(node).ok()? == 0x0F {
                bank.u32(node + 0xC).ok()? as usize
            } else {
                node
            };
            bank.raw_keys(raw).ok()
        })
    }

    /// A part's local matrix at `frame`: its pose, bone 1 under bone 0,
    /// each `S * R * T`. A channel with no track stays identity.
    pub fn part_local(&self, node: usize, frame: f32) -> Matrix {
        let mut pose = [0.0f32; POSE];
        for bone in 0..2 {
            let base = bone * BONE;
            pose[base..base + 4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
            pose[base + 4..base + 8].copy_from_slice(&[0.0, 0.0, 0.0, 1.0]);
            pose[base + 8..base + 12].copy_from_slice(&[0.0, 0.0, 0.0, 1.0]);
        }
        for track in self.node_tracks(node) {
            track.write(frame, &mut pose);
        }
        let bone = |base: usize| {
            pose_matrix(
                [pose[base], pose[base + 1], pose[base + 2]],
                [
                    pose[base + 4],
                    pose[base + 5],
                    pose[base + 6],
                    pose[base + 7],
                ],
                [pose[base + 8], pose[base + 9], pose[base + 10]],
            )
        };
        multiply(&bone(BONE), &bone(0))
    }

    /// A part's world matrix at `frame`.
    pub fn part_world(&self, placement: usize, node: usize, frame: f32) -> Matrix {
        let Some(placement) = self.placements.get(placement) else {
            return IDENTITY;
        };
        multiply(&self.part_local(node, frame), &placement.matrix)
    }

    /// Where the part's static copy stands: its rest matrix under the
    /// placement's.
    pub fn part_rest_world(&self, placement: usize, node: usize) -> Matrix {
        match (self.placements.get(placement), self.nodes.get(node)) {
            (Some(placement), Some(node)) => multiply(&node.rest, &placement.matrix),
            _ => IDENTITY,
        }
    }

    /// The matrix taking the part's static copy, in world space, to where it
    /// is at `frame`: `rest_world⁻¹ * world(frame)`.
    pub fn part_motion(&self, placement: usize, node: usize, frame: f32) -> Matrix {
        let rest = self.part_rest_world(placement, node);
        multiply(&inverse(&rest), &self.part_world(placement, node, frame))
    }
}

/// How close a static instance has to stand to where a part's copy should be,
/// in metres. The census puts every copy at `rest * placement` to the
/// millimetre.
const COPY_TOLERANCE: f32 = 0.05;

/// One animated part's static copy in a cooked record: which part of which
/// placement it is, and where the copy stands, so the runtime can take its
/// faces from there to wherever the part is now.
///
/// The copy's own transform, not `rest * placement`: the census
/// (`tools/research-anim-light`) finds every copy's position at
/// `rest * placement` but its rotation and scale at the frame-0 pose's, and
/// the two disagree for the parts whose tracks scale bone 1 (planes 85 and
/// 87, the crane arms and cab), where the tool that wrote the rest matrices
/// divided their translation by the scale. The original never draws the
/// copies (`0x10`), so it never shows; measured from the copy itself, the
/// part lands exactly where the animation puts it either way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CookedAnimPart {
    pub placement: u16,
    pub node: u16,
    pub origin: [f32; 3],
    /// Rows, as `world_scene` applies them: `origin + point * axes`.
    pub axes: [[f32; 3]; 3],
}

impl CookedAnimPart {
    pub fn copy_matrix(&self) -> Matrix {
        let a = &self.axes;
        [
            [a[0][0], a[0][1], a[0][2], 0.0],
            [a[1][0], a[1][1], a[1][2], 0.0],
            [a[2][0], a[2][1], a[2][2], 0.0],
            [self.origin[0], self.origin[1], self.origin[2], 1.0],
        ]
    }

    /// The matrix taking the copy's world-space faces to the part at
    /// `frame`.
    pub fn motion(&self, scene: &Scene, frame: f32) -> Matrix {
        multiply(
            &inverse(&self.copy_matrix()),
            &scene.part_world(self.placement as usize, self.node as usize, frame),
        )
    }
}

/// A part's static copy, as the cook looks it up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CopyEntry {
    pub solid: u32,
    pub position: [f32; 3],
    pub placement: u16,
    pub node: u16,
    /// Whether the placement runs; a door's copy stands as scenery.
    pub moves: bool,
    /// A shop's roll-up door, which only the shop scenes move
    /// (`shop_scene`): kept apart like a running part, standing at frame 0
    /// until one does.
    pub door: bool,
}

/// Every part's static copy in a scene, found by solid and position.
#[derive(Clone, Debug, Default)]
pub struct AnimatedCopies {
    pub entries: Vec<CopyEntry>,
}

impl AnimatedCopies {
    pub fn from_scene(scene: &Scene) -> Self {
        let mut entries = Vec::new();
        for (placement_index, placement) in scene.placements.iter().enumerate() {
            for node in scene.parts(placement_index) {
                let rest = scene.part_rest_world(placement_index, node);
                entries.push(CopyEntry {
                    solid: scene.nodes[node].solid,
                    position: [rest[3][0], rest[3][1], rest[3][2]],
                    placement: placement_index as u16,
                    node: node as u16,
                    moves: placement.runs(),
                    door: placement.door_trigger != 0,
                });
            }
        }
        Self { entries }
    }

    /// The part a static instance of `solid` at `position` is a copy of.
    pub fn find(&self, solid: u32, position: [f32; 3]) -> Option<&CopyEntry> {
        self.entries.iter().find(|entry| {
            entry.solid == solid
                && (0..3).all(|axis| (entry.position[axis] - position[axis]).abs() < COPY_TOLERANCE)
        })
    }
}

/// `0x435140`'s time for one placement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clock {
    /// The time in frames.
    pub frame: f32,
    /// Real seconds before time moves again.
    hold: f32,
    /// `0x435880`'s flag `0x1000`: time runs from the end down.
    backward: bool,
}

impl Clock {
    pub fn new(placement: &Placement) -> Self {
        Self {
            frame: 0.0,
            hold: placement.start_delay.max(0.0) / placement.speed(),
            backward: false,
        }
    }

    /// A placement's clock in a race that runs `race_backward`: a `+0x3C`
    /// placement then starts at its cycle's end, `frames` (`0x435880`, the
    /// controller's `+0x60`), and runs down.
    pub fn directed(placement: &Placement, frames: usize, race_backward: bool) -> Self {
        let backward = placement.runs_backward(race_backward);
        Self {
            frame: if backward { frames as f32 } else { 0.0 },
            backward,
            ..Self::new(placement)
        }
    }

    /// Advances by `dt` seconds a placement whose cycle is `frames` long.
    /// A door, or anything that does not start by itself, stays at frame 0.
    pub fn advance(&mut self, placement: &Placement, frames: usize, dt: f32) {
        if !placement.runs() || frames == 0 || !(dt > 0.0) {
            return;
        }
        let speed = placement.speed();
        let mut dt = dt;
        if self.hold > 0.0 {
            let used = self.hold.min(dt);
            self.hold -= used;
            dt -= used;
            if dt <= 0.0 {
                return;
            }
        }
        let length = frames as f32;
        if self.backward {
            // `0x435140` with `0x1000`: down, and below 0 the length added.
            self.frame -= FRAMES_PER_SECOND * speed * dt;
            if self.frame < 0.0 {
                self.frame = (self.frame + length).rem_euclid(length);
                self.hold = placement.cycle_delay.max(0.0) / speed;
                if self.hold > 0.0 {
                    self.frame = length;
                }
            }
            return;
        }
        self.frame += FRAMES_PER_SECOND * speed * dt;
        if self.frame >= length {
            self.frame = (self.frame - length).rem_euclid(length);
            self.hold = placement.cycle_delay.max(0.0) / speed;
            if self.hold > 0.0 {
                self.frame = 0.0;
            }
        }
    }
}

/// `S * R * T` in row vectors: the rotation's rows scaled by `s`, `t` in the
/// last row. `R` is the active rotation of `(x, y, z, w)`, transposed for row
/// vectors, from an unnormalised quaternion exactly as given.
pub fn pose_matrix(scale: [f32; 3], q: [f32; 4], translate: [f32; 3]) -> Matrix {
    let [x, y, z, w] = q;
    let rotation = [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y + z * w),
            2.0 * (x * z - y * w),
        ],
        [
            2.0 * (x * y - z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z + x * w),
        ],
        [
            2.0 * (x * z + y * w),
            2.0 * (y * z - x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ];
    let mut out = IDENTITY;
    for row in 0..3 {
        for column in 0..3 {
            out[row][column] = rotation[row][column] * scale[row];
        }
    }
    out[3] = [translate[0], translate[1], translate[2], 1.0];
    out
}

pub fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    let mut out = [[0.0f32; 4]; 4];
    for row in 0..4 {
        for column in 0..4 {
            out[row][column] = (0..4).map(|k| a[row][k] * b[k][column]).sum();
        }
    }
    out
}

/// The inverse of an affine row-vector matrix.
pub fn inverse(m: &Matrix) -> Matrix {
    let a = [
        [m[0][0], m[0][1], m[0][2]],
        [m[1][0], m[1][1], m[1][2]],
        [m[2][0], m[2][1], m[2][2]],
    ];
    let det = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
        - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
        + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
    if det.abs() < 1e-12 {
        return IDENTITY;
    }
    let inv_det = 1.0 / det;
    let mut i = [[0.0f32; 3]; 3];
    i[0][0] = (a[1][1] * a[2][2] - a[1][2] * a[2][1]) * inv_det;
    i[0][1] = (a[0][2] * a[2][1] - a[0][1] * a[2][2]) * inv_det;
    i[0][2] = (a[0][1] * a[1][2] - a[0][2] * a[1][1]) * inv_det;
    i[1][0] = (a[1][2] * a[2][0] - a[1][0] * a[2][2]) * inv_det;
    i[1][1] = (a[0][0] * a[2][2] - a[0][2] * a[2][0]) * inv_det;
    i[1][2] = (a[0][2] * a[1][0] - a[0][0] * a[1][2]) * inv_det;
    i[2][0] = (a[1][0] * a[2][1] - a[1][1] * a[2][0]) * inv_det;
    i[2][1] = (a[0][1] * a[2][0] - a[0][0] * a[2][1]) * inv_det;
    i[2][2] = (a[0][0] * a[1][1] - a[0][1] * a[1][0]) * inv_det;
    let t = [m[3][0], m[3][1], m[3][2]];
    let mut out = IDENTITY;
    for row in 0..3 {
        out[row][..3].copy_from_slice(&i[row]);
    }
    for column in 0..3 {
        out[3][column] = -(0..3).map(|k| t[k] * i[k][column]).sum::<f32>();
    }
    out
}

/// A point through a row-vector matrix.
pub fn transform(m: &Matrix, p: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|column| {
        p[0] * m[0][column] + p[1] * m[1][column] + p[2] * m[2][column] + m[3][column]
    })
}

/// The matrix as the renderer stores it: column-major for column vectors,
/// which is a row-vector matrix's rows laid end to end.
pub fn column_major(m: &Matrix) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    for row in 0..4 {
        out[row * 4..row * 4 + 4].copy_from_slice(&m[row]);
    }
    out
}

fn walk(data: &[u8], start: usize, end: usize, visit: &mut dyn FnMut(u32, usize, usize)) {
    let mut at = start;
    while at + 8 <= end {
        let (Ok(id), Ok(size)) = (u32at(data, at), u32at(data, at + 4)) else {
            return;
        };
        let size = size as usize;
        if size > end - at - 8 {
            return;
        }
        visit(id, at, size);
        if id & 0x8000_0000 != 0 {
            walk(data, at + 8, at + 8 + size, visit);
        }
        at += 8 + size;
    }
}

fn u16at(data: &[u8], at: usize) -> Result<u16, String> {
    data.get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or_else(|| format!("read past the end at {at:#x}"))
}

fn u32at(data: &[u8], at: usize) -> Result<u32, String> {
    data.get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| format!("read past the end at {at:#x}"))
}

fn f32at(data: &[u8], at: usize) -> Result<f32, String> {
    u32at(data, at).map(f32::from_bits)
}

fn matrix_at(data: &[u8], at: usize) -> Result<Matrix, String> {
    let mut out = [[0.0f32; 4]; 4];
    for (row, values) in out.iter_mut().enumerate() {
        for (column, value) in values.iter_mut().enumerate() {
            *value = f32at(data, at + 16 * row + 4 * column)?;
        }
    }
    Ok(out)
}

/// One bank's `.data`, and which of its words are pointers.
pub(crate) struct Bank {
    pub(crate) data: Vec<u8>,
    pointers: std::collections::HashSet<u32>,
    bank: usize,
    /// The `__Skeleton:::<name>` symbols a skeleton bank carries (the
    /// intros' actors, item 157): the name and its `.data` offset.
    pub(crate) skeletons: Vec<(String, usize)>,
}

impl Bank {
    pub(crate) fn read(payload: &[u8]) -> Result<Bank, String> {
        let at = payload
            .windows(4)
            .take(24)
            .position(|w| w == b"\x7fELF")
            .ok_or("an animation bank without its ELF")?;
        let elf = &payload[at..];
        let section_table = u32at(elf, 0x20)? as usize;
        let entry = u16at(elf, 0x2E)? as usize;
        let count = u16at(elf, 0x30)? as usize;
        let names_index = u16at(elf, 0x32)? as usize;
        let header = |index: usize| -> Result<[u32; 10], String> {
            let base = section_table + index * entry;
            let mut out = [0u32; 10];
            for (field, slot) in out.iter_mut().enumerate() {
                *slot = u32at(elf, base + 4 * field)?;
            }
            Ok(out)
        };
        let headers = (0..count).map(header).collect::<Result<Vec<_>, _>>()?;
        let names = headers
            .get(names_index)
            .ok_or("bank section names missing")?;
        let name_of = |header: &[u32; 10]| cstr(elf, names[4] as usize + header[0] as usize);
        let body = |header: &[u32; 10]| -> Result<&[u8], String> {
            elf.get(header[4] as usize..header[4] as usize + header[5] as usize)
                .ok_or_else(|| "bank section out of range".to_string())
        };
        let data_header = headers
            .iter()
            .find(|header| name_of(header) == ".data")
            .ok_or("bank without .data")?;
        let data = body(data_header)?.to_vec();
        let mut pointers = std::collections::HashSet::new();
        let mut bank = None;
        let mut skeletons = Vec::new();
        for header in &headers {
            match header[1] {
                // REL: offset, info
                9 => {
                    let table = body(header)?;
                    for relocation in table.chunks_exact(8) {
                        pointers.insert(u32at(relocation, 0)?);
                    }
                }
                // SYMTAB, with its strings in the section it links to
                2 => {
                    let strings = headers.get(header[6] as usize).ok_or("bad symtab link")?;
                    let table = body(header)?;
                    for symbol in table.chunks_exact(16) {
                        let name = cstr(elf, strings[4] as usize + u32at(symbol, 0)? as usize);
                        if name.starts_with("__AnimationBank") {
                            bank = Some(u32at(symbol, 4)? as usize);
                        } else if let Some(skeleton) = name.strip_prefix("__Skeleton:::") {
                            skeletons.push((skeleton.to_string(), u32at(symbol, 4)? as usize));
                        }
                    }
                }
                _ => {}
            }
        }
        if bank.is_none() && skeletons.is_empty() {
            return Err("bank without __AnimationBank or __Skeleton".to_string());
        }
        Ok(Bank {
            data,
            pointers,
            bank: bank.unwrap_or(0),
            skeletons,
        })
    }

    pub(crate) fn u8(&self, at: usize) -> Result<u8, String> {
        self.data
            .get(at)
            .copied()
            .ok_or_else(|| format!("bank read past its end at {at:#x}"))
    }

    pub(crate) fn u16(&self, at: usize) -> Result<u16, String> {
        u16at(&self.data, at)
    }

    pub(crate) fn u32(&self, at: usize) -> Result<u32, String> {
        u32at(&self.data, at)
    }

    pub(crate) fn f32(&self, at: usize) -> Result<f32, String> {
        f32at(&self.data, at)
    }

    pub(crate) fn pointer(&self, at: usize) -> Result<Option<usize>, String> {
        Ok(self
            .pointers
            .contains(&(at as u32))
            .then_some(self.u32(at)? as usize))
    }

    pub(crate) fn anims(&self) -> Result<Vec<(String, usize)>, String> {
        let count = self.u32(self.bank + 4)? as usize;
        let anims = self.u32(self.bank + 0x10)? as usize;
        let names = self.u32(self.bank + 0x14)? as usize;
        (0..count)
            .map(|index| {
                let name = cstr(&self.data, self.u32(names + 4 * index)? as usize);
                Ok((name, self.u32(anims + 4 * index)? as usize))
            })
            .collect()
    }

    /// A raw node's keys (node type 0, the cars' part animations,
    /// `CARS/<CAR>/PARTS_ANIMATIONS.bin`): the count of components a key
    /// at `+8`, the frames at `+0xC`, and after the signature's two copies
    /// (`+0x10 + 8L`, `0x6E75A0`) every frame's components as floats.
    fn raw_keys(&self, at: usize) -> Result<Vec<Vec<f32>>, String> {
        if self.u16(at)? != 0 {
            return Err(format!("not a raw node at {at:#x}"));
        }
        let length = self.u32(at + 4)? as usize;
        let components = self.u32(at + 8)? as usize;
        let frames = self.u32(at + 0xC)? as usize;
        if length > 64 || components > 16 || frames > 4096 {
            return Err(format!("a raw node of {components} by {frames} at {at:#x}"));
        }
        let first = at + 0x10 + 8 * length;
        (0..frames)
            .map(|frame| {
                (0..components)
                    .map(|component| self.f32(first + 4 * (frame * components + component)))
                    .collect()
            })
            .collect()
    }

    /// Node type 0 as a track (`0x6E75A0`, `0x6E7790`): `+4` the
    /// signature's length L in words, `+8` floats a frame, `+0xC` frames,
    /// `+0x10` the signature, per bone in order a count and that many
    /// channel codes, then its copy, then the frames from `+0x10 + 8L`, each
    /// frame's floats in signature order. Code 0 is a quaternion into the
    /// bone's q, 1 Euler degrees made one (`0x6E71F0`, `0x6E7130`), 2 a
    /// translation into its t; any other is refused, as `0x6E75A0` prints
    /// "Bad signature channel type".
    fn raw_pose(&self, at: usize) -> Result<Track, String> {
        let length = self.u32(at + 4)? as usize;
        let per_frame = self.u32(at + 8)? as usize;
        let frames = self.u32(at + 0xC)? as usize;
        if length > 64 || per_frame > 64 || frames > 4096 {
            return Err(format!(
                "a raw node of {length} words, {per_frame} by {frames} at {at:#x}"
            ));
        }
        // (code, first pose component) in the frame's order.
        let mut channels = Vec::new();
        let mut word = 0;
        let mut bone = 0;
        while word < length {
            let count = self.u32(at + 0x10 + 4 * word)? as usize;
            word += 1;
            for _ in 0..count {
                let code = self.u32(at + 0x10 + 4 * word)?;
                word += 1;
                let first = match code {
                    0 | 1 => BONE * bone + 4,
                    2 => BONE * bone + 8,
                    other => {
                        return Err(format!("bad signature channel type {other} at {at:#x}"));
                    }
                };
                channels.push((code, first));
            }
            bone += 1;
        }
        let floats: usize = channels
            .iter()
            .map(|(code, _)| if *code == 0 { 4 } else { 3 })
            .sum();
        if floats != per_frame {
            return Err(format!(
                "a raw node's signature of {floats} floats against {per_frame} at {at:#x}"
            ));
        }
        let data = at + 0x10 + 8 * length;
        let mut track = Track {
            frames,
            ..Track::default()
        };
        let mut offset = 0;
        for (code, first) in channels {
            let width = if code == 0 { 4 } else { 3 };
            let mut keys = vec![Vec::with_capacity(frames); if code == 2 { 3 } else { 4 }];
            for frame in 0..frames {
                let base = data + 4 * (frame * per_frame + offset);
                let values = (0..width)
                    .map(|k| self.f32(base + 4 * k))
                    .collect::<Result<Vec<_>, _>>()?;
                let value = match code {
                    1 => euler_quaternion(
                        [values[0], values[1], values[2]].map(|degrees| degrees * DEGREES),
                    )
                    .to_vec(),
                    _ => values,
                };
                for (series, value) in keys.iter_mut().zip(value) {
                    series.push(value);
                }
            }
            if code != 2 {
                track.quaternions.push(first);
            }
            for (k, series) in keys.into_iter().enumerate() {
                track.components.push((first + k, Series::Keys(series)));
            }
            offset += width;
        }
        Ok(track)
    }

    /// Node type 2 (`0x6E2500`): `+4` n, `+6` frames, `+8` n `u16` pose
    /// indices, the frames from `+8 + 2 * ((n + 1) & !1)`, n floats each,
    /// blended linearly (`0x6E2610`).
    fn raw_floats(&self, at: usize) -> Result<Track, String> {
        let n = self.u16(at + 4)? as usize;
        let frames = self.u16(at + 6)? as usize;
        let data = at + 8 + 2 * ((n + 1) & !1);
        let mut track = Track {
            frames,
            ..Track::default()
        };
        for component in 0..n {
            let out = self.u16(at + 8 + 2 * component)? as usize;
            let keys = (0..frames)
                .map(|frame| self.f32(data + 4 * (frame * n + component)))
                .collect::<Result<Vec<_>, _>>()?;
            track.components.push((out, Series::Keys(keys)));
        }
        Ok(track)
    }

    /// A node and everything under it; whether it had key times.
    fn decode(&self, at: usize, depth: usize) -> Result<(Track, bool), String> {
        if depth > 8 {
            return Err("animation nodes nest too deep".to_string());
        }
        match self.u16(at)? {
            0x0F => {
                let children = self.u16(at + 8)? as usize;
                let mut track = Track {
                    frames: self.u16(at + 0xA)? as usize,
                    ..Track::default()
                };
                let mut timed = false;
                for child in 0..children {
                    let (inner, child_timed) =
                        self.decode(self.u32(at + 0xC + 4 * child)? as usize, depth + 1)?;
                    track.components.extend(inner.components);
                    track.quaternions.extend(inner.quaternions);
                    timed |= child_timed;
                }
                Ok((track, timed))
            }
            0x00 => Ok((self.raw_pose(at)?, false)),
            0x02 => Ok((self.raw_floats(at)?, false)),
            0x0B => Ok((self.delta_quaternion(at)?, false)),
            0x0A => Ok((self.delta_floats(at)?, false)),
            0x14 => self.packed(at, 3),
            0x15 => self.packed(at, 1),
            other => Err(format!("animation node type {other:#x} at {at:#x}")),
        }
    }

    /// `0x6EFA20`: `v[0] = initial; v[f + 1] = v[f] + q * scale + bias`.
    fn delta_quaternion(&self, at: usize) -> Result<Track, String> {
        let block = self.u32(at + 4)? as usize;
        let frames = self.u16(at + 8)? as usize;
        let n = self.u16(block)? as usize;
        let bits = self.u8(block + 2)?;
        let parameters = (0..n)
            .map(|i| {
                let p = block + 4 + 12 * i;
                Ok([self.f32(p)?, self.f32(p + 4)?, self.f32(p + 8)?])
            })
            .collect::<Result<Vec<_>, String>>()?;
        let data = block + 4 + 12 * n;
        let mut keys = vec![Vec::with_capacity(frames); n];
        let mut current = parameters.iter().map(|p| p[2]).collect::<Vec<_>>();
        for (component, value) in current.iter().enumerate() {
            keys[component].push(*value);
        }
        for row in 0..frames.saturating_sub(1) {
            for (component, value) in current.iter_mut().enumerate() {
                let q = match bits {
                    8 => f32::from(self.u8(data + n * row + component)?),
                    16 => f32::from(self.u16(data + 2 * (n * row + component))?),
                    4 => {
                        let byte = self.u8(data + ((n + 1) >> 1) * row + (component >> 1))?;
                        f32::from(if component & 1 == 0 {
                            byte & 0xF
                        } else {
                            byte >> 4
                        })
                    }
                    other => return Err(format!("delta quaternion of {other} bits")),
                };
                *value += q * parameters[component][1] + parameters[component][0];
                keys[component].push(*value);
            }
        }
        let mut track = Track {
            frames,
            ..Track::default()
        };
        for quaternion in 0..n / 4 {
            let out = self.u16(at + 0xA + 2 * quaternion)? as usize;
            for c in 0..4 {
                track
                    .components
                    .push((out + c, Series::Keys(keys[4 * quaternion + c].clone())));
            }
        }
        Ok(track)
    }

    /// `0x6E5460`, node type `0x0A`: the delta block `0x0B` uses, each
    /// component with an output index of its own at `+0x0A` rather than in
    /// fours. The shop scenes' car translation and scale
    /// (`tools/research-run44/nis.py`).
    fn delta_floats(&self, at: usize) -> Result<Track, String> {
        let block = self.u32(at + 4)? as usize;
        let frames = self.u16(at + 8)? as usize;
        let n = self.u16(block)? as usize;
        let bits = self.u8(block + 2)?;
        let parameters = (0..n)
            .map(|i| {
                let p = block + 4 + 12 * i;
                Ok([self.f32(p)?, self.f32(p + 4)?, self.f32(p + 8)?])
            })
            .collect::<Result<Vec<_>, String>>()?;
        let data = block + 4 + 12 * n;
        let mut keys = vec![Vec::with_capacity(frames); n];
        let mut current = parameters.iter().map(|p| p[2]).collect::<Vec<_>>();
        for (component, value) in current.iter().enumerate() {
            keys[component].push(*value);
        }
        for row in 0..frames.saturating_sub(1) {
            for (component, value) in current.iter_mut().enumerate() {
                let q = match bits {
                    8 => f32::from(self.u8(data + n * row + component)?),
                    16 => f32::from(self.u16(data + 2 * (n * row + component))?),
                    4 => {
                        let byte = self.u8(data + ((n + 1) >> 1) * row + (component >> 1))?;
                        f32::from(if component & 1 == 0 {
                            byte & 0xF
                        } else {
                            byte >> 4
                        })
                    }
                    other => return Err(format!("delta floats of {other} bits")),
                };
                *value += q * parameters[component][1] + parameters[component][0];
                keys[component].push(*value);
            }
        }
        let mut track = Track {
            frames,
            ..Track::default()
        };
        for (component, series) in keys.into_iter().enumerate() {
            let out = self.u16(at + 0xA + 2 * component)? as usize;
            track.components.push((out, Series::Keys(series)));
        }
        Ok(track)
    }

    /// `0x6E89C0` (vec3, `per` 3) and `0x6E78F0` (scalar, `per` 1).
    fn packed(&self, at: usize, per: usize) -> Result<(Track, bool), String> {
        let outputs = self.pointer(at + 4)?;
        let timed = self.pointer(at + 8)?.is_some();
        let keys = self.u16(at + 0xC)? as usize;
        let channels = self.u16(at + 0xE)? as usize;
        let shift = self.u8(at + 0x10)? as usize;
        let constants = self.u8(at + 0x11)? as usize;
        let parameter_size = if per == 3 { 36 } else { 12 };
        let mut parameters = Vec::with_capacity(channels);
        for channel in 0..channels {
            let p = at + 0x14 + parameter_size * channel;
            let mut bias = [0.0f32; 3];
            let mut scale = [0.0f32; 3];
            let mut delta_bias = [0.0f32; 3];
            let mut delta_scale = [0.0f32; 3];
            for k in 0..per {
                let range = self.f32(p + 4 * per + 4 * k)?;
                bias[k] = self.f32(p + 4 * k)?;
                scale[k] = range / 65535.0;
                let d_bias = f32::from(self.u16(p + 8 * per + 2 * k)?);
                let d_range = f32::from(self.u16(p + 10 * per + 2 * k)?);
                delta_bias[k] = d_bias * range / 65535.0 * 2.0 - range;
                delta_scale[k] = d_range * range / 65535.0 * 2.0 / 255.0;
            }
            parameters.push((bias, scale, delta_bias, delta_scale));
        }
        let base = at + 0x14 + parameter_size * channels;
        let block_size = (per * channels * ((1 << shift) + 1) + 1) & !1;
        let mut values = vec![vec![Vec::with_capacity(keys); per]; channels];
        for key in 0..keys {
            let (block, offset) = (key >> shift, key & ((1 << shift) - 1));
            let p = base + block * block_size;
            for (channel, (bias, scale, delta_bias, delta_scale)) in parameters.iter().enumerate() {
                for k in 0..per {
                    let mut value =
                        bias[k] + f32::from(self.u16(p + 2 * (per * channel + k))?) * scale[k];
                    for row in 1..=offset {
                        let rp = p + 2 * per * channels + per * channels * (row - 1);
                        value += delta_bias[k]
                            + f32::from(self.u8(rp + per * channel + k)?) * delta_scale[k];
                    }
                    values[channel][k].push(value);
                }
            }
        }
        let mut end = base + (keys >> shift) * block_size;
        let remainder = keys & ((1 << shift) - 1);
        if remainder > 0 {
            end = (end + per * channels * (remainder + 1) + 1) & !1;
        }
        if channels == 0 {
            end = (end + 1) & !1;
        }
        let constant_values = (end + 2 * constants + 3) & !3;
        let mut track = Track {
            frames: keys,
            ..Track::default()
        };
        if let Some(outputs) = outputs {
            for (channel, series) in values.into_iter().enumerate() {
                let out = self.u16(outputs + 2 * channel)? as usize;
                for (k, keys) in series.into_iter().enumerate() {
                    track.components.push((out + k, Series::Keys(keys)));
                }
            }
        }
        for constant in 0..constants {
            let out = self.u16(end + 2 * constant)? as usize;
            for k in 0..per {
                let value = self.f32(constant_values + 4 * (per * constant + k))?;
                track.components.push((out + k, Series::Constant(value)));
            }
        }
        Ok((track, timed))
    }
}

/// `0x7C1CC8 * 0x7A3448`: degrees to radians, as `0x6E71F0` takes them.
const DEGREES: f32 = std::f32::consts::PI / 180.0;

/// `0x6E7130`: Euler angles in radians, halved, to `(x, y, z, w)`.
fn euler_quaternion(angles: [f32; 3]) -> [f32; 4] {
    let (sx, cx) = (angles[0] * 0.5).sin_cos();
    let (sy, cy) = (angles[1] * 0.5).sin_cos();
    let (sz, cz) = (angles[2] * 0.5).sin_cos();
    [
        sx * cy * cz - cx * sy * sz,
        cx * sy * cz + sx * cy * sz,
        cx * cy * sz - sx * sy * cz,
        cx * cy * cz + sx * sy * sz,
    ]
}

fn cstr(data: &[u8], at: usize) -> String {
    let tail = data.get(at..).unwrap_or_default();
    let end = tail.iter().position(|&b| b == 0).unwrap_or(tail.len());
    String::from_utf8_lossy(&tail[..end]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: &Matrix, b: &Matrix) -> bool {
        a.iter()
            .flatten()
            .zip(b.iter().flatten())
            .all(|(x, y)| (x - y).abs() < 1e-5)
    }

    /// The quaternion's rotation, in row vectors: a quarter turn about z
    /// carries x onto y.
    #[test]
    fn a_quarter_turn_about_z_carries_x_onto_y() {
        let half = std::f32::consts::FRAC_PI_4;
        let m = pose_matrix([1.0; 3], [0.0, 0.0, half.sin(), half.cos()], [0.0; 3]);
        let p = transform(&m, [1.0, 0.0, 0.0]);
        assert!((p[0]).abs() < 1e-6 && (p[1] - 1.0).abs() < 1e-6, "{p:?}");
    }

    /// `S * R * T`: scaled first, then turned, then moved.
    #[test]
    fn scale_then_rotate_then_translate() {
        let half = std::f32::consts::FRAC_PI_4;
        let m = pose_matrix(
            [2.0, 1.0, 1.0],
            [0.0, 0.0, half.sin(), half.cos()],
            [10.0, 0.0, 5.0],
        );
        let p = transform(&m, [1.0, 0.0, 0.0]);
        assert!(
            (p[0] - 10.0).abs() < 1e-5 && (p[1] - 2.0).abs() < 1e-5 && (p[2] - 5.0).abs() < 1e-5
        );
    }

    #[test]
    fn an_affine_matrix_inverts() {
        let half = 0.3f32;
        let m = pose_matrix(
            [1.5, 0.5, 2.0],
            [0.1, 0.2, half.sin(), half.cos()],
            [3.0, -4.0, 7.0],
        );
        assert!(close(&multiply(&m, &inverse(&m)), &IDENTITY));
    }

    /// Key interpolation: linear between whole frames, the last key held.
    #[test]
    fn keys_interpolate_and_the_last_one_holds() {
        let series = Series::Keys(vec![0.0, 10.0, 30.0]);
        assert_eq!(series.at(-1.0), 0.0);
        assert_eq!(series.at(0.5), 5.0);
        assert_eq!(series.at(1.25), 15.0);
        assert_eq!(series.at(2.0), 30.0);
        assert_eq!(series.at(9.0), 30.0);
        assert_eq!(Series::Constant(4.0).at(3.3), 4.0);
    }

    fn placement(speed: f32, start: f32, cycle: f32, door: u32) -> Placement {
        Placement {
            id: 0,
            tree: 1,
            flags: 0x28,
            speed,
            start_delay: start,
            cycle_delay: cycle,
            door_trigger: door,
            direction_control: 0,
            matrix: IDENTITY,
        }
    }

    /// 30 frames a second times the speed, the start delay first, a wrap at
    /// the frame count and the cycle delay after it.
    #[test]
    fn the_clock_runs_the_controllers_rules() {
        let p = placement(0.5, 2.0, 1.0, 0);
        let mut clock = Clock::new(&p);
        // The start delay is 2 / 0.5 = 4 s of real time.
        clock.advance(&p, 60, 3.9);
        assert_eq!(clock.frame, 0.0);
        clock.advance(&p, 60, 0.1 + 2.0);
        assert!((clock.frame - 30.0).abs() < 1e-3, "{}", clock.frame);
        // 60 frames at 15 a second: past the end in 2 s, then 2 s of delay.
        clock.advance(&p, 60, 2.5);
        assert_eq!(clock.frame, 0.0, "held at the start of the cycle");
        clock.advance(&p, 60, 1.9);
        assert_eq!(clock.frame, 0.0);
        clock.advance(&p, 60, 0.1 + 1.0);
        assert!((clock.frame - 15.0).abs() < 1e-3, "{}", clock.frame);
    }

    /// A shop door waits for a cutscene that free roam never plays.
    #[test]
    fn a_door_stays_shut() {
        let p = placement(1.0, 0.0, 0.0, 0xB8A1_8038);
        let mut clock = Clock::new(&p);
        clock.advance(&p, 91, 10.0);
        assert_eq!(clock.frame, 0.0);
        assert!(!p.runs());
    }

    /// The name hash continues: a node's animation hash carried on with the
    /// channel suffix is the track name's hash.
    #[test]
    fn a_track_hash_continues_its_nodes() {
        let anim = bstring_hash("ANM_DoorAnim_RB_00_XO_DoorPieceA_1a_RB_00");
        assert_eq!(
            hash_continue(anim, "_q"),
            bstring_hash("ANM_DoorAnim_RB_00_XO_DoorPieceA_1a_RB_00_q")
        );
        assert_eq!(bstring_hash("XO_DOORPIECEB_1A_RB_00"), 0x142E_F2A4);
    }

    /// The motion of a part at rest is nothing, and a translation of the
    /// pose moves its static copy by that much in the placement's frame.
    #[test]
    fn the_motion_takes_the_static_copy_to_the_pose() {
        let half = 0.4f32;
        let mut scene = Scene::default();
        scene.placements.push(Placement {
            matrix: pose_matrix(
                [1.0; 3],
                [0.0, 0.0, half.sin(), half.cos()],
                [100.0, 50.0, 3.0],
            ),
            ..placement(1.0, 0.0, 0.0, 0)
        });
        scene.nodes.push(Node {
            hash: 7,
            parent: 1,
            solid: 9,
            tree: 1,
            anim: 42,
            channels: 1,
            rest: pose_matrix([1.0; 3], [0.0, 0.0, 0.0, 1.0], [2.0, 0.0, 0.0]),
        });
        scene.tracks.insert(
            hash_continue(42, "_t"),
            Track {
                frames: 2,
                components: vec![
                    (BONE + 8, Series::Keys(vec![2.0, 6.0])),
                    (BONE + 9, Series::Keys(vec![0.0, 0.0])),
                    (BONE + 10, Series::Keys(vec![0.0, 0.0])),
                ],
                quaternions: Vec::new(),
            },
        );
        assert!(close(&scene.part_motion(0, 0, 0.0), &IDENTITY));
        let rest_point = transform(&scene.part_rest_world(0, 0), [0.0, 0.0, 1.0]);
        let moved = transform(&scene.part_motion(0, 0, 1.0), rest_point);
        let expected = transform(&scene.part_world(0, 0, 1.0), [0.0, 0.0, 1.0]);
        for axis in 0..3 {
            assert!(
                (moved[axis] - expected[axis]).abs() < 1e-3,
                "{moved:?} {expected:?}"
            );
        }
    }

    /// A copy is found by its solid and where it stands, and a door's copy
    /// is marked as one that stays.
    #[test]
    fn a_static_copy_is_found_by_solid_and_place() {
        let mut scene = Scene::default();
        scene.placements.push(Placement {
            matrix: pose_matrix([1.0; 3], [0.0, 0.0, 0.0, 1.0], [10.0, 20.0, 0.0]),
            ..placement(1.0, 0.0, 0.0, 0)
        });
        scene.placements.push(Placement {
            tree: 2,
            ..placement(1.0, 0.0, 0.0, 0xDEAD)
        });
        for tree in [1, 2] {
            scene.nodes.push(Node {
                hash: 100 + tree,
                parent: tree,
                solid: 0xABCD,
                tree,
                anim: 0,
                channels: 0,
                rest: pose_matrix([1.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
            });
        }
        let copies = AnimatedCopies::from_scene(&scene);
        let moving = copies
            .find(0xABCD, [11.0, 20.0, 0.0])
            .expect("the running part");
        assert!(moving.moves);
        let door = copies
            .find(0xABCD, [1.0, 0.0, 0.0])
            .expect("the door's part");
        assert!(!door.moves);
        assert!(copies.find(0xABCD, [11.2, 20.0, 0.0]).is_none());
        assert!(copies.find(0x1234, [11.0, 20.0, 0.0]).is_none());
    }

    /// The motion measured from a copy's own transform takes that copy's
    /// faces to the animated part, whatever the rest matrix says.
    #[test]
    fn a_copys_motion_lands_it_on_the_animation() {
        let mut scene = Scene::default();
        scene.placements.push(Placement {
            matrix: pose_matrix([1.0; 3], [0.0, 0.0, 0.0, 1.0], [5.0, 0.0, 0.0]),
            ..placement(1.0, 0.0, 0.0, 0)
        });
        scene.nodes.push(Node {
            hash: 3,
            parent: 1,
            solid: 9,
            tree: 1,
            anim: 77,
            channels: 1,
            rest: IDENTITY,
        });
        scene.tracks.insert(
            hash_continue(77, "_t"),
            Track {
                frames: 2,
                components: vec![
                    (BONE + 8, Series::Keys(vec![0.0, 10.0])),
                    (BONE + 9, Series::Keys(vec![0.0, 0.0])),
                    (BONE + 10, Series::Keys(vec![0.0, 0.0])),
                ],
                quaternions: Vec::new(),
            },
        );
        // A copy standing somewhere of its own, scaled by a half.
        let copy = CookedAnimPart {
            placement: 0,
            node: 0,
            origin: [100.0, 0.0, 0.0],
            axes: [[0.5, 0.0, 0.0], [0.0, 0.5, 0.0], [0.0, 0.0, 0.5]],
        };
        let local = [0.0, 0.0, 2.0];
        let copied = transform(&copy.copy_matrix(), local);
        let moved = transform(&copy.motion(&scene, 1.0), copied);
        let expected = transform(&scene.part_world(0, 0, 1.0), local);
        for axis in 0..3 {
            assert!(
                (moved[axis] - expected[axis]).abs() < 1e-3,
                "{moved:?} {expected:?}"
            );
        }
    }

    /// A bank of raw bytes at offset 0, for the node decoders.
    fn bank_of(words: &[u32]) -> Bank {
        Bank {
            data: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
            pointers: Default::default(),
            bank: 0,
            skeletons: Vec::new(),
        }
    }

    /// A type-0 node: L words of signature twice, then `frames` frames.
    fn raw_node(signature: &[u32], per_frame: u32, frames: &[&[f32]]) -> Vec<u32> {
        let mut words = vec![0, signature.len() as u32, per_frame, frames.len() as u32];
        words.extend_from_slice(signature);
        words.extend_from_slice(signature);
        for frame in frames {
            words.extend(frame.iter().map(|v| v.to_bits()));
        }
        words
    }

    fn component(track: &Track, index: usize, frame: f32) -> f32 {
        track.value(index, frame).expect("component written")
    }

    /// `0x6E75A0`'s signature: a count per bone, then its codes, each
    /// code's floats in order, landing on the bone's q or t.
    #[test]
    fn a_signature_node_writes_its_bones_channels() {
        // L 2, [1, 0]: bone 0's quaternion, frames from +0x20.
        let bank = bank_of(&raw_node(
            &[1, 0],
            4,
            &[&[0.0, 0.0, 0.0, 1.0], &[0.1, 0.2, 0.3, 0.9]],
        ));
        let (track, _) = bank.decode(0, 0).unwrap();
        assert_eq!(track.frames, 2);
        assert_eq!(track.quaternions, vec![4]);
        assert_eq!(component(&track, 6, 1.0), 0.3);
        // L 2, [1, 2]: bone 0's translation.
        let bank = bank_of(&raw_node(&[1, 2], 3, &[&[1.0, 2.0, 3.0]]));
        let (track, _) = bank.decode(0, 0).unwrap();
        assert_eq!(
            (component(&track, 8, 0.0), component(&track, 10, 0.0)),
            (1.0, 3.0)
        );
        assert!(track.quaternions.is_empty());
        // L 3, [0, 1, 0]: no channel on bone 0, bone 1's q, frames from +0x28.
        let words = raw_node(&[0, 1, 0], 4, &[&[0.5, 0.5, 0.5, 0.5]]);
        assert_eq!(f32::from_bits(words[10]), 0.5);
        let (track, _) = bank_of(&words).decode(0, 0).unwrap();
        assert_eq!(track.quaternions, vec![16]);
        assert_eq!(component(&track, 19, 0.0), 0.5);
        assert_eq!(bank_of(&words).raw_keys(0).unwrap(), vec![vec![0.5; 4]]);
        // Code 1, Euler degrees: (0, 0, 90) is a quarter turn about z.
        let (track, _) = bank_of(&raw_node(&[1, 1], 3, &[&[0.0, 0.0, 90.0]]))
            .decode(0, 0)
            .unwrap();
        let half = std::f32::consts::FRAC_1_SQRT_2;
        for (index, expected) in [(4, 0.0), (5, 0.0), (6, half), (7, half)] {
            assert!((component(&track, index, 0.0) - expected).abs() < 1e-6);
        }
        // Code 3 is "Bad signature channel type".
        assert!(bank_of(&raw_node(&[1, 3], 3, &[&[0.0; 3]]))
            .decode(0, 0)
            .is_err());
        // A signature that does not add up to the floats a frame is refused.
        assert!(bank_of(&raw_node(&[1, 0], 3, &[&[0.0; 3]]))
            .decode(0, 0)
            .is_err());
    }

    /// `0x6E7130`'s order: x, then y, then z, as yaw-pitch-roll.
    #[test]
    fn euler_angles_compose_as_the_original() {
        let q = euler_quaternion([0.3, -0.7, 1.1]);
        let norm = q.iter().map(|c| c * c).sum::<f32>();
        assert!((norm - 1.0).abs() < 1e-6);
        let only_x = euler_quaternion([1.0, 0.0, 0.0]);
        assert!((only_x[0] - 0.5f32.sin()).abs() < 1e-6 && only_x[1] == 0.0);
    }

    /// `0x6E4450`: the short way, normalised; a translation stays linear.
    #[test]
    fn a_signature_quaternion_blends_normalised() {
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let frames: [&[f32]; 2] = [
            &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
            &[0.0, 0.0, half, half, 2.0, 4.0, 6.0],
        ];
        let (track, _) = bank_of(&raw_node(&[2, 0, 2], 7, &frames))
            .decode(0, 0)
            .unwrap();
        let mut pose = [0.0f32; POSE];
        track.write(0.5, &mut pose);
        let norm = pose[4..8].iter().map(|c| c * c).sum::<f32>().sqrt();
        assert!((norm - 1.0).abs() < 1e-6, "{norm}");
        assert_eq!(&pose[8..11], &[1.0, 2.0, 3.0]);
        // b on the far side: a.b < 0 blends towards -b.
        let flipped: [&[f32]; 2] = [&[0.0, 0.0, 0.0, 1.0], &[0.0, 0.0, -half, -half]];
        let (track, _) = bank_of(&raw_node(&[1, 0], 4, &flipped))
            .decode(0, 0)
            .unwrap();
        track.write(0.5, &mut pose);
        assert!(pose[7] > 0.9 && pose[6] > 0.0, "{:?}", &pose[4..8]);
        // A whole frame is the key as filed.
        track.write(1.0, &mut pose);
        assert_eq!(&pose[4..8], &[0.0, 0.0, -half, -half]);
    }

    /// `0x6E2500`: n indices padded to an even count, then n floats a frame.
    #[test]
    fn a_raw_float_node_reads_and_blends() {
        let mut words = vec![2, 3 | (2 << 16), 0 | (1 << 16), 2];
        words.extend([1.0f32, 1.0, 1.0, 3.0, 5.0, 7.0].map(f32::to_bits));
        let (track, _) = bank_of(&words).decode(0, 0).unwrap();
        assert_eq!(track.frames, 2);
        assert_eq!(component(&track, 0, 0.0), 1.0);
        assert_eq!(component(&track, 2, 0.5), 4.0);
        assert_eq!(component(&track, 1, 1.0), 5.0);
    }

    /// One node type not read costs its anim, not the bank's others.
    #[test]
    fn an_unknown_node_type_is_counted_not_fatal() {
        // `.anims()` at the bank: count 2, anims at 0x18, names at 0x20.
        let mut words = vec![0, 2, 0, 0, 0x18, 0x20, 0x30, 0x34, 0x28, 0x2C];
        words.extend([u32::from_le_bytes(*b"a_t\0"), u32::from_le_bytes(*b"b_t\0")]);
        // 0x30: type 0x11, not read; 0x34: a type-2 node of one float.
        words.extend([0x11, 2, 1 | (1 << 16), 0, 9.0f32.to_bits()]);
        let bank = bank_of(&words);
        let mut tracks = 0;
        let mut unread = 0;
        for (_, node) in bank.anims().unwrap() {
            match bank.decode(node, 0) {
                Ok(_) => tracks += 1,
                Err(_) => unread += 1,
            }
        }
        assert_eq!((tracks, unread), (1, 1));
    }

    /// `0x43A4A0` with `0x435880`: only a door waits; a `+0x3C` placement
    /// runs down from its end in a backward race.
    #[test]
    fn a_direction_placement_runs_and_reverses() {
        let mut p = placement(1.0, 0.0, 0.0, 0);
        p.direction_control = 1;
        assert!(p.runs());
        let mut door = p.clone();
        door.door_trigger = 0xB8A1_8038;
        assert!(!door.runs());
        let mut clock = Clock::directed(&p, 30, true);
        assert_eq!(clock.frame, 30.0);
        clock.advance(&p, 30, 0.5);
        assert!((clock.frame - 15.0).abs() < 1e-3, "{}", clock.frame);
        clock.advance(&p, 30, 0.6);
        assert!(
            (clock.frame - 27.0).abs() < 1e-3,
            "wrapped: {}",
            clock.frame
        );
        // Forward, or a placement without `+0x3C`, is the forward clock.
        assert_eq!(Clock::directed(&p, 30, false), Clock::new(&p));
        let plain = placement(1.0, 0.0, 0.0, 0);
        assert_eq!(Clock::directed(&plain, 30, true), Clock::new(&plain));
    }

    fn bundle(name: &str) -> Option<Vec<u8>> {
        std::fs::read(format!("../nfsu2/TRACKS/{name}")).ok()
    }

    /// Region B's scene whole: the jumbo planes and the subway trams.
    #[test]
    fn region_bs_scene_reads_and_its_trams_run() {
        let Some(bytes) = bundle("L4RB.BUN") else {
            return;
        };
        let scene = Scene::parse(&bytes).unwrap();
        assert_eq!(
            (
                scene.placements.len(),
                scene.trees.len(),
                scene.nodes.len(),
                scene.banks,
                scene.tracks.len(),
                scene.unread,
            ),
            (7, 7, 35, 28, 84, 0)
        );
        assert_eq!(scene.placements.iter().filter(|p| p.runs()).count(), 7);
        let trams = scene
            .placements
            .iter()
            .position(|p| p.direction_control != 0)
            .expect("the trams' placement");
        let parts = scene.parts(trams);
        assert_eq!(parts.len(), 22);
        assert_eq!(scene.tree_frames(scene.placements[trams].tree), 101);
        for node in parts {
            let anim = scene.nodes[node].anim;
            let track = |suffix: &str| &scene.tracks[&hash_continue(anim, suffix)];
            let written = |t: &Track| {
                let mut indices = t.components.iter().map(|(i, _)| *i).collect::<Vec<_>>();
                indices.sort();
                indices
            };
            assert_eq!(written(track("_q")), vec![4, 5, 6, 7]);
            assert_eq!(written(track("_t")), vec![8, 9, 10]);
            assert_eq!(written(track("_s")), vec![0, 1, 2]);
            assert_eq!(track("_q").keys(), 101);
            assert!((track("_s").value(1, 50.5).unwrap() - 1.0).abs() < 1e-5);
            // Unit through every blend: no 5% shrink mid-step.
            let local = scene.part_local(node, 37.5);
            let row = (0..3)
                .map(|k| local[0][k] * local[0][k])
                .sum::<f32>()
                .sqrt();
            assert!((row - 1.0).abs() < 1e-4, "{row}");
        }
        let copies = AnimatedCopies::from_scene(&scene);
        assert_eq!(
            copies
                .entries
                .iter()
                .filter(|e| e.moves && e.placement as usize == trams)
                .count(),
            22
        );
    }

    /// L4RA's scene is as it was: 22 of 45 running, nothing unread.
    #[test]
    fn bayviews_scene_is_unchanged() {
        let Some(bytes) = bundle("L4RA.BUN") else {
            return;
        };
        let scene = Scene::parse(&bytes).unwrap();
        assert_eq!(
            (
                scene.placements.len(),
                scene.trees.len(),
                scene.nodes.len(),
                scene.banks,
                scene.tracks.len(),
                scene.unread,
            ),
            (45, 23, 59, 36, 102, 0)
        );
        assert_eq!(scene.placements.iter().filter(|p| p.runs()).count(), 22);
        assert!(scene.placements.iter().all(|p| p.direction_control == 0));
    }

    #[test]
    fn column_major_is_the_rows_laid_end_to_end() {
        let m = pose_matrix([1.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0, 2.0, 3.0]);
        let flat = column_major(&m);
        assert_eq!(&flat[12..15], &[1.0, 2.0, 3.0]);
    }
}
