//! The mix maps wired to the sounds (items 38, 91 and 144; research note N1,
//! `tools/research-next/NEXT.md` and `n1_handover_spec.json`, with N27's
//! teardown supplement `n27_teardown_spec.json`).
//!
//! The original's sound manager keeps nine pools of receivers, one a mix
//! family (`0x485666`..`0x48598F`): the global sounds, the player's car,
//! the opponents, traffic, the fountains, the collisions, the wooshes, the
//! planes and the train. Each receiver holds its controllers, position
//! controllers and sound objects; the map (`SOUND/MIXMAPS/*.mxb`, chosen by
//! the race, `0x486DB0`) gets one instance a receiver, dense from 0
//! (`0x485FA0`), and binds every record to its receiver's sources
//! (`mix_sources`). An accepted tick (`0x483B40`, more than 15 ms since the
//! last) runs the pools' controllers and movement, then every instance in
//! family and instance order (`0x478FE0`), then the sounds' event writers,
//! which read their channels (`0x45E390`, `0x45E3B0`).
//!
//! - **Families and counts** (`n1_instances`): global 1, player 1 (of 2),
//!   opponents the race's racers (of 8), traffic 6 where traffic runs,
//!   fountains 5 on tracks 4000 to 4198, collisions 6, wooshes 6, planes 3,
//!   train 6. An inactive receiver keeps its instance.
//! - **Pulses** (`n1_order`'s `source_visibility`): a trigger's export is
//!   set before the mix and its writer clears it after, so one evaluation
//!   sees it. The port's triggers fire in the frame's sound update, after
//!   the mix: a pulse is held for the next accepted tick (ours).
//! - **Teardown** (N27): the port evaluates the mix only on its main loop,
//!   between frames, and nothing reenters it; a reload resets the mixer and
//!   the pools and rebinds dense indices before the next tick, and a single
//!   receiver's removal leaves its index a hole whose instance is no longer
//!   evaluated (`0x463D10`; the original's value there is undefined).
//!
//! - **The options** ([`Frame::volume`]): Audio's seven volumes as
//!   `0x469050` copies them into the manager (`+0x38`, the settings'
//!   `pause_menu::Settings::volumes`). MasterVol (`0x471970`) and the
//!   controllers that read it put each inside the channels the map gives
//!   it, so a voice's level carries its options once and nothing after it
//!   multiplies them again (N35's `bus_option_already_in_channel`): Sound
//!   Effects the world's, the ambience, the racers' engines, traffic, the
//!   collisions, the nitrous and the NIS streams; Engine the player's
//!   engine, gear changes, turbo and spark chatter, and the ducks that rise
//!   as it falls (the game music, the ambience, the road's channels 6 and 7
//!   and the rain); Tire every car's skids and the road's tyre sounds, and
//!   the engine's duck under them; the music volumes the Music channels
//!   and, through lane 14, the wind, wet road and rain layers that rise as
//!   the game music falls. Each option is straight in its channels; Master
//!   is on its curve ([`crate::mix_sources::option_scale`]). Until the
//!   push's group 33 the port kept the options outside the maps, gear
//!   changes, turbo and spark chatter under Sound Effects, the racers'
//!   engines under Engine and the ambience under none; an older settings
//!   file's levels move where the maps put a sound elsewhere
//!   (`settings_store::migrate`).
//!
//! Ours: the flow state is in-game (`0x8900D8` neither 1, 5 nor 7); no speech, NIS-stream or movie flags; the Jump
//! Camera's camera state word is taken as its kind, 7. The port has no
//! source for the spark chatter's bank feedback or the planes' positions:
//! those lanes and places keep their constructor zero.

use crate::mix_map::{self, Attachment, Bound, Instance, MixMap, Place};
use crate::mix_sources::{
    self as sources, Lanes, Listener, MasterFlags, Node, Physics, Resolved, Role,
};
use crate::sound_mix::Channels;

/// The nine families.
pub const FAMILIES: usize = 9;

pub mod family {
    pub const GLOBAL: usize = 0;
    pub const PLAYER: usize = 1;
    pub const OPPONENT: usize = 2;
    pub const TRAFFIC: usize = 3;
    pub const FOUNTAIN: usize = 4;
    pub const COLLISION: usize = 5;
    pub const WOOSH: usize = 6;
    pub const PLANE: usize = 7;
    pub const TRAIN: usize = 8;
}

/// The sound objects the port reads channels of (`descriptor +0`: the pool
/// in bits 16 to 23, the subtype in bits 4 to 10).
pub mod object {
    pub const ENGINE: u32 = 0x1_0000;
    /// An AI racer's engine (`0x40020000`, the opponents' family; S13).
    pub const AI_ENGINE: u32 = 0x2_0000;
    /// A racer's turbo, nitrous, skids and stereo (S13 step 5, the
    /// opponents' family's objects `0x40020020`, `0x40020030`, `0x40020050`,
    /// `0x400200F0`; its mask `0x802D`).
    pub const AI_TURBO: u32 = 0x2_0020;
    pub const AI_NITROUS: u32 = 0x2_0030;
    pub const AI_SKIDS: u32 = 0x2_0050;
    pub const AI_STEREO: u32 = 0x2_00F0;
    /// The objects a car's receiver makes, one bit a subtype (bit
    /// `subtype >> 4`): a racer's `0x802D` (`0x476B7D`, `0x476BB2`: the
    /// engine, turbo, nitrous, skids and stereo, and no more: no shifting,
    /// sweetener, road, wind or landing, and `0x469980` drops the
    /// backfire's request 9), the player's `0x5FFF` (`0x476AAE`), traffic's
    /// `0x1F` (`0x476B30`; its bottom-out is pool 3's own bit 4).
    pub const RACER_OBJECTS: u32 = 0x802D;
    pub const PLAYER_OBJECTS: u32 = 0x5FFF;
    pub const TRAFFIC_OBJECTS: u32 = 0x1F;
    pub const SHIFT: u32 = 0x1_0010;
    pub const TURBO: u32 = 0x1_0020;
    pub const NITROUS: u32 = 0x1_0030;
    pub const SPARK: u32 = 0x1_0040;
    pub const SKIDS: u32 = 0x1_0050;
    pub const ROAD: u32 = 0x1_0060;
    pub const WIND: u32 = 0x1_0070;
    pub const RAIN: u32 = 0x1_0090;
    pub const BOTTOM: u32 = 0x1_00B0;
    pub const DRIVE_BY: u32 = 0x1_00C0;
    pub const TRAFFIC_ENGINE: u32 = 0x3_0000;
    /// A traffic car's own woosh (`CARSFX_TrafficWoosh`, `0x40030010`).
    pub const TRAFFIC_WOOSH: u32 = 0x3_0010;
    pub const TRAFFIC_HORN: u32 = 0x3_0020;
    /// Its landings (`CARSFX_TrafficBottomOut`, `0x40030040`).
    pub const TRAFFIC_BOTTOM: u32 = 0x3_0040;
    /// A traffic car's stereo (`CARSFX_TrafficStereo`, `0x40030030`).
    pub const TRAFFIC_STEREO: u32 = 0x3_0030;
    pub const FOUNTAIN: u32 = 0x4_0000;
    pub const COLLISION: u32 = 0x5_0000;
    pub const WOOSH: u32 = 0x6_0000;
    pub const TRAIN: u32 = 0x8_0000;
    /// SFXObj_NISStream (record `0x7ED504`, `0x40000050`, masters 6 to
    /// 8): the NIS streams read it, at the channel for the request's kind
    /// (`nis_audio::channel`, `0x45AC20`).
    pub const NIS: u32 = 0x0050;
    /// SFXObj_Common (`0x40000040`): the photo shoot's camera reads its
    /// channel 0 (`0x45E5F3`).
    pub const COMMON: u32 = 0x0040;
    /// SFXObj_FEHUD (record `0x7ED514`, `0x40000060`, master 9): a part
    /// opened in a photo shoot reads its channel 4 (`0x4815B0`); N35's
    /// vector (its channel 3, 6,157) is its.
    pub const FEHUD: u32 = 0x0060;
    /// SFXObj_Music (`0x7ED4C4`) and SFXObj_Ambience (`0x7ED4D4`): their
    /// channels 0 (the front end's) and 1 (the game's) carry the
    /// soundtrack's level (N63c).
    pub const MUSIC: u32 = 0x0000;
    pub const AMBIENCE: u32 = 0x0020;
    /// SFXObj_Speech (`0x7ED4E4`): the career's lines' level.
    pub const SPEECH: u32 = 0x0010;
}

/// `0x7EDE4C`: the four maps, under `SOUND/MIXMAPS/`.
pub const MAPS: [&str; 4] = [
    "MAPOUTPUT.mxb",
    "MAPOUTPUTDFT.mxb",
    "MAPOUTPUTDRG.mxb",
    "MAPOUTPUTURL.mxb",
];

/// The options' seven volumes at the original's defaults (`manager +0x38`:
/// master, speech and movies, menu music, game music, effects, engine,
/// tyres; N70: 1, 1, 0.7, 1, 1, 1, 1), a fresh profile's.
pub const DEFAULT_VOLUMES: [f32; 7] = [1.0, 1.0, 0.7, 1.0, 1.0, 1.0, 1.0];

/// The pools' capacities and object masks (`0x485666`..`0x48598F`).
pub const CAPACITY: [usize; FAMILIES] = [1, 2, 8, 6, 5, 6, 6, 12, 8];
pub const MASKS: [u32; FAMILIES] = [0x7F, 0x5FFF, 0x802D, 0x1F, 1, 1, 1, 1, 1];
/// The families' names, for the run log.
pub const NAMES: [&str; FAMILIES] = [
    "global",
    "player",
    "opponents",
    "traffic",
    "fountains",
    "collisions",
    "wooshes",
    "planes",
    "train",
];

/// `0x4869A0`, `0x486DB0`: the map by the race's flags, a drag first
/// (`0x89E7D8` or `0x890108`), then the U.R.L. (`0x89E7E1`), then a drift
/// (`0x89E7D9` or `0x890104`), else `MAPOUTPUT`.
pub fn map_select(drag: bool, drag108: bool, url: bool, drift: bool, drift104: bool) -> usize {
    if drag || drag108 {
        2
    } else if url {
        3
    } else if drift || drift104 {
        1
    } else {
        0
    }
}

