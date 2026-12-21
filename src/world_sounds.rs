//! The world's placed sounds (research note O3, `tools/research-open/OPEN.md`
//! W1 and W2): traffic's engines and the fountains, each through the mix
//! maps' kernels (`sound_mix`) to its event's fields.
//!
//! - **Traffic's engines** (W2, `0x463E30`, `0x462240`): six voices of
//!   `TRAFFIC_MB.abk`'s `FX_TRAFFIC`. The traffic cars are walked in their
//!   order each frame: one bound to a voice keeps it while it is under 70 m
//!   from the player's car, in three dimensions, and gives it back at 70; an
//!   unbound one under 70 takes a free voice, and with none free it waits
//!   (no replacement). The fields are the start's selector (a counter
//!   alternating 1 and 0, `0x4621C0`), the gain, the Doppler's pitch, the
//!   pan and the speed (`mph / 140 x 1,024`). The gain is the engine
//!   master's -550 millibels (`MAPOUTPUT`) and the source's spatial level
//!   from the camera, by quadrant: shape 6 from 5 to 70 m ahead, shape 4
//!   from 4 to 40 m on either side, shape 6 from 1 to 25 m behind. The
//!   Doppler is the player's car's distance's change, averaged over four
//!   frames, at 0.33 and held to 0.8 to 1.2 (`0x45E1F0`, `0x45E290`).
//! - **Traffic's horn** (N80, N82, `0x4759C0`, `0x462550`): a car whose
//!   horn sounds (`traffic_horn`) while it holds a voice plays
//!   `ENV_COMMON_MB.abk`'s `ENV_STATIC` with its variant, 5 to 7, the
//!   bank's patches 4 to 6; its gain the horn object's channel 1 times its
//!   envelope, its pan that channel's, its pitch the voice's Doppler at
//!   0.35 times 4,096 (a pitch of 0 is silent). It stops with its envelope
//!   or with its voice.
//! - **Traffic's stereo** (S13 step 5 Task 2, `CARSFX_TrafficStereo`,
//!   pool 3, `0x47F410`; [`Stereo`]): each traffic receiver's
//!   car stereo, rolled at each activation (`0x476580`): on for one car in
//!   three (`0x43C1C0(3)` giving 0), never for the taxis (car types `0x1F`
//!   and `0x22`, `[[C+0x10]]`), `ENV_STATIC`'s selector 8 or 9; heard while
//!   its object's channel 0 (`0x40030030`) is not 0, so with the mix maps
//!   wired only (ours: unwired it is silent, the map its only level).
//! - **The fountains** (W1, `0x4647E0`, `0x463820`): five voices of
//!   `ENV_COMMON_MB.abk`'s `ENV_STATIC` over the 38 rows compiled into the
//!   executable (`sound_mix::FOUNTAINS`), on track 4000. A row under 150 m
//!   from the player's car keeps its voice while it stays under; a new one
//!   takes a free voice or the first whose row is strictly farther. Fields
//!   `[4, gain, pitch, pan, 0]`: a kind 0 row on the master's output 0
//!   (-1,075 millibels, pitch 5,200), a kind 1 on output 1 (-850, 4,000),
//!   the master at -900; shape 4 from 5 to 60 m in every quadrant.
//!
//! - **The train** (W1, `0x463020`, `0x462AE0`, `0x4631E0`): six voices
//!   of `ENV_STATIC` over 24 compiled pairs of an animated instance and one
//!   of its nodes (`0x7ED798`), heard where the node is now; in Bayview only
//!   instance 106's three, the graffiti train, resolve. A node under 400 m
//!   from the player's car keeps or takes a free voice, at 400 it gives it
//!   back. Fields `[0, gain, 4,096, pan, 0]`, the master at -1,750, shape
//!   4 from 4 to 300 m. The planes' (`0x7ED690`) wait with the planes
//!   themselves (item 31).
//! - **The drive-bys** (W3, `0x471080`, `0x474A20`): the route file's
//!   zones of type 5, 6 and 7, the city's overhead structures, sought in
//!   that order at the point the car's forward speed puts 0.3 s ahead, a
//!   zone with a height only while it is over the car. Entering one ahead
//!   from outside any starts list 1's pattern 45 to 47 (a counter for type 5
//!   and one for the others), leaving a type 5 for none ahead 54 to 56, each
//!   with a 3 s cooldown unless the zone changes, above 18 m/s (`0x7F0B40`:
//!   18 to 45 m/s as 0 to 1, over 0.01). Their level is master 15's (-900,
//!   the exit's output -350 more) with the speed's control (`0x470B19`,
//!   shape 7, config 779), shape 0 from 4 to 50 m from the car.
//! - **The wooshes** (W3, `0x469A10`, `0x474DE0`): a traffic car under 8 m
//!   from the player's, in three dimensions, passing at 15 m/s or more takes
//!   one of six receivers, none if one is within 0.5 m of it, and plays list
//!   1's pattern `9 - 6 trunc(-0.0234375 s) + n` (`s` the passing speed's
//!   share of 18 to 45 m/s at most 0.99, times 127; `n` a counter to 6), its
//!   level master 0's of family 6 (-800, output 3 -775 more), the speed's
//!   control (shape 5, config 600) and the nitrous's +510 while it boosts,
//!   shape 2 from 4 to 60 m. The receiver is free again when its hits have
//!   played.
//!
//! Ours: the masters' other inputs (the pause, the speech's ducking, the
//! effects volume and the camera view's) taken as none, the runtime's own
//! volume standing for the effects volume; the music's map, `MAPOUTPUT`,
//! for free roam; one player; a pattern's hits played at their start's
//! level and pan where the original updates them while they play; a
//! woosh's level the mix's gain times its strength's; the nitrous's fade
//! taken as its full step.
//!
//! **With the mix maps wired** (`mix_wiring`, research note N1, [`WorldSounds::mix`])
//! every gain and pan above is the map's channel instead, its masters'
//! inputs whole: traffic's engine its receiver's channel 0, a fountain's 0
//! or 1 by its kind, the train's 0, a woosh's 3 (its strength picks the
//! pattern and reaches the mix as the woosh's export), the drive-bys'
//! entry 0 and exit 4. Each voice's slot is its family's receiver. A voice
//! newly bound starts at gain 0 and takes its channel the next frame, and
//! a woosh's or a drive-by's pattern starts the frame after its trigger,
//! once the mix has heard its new place (the port runs the mix before the
//! sounds' update; the original between its triggers and its writers).

use crate::car_sounds::{event, slot, Patterns, Stereo};
use crate::shops::Zone;
use crate::sound_bank::{Command, Payload};
use crate::sound_mix::{self, Doppler, Quadrant};
use std::sync::Arc;

/// The listener (`0x45DF00`, mode 0): the camera's place in the ground plane
/// and its heading there, of unit length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Listener {
    pub position: [f32; 2],
    pub axis: [f32; 2],
}

/// One traffic car as its engine's sound sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrafficSource {
    pub shown: bool,
    pub position: [f32; 3],
    /// Metres a second along its way.
    pub speed: f32,
    /// Its horn (`traffic_horn`): the variant sounding and its envelope's
    /// level (`+0xE4`), none while it is silent.
    pub horn: Option<(u32, f32)>,
    /// Its car type, the `CarTypeInfo` record (`[[C+0x10]]`): the stereo
    /// skips the taxis'.
    pub car_type: Option<usize>,
}

/// The car types whose stereo is never on (`0x47659B`, `0x4765A0`): `TAXI`
/// and `TAXI02`.
pub const SILENT_STEREOS: [usize; 2] = [0x1F, 0x22];

/// W2: the receivers (`0x48576F`, capacity 6).
pub const TRAFFIC_VOICES: usize = 6;
/// `0x463E30`: a car is heard strictly under this, metres in three
/// dimensions from the player's car.
pub const TRAFFIC_RANGE: f32 = 70.0;
/// The traffic engine master's `k` in `MAPOUTPUT.mxb` (family 3, master 0).
pub const TRAFFIC_MASTER: i32 = 550;
/// Family 3's spatial record 0: ahead, a side, behind, the other side.
pub const TRAFFIC_QUADRANTS: [Quadrant; 4] = [
    Quadrant::new(6, 5, 70),
    Quadrant::new(4, 4, 40),
    Quadrant::new(6, 1, 25),
    Quadrant::new(4, 4, 40),
];
/// `0x7F3764`: the traffic's Doppler scale.
pub const TRAFFIC_DOPPLER: f32 = 0.33;
/// `0x7F3760`: the horn's (`0x462550` asks `0x45E290` for scale 0).
pub const HORN_DOPPLER: f32 = 0.35;
/// `0x78A2E0`, `0x46258E`: the horn's pitch at a Doppler of 1, and its top.
pub const HORN_PITCH: f32 = 4_096.0;
pub const HORN_PITCH_TOP: i32 = 8_096;
/// The horn's channel on its object (`0x4625A6`, `0x4625DD`).
pub const HORN_CHANNEL: usize = 1;
/// `0x78426C`: metres a second to miles an hour.
pub const MPH: f32 = 2.237;
/// `0x788888`: the speed field's top, miles an hour, at 1,024.
pub const TRAFFIC_TOP_MPH: f32 = 140.0;