/// What `0x486DB0` (and the menu's `0x486B30`) does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Transition {
    /// Audio off, or the guard `0x82B90C` set: nothing.
    Retain(usize),
    /// The pools named initialized, then the map loaded.
    Load { map: usize, initialized: Vec<usize> },
    /// The pools initialized, no mixer to load into.
    NoMixer { map: usize, initialized: Vec<usize> },
}

/// The race's map flags.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MapFlags {
    pub drag: bool,
    pub drag108: bool,
    pub url: bool,
    pub drift: bool,
    pub drift104: bool,
}

/// `0x486DB0`, `0x486B30`: a map change.
pub fn transition(
    prior: usize,
    flags: MapFlags,
    audio: bool,
    guard: bool,
    mixer: bool,
    menu: bool,
) -> Transition {
    if !audio || (guard && !menu) {
        return Transition::Retain(prior);
    }
    if menu {
        return Transition::Load {
            map: 0,
            initialized: vec![0],
        };
    }
    let initialized: Vec<usize> = (1..FAMILIES).collect();
    if !mixer {
        return Transition::NoMixer {
            map: prior,
            initialized,
        };
    }
    Transition::Load {
        map: map_select(
            flags.drag,
            flags.drag108,
            flags.url,
            flags.drift,
            flags.drift104,
        ),
        initialized,
    }
}

/// `0x485FA0` and the pools' initializers: a family's receivers. The
/// player's and the opponents' are their eligible descriptors, more than
/// the capacity outside the original's valid domain (`0x476B8B`
/// dereferences the failed allocation): `None`.
pub fn population(family: usize, eligible: usize, track: u32) -> Option<usize> {
    match family {
        family::GLOBAL => Some(1),
        family::PLAYER | family::OPPONENT => (eligible <= CAPACITY[family]).then_some(eligible),
        family::TRAFFIC => Some(eligible.min(6)),
        family::FOUNTAIN => Some(if (4000..4199).contains(&track) { 5 } else { 0 }),
        family::COLLISION | family::WOOSH | family::TRAIN => Some(6),
        family::PLANE => Some(3),
        _ => None,
    }
}

/// `0x4690E0`, `0x469160`: the pool a car's receiver goes to by its role;
/// a flagged car (`+0x900`) registers with the opponents but its removal
/// has no such route.
pub fn route(role: i32, flag900: bool, audio: bool, remove: bool) -> Option<usize> {
    if !audio {
        return None;
    }
    if role == 1 && !flag900 {
        return Some(family::PLAYER);
    }
    if role == 2 || (flag900 && !remove) {
        return Some(family::OPPONENT);
    }
    (role == 3).then_some(family::TRAFFIC)
}

/// An opponent receiver (`0x476B50`): its index, its descriptor and the
/// car attached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opponent<T> {
    pub index: usize,
    pub descriptor: T,
    pub car: Option<T>,
}

/// `0x476B50`: a receiver for each descriptor of role 2 or flagged, in
/// order; more than eight is outside the valid domain.
pub fn opponent_create<T: Clone>(descriptors: &[(T, i32, bool)]) -> Option<Vec<Opponent<T>>> {
    let chosen: Vec<T> = descriptors
        .iter()
        .filter(|(_, role, flag)| *role == 2 || *flag)
        .map(|(id, _, _)| id.clone())
        .collect();
    (chosen.len() <= CAPACITY[family::OPPONENT]).then(|| {
        chosen
            .into_iter()
            .enumerate()
            .map(|(index, descriptor)| Opponent {
                index,
                descriptor,
                car: None,
            })
            .collect()
    })
}

/// `0x463CC0`, `0x4698D0`: the first receiver of the descriptor with no car
/// takes it; no distance test, no replacement.
pub fn opponent_attach<T: PartialEq + Clone>(
    states: &mut [Opponent<T>],
    descriptor: &T,
    car: T,
) -> Option<usize> {
    let state = states
        .iter_mut()
        .find(|s| &s.descriptor == descriptor && s.car.is_none())?;
    state.car = Some(car);
    Some(state.index)
}

/// `0x463D10`: the first receiver holding the car is destroyed; the others
/// keep their indices (no compaction).
pub fn opponent_remove<T: PartialEq>(
    states: &mut Vec<Opponent<T>>,
    car: &Option<T>,
) -> Option<usize> {
    let at = states.iter().position(|s| &s.car == car)?;
    Some(states.remove(at).index)
}

/// `0x464350`, `0x46A540`: a collision source's receiver, its cached one or
/// the first inactive; with all six active, none (the source releases).
/// The receiver and whether it is newly bound.
pub fn collision_bind(active: &mut [bool], cached: Option<usize>) -> (Option<usize>, bool) {
    if cached.is_some() {
        return (cached, false);
    }
    match active.iter().position(|a| !a) {
        Some(at) => {
            active[at] = true;
            (Some(at), true)
        }
        None => (None, false),
    }
}

/// `0x4818C8`: the hits by their claim to a place: those with a player's car
/// in their own order, then the others by their distance, of two as far the
/// earlier.
pub fn ranked(rows: &[(bool, f32)]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..rows.len()).collect();
    let key = |k: usize| (!rows[k].0, if rows[k].0 { 0.0 } else { rows[k].1 });
    order.sort_by(|&a, &b| {
        let ((a, near), (b, far)) = (key(a), key(b));
        a.cmp(&b).then(near.total_cmp(&far))
    });
    order
}

/// `0x481850`: which of the hits waiting start, by their place in `waiting`,
/// and which of those `playing` each stops, `count` patterns playing already.
/// While all fit in `limit` every one starts. Else only those that take a
/// place: the waiting from the front of their ranking ([`ranked`], each
/// entry a player's car in its pair and its distance from one) against the
/// playing from the back of theirs, one with the player's car over one
/// without, else the strictly nearer; the first that takes none ends it
/// unless one already has.
pub fn schedule(
    waiting: &[(bool, f32)],
    playing: &[(bool, f32)],
    count: usize,
    limit: usize,
) -> Vec<(usize, Option<usize>)> {
    if waiting.len() + count <= limit {
        return (0..waiting.len()).map(|k| (k, None)).collect();
    }
    let mut out = Vec::new();
    for (&new, &old) in ranked(waiting).iter().zip(ranked(playing).iter().rev()) {
        let ((ours, near), (theirs, far)) = (waiting[new], playing[old]);
        if ours != theirs && ours || !ours && !theirs && near < far {
            out.push((new, Some(old)));
        } else if theirs && !ours || out.is_empty() {
            break;
        }
    }
    out
}

/// `0x4814C0` to `0x480E60`: a race's cleanup, in order: the guard, the
/// collision source manager, the mixer (its owner cleared), then pools 1
/// to 8.
pub fn race_cleanup(pools_present: &[usize], mixer: bool, sources: bool) -> Vec<String> {
    let mut stages = vec!["clear_82b90c".to_string()];
    if sources {
        stages.push("reset_collision_source_manager".into());
    }
    if mixer {
        stages.push("destroy_mixer_clear_owner28_20".into());
    }
    for pool in 1..FAMILIES {
        if pools_present.contains(&pool) {
            stages.push(format!("destroy_pool_{pool}"));
        }
    }
    stages
}

/// `0x478FE0`: the instances in family, then instance, order.
pub fn mixer_order(counts: &[usize; FAMILIES]) -> Vec<(usize, usize)> {
    counts
        .iter()
        .enumerate()
        .flat_map(|(family, &n)| (0..n).map(move |instance| (family, instance)))
        .collect()
}

/// `0x483BD5`..`0x483BE3`: a tick is accepted only past 15 ms (`0x787AF4`)
/// of the manager's timer, strictly.
pub const TICK_MS: f32 = 15.0;

/// `0x483B40`: an accepted tick's pool dt, zero while the manager pauses;
/// the mixer keeps the frame's.
pub fn pool_dt(dt: f32, paused: bool) -> f32 {
    if paused {
        0.0
    } else {
        dt
    }
}

/// `n1_order`'s `source_visibility`: what the mixer sees of a pulse, the
/// object after its writer, and the ambience's next tick.
pub fn source_visibility(prior: i32, trigger: bool, delegate_after: i32) -> (i32, i32, i32) {
    (if trigger { 1 } else { prior }, 0, delegate_after)
}

/// `0x46D7E0`: the spatial profile the camera asks for: 3 in the Jump
/// Camera's modes 6 and 7, else the bumper view 1, the hood 2, any other 0.
pub fn view_request(player_mode: i32, view: i32) -> u32 {
    if matches!(player_mode, 6 | 7) {
        3
    } else {
        match view {
            2 => 1,
            4 => 2,
            _ => 0,
        }
    }
}

/// A receiver lifetime event (`n1_handover`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Remove(usize),
    DestroyAllPools,
    ClearMixer,
    Reload(usize),
    Rebind,
    Evaluate,
    ServiceIo,
    CallbackBegin,
    CallbackEnd,
}

/// What an evaluation would read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evaluation {
    /// No mixer (`0x483D26`: owner `+0x28` null).
    SkipNoMixer,
    /// A private binding still points at a removed receiver.
    OutsideValidDomain,
    LiveSources,
}

/// `0x4809E0`: a failed lookup keeps the old pointer. The pointer, whether
/// it changed, and whether it is live.
pub fn binding(
    prior: Option<usize>,
    lookup: Option<usize>,
    live: &[usize],
) -> (Option<usize>, bool, bool) {
    let pointer = lookup.or(prior);
    (
        pointer,
        lookup.is_some(),
        pointer.is_none_or(|p| live.contains(&p)),
    )
}

/// A family's receivers' logical lifetime (`n1_handover`'s `lifetime`):
/// which receivers live, their indices, the mixer's private bindings and
/// the mixer itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lifetime {
    pub live: Vec<usize>,
    pub indices: Vec<usize>,
    pub bindings: Vec<Option<usize>>,
    pub mixer: bool,
}

impl Lifetime {
    pub fn new(count: usize) -> Self {
        Lifetime {
            live: (0..count).collect(),
            indices: (0..count).collect(),
            bindings: (0..count).map(Some).collect(),
            mixer: true,
        }
    }

    /// One event; a reload before the pools and the mixer are both gone is
    /// refused (`Err`), and an evaluation answers what it would read.
    pub fn apply(&mut self, event: Event) -> Result<Option<Evaluation>, ()> {
        match event {
            Event::Remove(receiver) => {
                if let Some(at) = self.live.iter().position(|&r| r == receiver) {
                    self.live.remove(at);
                    if let Some(at) = self.indices.iter().position(|&r| r == receiver) {
                        self.indices.remove(at);
                    }
                }
            }
            Event::DestroyAllPools => {
                self.live.clear();
                self.indices.clear();
            }
            Event::ClearMixer => {
                self.mixer = false;
                self.bindings.clear();
            }
            Event::Reload(count) => {
                if !self.live.is_empty() || self.mixer {
                    return Err(());
                }
                *self = Lifetime::new(count);
            }
            Event::Rebind => {
                let live = self.live.clone();
                for (i, old) in self.bindings.iter_mut().enumerate() {
                    let lookup = live.contains(&i).then_some(i);
                    *old = binding(*old, lookup, &live).0;
                }
            }
            Event::Evaluate => {
                let stale = self
                    .bindings
                    .iter()
                    .flatten()
                    .any(|p| !self.live.contains(p));
                return Ok(Some(if !self.mixer {
                    Evaluation::SkipNoMixer
                } else if stale {
                    Evaluation::OutsideValidDomain
                } else {
                    Evaluation::LiveSources
                }));
            }
            Event::ServiceIo | Event::CallbackBegin | Event::CallbackEnd => {}
        }
        Ok(None)
    }
}

const CONTROLLER: u32 = 0x6000_0000;
const OBJECT: u32 = 0x4000_0000;

/// The controllers, position controllers and objects the port keeps for a
/// receiver of each family: those the four maps read.
fn kept(family: usize) -> &'static [(u32, u32)] {
    match family {
        // MasterVol; Music, Speech, Ambience, Movies, Common, NIS, FE.
        family::GLOBAL => &[
            (CONTROLLER, 0),
            (OBJECT, 0),
            (OBJECT, 1),
            (OBJECT, 2),
            (OBJECT, 3),
            (OBJECT, 4),
            (OBJECT, 5),
            (OBJECT, 6),
        ],
        // Physics, Skid, Shifting, Tunnel; the car's, the tunnel's and the
        // right and left wheels' positions; Shift, Nitrous, SparkChatter,
        // Rain, BottomOut, DriveBy.
        family::PLAYER => &[
            (CONTROLLER, 0),
            (CONTROLLER, 2),
            (CONTROLLER, 3),
            (CONTROLLER, 7),
            (CONTROLLER, 8),
            (CONTROLLER, 0xA),
            (CONTROLLER, 0xB),
            (CONTROLLER, 0xC),
            (OBJECT, 1),
            (OBJECT, 3),
            (OBJECT, 4),
            (OBJECT, 9),
            (OBJECT, 0xB),
            (OBJECT, 0xC),
        ],
        family::OPPONENT => &[(CONTROLLER, 8)],
        // The position; the engine, its woosh and its horn.
        family::TRAFFIC => &[(CONTROLLER, 0), (OBJECT, 0), (OBJECT, 1), (OBJECT, 2)],
        // The impact's and the scrape's positions; the collision.
        family::COLLISION => &[(CONTROLLER, 0), (CONTROLLER, 1), (OBJECT, 0)],
        family::WOOSH => &[(CONTROLLER, 0), (OBJECT, 0)],
        _ => &[(CONTROLLER, 0)],
    }
}

/// A record's bound source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Lane { node: u8, lane: u8 },
    Value(i32),
}

/// One instance's bound records.
#[derive(Clone, Debug, Default)]
struct Binding {
    controls: Vec<(Source, Source)>,
    externals: Vec<(Source, Source)>,
    places: Vec<Option<u8>>,
}

/// A receiver: its nodes and their lanes.
#[derive(Clone, Debug, Default)]
pub struct Receiver {
    pub nodes: Vec<Node>,
    pub lanes: Vec<Lanes>,
}

impl Receiver {
    fn new(family: usize, instance: usize) -> Self {
        let nodes: Vec<Node> = kept(family)
            .iter()
            .map(|&(kind, subtype)| Node {
                pool: family as u32,
                instance: instance as u32,
                kind,
                subtype,
            })
            .collect();
        let lanes = vec![[0; 16]; nodes.len()];
        Receiver { nodes, lanes }
    }

    fn lanes_mut(&mut self, kind: u32, subtype: u32) -> Option<&mut Lanes> {
        let at = self
            .nodes
            .iter()
            .position(|n| n.kind == kind && n.subtype == subtype)?;
        self.lanes.get_mut(at)
    }

    fn lanes(&self, kind: u32, subtype: u32) -> Option<&Lanes> {
        let at = self
            .nodes
            .iter()
            .position(|n| n.kind == kind && n.subtype == subtype)?;
        self.lanes.get(at)
    }

    fn value(&self, source: Source) -> i32 {
        match source {
            Source::Lane { node, lane } => self
                .lanes
                .get(usize::from(node))
                .map_or(0, |l| l[usize::from(lane) & 15]),
            Source::Value(value) => value,
        }
    }

    /// A position controller's lanes as the spatial record reads them
    /// (`0x468430`: controller `+4`).
    fn place(&self, node: Option<u8>) -> Option<Place> {
        let l = self.lanes.get(usize::from(node?))?;
        Some(Place {
            car_distance: l[0],
            camera_distance: l[1],
            car_angle: l[2] as u16,
            camera_angle: l[3] as u16,
        })
    }
}

/// A woosh receiver's source this frame (`0x477100`): where it is, its
/// creation's pulse and its level (`0x461F00`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WooshSource {
    pub at: [f32; 3],
    pub created: bool,
    pub level: i32,
}

/// A collision receiver's source this frame (`0x461B60`, N82's
/// `contact_sound`): its object's first update, the hit not yet finished,
/// the strength, the kind and the nearest player's distance.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CollisionSource {
    pub first: bool,
    pub new_hit: bool,
    pub strength: i32,
    pub kind: i32,
    pub nearest: Option<f32>,
}

/// What the port gives a tick.
#[derive(Clone, Debug, Default)]
pub struct Frame {
    /// The frame's wall time, milliseconds, for the tick's gate; the mix's
    /// dt, seconds.
    pub wall_ms: f32,
    pub dt: f32,
    /// The sound manager's pause (`+0x13`).
    pub paused: bool,
    pub volume: Option<[f32; 7]>,
    pub master: MasterFlags,
    /// `0x46D7E0`'s request.
    pub view: u32,
    /// The camera's and the car's listeners; no camera writes the missing
    /// places (`0x45DF00`).
    pub camera: Option<Listener>,
    pub car: Listener,
    pub physics: Physics,
    /// The skid controller's six values, the right side's slide, drift and
    /// scrub then the left's (`+0x194`..`+0x1A8`).
    pub skid: [i32; 6],
    /// The tunnel controller's lanes 0 to 3 (`0x45DB40`).
    pub tunnel: [i32; 4],
    /// The shifting controller's state (`+0x78`).
    pub shift_state: i32,
    /// The nitrous's lane 0 (a boost started and not stopped), the rain's
    /// lane 2 (its event held, not stopping).
    pub nitrous: bool,
    pub rain: bool,
    /// The pulses: the bottoming out's lanes 0 and 1, the drive-by's 5.
    pub bottom: [bool; 2],
    pub drive_by: bool,
    /// The player's position controllers' sources: the engine
    /// (`0x47C010`), the drive-by's last point (`0x471080`), the right and
    /// left wheels' corners (`0x46E8B0`).
    pub engine_at: [f32; 3],
    pub tunnel_at: [f32; 3],
    pub wheels_at: [[f32; 3]; 2],
    /// Each receiver's source, none while unbound.
    pub opponents: Vec<Option<[f32; 3]>>,
    pub traffic: Vec<Option<[f32; 3]>>,
    /// Each traffic receiver's car's horn event held (`0x4624C0`).
    pub horns: Vec<bool>,
    pub fountains: Vec<Option<[f32; 3]>>,
    pub collisions: Vec<Option<[f32; 3]>>,
    /// Each collision receiver's source, none while unbound.
    pub collision_sources: Vec<Option<CollisionSource>>,
    pub wooshes: Vec<Option<WooshSource>>,
    /// Each traffic receiver's own woosh started (`0x475F7E`).
    pub traffic_wooshes: Vec<bool>,
    pub train: Vec<Option<[f32; 3]>>,
    /// A career line plays (`career_speech`, SFXObj_Speech's lanes).
    pub speech: bool,
    /// A race's scene before the start plays, the race object's stage 2
    /// (`0x475464`..`0x475494`): the maps lower the other cars' engines and
    /// stereos, the rain, the wind and the music under it.
    pub intro: bool,
    /// The Ambience object's exports 2 and 3, the music delegate's
    /// (`0x47B260`, `music_runtime::Director::ambience_exports`): lane 2
    /// is what the global external 1 watches to fade the bed's channel.
    pub ambience: [i32; 2],
}

/// The mix wired: the map, the families' instances, their receivers and
/// bindings.
pub struct Wiring {
    pub map_index: usize,
    map: MixMap,
    attachments: Vec<Vec<Attachment>>,
    pub families: Vec<Vec<Instance>>,
    pub receivers: Vec<Vec<Receiver>>,
    bindings: Vec<Vec<Binding>>,
    /// Receivers removed singly: their instances are not evaluated.
    holes: Vec<Vec<bool>>,
    lifetimes: Vec<Lifetime>,
    /// MasterVol's export (`0x7ED344`), which Shifting reads.
    export: i32,
    elapsed_ms: f32,
    /// The pulses held for the next accepted tick.
    held_bottom: [bool; 2],
    held_drive_by: bool,
    held_wooshes: Vec<bool>,
    held_traffic_wooshes: Vec<bool>,
    /// Accepted ticks so far.
    pub ticks: u64,
    controls: Vec<(i32, i32)>,
    externals: Vec<(i32, i32)>,
    places: Vec<Place>,
}

impl Wiring {
    /// The map loaded and every family allocated and bound (`0x485FA0`).
    pub fn new(map: MixMap, map_index: usize, counts: [usize; FAMILIES]) -> Wiring {
        let attachments = map.families.iter().map(mix_map::attachments).collect();
        let mut wiring = Wiring {
            map_index,
            map,
            attachments,
            families: Vec::new(),
            receivers: Vec::new(),
            bindings: Vec::new(),
            holes: Vec::new(),
            lifetimes: Vec::new(),
            export: 0,
            elapsed_ms: 0.0,
            held_bottom: [false; 2],
            held_drive_by: false,
            held_wooshes: Vec::new(),
            held_traffic_wooshes: Vec::new(),
            ticks: 0,
            controls: Vec::new(),
            externals: Vec::new(),
            places: Vec::new(),
        };
        wiring.load(counts);
        wiring
    }