/// W1: the fountains' receivers (`0x4857FF`, capacity 5).
pub const FOUNTAIN_VOICES: usize = 5;
/// `0x78A584`: a fountain is heard strictly under this, metres.
pub const FOUNTAIN_RANGE: f32 = 150.0;
/// The fountains' master `k` in `MAPOUTPUT.mxb`, and its two outputs'
/// offsets (`0xE000FBCD`, `0xE101FCAE`).
pub const FOUNTAIN_MASTER: i32 = 900;
pub const FOUNTAIN_OFFSETS: [i32; 2] = [-1075, -850];
/// `0x463820`: each kind's pitch.
pub const FOUNTAIN_PITCH: [i32; 2] = [5200, 4000];
pub const FOUNTAIN_QUADRANTS: [Quadrant; 4] = [Quadrant::new(4, 5, 60); 4];

/// W1: the train's sources (`0x7ED798`, 12 bytes each, the third word 0):
/// an animated instance's id and one of its nodes' hash.
pub const TRAIN_SOURCES: [(u32, u32); 24] = [
    (132, 0x863F23F3),
    (132, 0x863F23F2),
    (132, 0x863F23F1),
    (126, 0x863F23F0),
    (126, 0x863F23EF),
    (126, 0x863F23CB),
    (110, 0x863F23EC),
    (114, 0x863F23ED),
    (118, 0x863F23EE),
    (106, 0x863F23EB),
    (106, 0x863F23EA),
    (106, 0x863F23D2),
    (113, 0x863F23CC),
    (113, 0x863F23CD),
    (113, 0x863F23CE),
    (121, 0x863F23D1),
    (121, 0x863F23D0),
    (121, 0x863F23CF),
    (16, 0x5289C4C8),
    (16, 0x5289C4C9),
    (16, 0x863F236B),
    (16, 0x863F236D),
    (16, 0x863F236A),
    (16, 0x863F2387),
];
/// The train's receivers (six), its range (strict, 3D), master and
/// quadrants.
pub const TRAIN_VOICES: usize = 6;
pub const TRAIN_RANGE: f32 = 400.0;
pub const TRAIN_MASTER: i32 = 1750;
pub const TRAIN_QUADRANTS: [Quadrant; 4] = [Quadrant::new(4, 4, 300); 4];

/// W3: the drive-bys' zone types, in the order they are sought.
pub const DRIVE_BY_KINDS: [u32; 3] = [5, 6, 7];
/// `0x78758C`: how far ahead the drive-by looks, seconds of forward speed.
pub const DRIVE_BY_AHEAD: f32 = 0.3;
/// The drive-bys' cooldown, seconds, and the fraction's and cooldown's
/// floor.
pub const DRIVE_BY_COOLDOWN: f32 = 3.0;
pub const DRIVE_BY_FLOOR: f32 = 0.01;
/// Master 15's `k` in `MAPOUTPUT.mxb` and its exit output's offset.
pub const DRIVE_BY_MASTER: i32 = 900;
pub const DRIVE_BY_EXIT_OFFSET: i32 = -350;
/// Control 6's config, and spatial record 1's quadrants.
pub const DRIVE_BY_CONTROL: i32 = 779;
pub const DRIVE_BY_QUADRANTS: [Quadrant; 4] = [Quadrant::new(0, 4, 50); 4];

/// W3: the woosh receivers (`0x476DD0`, six).
pub const WOOSH_VOICES: usize = 6;
/// `0x469A10`: a car is a woosh strictly under 8 m and at 15 m/s or more.
pub const WOOSH_RANGE: f32 = 8.0;
pub const WOOSH_SPEED: f32 = 15.0;
/// `0x464370`: no new woosh within this of an active one.
pub const WOOSH_SPACING: f32 = 0.5;
/// Family 6's master 0, its output 3's offset, control 7's config, the
/// nitrous's external and the spatial record's quadrants.
pub const WOOSH_MASTER: i32 = 800;
pub const WOOSH_OFFSET: i32 = -775;
pub const WOOSH_CONTROL: i32 = 600;
pub const WOOSH_NITROUS: i32 = 510;
pub const WOOSH_QUADRANTS: [Quadrant; 4] = [Quadrant::new(2, 4, 60); 4];

/// The voices' handles on the effects' bus, apart from the car's and the
/// streams' (ours).
const HANDLE_BASE: u32 = 0xFFF0_0000;

/// The player's car as the drive-bys and wooshes see it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerCar {
    pub position: [f32; 3],
    /// Its velocity in the ground plane, metres a second.
    pub velocity: [f32; 2],
    /// Its heading in the ground plane, of unit length.
    pub axis: [f32; 2],
    /// Its speed along that heading, signed.
    pub forward_speed: f32,
    pub boosting: bool,
}

/// The drive-bys' state (`SFXCTL_Tunnel`'s `+0x70..+0xA8`).
#[derive(Clone, Copy, Debug, Default)]
struct DriveBy {
    inside: bool,
    current: Option<(usize, u32)>,
    cooldown: [f32; 2],
    last: [Option<usize>; 2],
    /// `0x82CB54`, `0x82CB58`, `0x82CB50`.
    counters: [i32; 3],
    /// The point the last trigger looked at (`0x471080` stores it only
    /// then), the tunnel position controller's source.
    point: [f32; 3],
    /// A pattern accepted (`0x474A20`'s export 5) since the mix last took
    /// it.
    pulse: bool,
    /// Wired, the accepted pattern waiting for the mix: its ordinal, its
    /// selector and whether it is the exit's.
    pending: Option<(usize, i32, bool)>,
}

#[derive(Clone, Debug)]
struct Woosh {
    position: [f32; 3],
    handles: Vec<u32>,
    /// Wired, the pattern waiting for the mix to hear the receiver's place.
    pending: Option<usize>,
    /// The creation's export: its pulse not yet taken, and the level
    /// (`0x461F00`).
    created: bool,
    level: i32,
}

/// The mix maps' channels the world's sounds read this frame (research note N1b,
/// `mix_wiring`): each receiver's object's, by its slot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldChannels {
    pub traffic: [sound_mix::Channels; TRAFFIC_VOICES],
    /// Each traffic receiver's horn object's (`0x30020`).
    pub horns: [sound_mix::Channels; TRAFFIC_VOICES],
    /// Each traffic receiver's stereo object's (`0x30030`).
    pub stereos: [sound_mix::Channels; TRAFFIC_VOICES],
    pub fountains: [sound_mix::Channels; FOUNTAIN_VOICES],
    pub train: [sound_mix::Channels; TRAIN_VOICES],
    pub wooshes: [sound_mix::Channels; WOOSH_VOICES],
    /// The player's drive-by object's.
    pub drive_by: sound_mix::Channels,
}

/// A woosh receiver's source as the mix reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WooshSource {
    pub at: [f32; 3],
    pub created: bool,
    pub level: i32,
}

#[derive(Clone, Copy, Debug)]
struct TrafficVoice {
    source: usize,
    handle: u32,
    selector: i32,
    doppler: Doppler,
    /// The Doppler's mean this frame.
    mean: f32,
    /// Its car's horn event (`+0xB4`): the handle and the variant.
    horn: Option<(u32, u32)>,
    /// Its car's stereo.
    stereo: Stereo,
}

#[derive(Clone, Copy, Debug)]
struct FountainVoice {
    row: usize,
    handle: u32,
}

/// The world's placed sounds between frames.
#[derive(Debug, Default)]
pub struct WorldSounds {
    traffic: [Option<TrafficVoice>; TRAFFIC_VOICES],
    fountains: [Option<FountainVoice>; FOUNTAIN_VOICES],
    /// `0x82CB38`: the traffic engines' start counter.
    starts: i32,
    next_handle: u32,
    /// The route file's drive-by zones and the patterns they play.
    zones: Vec<Zone>,
    patterns: Option<Arc<Patterns>>,
    drive_by: DriveBy,
    wooshes: [Option<Woosh>; WOOSH_VOICES],
    /// `0x82CB60`.
    woosh_counter: i32,
    rng: u32,
    /// The train's voices: the source's index and the handle.
    train: [Option<(usize, u32)>; TRAIN_VOICES],
    /// The mix maps' channels this frame, none where they are not wired.
    pub mix: Option<WorldChannels>,
    /// The options' effects volume a woosh's level carries (`0x461F00`'s
    /// Master times Sound Effects, W3's `volume_scale`;
    /// `mix_sources::sfx_volume`), none full.
    pub effects_volume: Option<i32>,
    /// The stereo's draws (`0x43C1C0`; ours: the original's one shared
    /// generator `0x7EA624`).
    stereo_seed: u32,
}

/// `0x462550`'s fields for a horn of `variant` (`ENV_STATIC`'s selector:
/// `ENV_COMMON_MB.abk`'s patches 4 to 6, each a 0.95 s loop) at the
/// envelope's `level` (`+0xE4`): wired, `trunc(channel 1's gain x level)`
/// and channel 1's pan, each held to its field (a missing channel reads 0);
/// the pitch `trunc(Doppler x 4,096)` to 8,096 on the Doppler's `mean` at
/// the horn's scale. Unwired, `engine`'s gain and pan stand for the
/// channel's (ours).
pub fn horn_fields(
    variant: u32,
    level: f32,
    mean: f32,
    engine: [i32; 5],
    channels: Option<sound_mix::Channels>,
) -> [i32; 5] {
    let (gain, pan) = match channels {
        Some(channels) => (channels.gain(HORN_CHANNEL), channels.pan(HORN_CHANNEL)),
        None => (engine[1], engine[3]),
    };
    // `0x4625AD`: the gain loaded as an integer, times the float, to the
    // original's truncating store (`0x75BED4`).
    let gain = ((f64::from(gain) * f64::from(level)) as i32).clamp(0, 32_767);
    let doppler = f64::from(sound_mix::pitch(mean, HORN_DOPPLER));
    let pitch = ((doppler * f64::from(HORN_PITCH)) as i32).clamp(0, HORN_PITCH_TOP);
    [variant as i32, gain, pitch, pan.clamp(0, 65_535), 0]
}