    /// Each family's instances.
    pub fn counts(&self) -> [usize; FAMILIES] {
        std::array::from_fn(|f| self.families.get(f).map_or(0, Vec::len))
    }

    fn load(&mut self, counts: [usize; FAMILIES]) {
        self.families = (0..FAMILIES)
            .map(|f| {
                (0..counts[f])
                    .map(|_| Instance::new(&self.map, f))
                    .collect()
            })
            .collect();
        self.receivers = (0..FAMILIES)
            .map(|f| (0..counts[f]).map(|i| Receiver::new(f, i)).collect())
            .collect();
        self.holes = counts.iter().map(|&n| vec![false; n]).collect();
        self.lifetimes = counts.iter().map(|&n| Lifetime::new(n)).collect();
        self.held_wooshes = vec![false; counts[family::WOOSH]];
        self.held_traffic_wooshes = vec![false; counts[family::TRAFFIC]];
        self.bind();
    }

    /// `0x485E90`: every allocated receiver's records bound.
    fn bind(&mut self) {
        let map = &self.map;
        self.bindings = (0..FAMILIES)
            .map(|f| {
                let Some(fam) = map.families.get(f) else {
                    return Vec::new();
                };
                self.receivers[f]
                    .iter()
                    .enumerate()
                    .map(|(i, receiver)| {
                        let source = |code: u32, role: Role| -> Source {
                            match sources::resolve(code, role, i as u32, &receiver.nodes) {
                                Resolved::Bound { node, lane } => Source::Lane {
                                    node: node as u8,
                                    lane: lane as u8,
                                },
                                Resolved::Fallback => Source::Value(sources::FALLBACK),
                                // Not reached by the four maps and the port's
                                // receivers (a host test checks it).
                                Resolved::Retained | Resolved::Invalid => Source::Value(0),
                            }
                        };
                        Binding {
                            controls: fam
                                .controls
                                .iter()
                                .map(|c| {
                                    (
                                        source(c[0], Role::ControllerInput),
                                        source(c[2], Role::Scale),
                                    )
                                })
                                .collect(),
                            externals: fam
                                .externals
                                .iter()
                                .map(|e| {
                                    (source(e[2], Role::Scale), source(e[3], Role::WatchedOutput))
                                })
                                .collect(),
                            places: fam
                                .spatial
                                .iter()
                                .map(|s| {
                                    match sources::resolve(
                                        s.head,
                                        Role::PositionController,
                                        i as u32,
                                        &receiver.nodes,
                                    ) {
                                        Resolved::Bound { node, .. } => Some(node as u8),
                                        _ => None,
                                    }
                                })
                                .collect(),
                        }
                    })
                    .collect()
            })
            .collect();
    }

    /// The records no source of the port answers: a control whose source
    /// is missing (its binding kept), a spatial record without its
    /// position controller, for the run log; empty with the four maps.
    pub fn unbound(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (f, fam) in self.map.families.iter().enumerate().take(FAMILIES) {
            let Some(receiver) = self.receivers.get(f).and_then(|r| r.first()) else {
                continue;
            };
            for c in &fam.controls {
                if sources::resolve(c[0], Role::ControllerInput, 0, &receiver.nodes)
                    == Resolved::Retained
                {
                    out.push(format!("{}:{:08X}", NAMES[f], c[0]));
                }
            }
            for s in &fam.spatial {
                if sources::resolve(s.head, Role::PositionController, 0, &receiver.nodes)
                    == Resolved::Invalid
                {
                    out.push(format!("{}:{:08X}", NAMES[f], s.head));
                }
            }
        }
        out
    }

    /// N27: a reload, synchronous before the next tick. The mixer is cleared
    /// and the pools destroyed (`0x480E60`), then the pools allocated at the
    /// new counts and rebound with dense indices.
    pub fn reload(&mut self, counts: [usize; FAMILIES]) {
        for lifetime in &mut self.lifetimes {
            let _ = lifetime.apply(Event::ClearMixer);
            let _ = lifetime.apply(Event::DestroyAllPools);
        }
        self.export = 0;
        self.elapsed_ms = 0.0;
        self.held_bottom = [false; 2];
        self.held_drive_by = false;
        self.load(counts);
    }

    /// `0x463D10`: one receiver removed; its index stays a hole and its
    /// instance is no longer evaluated.
    pub fn remove(&mut self, family: usize, receiver: usize) {
        if let Some(hole) = self.holes.get_mut(family).and_then(|h| h.get_mut(receiver)) {
            *hole = true;
        }
        if let Some(lifetime) = self.lifetimes.get_mut(family) {
            let _ = lifetime.apply(Event::Remove(receiver));
        }
    }

    /// One frame. A tick is accepted past 15 ms; it runs the pools'
    /// controllers and movement, the mix in family and instance order, then
    /// the writers' clears. Whether it ran.
    pub fn tick(&mut self, frame: &Frame) -> bool {
        // The frame's pulses, held until a tick sees them.
        self.held_bottom[0] |= frame.bottom[0];
        self.held_bottom[1] |= frame.bottom[1];
        self.held_drive_by |= frame.drive_by;
        for (held, woosh) in self.held_wooshes.iter_mut().zip(&frame.wooshes) {
            *held |= woosh.is_some_and(|w| w.created);
        }
        for (held, &started) in self
            .held_traffic_wooshes
            .iter_mut()
            .zip(&frame.traffic_wooshes)
        {
            *held |= started;
        }
        self.elapsed_ms += frame.wall_ms;
        if !(self.elapsed_ms > TICK_MS) {
            return false;
        }
        self.elapsed_ms = 0.0;
        self.update_sources(frame);
        self.mix(frame.dt, frame.view);
        self.clear_pulses();
        self.ticks += 1;
        true
    }

    fn update_sources(&mut self, frame: &Frame) {
        let volume = frame.volume.as_ref();
        let camera = frame.camera.unwrap_or_default();
        let gate = frame.camera.is_some();
        let car = frame.car;
        let position = |lanes: &mut Lanes, source: Option<[f32; 3]>| {
            sources::spatial_exports(lanes, source, gate, 0, 0, car, camera, false);
        };
        if let Some(global) = self.receivers[family::GLOBAL].first_mut() {
            if let Some(lanes) = global.lanes_mut(CONTROLLER, 0) {
                if let Some(export) = sources::mastervol(lanes, volume, &frame.master) {
                    self.export = export;
                }
            }
            if let Some(lanes) = global.lanes_mut(OBJECT, 1) {
                if frame.speech {
                    // A career line plays (`0x4751A0`): lane 1 in the
                    // running game (`0x8654A4` 6, not 3), lane 0 kept.
                    sources::speech_exports(lanes, false, false, 0, 0, 2, 6);
                } else {
                    // No speech stream plays: no index, both lanes clear.
                    sources::speech_exports(lanes, false, false, 0, -1, 0, 0);
                }
            }
            if let Some(lanes) = global.lanes_mut(OBJECT, 5) {
                sources::nis(lanes, frame.intro, 2, false, 0);
            }
            // The music delegate's (`0x47B260`: `+0xD0`'s `+0xC`, `+0x10`).
            if let Some(lanes) = global.lanes_mut(OBJECT, 2) {
                lanes[2] = frame.ambience[0];
                lanes[3] = frame.ambience[1];
            }
        }
        let export = self.export;
        let held_bottom = self.held_bottom;
        let held_drive_by = self.held_drive_by;
        if let Some(player) = self.receivers[family::PLAYER].first_mut() {
            if let Some(lanes) = player.lanes_mut(CONTROLLER, 0) {
                let _ = sources::physics(lanes, &frame.physics);
            }
            if let Some(lanes) = player.lanes_mut(CONTROLLER, 2) {
                sources::skid(lanes, &frame.skid);
            }
            if let Some(lanes) = player.lanes_mut(CONTROLLER, 3) {
                sources::shifting(lanes, volume, export);
            }
            if let Some(lanes) = player.lanes_mut(CONTROLLER, 7) {
                lanes[..4].copy_from_slice(&frame.tunnel);
            }
            for (subtype, at) in [
                (8, frame.engine_at),
                (0xA, frame.tunnel_at),
                (0xB, frame.wheels_at[0]),
                (0xC, frame.wheels_at[1]),
            ] {
                if let Some(lanes) = player.lanes_mut(CONTROLLER, subtype) {
                    position(lanes, Some(at));
                }
            }
            if let Some(lanes) = player.lanes_mut(OBJECT, 1) {
                sources::shift_export(lanes, frame.shift_state);
            }
            if let Some(lanes) = player.lanes_mut(OBJECT, 3) {
                lanes[0] = i32::from(frame.nitrous);
            }
            if let Some(lanes) = player.lanes_mut(OBJECT, 9) {
                lanes[2] = i32::from(frame.rain);
            }
            if let Some(lanes) = player.lanes_mut(OBJECT, 0xB) {
                // `0x47EA30`, `0x47EC60`.
                for (lane, &held) in held_bottom.iter().enumerate() {
                    if held {
                        lanes[lane] = 1;
                    }
                }
            }
            if let Some(lanes) = player.lanes_mut(OBJECT, 0xC) {
                sources::driveby_export(lanes, held_drive_by, false, [false; 2], [false; 2]);
            }
        }
        let each = |receivers: &mut Vec<Receiver>, at: &[Option<[f32; 3]>], subtype: u32| {
            for (i, receiver) in receivers.iter_mut().enumerate() {
                if let Some(lanes) = receiver.lanes_mut(CONTROLLER, subtype) {
                    position(lanes, at.get(i).copied().flatten());
                }
            }
        };
        each(&mut self.receivers[family::OPPONENT], &frame.opponents, 8);
        each(&mut self.receivers[family::TRAFFIC], &frame.traffic, 0);
        for (i, receiver) in self.receivers[family::TRAFFIC].iter_mut().enumerate() {
            if let Some(lanes) = receiver.lanes_mut(OBJECT, 0) {
                sources::traffic_engine(lanes, volume);
            }
            if let Some(lanes) = receiver.lanes_mut(OBJECT, 1) {
                if self.held_traffic_wooshes.get(i) == Some(&true) {
                    lanes[2] = 1;
                }
            }
            if let Some(lanes) = receiver.lanes_mut(OBJECT, 2) {
                sources::traffic_horn(lanes, frame.horns.get(i).copied().unwrap_or(false));
            }
        }
        each(&mut self.receivers[family::FOUNTAIN], &frame.fountains, 0);
        each(&mut self.receivers[family::COLLISION], &frame.collisions, 0);
        each(&mut self.receivers[family::COLLISION], &frame.collisions, 1);
        for (i, receiver) in self.receivers[family::COLLISION].iter_mut().enumerate() {
            if let Some(lanes) = receiver.lanes_mut(OBJECT, 0) {
                let source = frame.collision_sources.get(i).copied().flatten();
                sources::collision(
                    lanes,
                    source.is_some(),
                    source.is_some_and(|s| s.first),
                    source.map_or(0, |s| s.strength),
                    source.and_then(|s| s.nearest),
                    volume,
                    source.is_some_and(|s| s.new_hit),
                    source.map_or(0, |s| s.kind),
                );
            }
        }
        each(&mut self.receivers[family::PLANE], &[], 0);
        each(&mut self.receivers[family::TRAIN], &frame.train, 0);
        for (i, receiver) in self.receivers[family::WOOSH].iter_mut().enumerate() {
            let source = frame.wooshes.get(i).copied().flatten();
            if let Some(lanes) = receiver.lanes_mut(CONTROLLER, 0) {
                position(lanes, source.map(|w| w.at));
            }
            if let Some(lanes) = receiver.lanes_mut(OBJECT, 0) {
                if self.held_wooshes.get(i) == Some(&true) {
                    lanes[6] = 1;
                    lanes[7] = source.map_or(lanes[7], |w| w.level);
                }
            }
        }
    }

    fn mix(&mut self, dt: f32, view: u32) {
        for f in 0..FAMILIES {
            for i in 0..self.families[f].len() {
                if self.holes[f].get(i).copied().unwrap_or(false) {
                    continue;
                }
                let receiver = &self.receivers[f][i];
                let binding = &self.bindings[f][i];
                self.controls.clear();
                self.controls.extend(
                    binding
                        .controls
                        .iter()
                        .map(|&(s, k)| (receiver.value(s), receiver.value(k))),
                );
                self.externals.clear();
                self.externals.extend(
                    binding
                        .externals
                        .iter()
                        .map(|&(k, w)| (receiver.value(k), receiver.value(w))),
                );
                self.places.clear();
                self.places.extend(
                    binding
                        .places
                        .iter()
                        .map(|&node| receiver.place(node).unwrap_or_default()),
                );
                let bound = Bound {
                    controls: &self.controls,
                    externals: &self.externals,
                    places: &self.places,
                    view,
                };
                let mut instance = std::mem::take(&mut self.families[f][i]);
                mix_map::evaluate(&self.map, &self.families, &mut instance, &bound, dt, false);
                self.families[f][i] = instance;
            }
        }
    }

    /// The writers' clears after the mix (`0x47F100`, `0x47E0D0`,
    /// `0x47E2C0`, `0x47E8D0`).
    fn clear_pulses(&mut self) {
        if let Some(player) = self.receivers[family::PLAYER].first_mut() {
            if let Some(lanes) = player.lanes_mut(OBJECT, 0xB) {
                sources::clear_exports(lanes, sources::Pulse::Bottom);
            }
            if let Some(lanes) = player.lanes_mut(OBJECT, 0xC) {
                sources::clear_exports(lanes, sources::Pulse::DriveBy);
            }
        }
        for receiver in &mut self.receivers[family::WOOSH] {
            if let Some(lanes) = receiver.lanes_mut(OBJECT, 0) {
                sources::clear_exports(lanes, sources::Pulse::Woosh);
            }
        }
        for receiver in &mut self.receivers[family::TRAFFIC] {
            if let Some(lanes) = receiver.lanes_mut(OBJECT, 1) {
                sources::clear_exports(lanes, sources::Pulse::TrafficWoosh);
            }
        }
        self.held_bottom = [false; 2];
        self.held_drive_by = false;
        self.held_wooshes.iter_mut().for_each(|held| *held = false);
        self.held_traffic_wooshes
            .iter_mut()
            .for_each(|held| *held = false);
    }

    /// An object's channels as its getters read them: each channel's
    /// attached slot of its group in the instance; none where the map
    /// attaches nothing or the instance does not exist.
    pub fn channels(&self, family: usize, instance: usize, object: u32) -> Channels {
        let mut out = Channels::default();
        let group = OBJECT | (object & 0x00FF_07F0);
        let Some(attachment) = self
            .attachments
            .get(family)
            .and_then(|list| list.iter().find(|a| a.group == group))
        else {
            return out;
        };
        let Some(slots) = self
            .families
            .get(family)
            .and_then(|list| list.get(instance))
            .and_then(|instance| instance.slots(group))
        else {
            return out;
        };
        for (channel, slot) in attachment.slots.iter().enumerate() {
            out.0[channel] = slot.map(|slot| slots[usize::from(slot)]);
        }
        out
    }

    /// A receiver's lanes, for the run log and the tests.
    pub fn lanes(&self, family: usize, instance: usize, kind: u32, subtype: u32) -> Option<&Lanes> {
        self.receivers
            .get(family)?
            .get(instance)?
            .lanes(kind, subtype)
    }

    /// The run log's line at a load: the map, each family's instances, the
    /// records left unbound and the sources the port holds at zero.
    pub fn describe(&self) -> String {
        let counts = self.counts();
        let families: Vec<String> = (0..FAMILIES)
            .map(|f| format!("{} {}", NAMES[f], counts[f]))
            .collect();
        let unbound = self.unbound();
        format!(
            "map {} families {}; unbound {}; held at zero: {}",
            MAPS.get(self.map_index).unwrap_or(&"?"),
            families.join(" "),
            if unbound.is_empty() {
                "none".to_string()
            } else {
                unbound.join(" ")
            },
            HELD_AT_ZERO,
        )
    }

    /// The run log's periodic line: the accepted ticks, the gains of the
    /// car's chief channels and of each world receiver's, the global pause
    /// fade (external 0) and the engine's duck (the player's sub 5).
    pub fn summary(&self) -> String {
        let gain = |family: usize, instance: usize, object: u32, channel: usize| {
            self.channels(family, instance, object).gain(channel)
        };
        let list = |family: usize, object: u32, channel: usize| -> String {
            (0..self.families[family].len())
                .map(|i| gain(family, i, object, channel).to_string())
                .collect::<Vec<_>>()
                .join(",")
        };
        let player = |object: u32, channel: usize| gain(family::PLAYER, 0, object, channel);
        let pause = self.families[family::GLOBAL]
            .first()
            .and_then(|i| i.fade(0))
            .unwrap_or(0);
        let duck = self.families[family::PLAYER]
            .first()
            .and_then(|i| i.sub(5))
            .unwrap_or(0);
        format!(
            "ticks {} engine {} shift {}/{} skids {}/{} road {}/{} wind {}/{} nitrous {} \
             rain {}/{} drive-by {} traffic [{}] fountains [{}|{}] train [{}] wooshes [{}] \
             pause fade {} engine duck {}",
            self.ticks,
            player(object::ENGINE, 0),
            player(object::SHIFT, 0),
            player(object::SHIFT, 1),
            player(object::SKIDS, 0),
            player(object::SKIDS, 3),
            player(object::ROAD, 0),
            player(object::ROAD, 1),
            player(object::WIND, 0),
            player(object::WIND, 1),
            player(object::NITROUS, 0),
            player(object::RAIN, 0),
            player(object::RAIN, 1),
            player(object::DRIVE_BY, 0),
            list(family::TRAFFIC, object::TRAFFIC_ENGINE, 0),
            list(family::FOUNTAIN, object::FOUNTAIN, 0),
            list(family::FOUNTAIN, object::FOUNTAIN, 1),
            list(family::TRAIN, object::TRAIN, 0),
            list(family::WOOSH, object::WOOSH, 3),
            pause,
            duck,
        )
    }
}

/// What the port has no source for, held at the constructor's zero.
pub const HELD_AT_ZERO: &str = "the spark chatter's bank feedback (0x45F760), \
     the movies' flag, the planes' places";

#[cfg(test)]
mod tests {
    use super::*;

    /// A racer's mask is its five objects' subtypes, one bit each.
    #[test]
    fn a_racers_objects_are_its_mask() {
        let bits = [
            object::AI_ENGINE,
            object::AI_TURBO,
            object::AI_NITROUS,
            object::AI_SKIDS,
            object::AI_STEREO,
        ]
        .iter()
        .fold(0u32, |mask, object| mask | 1 << ((object & 0x7F0) >> 4));
        assert_eq!(bits, object::RACER_OBJECTS);
    }

    /// The volume block the port's earlier evaluations were pinned at: no
    /// music, every other option full.
    const MUSIC_OFF: [f32; 7] = [1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0];

    fn maps() -> Option<Vec<MixMap>> {
        MAPS.iter()
            .map(|name| {
                let path = format!("../nfsu2/SOUND/MIXMAPS/{name}");
                let bytes = std::fs::read(path).ok()?;
                MixMap::parse(&bytes)
            })
            .collect()
    }

    /// Every record of the four maps binds to a source the port keeps (no
    /// control keeps a dangling binding, no spatial record lacks its
    /// position controller), for every family allocated.
    #[test]
    fn every_record_binds() {
        let Some(maps) = maps() else {
            return;
        };
        for (index, map) in maps.into_iter().enumerate() {
            let wiring = Wiring::new(map, index, [1, 1, 8, 6, 5, 6, 6, 3, 6]);
            assert!(
                wiring.unbound().is_empty(),
                "{index}: {:?}",
                wiring.unbound()
            );
        }
    }