fn distance3(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

impl WorldSounds {
    fn handle(&mut self) -> u32 {
        self.next_handle = self.next_handle.wrapping_add(1) & 0x000F_FFFF;
        HANDLE_BASE | self.next_handle
    }

    /// How many voices are bound: traffic's, the fountains' and the
    /// train's.
    pub fn voices(&self) -> (usize, usize, usize) {
        (
            self.traffic.iter().flatten().count(),
            self.fountains.iter().flatten().count(),
            self.train.iter().flatten().count(),
        )
    }

    /// Forgets the voices without a command: the bus they ran on is gone.
    pub fn forget(&mut self) {
        self.traffic = [None; TRAFFIC_VOICES];
        self.fountains = [None; FOUNTAIN_VOICES];
        self.wooshes = Default::default();
        self.train = [None; TRAIN_VOICES];
        self.drive_by.pending = None;
    }

    /// Each traffic voice's source, by its slot (the traffic family's
    /// receivers, `0x463E30`).
    pub fn traffic_slots(&self) -> [Option<usize>; TRAFFIC_VOICES] {
        self.traffic.map(|voice| voice.map(|voice| voice.source))
    }

    /// Each fountain voice's row, by its slot.
    pub fn fountain_rows(&self) -> [Option<usize>; FOUNTAIN_VOICES] {
        self.fountains.map(|voice| voice.map(|voice| voice.row))
    }

    /// Each train voice's source, by its slot.
    pub fn train_slots(&self) -> [Option<usize>; TRAIN_VOICES] {
        self.train.map(|voice| voice.map(|(source, _)| source))
    }

    /// Each woosh receiver's source, its creation's pulse taken.
    pub fn take_woosh_sources(&mut self) -> [Option<WooshSource>; WOOSH_VOICES] {
        std::array::from_fn(|slot| {
            self.wooshes[slot].as_mut().map(|woosh| WooshSource {
                at: woosh.position,
                created: std::mem::take(&mut woosh.created),
                level: woosh.level,
            })
        })
    }

    /// The point the drive-by's last trigger looked at.
    pub fn drive_by_point(&self) -> [f32; 3] {
        self.drive_by.point
    }

    /// A drive-by accepted since the last call (`0x474A20`'s export 5).
    pub fn take_drive_by_pulse(&mut self) -> bool {
        std::mem::take(&mut self.drive_by.pulse)
    }

    /// The train (W1): `sources` the resolved nodes' places now, in the
    /// table's order, none for a pair that does not resolve.
    pub fn update_train(
        &mut self,
        sources: &[Option<[f32; 3]>],
        player: [f32; 3],
        listener: Listener,
        commands: &mut Vec<Command>,
    ) {
        let mut fresh = [false; TRAIN_VOICES];
        for (index, source) in sources.iter().enumerate() {
            let near = source.is_some_and(|at| distance3(at, player) < TRAIN_RANGE);
            let bound = self
                .train
                .iter()
                .position(|voice| voice.is_some_and(|(at, _)| at == index));
            match (bound, near) {
                (Some(slot), false) => {
                    if let Some((_, handle)) = self.train[slot].take() {
                        commands.push(Command::Stop { handle });
                    }
                }
                (None, true) => {
                    if let Some(slot) = self.train.iter().position(Option::is_none) {
                        let handle = self.handle();
                        self.train[slot] = Some((index, handle));
                        fresh[slot] = true;
                        // Wired, the mix has not heard this receiver's
                        // place yet: gain 0 until the next frame.
                        let fields = match self.mix {
                            Some(_) => [0, 0, 4_096, 0, 0],
                            None => Self::train_fields(source.unwrap_or_default(), listener),
                        };
                        commands.push(Command::Start {
                            handle,
                            slot: slot::ENVIRONMENT,
                            event: event::ENVIRONMENT,
                            payload: Payload::new(&fields),
                        });
                    }
                }
                _ => {}
            }
        }
        for (slot, (index, handle)) in self
            .train
            .iter()
            .enumerate()
            .filter_map(|(slot, voice)| voice.map(|voice| (slot, voice)))
        {
            let Some(Some(at)) = sources.get(index) else {
                continue;
            };
            // `0x4631F8`, `0x46322B`: wired, the receiver's channel 0 (none
            // yet for a voice bound this frame).
            let fields = match self.mix {
                Some(mix) => {
                    let channels = if fresh[slot] {
                        sound_mix::Channels::default()
                    } else {
                        mix.train[slot]
                    };
                    [0, channels.gain(0), 4_096, channels.pan(0), 0]
                }
                None => Self::train_fields(*at, listener),
            };
            commands.push(Command::Update {
                handle,
                payload: Payload::new(&fields),
            });
        }
    }

    /// `0x4631E0`'s five fields.
    fn train_fields(at: [f32; 3], listener: Listener) -> [i32; 5] {
        let at = [at[0], at[1]];
        let distance = sound_mix::xy_distance(at, listener.position);
        let angle = sound_mix::angle(at, listener.position, listener.axis);
        let spatial = sound_mix::spatial_level(&TRAIN_QUADRANTS, distance, angle);
        let master = sound_mix::master_level(TRAIN_MASTER, 0, false);
        [
            0,
            sound_mix::output_gain(master, 0, spatial),
            4_096,
            i32::from(angle),
            0,
        ]
    }

    /// The route file's zones (the drive-bys keep types 5, 6 and 7) and the
    /// patterns the drive-bys and wooshes play.
    pub fn set_world(&mut self, zones: &[Zone], patterns: Option<Arc<Patterns>>) {
        self.zones = zones
            .iter()
            .filter(|zone| DRIVE_BY_KINDS.contains(&zone.kind))
            .cloned()
            .collect();
        self.patterns = patterns;
        if self.rng == 0 {
            self.rng = 0x1D87_2B41;
        }
    }

    /// The patterns, when the bus's banks were loaded again.
    pub fn set_patterns(&mut self, patterns: Option<Arc<Patterns>>) {
        if !(self.patterns.is_none() && patterns.is_none()) {
            self.patterns = patterns;
        }
    }

    /// The first zone of the kinds in their order under `point`, with a
    /// height only while it is over `z` (`0x471080`).
    fn zone_at(&self, point: [f32; 2], z: f32, kinds: &[u32]) -> Option<(usize, u32)> {
        kinds.iter().find_map(|&kind| {
            self.zones
                .iter()
                .enumerate()
                .find(|(_, zone)| {
                    zone.kind == kind
                        && zone.contains(point)
                        && (zone.height == 0.0 || zone.height >= z)
                })
                .map(|(index, _)| (index, kind))
        })
    }

    /// A pattern of list 1 with its level and pan from the mix; the handles
    /// it started.
    fn play(
        &mut self,
        ordinal: usize,
        selector: i32,
        gain: i32,
        pan: u16,
        out: &mut Vec<Command>,
    ) -> Vec<u32> {
        let Some(patterns) = self.patterns.clone() else {
            return Vec::new();
        };
        let mut rng = self.rng;
        let started = crate::car_sounds::stitch(
            &patterns,
            1,
            ordinal,
            [selector, gain, 0, i32::from(pan), 0],
            &mut rng,
            &mut || self.handle(),
            out,
        );
        self.rng = rng;
        started
    }

    /// The drive-bys, once a frame (`0x471080`, `0x474A20`).
    pub fn update_drive_by(&mut self, car: PlayerCar, dt: f32, out: &mut Vec<Command>) {
        // Wired, last frame's accepted pattern on the drive-by object's
        // channel the mix gave it: the entry's 0, the exit's 4 (`0x47E12E`,
        // `0x47E1C0`).
        if let (Some(mix), Some((ordinal, selector, exit))) = (self.mix, self.drive_by.pending) {
            self.drive_by.pending = None;
            let channel = if exit { 4 } else { 0 };
            let pan = mix.drive_by.pan(channel).clamp(0, 65_535) as u16;
            self.play(ordinal, selector, mix.drive_by.gain(channel), pan, out);
        }
        for cooldown in &mut self.drive_by.cooldown {
            *cooldown = (*cooldown - dt).max(0.0);
        }
        let point = [car.position[0], car.position[1]];
        let reach = car.forward_speed * DRIVE_BY_AHEAD;
        let ahead = [
            point[0] + reach * car.axis[0],
            point[1] + reach * car.axis[1],
        ];
        let fraction = sound_mix::speed_fraction(car.forward_speed);
        let predicted = self.zone_at(ahead, car.position[2], &DRIVE_BY_KINDS);
        let control = sound_mix::control_level(
            sound_mix::shape(7, sound_mix::physics_speed(car.forward_speed)),
            DRIVE_BY_CONTROL,
        );
        let master = sound_mix::master_level(DRIVE_BY_MASTER, control, false);
        let distance = sound_mix::xy_distance(ahead, point);
        let angle = sound_mix::angle(ahead, point, car.axis);
        let spatial = sound_mix::spatial_level(&DRIVE_BY_QUADRANTS, distance, angle);
        if let Some((zone, kind)) = predicted {
            let state = self.drive_by;
            if !state.inside
                && (state.cooldown[0] < DRIVE_BY_FLOOR || state.last[0] != Some(zone))
                && fraction > DRIVE_BY_FLOOR
            {
                self.drive_by.cooldown[0] = DRIVE_BY_COOLDOWN;
                self.drive_by.last[0] = Some(zone);
                let which = if kind == 5 { 0 } else { 1 };
                let counter = self.drive_by.counters[which] % 3;
                self.drive_by.counters[which] = counter + 1;
                let ordinal = (3 * (15 - (fraction * -0.023_437_5) as i32) + counter) as usize;
                self.drive_by.point = [ahead[0], ahead[1], car.position[2]];
                self.drive_by.pulse = true;
                if self.mix.is_some() {
                    self.drive_by.pending = Some((ordinal, 0, false));
                } else {
                    let gain = sound_mix::output_gain(master, 0, spatial);
                    self.play(ordinal, 0, gain, angle, out);
                }
            }
        } else if let Some((zone, 5)) = self.drive_by.current {
            let state = self.drive_by;
            if state.inside
                && (state.cooldown[1] < DRIVE_BY_FLOOR || state.last[1] != Some(zone))
                && fraction > DRIVE_BY_FLOOR
            {
                self.drive_by.cooldown[1] = DRIVE_BY_COOLDOWN;
                self.drive_by.last[1] = Some(zone);
                let counter = self.drive_by.counters[2] % 3;
                self.drive_by.counters[2] = counter + 1;
                let ordinal = (3 * (18 - (fraction * -0.015_625) as i32) + counter) as usize;
                self.drive_by.point = [ahead[0], ahead[1], car.position[2]];
                self.drive_by.pulse = true;
                if self.mix.is_some() {
                    self.drive_by.pending = Some((ordinal, 4, true));
                } else {
                    let gain = sound_mix::output_gain(master, DRIVE_BY_EXIT_OFFSET, spatial);
                    self.play(ordinal, 4, gain, angle, out);
                }
            }
        }
        // Then where the car is (`0x483250`).
        self.drive_by.current = self.zone_at(point, car.position[2], &DRIVE_BY_KINDS);
        self.drive_by.inside = self.drive_by.current.is_some();
    }

    /// The tunnel controller's outputs 0 to 2, which the mix maps' fades
    /// watch (`0x45DB40`): while the car is inside a zone, a type 6 or 7 one
    /// is output 1 and any other kind this tracks (type 5) output 0; output
    /// 2 is type 20's, which the drive-bys do not seek (it stays 0). The
    /// rain's sound ducks by them (`weather_sound`).
    pub fn tunnel_outputs(&self) -> [i32; 3] {
        match self.drive_by.current {
            Some((_, 6 | 7)) => [0, 1, 0],
            Some(_) => [1, 0, 0],
            None => [0, 0, 0],
        }
    }

    /// The wooshes of the traffic cars passing the player's, once a frame
    /// (`0x469A10`, `0x464370`, `0x477100`, `0x474DE0`).
    pub fn update_wooshes(
        &mut self,
        traffic: &[TrafficSource],
        velocities: &[[f32; 2]],
        car: PlayerCar,
        alive: &dyn Fn(u32) -> bool,
        out: &mut Vec<Command>,
    ) {
        // Wired, last frame's wooshes on their receivers' channel 3, the
        // last a relative source's kind (9) reads (`0x47E377`).
        if let Some(mix) = self.mix {
            let channel = *sound_mix::select::woosh(9).last().unwrap_or(&3);
            for slot in 0..WOOSH_VOICES {
                let Some(ordinal) = self.wooshes[slot].as_mut().and_then(|w| w.pending.take())
                else {
                    continue;
                };
                let gain = mix.wooshes[slot].gain(channel);
                let pan = mix.wooshes[slot].pan(channel).clamp(0, 65_535) as u16;
                let handles = self.play(ordinal, 0, gain, pan, out);
                if let Some(woosh) = self.wooshes[slot].as_mut() {
                    woosh.handles = handles;
                }
            }
        }
        for slot in &mut self.wooshes {
            if slot.as_ref().is_some_and(|woosh| {
                woosh.pending.is_none() && !woosh.handles.iter().any(|&handle| alive(handle))
            }) {
                *slot = None;
            }
        }
        for (source, velocity) in traffic.iter().zip(velocities) {
            if !source.shown || distance3(source.position, car.position) >= WOOSH_RANGE {
                continue;
            }
            let relative = (velocity[0] - car.velocity[0]).hypot(velocity[1] - car.velocity[1]);
            if relative < WOOSH_SPEED {
                continue;
            }
            if self
                .wooshes
                .iter()
                .flatten()
                .any(|woosh| distance3(woosh.position, source.position) < WOOSH_SPACING)
            {
                continue;
            }
            let Some(slot) = self.wooshes.iter().position(Option::is_none) else {
                continue;
            };
            let strength =
                (sound_mix::speed_fraction(relative).min(0.99) * 127.0).clamp(0.0, 127.0);
            let counter = self.woosh_counter % 6;
            self.woosh_counter = counter + 1;
            let ordinal = (9 - 6 * (strength * -0.023_437_5) as i32 + counter) as usize;
            // `0x461F00`: the woosh's export 7, its strength times 256 at the
            // options' effects volume (a local external's scale, no input
            // of the woosh's master 0).
            let volume = i64::from(self.effects_volume.unwrap_or(32_767));
            let level = ((((strength as i32) << 8).clamp(0, 32_767) as i64 * volume) >> 15) as i32;
            if self.mix.is_some() {
                self.wooshes[slot] = Some(Woosh {
                    position: source.position,
                    handles: Vec::new(),
                    pending: Some(ordinal),
                    created: true,
                    level,
                });
                continue;
            }
            let control = sound_mix::control_level(
                sound_mix::shape(5, sound_mix::physics_speed(car.forward_speed)),
                WOOSH_CONTROL,
            );
            let nitrous = if car.boosting { WOOSH_NITROUS } else { 0 };
            let master = sound_mix::master_level(WOOSH_MASTER, control + nitrous, false);
            let at = [source.position[0], source.position[1]];
            let point = [car.position[0], car.position[1]];
            let distance = sound_mix::xy_distance(at, point);
            let angle = sound_mix::angle(at, point, car.axis);
            let spatial = sound_mix::spatial_level(&WOOSH_QUADRANTS, distance, angle);
            let mix = sound_mix::output_gain(master, WOOSH_OFFSET, spatial);
            let level = ((strength as i32) << 8).clamp(0, 32_767);
            let gain = ((i64::from(mix) * i64::from(level)) >> 15) as i32;
            let handles = self.play(ordinal, 0, gain, angle, out);
            if !handles.is_empty() {
                self.wooshes[slot] = Some(Woosh {
                    position: source.position,
                    handles,
                    pending: None,
                    created: true,
                    level,
                });
            }
        }
    }

    /// One frame of `dt` seconds.
    pub fn update(
        &mut self,
        traffic: &[TrafficSource],
        fountains: bool,
        player: [f32; 3],
        listener: Listener,
        dt: f32,
        commands: &mut Vec<Command>,
    ) {
        self.update_traffic(traffic, player, listener, dt, commands);
        self.update_fountains(fountains, player, listener, commands);
    }

    fn update_traffic(
        &mut self,
        traffic: &[TrafficSource],
        player: [f32; 3],
        listener: Listener,
        dt: f32,
        commands: &mut Vec<Command>,
    ) {
        // `0x463E30`: the sources in order; a bound one stops at 70, an
        // unbound one under 70 takes a free voice or waits.
        let mut fresh = [false; TRAFFIC_VOICES];
        for (index, source) in traffic.iter().enumerate() {
            let bound = self
                .traffic
                .iter()
                .position(|voice| voice.is_some_and(|voice| voice.source == index));
            let near = source.shown && distance3(source.position, player) < TRAFFIC_RANGE;
            match (bound, near) {
                (Some(slot), false) => {
                    if let Some(voice) = self.traffic[slot].take() {
                        Self::stop_traffic(&voice, commands);
                    }
                }
                (None, true) => {
                    if let Some(slot) = self.traffic.iter().position(Option::is_none) {
                        // `0x4621C0`: the counter's signed remainder by 2.
                        self.starts = (self.starts + 1) % 2;
                        let stereo = self.roll_stereo(source.car_type);
                        let voice = TrafficVoice {
                            source: index,
                            handle: self.handle(),
                            selector: self.starts,
                            doppler: Doppler::default(),
                            mean: 1.0,
                            horn: None,
                            stereo,
                        };
                        self.traffic[slot] = Some(voice);
                        fresh[slot] = true;
                        let mut fields = Self::traffic_fields(
                            self.traffic[slot].as_mut().unwrap(),
                            source,
                            player,
                            listener,
                            dt,
                        );
                        // Wired, the mix has not heard this receiver's place
                        // yet: gain 0 until the next frame.
                        if self.mix.is_some() {
                            fields[1] = 0;
                            fields[3] = 0;
                        }
                        commands.push(Command::Start {
                            handle: voice.handle,
                            slot: slot::TRAFFIC,
                            event: event::TRAFFIC,
                            payload: Payload::new(&fields),
                        });
                    }
                }
                _ => {}
            }
        }
        // Sources gone from the list.
        for voice in self.traffic.iter_mut() {
            if voice.is_some_and(|voice| voice.source >= traffic.len()) {
                if let Some(voice) = voice.take() {
                    Self::stop_traffic(&voice, commands);
                }
            }
        }
        let mix = self.mix;
        for (slot, voice) in self.traffic.iter_mut().enumerate() {
            let Some(voice) = voice.as_mut() else {
                continue;
            };
            let source = traffic[voice.source];
            let mut fields = Self::traffic_fields(voice, &source, player, listener, dt);
            // `0x46235B`, `0x462389`: wired, the receiver's channel 0 (none
            // yet for a voice bound this frame).
            if let Some(mix) = mix {
                let channels = if fresh[slot] {
                    sound_mix::Channels::default()
                } else {
                    mix.traffic[slot]
                };
                fields[1] = channels.gain(0);
                fields[3] = channels.pan(0);
            }
            commands.push(Command::Update {
                handle: voice.handle,
                payload: Payload::new(&fields),
            });
            let horns = mix.map(|mix| {
                if fresh[slot] {
                    sound_mix::Channels::default()
                } else {
                    mix.horns[slot]
                }
            });
            let handle = &mut self.next_handle;
            Self::update_horn(voice, &source, fields, horns, handle, commands);
            // The stereo on its receiver's channel 0 (none yet for a voice
            // bound this frame); unwired, silent.
            let stereo = mix.map_or_else(sound_mix::Channels::default, |mix| {
                if fresh[slot] {
                    sound_mix::Channels::default()
                } else {
                    mix.stereos[slot]
                }
            });
            voice.stereo.update(
                stereo,
                &mut || {
                    *handle = handle.wrapping_add(1) & 0x000F_FFFF;
                    HANDLE_BASE | *handle
                },
                commands,
            );
        }
    }

    /// `0x476580` on a traffic car's activation: on for one in three but the
    /// taxis', then the selector `8 + 0x43C1C0(2)`.
    fn roll_stereo(&mut self, car_type: Option<usize>) -> Stereo {
        let on = if car_type.is_some_and(|car| SILENT_STEREOS.contains(&car)) {
            false
        } else {
            let (seed, draw) = crate::native_math::bounded(self.stereo_seed, 3);
            self.stereo_seed = seed;
            draw == 0
        };
        let (seed, draw) = crate::native_math::bounded(self.stereo_seed, 2);
        self.stereo_seed = seed;
        Stereo::new(on, draw)
    }

    /// A traffic voice given back: its engine and its horn stopped, its
    /// stereo ended.
    fn stop_traffic(voice: &TrafficVoice, commands: &mut Vec<Command>) {
        commands.push(Command::Stop {
            handle: voice.handle,
        });
        if let Some((handle, _)) = voice.horn {
            commands.push(Command::Stop { handle });
        }
        let mut stereo = voice.stereo;
        stereo.stop(commands);
    }

    /// `CARSFX_TrafficHorn` on its car's voice: `0x4759C0` starts
    /// `ENV_STATIC` with the variant, `0x462550` writes the rest each frame
    /// ([`horn_fields`]), `0x4624E0` releases it.
    fn update_horn(
        voice: &mut TrafficVoice,
        source: &TrafficSource,
        engine: [i32; 5],
        horns: Option<sound_mix::Channels>,
        next_handle: &mut u32,
        commands: &mut Vec<Command>,
    ) {
        let Some((variant, level)) = source.horn else {
            if let Some((handle, _)) = voice.horn.take() {
                commands.push(Command::Stop { handle });
            }
            return;
        };
        let fields = horn_fields(variant, level, voice.mean, engine, horns);
        match voice.horn {
            Some((handle, playing)) if playing == variant => commands.push(Command::Update {
                handle,
                payload: Payload::new(&fields),
            }),
            _ => {
                if let Some((handle, _)) = voice.horn.take() {
                    commands.push(Command::Stop { handle });
                }
                *next_handle = next_handle.wrapping_add(1) & 0x000F_FFFF;
                let handle = HANDLE_BASE | *next_handle;
                voice.horn = Some((handle, variant));
                commands.push(Command::Start {
                    handle,
                    slot: slot::ENVIRONMENT,
                    event: event::ENVIRONMENT,
                    payload: Payload::new(&fields),
                });
            }
        }
    }

    /// `0x462240`'s five fields.
    fn traffic_fields(
        voice: &mut TrafficVoice,
        source: &TrafficSource,
        player: [f32; 3],
        listener: Listener,
        dt: f32,
    ) -> [i32; 5] {
        let at = [source.position[0], source.position[1]];
        let distance = sound_mix::xy_distance(at, listener.position);
        let angle = sound_mix::angle(at, listener.position, listener.axis);
        let spatial = sound_mix::spatial_level(&TRAFFIC_QUADRANTS, distance, angle);
        let master = sound_mix::master_level(TRAFFIC_MASTER, 0, false);
        let gain = sound_mix::output_gain(master, 0, spatial);
        // The Doppler on the player's car's whole metres (mode 1).
        let car = sound_mix::xy_distance(at, [player[0], player[1]]) as f32;
        let mean = voice.doppler.step(car, dt);
        voice.mean = mean;
        let pitch = sound_mix::pitch(mean, TRAFFIC_DOPPLER);
        let doppler = ((pitch * 16_383.0 - 16_383.0) as i32).clamp(-16_383, 16_383);
        let mph = source.speed * MPH;
        let speed = if mph > 0.0 {
            ((mph / TRAFFIC_TOP_MPH * 1024.0).min(1024.0) as i32).clamp(0, 1023)
        } else {
            0
        };
        [
            voice.selector.clamp(0, 15),
            gain.clamp(0, 32_767),
            doppler,
            i32::from(angle),
            speed,
        ]
    }

    fn update_fountains(
        &mut self,
        on: bool,
        player: [f32; 3],
        listener: Listener,
        commands: &mut Vec<Command>,
    ) {
        if !on {
            for voice in self.fountains.iter_mut().filter_map(Option::take) {
                commands.push(Command::Stop {
                    handle: voice.handle,
                });
            }
            return;
        }
        let distance = |row: usize| distance3(sound_mix::FOUNTAINS[row].0, player);
        let mut fresh = [false; FOUNTAIN_VOICES];
        // `0x4647E0`: each row in order.
        for row in 0..sound_mix::FOUNTAINS.len() {
            let away = distance(row);
            let bound = self
                .fountains
                .iter()
                .position(|voice| voice.is_some_and(|voice| voice.row == row));
            match (bound, away < FOUNTAIN_RANGE) {
                (Some(slot), false) => {
                    if let Some(voice) = self.fountains[slot].take() {
                        commands.push(Command::Stop {
                            handle: voice.handle,
                        });
                    }
                }
                (None, true) => {
                    let slot = self.fountains.iter().position(Option::is_none).or_else(|| {
                        self.fountains
                            .iter()
                            .position(|voice| voice.is_some_and(|voice| distance(voice.row) > away))
                    });
                    if let Some(slot) = slot {
                        if let Some(old) = self.fountains[slot].take() {
                            commands.push(Command::Stop { handle: old.handle });
                        }
                        let voice = FountainVoice {
                            row,
                            handle: self.handle(),
                        };
                        self.fountains[slot] = Some(voice);
                        fresh[slot] = true;
                        let fields = match self.mix {
                            // Wired, the mix has not heard this receiver's
                            // place yet: gain 0 until the next frame.
                            Some(_) => Self::fountain_channels(row, sound_mix::Channels::default()),
                            None => Self::fountain_fields(row, listener),
                        };
                        commands.push(Command::Start {
                            handle: voice.handle,
                            slot: slot::ENVIRONMENT,
                            event: event::ENVIRONMENT,
                            payload: Payload::new(&fields),
                        });
                    }
                }
                _ => {}
            }
        }
        for (slot, voice) in self.fountains.iter().enumerate() {
            let Some(voice) = voice else {
                continue;
            };
            let fields = match self.mix {
                Some(_) if fresh[slot] => {
                    Self::fountain_channels(voice.row, sound_mix::Channels::default())
                }
                Some(mix) => Self::fountain_channels(voice.row, mix.fountains[slot]),
                None => Self::fountain_fields(voice.row, listener),
            };
            commands.push(Command::Update {
                handle: voice.handle,
                payload: Payload::new(&fields),
            });
        }
    }

    /// `0x463820`'s five fields from the receiver's channels: a row of
    /// kind 0 reads channel 0, any other 1 (`0x46384C`, `0x46387F`); the
    /// pan is that channel's (`0x4638B2`).
    fn fountain_channels(row: usize, channels: sound_mix::Channels) -> [i32; 5] {
        let kind = sound_mix::FOUNTAINS[row].1;
        let channel = sound_mix::select::fountain(i32::from(kind));
        [
            4,
            channels.gain(channel),
            FOUNTAIN_PITCH[usize::from(kind.min(1))],
            channels.pan(channel),
            0,
        ]
    }

    /// `0x463820`'s five fields.
    fn fountain_fields(row: usize, listener: Listener) -> [i32; 5] {
        let (xyz, kind) = sound_mix::FOUNTAINS[row];
        let kind = usize::from(kind.min(1));
        let at = [xyz[0], xyz[1]];
        let distance = sound_mix::xy_distance(at, listener.position);
        let angle = sound_mix::angle(at, listener.position, listener.axis);
        let spatial = sound_mix::spatial_level(&FOUNTAIN_QUADRANTS, distance, angle);
        let master = sound_mix::master_level(FOUNTAIN_MASTER, 0, false);
        let gain = sound_mix::output_gain(master, FOUNTAIN_OFFSETS[kind], spatial);
        [4, gain, FOUNTAIN_PITCH[kind], i32::from(angle), 0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listener_at(x: f32, y: f32) -> Listener {
        Listener {
            position: [x, y],
            axis: [1.0, 0.0],
        }
    }

    fn starts(commands: &[Command]) -> Vec<(u32, usize, u16, Vec<i32>)> {
        commands
            .iter()
            .filter_map(|command| match command {
                Command::Start {
                    handle,
                    slot,
                    event,
                    payload,
                } => Some((*handle, *slot, *event, payload.as_slice().to_vec())),
                _ => None,
            })
            .collect()
    }

    fn stops(commands: &[Command]) -> usize {
        commands
            .iter()
            .filter(|command| matches!(command, Command::Stop { .. }))
            .count()
    }

    /// Six voices for the cars under 70 m in their order, none taken from
    /// a nearer car past the sixth; a car at 70 gives its voice back.
    #[test]
    fn traffic_takes_six_voices_in_order() {
        let mut sounds = WorldSounds::default();
        let mut cars: Vec<TrafficSource> = (0..8)
            .map(|i| TrafficSource {
                shown: true,
                position: [10.0 + 5.0 * i as f32, 0.0, 0.0],
                speed: 10.0,
                horn: None,
                car_type: None,
            })
            .collect();
        let mut commands = Vec::new();
        sounds.update(
            &cars,
            false,
            [0.0; 3],
            listener_at(0.0, 0.0),
            1.0 / 60.0,
            &mut commands,
        );
        let started = starts(&commands);
        assert_eq!(started.len(), 6);
        assert!(started
            .iter()
            .all(|(_, slot, event, _)| *slot == slot::TRAFFIC && *event == event::TRAFFIC));
        // The selectors alternate from 1; the speed field is 163 at 10 m/s.
        let selectors: Vec<i32> = started.iter().map(|(_, _, _, fields)| fields[0]).collect();
        assert_eq!(selectors, [1, 0, 1, 0, 1, 0]);
        assert!(started.iter().all(|(_, _, _, fields)| fields[4] == 163));
        assert_eq!(sounds.voices().0, 6);
        // The first car leaves for 70 m: its voice is given back and the
        // seventh car, waiting, takes it.
        cars[0].position = [70.0, 0.0, 0.0];
        commands.clear();
        sounds.update(
            &cars,
            false,
            [0.0; 3],
            listener_at(0.0, 0.0),
            1.0 / 60.0,
            &mut commands,
        );
        assert_eq!(stops(&commands), 1);
        assert_eq!(starts(&commands).len(), 1);
        assert_eq!(sounds.voices().0, 6);
    }

    /// The gain falls with the camera's distance and is silent behind past
    /// 25 m; a car closing on the player's car is pitched up.
    #[test]
    fn a_traffic_engine_fades_and_shifts() {
        let mut sounds = WorldSounds::default();
        let gain_at = |sounds: &mut WorldSounds, x: f32| {
            let car = [TrafficSource {
                shown: true,
                position: [x, 0.0, 0.0],
                speed: 15.0,
                horn: None,
                car_type: None,
            }];
            let mut commands = Vec::new();
            sounds.update(
                &car,
                false,
                [0.0; 3],
                listener_at(0.0, 0.0),
                1.0 / 60.0,
                &mut commands,
            );
            commands
                .iter()
                .find_map(|command| match command {
                    Command::Update { payload, .. } => Some(payload.as_slice().to_vec()),
                    _ => None,
                })
                .unwrap()
        };
        // Shape 6 ahead: still heard at 40 m, gone by 60.
        let near = gain_at(&mut sounds, 10.0);
        let far = gain_at(&mut sounds, 40.0);
        assert_eq!(gain_at(&mut sounds, 60.0)[1], 0);
        assert!(near[1] > far[1] && far[1] > 0, "{near:?} {far:?}");
        let behind = gain_at(&mut sounds, -30.0);
        assert_eq!(behind[1], 0, "{behind:?}");
        // Closing: 2 m a frame at 60 frames a second, 120 m/s.
        let mut sounds = WorldSounds::default();
        let mut last = Vec::new();
        for frame in 0..6 {
            last = gain_at(&mut sounds, 50.0 - 2.0 * frame as f32);
        }
        assert!(last[2] > 0, "{last:?}");
    }

    /// The fountains: the plaza's rows within 150 m take the five voices on
    /// track 4000, the nearest kept; none off it.
    #[test]
    fn the_fountains_take_the_nearest_rows() {
        let mut sounds = WorldSounds::default();
        let mut commands = Vec::new();
        let player = [-106.0, -575.0, 17.0];
        let listener = listener_at(-110.0, -575.0);
        sounds.update(&[], true, player, listener, 1.0 / 60.0, &mut commands);
        let started = starts(&commands);
        // A nearer row met later takes the first farther one's voice.
        assert_eq!(started.len(), 5 + stops(&commands), "{started:?}");
        assert_eq!(sounds.voices().1, 5);
        for (_, slot, event, fields) in &started {
            assert_eq!(
                (*slot, *event, fields[0], fields[4]),
                (slot::ENVIRONMENT, event::ENVIRONMENT, 4, 0)
            );
            assert!(fields[2] == 5200 || fields[2] == 4000);
        }
        // Every bound row is within 150 m and no unbound row is nearer than
        // the farthest bound one.
        let rows: Vec<usize> = sounds
            .fountains
            .iter()
            .flatten()
            .map(|voice| voice.row)
            .collect();
        let away = |row: usize| distance3(sound_mix::FOUNTAINS[row].0, player);
        let farthest = rows.iter().map(|&row| away(row)).fold(0.0f32, f32::max);
        assert!(farthest < FOUNTAIN_RANGE);
        // Off track 4000, every voice stops.
        commands.clear();
        sounds.update(&[], false, player, listener, 1.0 / 60.0, &mut commands);
        assert_eq!(stops(&commands), 5);
        assert_eq!(sounds.voices(), (0, 0, 0));
        // Far from every fountain, nothing starts.
        commands.clear();
        sounds.update(
            &[],
            true,
            [5000.0, 5000.0, 0.0],
            listener,
            1.0 / 60.0,
            &mut commands,
        );
        assert!(starts(&commands).is_empty());
    }

    /// `0x462550`'s fields against N82's three settled channel-1 words
    /// (`n82_horn_spec.json`: MAPOUTPUT's base, attenuated and muted): the
    /// gain times the envelope, truncated; the pan as it is; the pitch the
    /// Doppler at 0.35 times 4,096, held by `0x45E290` to 0.8 to 1.2.
    #[test]
    fn the_horns_fields() {
        let word = |gain: u32, pan: u32| {
            let mut channels = sound_mix::Channels::default();
            channels.0[HORN_CHANNEL] = Some(pan << 16 | gain);
            Some(channels)
        };
        let engine = [1, 9_000, 0, 1_234, 0];
        assert_eq!(
            horn_fields(5, 1.0, 1.0, engine, word(4_757, 0)),
            [5, 4_757, 4_096, 0, 0]
        );
        assert_eq!(
            horn_fields(6, 0.5, 1.0, engine, word(794, 32_768)),
            [6, 397, 4_096, 32_768, 0]
        );
        assert_eq!(
            horn_fields(7, 1.0, 1.0, engine, word(0, 65_535)),
            [7, 0, 4_096, 65_535, 0]
        );
        // A missing channel reads 0 (`0x45E390`).
        assert_eq!(
            horn_fields(5, 1.0, 1.0, engine, Some(sound_mix::Channels::default())),
            [5, 0, 4_096, 0, 0]
        );
        // Approaching at a mean of 1.4: 1 + 0.4 x 0.35 = 1.14, 4,669;
        // the holds at 1.2 and 0.8.
        assert_eq!(horn_fields(5, 1.0, 1.4, engine, word(4_757, 0))[2], 4_669);
        assert_eq!(horn_fields(5, 1.0, 9.0, engine, word(4_757, 0))[2], 4_915);
        assert_eq!(horn_fields(5, 1.0, 0.0, engine, word(4_757, 0))[2], 3_276);
        // Unwired, the engine's gain and pan.
        assert_eq!(
            horn_fields(5, 0.5, 1.0, engine, None),
            [5, 4_500, 4_096, 1_234, 0]
        );
    }

    /// A car's horn on its voice: started on the environment's bank with
    /// its variant, updated while it sounds, stopped when it ends and with
    /// the voice.
    #[test]
    fn a_horn_rides_its_cars_voice() {
        let mut sounds = WorldSounds::default();
        let mut car = [TrafficSource {
            shown: true,
            position: [20.0, 0.0, 0.0],
            speed: 10.0,
            horn: None,
            car_type: None,
        }];
        let frame = |sounds: &mut WorldSounds, car: &[TrafficSource]| {
            let mut commands = Vec::new();
            sounds.update(
                car,
                false,
                [0.0; 3],
                listener_at(0.0, 0.0),
                1.0 / 60.0,
                &mut commands,
            );
            commands
        };
        let first = frame(&mut sounds, &car);
        assert_eq!(starts(&first).len(), 1);
        car[0].horn = Some((6, 1.0));
        let started = starts(&frame(&mut sounds, &car));
        assert_eq!(started.len(), 1);
        let (_, slot_index, event_id, fields) = &started[0];
        assert_eq!(
            (*slot_index, *event_id),
            (slot::ENVIRONMENT, event::ENVIRONMENT)
        );
        assert_eq!(fields[0], 6);
        assert!(fields[2] > 0, "a pitch of 0 is silent: {fields:?}");
        let held = frame(&mut sounds, &car);
        assert!(starts(&held).is_empty());
        assert_eq!(stops(&held), 0);
        car[0].horn = None;
        assert_eq!(stops(&frame(&mut sounds, &car)), 1);
        // A horn sounding when its car leaves for 70 m: both stopped.
        car[0].horn = Some((5, 1.0));
        frame(&mut sounds, &car);
        car[0].position = [80.0, 0.0, 0.0];
        assert_eq!(stops(&frame(&mut sounds, &car)), 2);
    }
}

#[cfg(test)]
mod heard {
    use super::*;

    /// `FX_TRAFFIC` and `ENV_STATIC` through their banks with fields as the
    /// writers give them: both sound.
    #[test]
    fn the_world_banks_sound() {
        for (path, slot, event, fields) in [
            (
                "IG_GLOBAL/TRAFFIC_MB.abk",
                slot::TRAFFIC,
                event::TRAFFIC,
                [1, 20_000, 0, 0, 300],
            ),
            (
                "IG_GLOBAL/ENV_COMMON_MB.abk",
                slot::ENVIRONMENT,
                event::ENVIRONMENT,
                [4, 20_000, 5200, 0, 0],
            ),
            // The horn's three variants (`0x47E7C6`) at a Doppler of 1.
            (
                "IG_GLOBAL/ENV_COMMON_MB.abk",
                slot::ENVIRONMENT,
                event::ENVIRONMENT,
                [5, 4_757, 4_096, 0, 0],
            ),
            (
                "IG_GLOBAL/ENV_COMMON_MB.abk",
                slot::ENVIRONMENT,
                event::ENVIRONMENT,
                [6, 4_757, 4_096, 0, 0],
            ),
            (
                "IG_GLOBAL/ENV_COMMON_MB.abk",
                slot::ENVIRONMENT,
                event::ENVIRONMENT,
                [7, 4_757, 4_096, 0, 0],
            ),
        ] {
            let Ok(bytes) = std::fs::read(format!("../nfsu2/SOUND/{path}")) else {
                return;
            };
            let bank = crate::sound_bank::Bank::parse(path, bytes).expect(path);
            let mut mixer = crate::sound_bank::Mixer::default();
            mixer.apply(Command::Bank {
                slot,
                bank: Some(std::sync::Arc::new(bank)),
            });
            mixer.apply(Command::Start {
                handle: 1,
                slot,
                event,
                payload: Payload::new(&fields),
            });
            let mut out = vec![0i16; 2 * crate::sound_bank::TICK_FRAMES];
            let mut peak = 0u16;
            for _ in 0..50 {
                mixer.render(&mut out, 1.0);
                peak = peak.max(out.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0));
            }
            assert_eq!(mixer.refused, 0, "{path}");
            assert!(peak > 100, "{path}: peak {peak}");
        }
    }
}

#[cfg(test)]
mod passing {
    use super::*;

    fn patterns() -> Option<Arc<Patterns>> {
        let bundle = std::fs::read("../nfsu2/GLOBAL/InGameCommon.bun").ok()?;
        let patterns = Patterns::parse(&bundle);
        (patterns.lists[1].len() > 60).then(|| Arc::new(patterns))
    }

    /// A 20 m square overpass of `kind` centred `x` along +x, 8 m up.
    fn overpass(kind: u32, x: f32) -> Zone {
        let (lo, hi) = ([x - 10.0, -10.0], [x + 10.0, 10.0]);
        Zone {
            kind,
            centre: [x, 0.0],
            direction: [1.0, 0.0],
            height: 8.0,
            box_min: lo,
            box_max: hi,
            name_hash: 0,
            words: [0; 3],
            polygon: vec![lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]],
        }
    }

    fn car_at(x: f32, speed: f32) -> PlayerCar {
        PlayerCar {
            position: [x, 0.0, 0.0],
            velocity: [speed, 0.0],
            axis: [1.0, 0.0],
            forward_speed: speed,
            boosting: false,
        }
    }

    fn whooshes(commands: &[Command]) -> usize {
        commands
            .iter()
            .filter(|command| {
                matches!(command, Command::Start { slot, .. } if *slot == slot::WHOOSH || *slot == slot::COLLISION)
            })
            .count()
    }

    /// At 30 m/s toward a type 5 overpass the drive-by fires as the point
    /// 9 m ahead enters it, once for the zone within its cooldown, and again
    /// as the car leaves it; at 15 m/s, under the fader's 18, never.
    #[test]
    fn an_overpass_is_heard_going_in_and_out() {
        let Some(patterns) = patterns() else {
            return;
        };
        let mut sounds = WorldSounds::default();
        sounds.set_world(&[overpass(5, 50.0)], Some(patterns.clone()));
        let dt = 1.0 / 60.0;
        let mut fired = Vec::new();
        let mut x = 0.0f32;
        while x < 120.0 {
            let mut commands = Vec::new();
            sounds.update_drive_by(car_at(x, 30.0), dt, &mut commands);
            if whooshes(&commands) > 0 {
                fired.push(x);
            }
            x += 30.0 * dt;
        }
        assert_eq!(fired.len(), 2, "{fired:?}");
        // In as the point ahead crosses 40 m, out as it leaves 60.
        assert!((fired[0] - 31.0).abs() < 1.0, "{fired:?}");
        assert!((fired[1] - 51.0).abs() < 1.0, "{fired:?}");
        let mut slow = WorldSounds::default();
        slow.set_world(&[overpass(5, 50.0)], Some(patterns));
        let mut commands = Vec::new();
        let mut x = 0.0f32;
        while x < 120.0 {
            slow.update_drive_by(car_at(x, 15.0), dt, &mut commands);
            x += 15.0 * dt;
        }
        assert_eq!(whooshes(&commands), 0);
    }

    /// The tunnel's outputs follow the zone the car is under: type 5 the
    /// first, 6 and 7 the second, none off them.
    #[test]
    fn the_tunnel_outputs_follow_the_zone_under_the_car() {
        for (kind, wanted) in [(5, [1, 0, 0]), (6, [0, 1, 0]), (7, [0, 1, 0])] {
            let mut sounds = WorldSounds::default();
            sounds.set_world(&[overpass(kind, 50.0)], None);
            let mut commands = Vec::new();
            assert_eq!(sounds.tunnel_outputs(), [0, 0, 0]);
            sounds.update_drive_by(car_at(0.0, 5.0), 1.0 / 60.0, &mut commands);
            assert_eq!(sounds.tunnel_outputs(), [0, 0, 0], "kind {kind} away");
            sounds.update_drive_by(car_at(50.0, 5.0), 1.0 / 60.0, &mut commands);
            assert_eq!(sounds.tunnel_outputs(), wanted, "kind {kind} under");
            sounds.update_drive_by(car_at(80.0, 5.0), 1.0 / 60.0, &mut commands);
            assert_eq!(sounds.tunnel_outputs(), [0, 0, 0], "kind {kind} past");
        }
    }

    /// A traffic car passing within 8 m at 30 m/s against the player's is a
    /// woosh; one beside it within 0.5 m, or one passing at 10, is not.
    #[test]
    fn a_passing_car_wooshes() {
        let Some(patterns) = patterns() else {
            return;
        };
        let mut sounds = WorldSounds::default();
        sounds.set_world(&[], Some(patterns));
        let car = |x: f32| TrafficSource {
            shown: true,
            position: [x, 3.0, 0.0],
            speed: 0.0,
            horn: None,
            car_type: None,
        };
        let traffic = [car(2.0), car(2.3), car(-4.0)];
        let velocities = [[-10.0, 0.0], [-10.0, 0.0], [10.0, 0.0]];
        let mut commands = Vec::new();
        sounds.update_wooshes(
            &traffic,
            &velocities,
            car_at(0.0, 20.0),
            &|_| true,
            &mut commands,
        );
        assert!(whooshes(&commands) > 0);
        assert_eq!(sounds.wooshes.iter().flatten().count(), 1);
        // Its hits done, the receiver is free again.
        sounds.update_wooshes(&[], &[], car_at(0.0, 20.0), &|_| false, &mut commands);
        assert_eq!(sounds.wooshes.iter().flatten().count(), 0);
    }
}

#[cfg(test)]
mod train {
    use super::*;

    /// A train node within 400 m takes a voice, the far ones and the
    /// unresolved none; leaving gives it back.
    #[test]
    fn the_train_is_heard_within_400_m() {
        let mut sounds = WorldSounds::default();
        let listener = Listener {
            position: [0.0, 0.0],
            axis: [1.0, 0.0],
        };
        let sources = [Some([100.0, 0.0, 0.0]), None, Some([500.0, 0.0, 0.0])];
        let mut commands = Vec::new();
        sounds.update_train(&sources, [0.0; 3], listener, &mut commands);
        let started: Vec<_> = commands
            .iter()
            .filter_map(|command| match command {
                Command::Start { payload, .. } => Some(payload.as_slice().to_vec()),
                _ => None,
            })
            .collect();
        assert_eq!(started.len(), 1);
        assert_eq!((started[0][0], started[0][2], started[0][3]), (0, 4096, 0));
        assert!(started[0][1] > 0 && started[0][1] < 4359, "{started:?}");
        commands.clear();
        sounds.update_train(
            &[Some([400.0, 0.0, 0.0])],
            [0.0; 3],
            listener,
            &mut commands,
        );
        assert!(commands
            .iter()
            .any(|command| matches!(command, Command::Stop { .. })));
    }
}

#[cfg(test)]
mod train_data {
    use super::*;

    /// In Bayview's animation instance 106's three nodes resolve, and they
    /// move.
    #[test]
    fn bayviews_train_resolves() {
        let Ok(bundle) = std::fs::read("../nfsu2/TRACKS/L4RA.BUN") else {
            return;
        };
        let scene = crate::world_anim::Scene::parse(&bundle).expect("the scene");
        let resolved: Vec<(u32, usize, usize)> = TRAIN_SOURCES
            .iter()
            .filter_map(|&(id, hash)| {
                let placement = scene.placements.iter().position(|p| p.id == id)?;
                let tree = scene.placements[placement].tree;
                let node = scene
                    .nodes
                    .iter()
                    .position(|n| n.hash == hash && n.tree == tree)?;
                Some((id, placement, node))
            })
            .collect();
        assert_eq!(resolved.len(), 3, "{resolved:?}");
        assert!(resolved.iter().all(|(id, _, _)| *id == 106));
        let (_, placement, node) = resolved[0];
        let at = |frame: f32| {
            let m = scene.part_world(placement, node, frame);
            [m[3][0], m[3][1], m[3][2]]
        };
        let (a, b) = (at(0.0), at(300.0));
        assert!(distance3(a, b) > 1.0, "{a:?} {b:?}");
    }
}

#[cfg(test)]
mod wired {
    use super::*;

    fn channels(gain: u32, pan: u32) -> sound_mix::Channels {
        sound_mix::Channels([Some(gain | (pan << 16)); 16])
    }

    fn fields(commands: &[Command]) -> Vec<Vec<i32>> {
        commands
            .iter()
            .filter_map(|command| match command {
                Command::Start { payload, .. } | Command::Update { payload, .. } => {
                    Some(payload.as_slice().to_vec())
                }
                _ => None,
            })
            .collect()
    }

    /// Wired (research note N1b), a traffic voice starts at gain 0, the mix not
    /// having heard its receiver's place, and takes the receiver's channel
    /// 0 and its pan from the next frame.
    #[test]
    fn a_wired_traffic_voice_takes_its_channel() {
        let mut sounds = WorldSounds {
            mix: Some(WorldChannels {
                traffic: [channels(1_234, 777); TRAFFIC_VOICES],
                ..WorldChannels::default()
            }),
            ..WorldSounds::default()
        };
        let car = [TrafficSource {
            shown: true,
            position: [10.0, 0.0, 0.0],
            speed: 10.0,
            horn: None,
            car_type: None,
        }];
        let listener = Listener {
            position: [0.0, 0.0],
            axis: [1.0, 0.0],
        };
        let mut commands = Vec::new();
        sounds.update(&car, false, [0.0; 3], listener, 1.0 / 60.0, &mut commands);
        assert!(
            fields(&commands).iter().all(|f| (f[1], f[3]) == (0, 0)),
            "{:?}",
            fields(&commands)
        );
        commands.clear();
        sounds.update(&car, false, [0.0; 3], listener, 1.0 / 60.0, &mut commands);
        assert_eq!(
            fields(&commands)
                .iter()
                .map(|f| (f[1], f[3]))
                .collect::<Vec<_>>(),
            [(1_234, 777)]
        );
        assert_eq!(sounds.traffic_slots()[0], Some(0));
    }

    /// Wired, a passing car's woosh binds its receiver at once (its place
    /// and its export) and plays its pattern the next frame on the
    /// receiver's channel 3.
    #[test]
    fn a_wired_woosh_waits_a_frame_for_its_channel() {
        let Ok(bundle) = std::fs::read("../nfsu2/GLOBAL/InGameCommon.bun") else {
            return;
        };
        let mut sounds = WorldSounds {
            mix: Some(WorldChannels {
                wooshes: [channels(2_000, 300); WOOSH_VOICES],
                ..WorldChannels::default()
            }),
            ..WorldSounds::default()
        };
        sounds.set_world(&[], Some(Arc::new(Patterns::parse(&bundle))));
        let traffic = [TrafficSource {
            shown: true,
            position: [2.0, 3.0, 0.0],
            speed: 0.0,
            horn: None,
            car_type: None,
        }];
        let car = PlayerCar {
            position: [0.0; 3],
            velocity: [20.0, 0.0],
            axis: [1.0, 0.0],
            forward_speed: 20.0,
            boosting: false,
        };
        let mut commands = Vec::new();
        sounds.update_wooshes(&traffic, &[[-10.0, 0.0]], car, &|_| true, &mut commands);
        assert!(commands.is_empty(), "{:?}", fields(&commands));
        let sources = sounds.take_woosh_sources();
        let bound = sources[0].expect("the receiver is bound");
        assert!(bound.created && bound.level > 0, "{bound:?}");
        assert!(!sounds.take_woosh_sources()[0].unwrap().created);
        sounds.update_wooshes(&[], &[], car, &|_| true, &mut commands);
        let hits: Vec<Vec<i32>> = commands
            .iter()
            .filter_map(|command| match command {
                Command::Start { payload, .. } => Some(payload.as_slice().to_vec()),
                _ => None,
            })
            .collect();
        assert!(!hits.is_empty());
        // Each hit's pan is the channel's plus its own offset (0 here).
        assert!(hits.iter().all(|hit| hit[4] == 300), "{hits:?}");
    }

    /// S13 step 5 Task 2: a traffic car's stereo is rolled at its voice's
    /// bind (`0x476580`): about one car in three on, a taxi's never. Wired,
    /// an on stereo starts the frame after its bind on its receiver's
    /// stereo channel 0, `ENV_STATIC` with its selector, and ends with its
    /// voice.
    #[test]
    fn a_traffic_stereo_rides_its_cars_voice() {
        let mut rolls = WorldSounds::default();
        let on = (0..300)
            .filter(|_| rolls.roll_stereo(Some(0x28)).on)
            .count();
        assert!((70..130).contains(&on), "{on} of 300");
        assert!((0..50).all(|_| !rolls.roll_stereo(Some(0x1F)).on));
        assert!((0..50).all(|_| !rolls.roll_stereo(Some(0x22)).on));
        assert!((0..20).all(|_| (8..=9).contains(&rolls.roll_stereo(None).selector)));
        let mut sounds = WorldSounds {
            mix: Some(WorldChannels {
                traffic: [channels(1_234, 777); TRAFFIC_VOICES],
                stereos: [channels(2_345, 888); TRAFFIC_VOICES],
                ..WorldChannels::default()
            }),
            ..WorldSounds::default()
        };
        let mut cars: Vec<TrafficSource> = (0..TRAFFIC_VOICES)
            .map(|i| TrafficSource {
                shown: true,
                position: [10.0 + i as f32, 0.0, 0.0],
                speed: 10.0,
                horn: None,
                car_type: Some(0x28),
            })
            .collect();
        let listener = Listener {
            position: [0.0, 0.0],
            axis: [1.0, 0.0],
        };
        let stereos = |commands: &[Command]| {
            commands
                .iter()
                .filter_map(|command| match command {
                    Command::Start {
                        handle,
                        slot: slot::ENVIRONMENT,
                        payload,
                        ..
                    } => Some((*handle, payload.as_slice().to_vec())),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let mut commands = Vec::new();
        sounds.update(&cars, false, [0.0; 3], listener, 1.0 / 60.0, &mut commands);
        assert!(
            stereos(&commands).is_empty(),
            "none before the mix hears it"
        );
        let expected = sounds
            .traffic
            .iter()
            .flatten()
            .filter(|voice| voice.stereo.on)
            .count();
        assert!(expected > 0, "no stereo on in six");
        commands.clear();
        sounds.update(&cars, false, [0.0; 3], listener, 1.0 / 60.0, &mut commands);
        let started = stereos(&commands);
        assert_eq!(started.len(), expected, "{started:?}");
        assert!(started
            .iter()
            .all(|(_, f)| (8..=9).contains(&f[0]) && f[1..].iter().all(|&v| v == 0)));
        let handles: Vec<u32> = started.iter().map(|(handle, _)| *handle).collect();
        assert!(handles
            .iter()
            .all(|handle| commands.iter().any(|command| matches!(
                command,
                Command::Update { handle: h, payload } if h == handle
                    && payload.as_slice()[1..4] == [2_345, 4_096, 888]
            ))));
        // The cars gone past 70 m: each stereo ended with its voice.
        for car in &mut cars {
            car.position[0] += 100.0;
        }
        commands.clear();
        sounds.update(&cars, false, [0.0; 3], listener, 1.0 / 60.0, &mut commands);
        assert!(handles.iter().all(|handle| commands
            .iter()
            .any(|command| matches!(command, Command::Kill { handle: h } if h == handle))));
    }
}