    /// A free-roam frame through the whole wiring: the car's channels are
    /// the map's, the pause fades every family down, and a traffic voice is
    /// heard by its place.
    /// N35's vector, FEHUD's channel 3 at full options (the music's off),
    /// no speech: -1,451 millibels, gain 6,157, 18 of 127, in all four
    /// maps; and the NIS streams on SFXObj_NISStream's channels by their
    /// kinds (group 39).
    /// The music delegate's crossfade (`0x47B260`): the Ambience object's
    /// export 2 set, the global external 1 every map holds (`A2003000`,
    /// target -10,000, watching `0x40000022`) takes the bed's game channel
    /// to silence, which the delegate waits for; cleared, it comes back.
    #[test]
    fn the_ambience_export_fades_its_channel_out_and_back() {
        let Some(maps) = maps() else {
            return;
        };
        for (index, map) in maps.into_iter().enumerate() {
            let mut wiring = Wiring::new(map, index, [1, 1, 0, 0, 0, 0, 0, 0, 0]);
            let mut frame = Frame {
                wall_ms: 16.7,
                dt: 1.0 / 60.0,
                volume: Some(DEFAULT_VOLUMES),
                ..Frame::default()
            };
            let gain =
                |wiring: &Wiring| wiring.channels(family::GLOBAL, 0, object::AMBIENCE).gain(1);
            for _ in 0..30 {
                wiring.tick(&frame);
            }
            let full = gain(&wiring);
            assert!(full > 0, "map {index}");
            frame.ambience = [1, 0];
            let mut ticks = 0;
            while gain(&wiring) > 0 && ticks < 600 {
                wiring.tick(&frame);
                ticks += 1;
            }
            assert_eq!(
                gain(&wiring),
                0,
                "map {index}: still {} after {ticks}",
                gain(&wiring)
            );
            assert!(ticks > 1, "map {index}: a fade, not a cut ({ticks} ticks)");
            frame.ambience = [0, 1];
            for _ in 0..600 {
                wiring.tick(&frame);
            }
            assert_eq!(gain(&wiring), full, "map {index}");
        }
    }

    /// The weather wind's channel 0 (`CARSFX_WindWeather`) is the game
    /// music's to hold down, 3 dB lower in the drift's and the U.R.L.'s
    /// maps, and the two sounds of a photo shoot have theirs: FEHUD's 4 for
    /// a part opened and the common object's 0 for the camera.
    #[test]
    fn the_wind_lies_under_the_music_and_a_shoot_is_heard() {
        let Some(maps) = maps() else {
            return;
        };
        for (index, map) in maps.into_iter().enumerate() {
            let quiet = index == 1 || index == 3;
            let levels = if quiet {
                [1_525, 766, 145]
            } else {
                [2_154, 1_082, 205]
            };
            for (music, wanted) in [0.0, 0.55, 1.0].into_iter().zip(levels) {
                let mut wiring = Wiring::new(map.clone(), index, [1, 1, 0, 0, 0, 0, 0, 0, 0]);
                let mut volumes = DEFAULT_VOLUMES;
                volumes[3] = music;
                let frame = Frame {
                    wall_ms: 16.7,
                    dt: 1.0 / 60.0,
                    volume: Some(volumes),
                    ..Frame::default()
                };
                for _ in 0..200 {
                    wiring.tick(&frame);
                }
                let wind = wiring.channels(family::PLAYER, 0, 0x1_00A0).gain(0);
                assert_eq!(wind, wanted, "map {index} music {music}");
                let opening = wiring.channels(family::GLOBAL, 0, object::FEHUD).gain(4);
                let camera = wiring.channels(family::GLOBAL, 0, object::COMMON).gain(0);
                assert_eq!((opening, camera), (6_522, 10_349), "map {index}");
            }
        }
    }

    /// `0x475330`'s lane 5, the race's scene before the start: all four
    /// maps lower the opponents' engines 9 dB under it and the game's music
    /// 7 dB, and silence the traffic's stereos; with the scene over they
    /// come back.
    #[test]
    fn a_race_intro_lowers_the_cars_and_the_music() {
        let Some(maps) = maps() else {
            return;
        };
        for (index, map) in maps.into_iter().enumerate() {
            let mut wiring = Wiring::new(map, index, [1, 1, 1, 1, 0, 0, 0, 0, 0]);
            let mut frame = Frame {
                wall_ms: 16.7,
                dt: 1.0 / 60.0,
                volume: Some(DEFAULT_VOLUMES),
                opponents: vec![Some([5.0, 0.0, 0.0])],
                traffic: vec![Some([5.0, 0.0, 0.0])],
                ..Frame::default()
            };
            let mut settled = |intro: bool| {
                frame.intro = intro;
                for _ in 0..300 {
                    wiring.tick(&frame);
                }
                [
                    wiring
                        .channels(family::OPPONENT, 0, object::AI_ENGINE)
                        .gain(0),
                    wiring
                        .channels(family::TRAFFIC, 0, object::TRAFFIC_STEREO)
                        .gain(0),
                    wiring.channels(family::GLOBAL, 0, object::MUSIC).gain(1),
                ]
            };
            let driving = settled(false);
            let scene = settled(true);
            let stereo = if index == 2 { 750 } else { 1_060 };
            assert_eq!(driving, [7_102, stereo, 11_585], "map {index}");
            assert_eq!(scene, [2_525, 0, 5_068], "map {index}");
            assert_eq!(settled(false), driving, "map {index}");
        }
    }

    #[test]
    fn the_nis_streams_read_their_kinds_channels() {
        let Some(maps) = maps() else {
            return;
        };
        for (index, map) in maps.into_iter().enumerate() {
            let mut wiring = Wiring::new(map, index, [1, 1, 0, 0, 0, 0, 0, 0, 0]);
            let frame = Frame {
                wall_ms: 16.7,
                dt: 1.0 / 60.0,
                volume: Some(MUSIC_OFF),
                ..Frame::default()
            };
            for _ in 0..30 {
                wiring.tick(&frame);
            }
            let byte = |b: u32| (f64::from(b) * f64::from((1.0f64 / 127.0) as f32)) as f32;
            let fehud = wiring.channels(family::GLOBAL, 0, object::FEHUD);
            assert_eq!(fehud.gain(3), 6_157, "map {index}: {fehud:?}");
            let level = crate::nis_audio::stream_level(fehud.gain(3), true);
            assert_eq!(level, byte(18));
            // Group 39: SFXObj_NISStream's channels 0 to 4 (g39_levels.py),
            // and the three streams' levels by their kinds.
            let gains: [i32; 5] = match index {
                0 => [25_968, 17_356, 21_849, 18_384, 15_467],
                1 => [25_968, 17_356, 24_516, 20_627, 17_356],
                2 => [29_137, 17_356, 30_863, 25_968, 21_849],
                _ => [29_137, 17_356, 21_849, 18_384, 15_467],
            };
            let nis = wiring.channels(family::GLOBAL, 0, object::NIS);
            for (channel, gain) in gains.iter().enumerate() {
                assert_eq!(nis.gain(channel), *gain, "map {index} channel {channel}");
            }
            use crate::nis_audio::{kind, kind_level};
            for (k, channel) in [(kind::SCENE, 0), (kind::THUNDER, 4), (kind::BLOWN, 3)] {
                assert_eq!(
                    kind_level(&nis, k),
                    crate::nis_audio::stream_level(gains[channel], true),
                    "map {index} kind {k}"
                );
            }
        }
    }

    /// A frame with every family's first receivers placed and sounding,
    /// through 200 ticks at `volume`; every channel of each family's first
    /// instance, by family, group and channel.
    fn every_channel(
        index: usize,
        map: &MixMap,
        volume: [f32; 7],
    ) -> Vec<(usize, u32, usize, i32)> {
        let mut wiring = Wiring::new(map.clone(), index, [1, 1, 2, 2, 1, 2, 2, 1, 2]);
        let frame = Frame {
            wall_ms: 16.7,
            dt: 1.0 / 60.0,
            volume: Some(volume),
            camera: Some(Listener {
                position: [-5.0, 0.0],
                axis: [1.0, 0.0],
            }),
            car: Listener {
                position: [0.0, 0.0],
                axis: [1.0, 0.0],
            },
            physics: Physics {
                speed: 20.0,
                engine: 4_000.0,
                contacts: 1.0,
                ..Physics::default()
            },
            skid: [20_000; 6],
            engine_at: [0.2, 0.0, 0.0],
            wheels_at: [[1.5, -0.8, 0.0], [1.5, 0.8, 0.0]],
            opponents: vec![Some([5.0, 2.0, 0.0]), Some([8.0, 2.0, 0.0])],
            traffic: vec![Some([8.0, -3.0, 0.0]), Some([12.0, -3.0, 0.0])],
            fountains: vec![Some([6.0, 0.0, 0.0])],
            collisions: vec![Some([1.0, 0.0, 0.0]), None],
            wooshes: vec![
                Some(WooshSource {
                    at: [3.0, 0.0, 0.0],
                    created: true,
                    level: 20_000,
                }),
                None,
            ],
            train: vec![Some([10.0, 0.0, 0.0]), None],
            ..Frame::default()
        };
        for _ in 0..200 {
            wiring.tick(&frame);
        }
        let mut out = Vec::new();
        for f in 0..FAMILIES {
            for attachment in &wiring.attachments[f] {
                let channels = wiring.channels(f, 0, attachment.group);
                for (channel, packed) in channels.0.iter().enumerate() {
                    if packed.is_some() {
                        out.push((f, attachment.group, channel, channels.gain(channel)));
                    }
                }
            }
        }
        out
    }

    /// Tire Volume (`0x83AA40`) moves the tyres' channels and nothing else
    /// of the sounds': every car's skids and the road's, straight, in all
    /// four maps; the player's engine only through its duck under them,
    /// which rises as they fall (the original's maps).
    #[test]
    fn tire_volume_moves_only_the_tyres_and_the_engines_duck() {
        let Some(maps) = maps() else {
            return;
        };
        let tyres = [
            OBJECT | object::SKIDS,
            OBJECT | object::ROAD,
            OBJECT | object::AI_SKIDS,
        ];
        for (index, map) in maps.iter().enumerate() {
            let full = every_channel(index, map, DEFAULT_VOLUMES);
            let mut half = DEFAULT_VOLUMES;
            half[6] = 0.5;
            let half = every_channel(index, map, half);
            let mut moved = 0;
            for (&(f, group, channel, was), &(_, _, _, now)) in full.iter().zip(&half) {
                let at = format!("map {index} family {f} {group:#X} channel {channel}");
                if tyres.contains(&group) {
                    if was > 1_000 {
                        let want = was as f32 * 0.5;
                        assert!(
                            (now as f32 - want).abs() <= 0.01 * want + 2.0,
                            "{at}: {was} to {now}"
                        );
                        moved += 1;
                    }
                } else if group == OBJECT | object::ENGINE && channel == 0 {
                    assert!(now > was, "{at}: the engine's duck, {was} to {now}");
                } else {
                    assert_eq!(now, was, "{at}");
                }
            }
            assert!(moved >= 12, "map {index}: {moved} tyre channels heard");
        }
    }

    /// The global family's Music and Ambience objects (`0x40000000`,
    /// `0x40000020`), which the soundtrack's director reads: channel 0 the
    /// front end's, 1 the game's.
    const MUSIC: u32 = 0x0000;
    const AMBIENCE: u32 = 0x0020;

    /// The channels each option raises as it falls: the maps' ducks under
    /// it, by family, group and channel. Game Music's are MasterVol's lane
    /// 14 layers, Engine's the game music, the ambience, the road's channels
    /// 6 and 7 and the rain, Tire's the player's engine; Speech, Menu Music
    /// and Sound Effects raise nothing.
    fn ducks(option: usize) -> Vec<(usize, u32, usize)> {
        let at = |f: usize, object: u32, channels: &[usize]| {
            channels
                .iter()
                .map(|&channel| (f, OBJECT | object, channel))
                .collect::<Vec<_>>()
        };
        let mut out = match option {
            3 => [
                at(family::PLAYER, object::ROAD, &[0, 1, 2, 3]),
                at(family::PLAYER, object::RAIN, &[0, 1]),
                at(family::PLAYER, 0x1_00A0, &[0]),
                at(family::TRAFFIC, object::TRAFFIC_STEREO, &[0]),
            ]
            .concat(),
            5 => [
                at(family::GLOBAL, MUSIC, &[1]),
                at(family::GLOBAL, AMBIENCE, &[0, 1]),
                at(family::PLAYER, object::ROAD, &[6, 7]),
                at(family::PLAYER, object::RAIN, &[0, 1]),
            ]
            .concat(),
            6 => at(family::PLAYER, object::ENGINE, &[0]),
            _ => Vec::new(),
        };
        out.sort_unstable();
        out
    }

    /// Each option is straight in every channel it lowers (Speech, the two
    /// music volumes, Sound Effects, Engine and Tire at 0.25 give a quarter,
    /// to the gain's rounding; N35's 1,541 of 6,157), so a saved level that
    /// multiplied its sounds straight before is heard the same where its
    /// channels carry it; and the channels it raises are exactly the maps'
    /// ducks under it ([`ducks`]), the same in all four maps. Until the
    /// push's group 33 the options were outside the maps and Engine Volume
    /// moved the engines alone; now a lower Engine also lifts the game
    /// music, the ambience, the road's channels 6 and 7 and the rain, as the
    /// original's does.
    #[test]
    fn an_option_lowers_its_channels_straight_and_raises_only_its_ducks() {
        let Some(maps) = maps() else {
            return;
        };
        for (index, map) in maps.iter().enumerate() {
            let base = every_channel(index, map, DEFAULT_VOLUMES);
            for option in 1..7 {
                let mut volume = DEFAULT_VOLUMES;
                volume[option] *= 0.25;
                let moved = every_channel(index, map, volume);
                let mut lowered = 0;
                let mut raised = Vec::new();
                for (&(f, group, channel, was), &(_, _, _, now)) in base.iter().zip(&moved) {
                    if now > was {
                        raised.push((f, group, channel));
                    } else if now < was && was > 1_000 {
                        let want = was as f32 * 0.25;
                        assert!(
                            (now as f32 - want).abs() <= 0.01 * want + 2.0,
                            "map {index} option {option} family {f} {group:#X} channel \
                             {channel}: {was} to {now}"
                        );
                        lowered += 1;
                    }
                }
                assert!(lowered > 0, "map {index} option {option} lowers nothing");
                raised.sort_unstable();
                assert_eq!(raised, ducks(option), "map {index} option {option}");
            }
        }
    }

    /// The option scale a channel's sound was heard at after its channel
    /// until the push's group 33, when the maps had the music volumes alone:
    /// the soundtrack's director's (the Music and Ambience objects) Master
    /// on the tap; the engines' (the player's engine object's channel 0, a
    /// racer's) Master times Engine Volume; every other sound's, the NIS
    /// streams' included, the effects' bus, Master times Sound Effects. None
    /// for a channel the port reads nowhere (the global family's other
    /// objects).
    fn older_scale(f: usize, group: u32, channel: usize, volume: &[f32; 7]) -> Option<f32> {
        let (master, effects, engine) = (volume[0], volume[4], volume[5]);
        if f == family::GLOBAL {
            return match group & !OBJECT {
                MUSIC | AMBIENCE => Some(master),
                object::NIS => Some(master * effects),
                _ => None,
            };
        }
        let engine_channel = channel == 0
            && ((f == family::PLAYER && group == OBJECT | object::ENGINE)
                || (f == family::OPPONENT && group == OBJECT | object::AI_ENGINE));
        Some(master * if engine_channel { engine } else { effects })
    }

    /// An older settings file's levels through the maps: each channel heard
    /// under the old law (the block with the music volumes alone, then
    /// [`older_scale`]) against the new (the settings' seven in the block,
    /// nothing after), with the file carried over by `settings_store`. A
    /// tester's (runlogs 0204 to 0214: Master full, Effects 25, Engine at
    /// the old default 73.24 with no line, Speech 55, both musics 45) moves
    /// only where the maps re-route or duck a sound, in all four maps:
    /// gear changes, turbo and spark chatter +9.3 dB (Sound Effects to
    /// Engine), the racers' engines -9.3 dB (Engine to Sound Effects), the
    /// ambience about -10.5 dB (no option to Sound Effects, with its duck
    /// under Engine), the player's engine about +2.3 dB (its duck under
    /// Tire 25, Tire carried from Effects), the game music, the road's
    /// channels 6 and 7 and the rain up under 5 dB (their ducks under
    /// Engine); every other sound as it was. Had the old Engine default not
    /// been carried, the engine would be +5.0 dB and the three +12 dB. An
    /// older file at full options and Engine 100 hears every channel as it
    /// did: Engine at 1.0 is the old 100 per cent path.
    #[test]
    fn an_older_files_levels_move_only_where_the_maps_reroute() {
        use crate::pause_menu::Settings;
        use crate::settings_store::{apply, parse, OLDER_ENGINE_DEFAULT};
        let Some(maps) = maps() else {
            return;
        };
        let carried = |text: &str| {
            let saved = parse(text);
            assert!(saved.migrated);
            let mut settings = Settings::new();
            apply(&saved, &mut settings);
            settings.volumes()
        };
        let engine = OLDER_ENGINE_DEFAULT / 100.0;
        let tester = "version=1\nsetting.effects_volume=25\nsetting.speech_volume=55\n\
                      setting.menu_music_volume=45\nsetting.game_music_volume=45\n";
        // The older build's volumes the file meant, Tire not yet an option.
        let tester_older = [1.0, 0.55, 0.45, 0.45, 0.25, engine, 1.0];
        let full_older = [1.0, 1.0, 0.7, 1.0, 1.0, 1.0, 1.0];
        let rerouted = 20.0 * (engine / 0.25).log10();
        for (index, map) in maps.iter().enumerate() {
            for (text, older) in [
                (tester, tester_older),
                ("version=1\nsetting.engine_volume=100\n", full_older),
            ] {
                let is_tester = text == tester;
                let block = [1.0, 1.0, older[2], older[3], 1.0, 1.0, 1.0];
                let before = every_channel(index, map, block);
                let after = every_channel(index, map, carried(text));
                let mut seen = [0usize; 5];
                for (&(f, group, channel, was), &(_, _, _, gain)) in before.iter().zip(&after) {
                    let Some(scale) = older_scale(f, group, channel, &older) else {
                        continue;
                    };
                    let heard = was as f32 * scale;
                    let db = 20.0 * (gain.max(1) as f32 / heard.max(1.0)).log10();
                    let at = format!(
                        "map {index} {} family {f} {group:#X} channel {channel}: {heard} to \
                         {gain}, {db:+.2} dB",
                        if is_tester { "the tester's" } else { "full" }
                    );
                    let class = match (f, group & !OBJECT, channel) {
                        _ if !is_tester => None,
                        (family::PLAYER, object::SHIFT | object::TURBO | object::SPARK, _) => {
                            assert!((db - rerouted).abs() < 0.1, "{at}");
                            Some(0)
                        }
                        (family::OPPONENT, object::AI_ENGINE, 0) => {
                            assert!((db + rerouted).abs() < 0.1, "{at}");
                            Some(1)
                        }
                        (family::GLOBAL, AMBIENCE, _) => {
                            assert!((-11.0..-10.0).contains(&db), "{at}");
                            Some(2)
                        }
                        (family::PLAYER, object::ENGINE, 0) => {
                            assert!((2.0..2.6).contains(&db), "{at}");
                            Some(3)
                        }
                        (family::GLOBAL, MUSIC, 1)
                        | (family::PLAYER, object::ROAD, 6 | 7)
                        | (family::PLAYER, object::RAIN, _) => {
                            assert!((0.2..5.0).contains(&db), "{at}");
                            Some(4)
                        }
                        _ => None,
                    };
                    match class {
                        Some(class) => seen[class] += 1,
                        None => assert!((gain as f32 - heard).abs() <= 0.01 * heard + 2.0, "{at}"),
                    }
                }
                if is_tester {
                    assert!(
                        seen[0] >= 3
                            && seen[1] == 1
                            && seen[2] == 2
                            && seen[3] == 1
                            && seen[4] >= 5,
                        "map {index}: {seen:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_frame_mixes_every_family() {
        let Some(maps) = maps() else {
            return;
        };
        let mut wiring = Wiring::new(maps[0].clone(), 0, [1, 1, 0, 6, 5, 6, 6, 3, 6]);
        let mut frame = Frame {
            wall_ms: 16.7,
            dt: 1.0 / 60.0,
            volume: Some(MUSIC_OFF),
            camera: Some(Listener {
                position: [-5.0, 0.0],
                axis: [1.0, 0.0],
            }),
            car: Listener {
                position: [0.0, 0.0],
                axis: [1.0, 0.0],
            },
            physics: Physics {
                speed: 20.0,
                engine: 4_000.0,
                contacts: 1.0,
                ..Physics::default()
            },
            engine_at: [0.2, 0.0, 0.0],
            wheels_at: [[1.5, -0.8, 0.0], [1.5, 0.8, 0.0]],
            traffic: vec![Some([20.0, 3.0, 0.0]), None, None, None, None, None],
            ..Frame::default()
        };
        for _ in 0..120 {
            assert!(wiring.tick(&frame));
        }
        let engine = wiring.channels(family::PLAYER, 0, object::ENGINE);
        let skids = wiring.channels(family::PLAYER, 0, object::SKIDS);
        let road = wiring.channels(family::PLAYER, 0, object::ROAD);
        let wind = wiring.channels(family::PLAYER, 0, object::WIND);
        let traffic = wiring.channels(family::TRAFFIC, 0, object::TRAFFIC_ENGINE);
        // The port's evaluation of the map at 20 m/s in the far view (not
        // research vectors): the engine -726 millibels with sub 5's idle
        // duck; the skids, the road and the traffic engine under it.
        assert_eq!(engine.gain(0), 13_833, "{engine:?}");
        assert_eq!(skids.gain(0), 7_742, "{skids:?}");
        assert_eq!(road.gain(0), 12_659, "{road:?}");
        assert!(traffic.gain(0) > 0, "{traffic:?}");
        // The wind's master 10 sits under sub 8 (k 10,000), whose inputs
        // reach about +3,700 at most: the map keeps it silent here.
        assert_eq!(wind.gain(0), 0, "{wind:?}");
        // The skids' channels pan by the wheels' corners round the car.
        assert_eq!((skids.pan(1), skids.pan(3)), (5_112, 60_423));
        // A traffic receiver with no car keeps its constructor place and
        // a channel; the collisions' channel 6 is attached by no map.
        let collision = wiring.channels(family::COLLISION, 0, object::COLLISION);
        assert_eq!(collision.0[6], None);
        // Paused: the global pause fade takes every channel down.
        frame.paused = true;
        frame.master.manager13 = true;
        for _ in 0..60 {
            wiring.tick(&frame);
        }
        let paused = wiring.channels(family::PLAYER, 0, object::ENGINE);
        assert_eq!(paused.gain(0), 0, "{paused:?}");
        // A reload rebinds dense indices and starts again from zero.
        wiring.reload([1, 1, 0, 0, 0, 6, 6, 3, 6]);
        assert_eq!(wiring.counts(), [1, 1, 0, 0, 0, 6, 6, 3, 6]);
        assert_eq!(
            wiring.channels(family::TRAFFIC, 0, object::TRAFFIC_ENGINE),
            Channels::default()
        );
    }

    /// S13 step 5: a racer's turbo, nitrous, skids and stereo objects and a
    /// traffic car's stereo read their channels from every map: the turbo
    /// its 0 to 2, the nitrous only its 0 (the purge's 1 attached nowhere,
    /// so silent), the skids only 3 to 5 (event 0's), the stereo its 0, which
    /// falls to 0 once the car is far enough from the camera.
    #[test]
    fn a_racers_objects_read_their_channels() {
        let Some(maps) = maps() else {
            return;
        };
        for (index, map) in maps.into_iter().enumerate() {
            let mut wiring = Wiring::new(map, index, [1, 1, 2, 1, 0, 0, 0, 0, 0]);
            let frame = Frame {
                wall_ms: 16.7,
                dt: 1.0 / 60.0,
                volume: Some(MUSIC_OFF),
                camera: Some(Listener {
                    position: [-5.0, 0.0],
                    axis: [1.0, 0.0],
                }),
                car: Listener {
                    position: [0.0, 0.0],
                    axis: [1.0, 0.0],
                },
                physics: Physics {
                    speed: 20.0,
                    engine: 4_000.0,
                    contacts: 1.0,
                    ..Physics::default()
                },
                engine_at: [0.2, 0.0, 0.0],
                wheels_at: [[1.5, -0.8, 0.0], [1.5, 0.8, 0.0]],
                opponents: vec![Some([5.0, 2.0, 0.0]), Some([900.0, 0.0, 0.0])],
                traffic: vec![Some([8.0, -3.0, 0.0])],
                ..Frame::default()
            };
            for _ in 0..60 {
                wiring.tick(&frame);
            }
            let near = |object| wiring.channels(family::OPPONENT, 0, object);
            let (turbo, nitrous, skids, stereo) = (
                near(object::AI_TURBO),
                near(object::AI_NITROUS),
                near(object::AI_SKIDS),
                near(object::AI_STEREO),
            );
            // The turbo's 0 at -1,100 mB under its 1 and 2 (0 mB).
            assert!(
                turbo.gain(0) > 0 && turbo.gain(1) == turbo.gain(2),
                "{index}"
            );
            let ratio = turbo.gain(0) as f32 / turbo.gain(1) as f32;
            assert!(
                (ratio - 10f32.powf(-1_100.0 / 2_000.0)).abs() < 0.01,
                "{ratio}"
            );
            assert!(nitrous.gain(0) > 0 && nitrous.0[1].is_none(), "{index}");
            assert_eq!(nitrous.gain(1), 0);
            assert!((3..6).all(|ch| skids.gain(ch) > 0), "{index}: {skids:?}");
            assert!((0..3).all(|ch| skids.0[ch].is_none()), "{index}: {skids:?}");
            assert!(stereo.gain(0) > 0, "{index}");
            // A racer's objects are those five and no more (the mask
            // `0x802D`): the maps drive none of its others.
            for undriven in [0x2_0010, 0x2_0040, 0x2_0060, 0x2_0070, 0x2_00B0] {
                assert!(
                    near(undriven).0.iter().all(Option::is_none),
                    "{index}: {undriven:#X}"
                );
            }
            let far = wiring.channels(family::OPPONENT, 1, object::AI_STEREO);
            assert_eq!(far.gain(0), 0, "{index}: 900 m off");
            let traffic = wiring.channels(family::TRAFFIC, 0, object::TRAFFIC_STEREO);
            assert!(traffic.gain(0) > 0, "{index}");
            // The port's evaluation of MAPOUTPUT here (not research
            // vectors).
            if index == 0 {
                assert_eq!(
                    (
                        turbo.gain(0),
                        turbo.gain(1),
                        nitrous.gain(0),
                        skids.gain(3),
                        stereo.gain(0),
                        traffic.gain(0)
                    ),
                    (768, 2_728, 4_081, 9_526, 3_579, 6_813)
                );
            }
        }
    }

    /// A hit on a collision receiver (N82): its first update hears the
    /// strength and the kind's trigger. MAPOUTPUT gives the kind's channel
    /// its level whether or not the receiver has a source (8,972 for the
    /// cars' and the walls' kinds, 12,999 for a prop's, the scrape's 9
    /// 16,365): the strength chooses the pattern, not its level.
    #[test]
    fn a_hit_reaches_its_kinds_channel() {
        let Some(maps) = maps() else {
            return;
        };
        for (kind, level) in [(0, 8_972), (1, 8_972), (4, 8_972), (5, 8_972), (7, 12_999)] {
            let mut wiring = Wiring::new(maps[0].clone(), 0, [1, 1, 0, 0, 0, 6, 0, 0, 0]);
            let frame = Frame {
                wall_ms: 16.7,
                dt: 1.0 / 60.0,
                volume: Some(MUSIC_OFF),
                camera: Some(Listener {
                    position: [-5.0, 0.0],
                    axis: [1.0, 0.0],
                }),
                collisions: vec![Some([1.0, 0.0, 0.0]), None, None, None, None, None],
                collision_sources: vec![
                    Some(CollisionSource {
                        first: true,
                        new_hit: true,
                        strength: 64,
                        kind,
                        nearest: Some(1.0),
                    }),
                    None,
                    None,
                    None,
                    None,
                    None,
                ],
                ..Frame::default()
            };
            assert!(wiring.tick(&frame));
            let heard = wiring.channels(family::COLLISION, 0, object::COLLISION);
            let idle = wiring.channels(family::COLLISION, 1, object::COLLISION);
            let channel = crate::sound_mix::select::impact(i64::from(kind));
            assert_eq!(heard.gain(channel), level, "kind {kind}");
            assert_eq!(idle.gain(channel), level, "kind {kind}");
            assert_eq!(heard.gain(9), 16_365);
        }
    }

    /// The turntable motor's level (`fe_screen_sounds::MOTOR_LEVEL`):
    /// FEHUD's channel 6, which `0x4793D0` gives the loop, over channel 1,
    /// which `0x469520` gives a one-shot, the same in all four maps and
    /// under the options, on the port's one-shot level.
    #[test]
    fn the_turntable_motor_is_fehud_s_channel_6() {
        let Some(maps) = maps() else {
            return;
        };
        for (index, map) in maps.into_iter().enumerate() {
            for volume in [DEFAULT_VOLUMES, MUSIC_OFF, [1.0; 7]] {
                let mut wiring = Wiring::new(map.clone(), index, [1, 1, 0, 0, 0, 0, 0, 0, 0]);
                let frame = Frame {
                    wall_ms: 16.7,
                    dt: 1.0 / 60.0,
                    volume: Some(volume),
                    ..Frame::default()
                };
                for _ in 0..30 {
                    wiring.tick(&frame);
                }
                let fehud = wiring.channels(family::GLOBAL, 0, object::FEHUD);
                assert_eq!(
                    [fehud.gain(1), fehud.gain(6)],
                    [6_157, 3_085],
                    "map {index}"
                );
            }
        }
        assert_eq!(crate::fe_screen_sounds::MOTOR_LEVEL, 0x7FFF * 3_085 / 6_157);
    }

    /// The shop's purge's level (`shop_purge::LEVEL`): FEHUD's channel 5,
    /// which `0x4794FD` gives it, the same way.
    #[test]
    fn the_shop_s_purge_is_fehud_s_channel_5() {
        let Some(maps) = maps() else {
            return;
        };
        for (index, map) in maps.into_iter().enumerate() {
            let mut wiring = Wiring::new(map, index, [1, 1, 0, 0, 0, 0, 0, 0, 0]);
            let frame = Frame {
                wall_ms: 16.7,
                dt: 1.0 / 60.0,
                volume: Some(DEFAULT_VOLUMES),
                ..Frame::default()
            };
            for _ in 0..30 {
                wiring.tick(&frame);
            }
            let fehud = wiring.channels(family::GLOBAL, 0, object::FEHUD);
            assert_eq!(
                [fehud.gain(1), fehud.gain(5)],
                [6_157, 4_486],
                "map {index}"
            );
        }
        assert_eq!(crate::shop_purge::LEVEL, 0x7FFF * 4_486 / 6_157);
    }
}
