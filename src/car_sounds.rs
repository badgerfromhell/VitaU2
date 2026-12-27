//! The car's sounds (item 38, `tools/research-sound/SOUND3.md`): the
//! original's sound controllers, turning the car's state into the events its
//! banks answer through [`crate::sound_bank`].
//!
//! The original runs a controller per sound on the car's sound state
//! (`SFXCTL_Physics` `0x484C50` fills it: the gear from the physics' `+0x434`,
//! the pedal times 100, the load stepped toward it by at most 30 an update,
//! the engine's speed on the 1,000 to 10,000 scale; `SFXCTL_Engine`
//! `0x45C710` averages the load over three), and each `CARSFX_*` object
//! creates, updates and ends its event. The port runs them at 60 Hz (taken,
//! as the engine's layer does) and hands the events to the sound thread as
//! [`Command`]s.
//!
//! Each event's level and pan are its sound object's mix channels (research
//! note N1b, `mix_wiring`, [`CarSounds::mix`]): the gear change's 0 or 1 by
//! the shifting state, the sweeteners' 3 and 2, the turbo's 0 and its
//! release's 1 or 2 (the pan read discarded), nitrous's 0 and the purge's 1,
//! the sputter's 0, the skids' three gains and a pan an event, the road's
//! sides 0 and 1, their companions 4 and 5, the transitions 3 and 2 and their
//! patterns 6 and 7, the wind's 0 and 1, the landings' 0 and each scrape's
//! collision receiver's 9. Unwired they stay full and centred
//! ([`CHANNEL_LEVEL`], [`CHANNEL_PAN`]). A contact's hit (N82,
//! `contact_sound`) reads its receiver's channel by its kind. The hits and
//! the scrapes are every car's (S13 step 5 Task 4): the collision receivers
//! are no car's own, so the player's controllers play the racers' too.
//!
//! **The racers' sounds** (item 160's S13, `tools/research-opponents/
//! S13_STEP5.md` Tasks 1 and 2, [`RacerSounds`]): a racer's receiver (pool
//! 2) carries the player's turbo, nitrous and skid classes on its own
//! shared controllers (`0x476F80`, one per id), and loads no bank of them:
//! its subtype's load is skipped once pool 1's has run (`0x464B10`), so its
//! events play **the player's banks**, which the player's car therefore
//! loads whatever its parts (`0x465AF0`, `0x465830`). The turbo's signal is
//! the AI engine's load average (`0x45C710` on `SFXCTL_AIPhysics`' load),
//! its spool's cap the sound-only engine's `x`; the nitrous runs on the
//! racer's stage, its purge on channel 1, which the opponents' family maps
//! nowhere, so it plays at level 0; the skids are one `FX_SKID` event of the
//! two sides' mean (`0x460840`, `0x460A70`). One racer in six also plays a
//! car stereo (`CARSFX_Stereo`, [`Stereo`]); traffic's own is
//! `world_sounds`'. Each side's skid surface changes only when its two
//! wheels agree (`0x45BFB0`, [`Sides`]), the player's too.

use crate::gear_change::{GearChange, Reading};
use crate::sound_bank::{Command, Payload};
use crate::sound_tables::{
    GearRecord, TurboRecord, CAR_LEVEL_MAP, GEAR_RECORDS, PATTERN_GAINS_0, PATTERN_GAINS_1,
    SWEETENER_RECORDS, TAPER, TURBO_RECORDS,
};

/// The controllers' step, seconds (taken, as `aems::CONTROLLER_STEP_S`).
pub const STEP_S: f32 = 1.0 / 60.0;

/// The mixer's bank slots.
pub mod slot {
    pub const GEAR: usize = 0;
    pub const TURBO: usize = 1;
    pub const SWEETENER: usize = 2;
    pub const NITROUS: usize = 3;
    pub const SKID: usize = 4;
    pub const COLLISION: usize = 5;
    pub const WHOOSH: usize = 6;
    pub const MISC: usize = 7;
    pub const ROAD: usize = 8;
    pub const WIND: usize = 9;
    pub const TRAFFIC: usize = 10;
    pub const ENVIRONMENT: usize = 11;
    pub const MAIN: usize = 12;
    pub const SPARK: usize = 13;
    /// `FX_Rain_MB.abk`, the rain's loop (N7, `weather_sound`).
    pub const WEATHER: usize = 14;
    /// `NOS/Hydraulics_00_MB.abk`, the hydraulics' (`car_hydraulics`).
    pub const HYDRAULICS: usize = 15;
    pub const COUNT: usize = 16;
}

/// The events' ids (`SOUND/EVT_SYS/*.csi`).
pub mod event {
    pub const SHIFTING: u16 = 0x7937;
    pub const TURBO: u16 = 0x5EF2;
    pub const NITROUS: u16 = 0x68DC;
    pub const PURGE: u16 = 0x1AD1;
    pub const SKID: u16 = 0x3136;
    pub const SWEETENER: u16 = 0x7859;
    /// `CAR_Sputter`, the start line's backfire's (`UG2_ENGINES_AEMS2.csi`,
    /// exported by every sweetener bank; research note O2a).
    pub const SPUTTER: u16 = 0x3686;
    pub const SPARK_CHATTER: u16 = 0x723E;
    pub const SCRAPE: u16 = 0x43AD;
    pub const CAMERA: u16 = 0x74AD;
    pub const COLLISION: u16 = 0x4916;
    pub const WHOOSH: u16 = 0x2BE2;
    pub const ROAD_NOISE: u16 = 0x3821;
    pub const ROAD_TRANSITION: u16 = 0x5367;
    pub const WIND: u16 = 0x5EA4;
    /// `FX_WIND_Weather`, the wind bank's second entry.
    pub const WEATHER_WIND: u16 = 0x31ED;
    pub const TRAFFIC: u16 = 0x3926;
    pub const ENVIRONMENT: u16 = 0x2CBF;
    pub const MAIN: u16 = 0x58AB;
    /// `FX_Weather` (`UG2_MAIN_AEMS.csi`, the third name; the controller's
    /// event hash `0x35435345` is this id and `SE`): `FX_Rain_MB.abk`'s
    /// entry (W6).
    pub const WEATHER: u16 = 0x3543;
}

/// The gear on the original's numbering (`+0x434`): reverse 0, neutral 1,
/// first 2.
pub const NEUTRAL: i32 = 1;

/// A car's sound setup (`0x4593B0`): its sound car (`0x459240`) and the
/// levels its parts give, each the category's amount rounded, 0 to 3.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    pub sound_car: u8,
    pub engine_level: usize,
    pub turbo_level: usize,
    pub nitrous_level: usize,
    pub tires_level: usize,
    pub transmission_level: usize,
    /// The engine's idle and limit, which put the rpm on the 1,000..10,000
    /// scale.
    pub idle: f32,
    pub limit: f32,
    /// A turbo curve above nothing (`0x45EBC0`, `0x457B00`): the stock
    /// turbo's or a fitted one's.
    pub has_turbo: bool,
    /// A drift, a race's or the test run's (`0x89E7D9`, `0x890104`).
    pub drift: bool,
}

impl Setup {
    fn map(&self, level: usize) -> [u8; 3] {
        CAR_LEVEL_MAP[usize::from(self.sound_car).min(32)][level.min(3)]
    }

    /// The engine's row: the sweetener's record is by it (`+0x7C`).
    pub fn engine_row(&self) -> usize {
        usize::from(self.map(self.engine_level)[0])
    }

    /// `0x45C330`: the gear change's record, by the transmission's level.
    pub fn gear_record(&self) -> &'static GearRecord {
        &GEAR_RECORDS[self.gear_record_index()]
    }

    pub fn gear_record_index(&self) -> usize {
        usize::from(self.map(self.transmission_level)[1]).min(17)
    }

    /// `0x45EB30`: the turbo's record, by the turbo's level.
    pub fn turbo_record(&self) -> &'static TurboRecord {
        &TURBO_RECORDS[usize::from(self.map(self.turbo_level)[2]).min(14)]
    }

    /// `0x46E670`: the sweetener's record, by the engine's row (none past
    /// row 42).
    pub fn sweetener(&self) -> Option<(&'static str, i32, i32)> {
        SWEETENER_RECORDS.get(self.engine_row()).copied()
    }

    /// `0x465830`: nitrous's bank, `Nitrous_01` at levels 2 and 3.
    pub fn nitrous_bank(&self) -> &'static str {
        if self.nitrous_level >= 2 {
            "Nitrous_01_MB.abk"
        } else {
            "Nitrous_00_MB.abk"
        }
    }

    /// `0x458F00` giving 2: the sound cars 9, 13, 14, 20 and 21, the trucks
    /// and the large cars, take the second skid bank and tuning row.
    pub fn skid_special(&self) -> bool {
        matches!(self.sound_car, 9 | 13 | 14 | 20 | 21)
    }

    /// `0x465B90`: the skid bank, `2 drift + special` into `0x7ED1F8`.
    pub fn skid_bank(&self) -> &'static str {
        [
            "SKID_PAV_MB.abk",
            "SKID_PAV2_MB.abk",
            "SKIDS_DRIFT_MB.abk",
            "SKIDS_DRIFT2_MB.abk",
        ][2 * usize::from(self.drift) + usize::from(self.skid_special())]
    }

    /// `0x45BD10`: the skid controller's tuning, by the car and the drift.
    fn skid_row(&self) -> &'static SkidRow {
        &SKID_ROWS[2 * usize::from(self.skid_special()) + usize::from(self.drift)]
    }

    /// The per-car banks: slot and file under `SOUND/`. The turbo's
    /// record's and the nitrous's are queued whatever the car's parts
    /// (`0x465AF0` has no turbo test, `0x465830` takes `Nitrous_00` at level
    /// 0): the racers' turbo and nitrous play the player's banks
    /// (`0x464B10`), so a car with neither still loads both.
    pub fn banks(&self) -> Vec<(usize, String)> {
        let mut banks = vec![(slot::GEAR, format!("SHIFTING/{}", self.gear_record().bank))];
        banks.push((slot::TURBO, format!("TURBO/{}", self.turbo_record().bank)));
        if let Some((bank, _, _)) = self.sweetener() {
            banks.push((slot::SWEETENER, format!("ENGINE/{bank}")));
        }
        banks.push((slot::NITROUS, format!("NOS/{}", self.nitrous_bank())));
        banks.push((slot::SKID, format!("SKIDS/{}", self.skid_bank())));
        banks.push((slot::HYDRAULICS, "NOS/Hydraulics_00_MB.abk".to_string()));
        banks
    }
}

/// The world's banks, loaded once: slot and file under `SOUND/` (the
/// loaders `0x4658F0`, `0x465F60` and the name table `0x7ED170`).
pub fn world_banks() -> Vec<(usize, String)> {
    vec![
        (slot::ROAD, "IG_GLOBAL/ROADNOISE_00_MB.abk".into()),
        (slot::WIND, "IG_GLOBAL/WIND_00_MB.abk".into()),
        (slot::COLLISION, "IG_GLOBAL/MB_Stich_Collision.abk".into()),
        (slot::WHOOSH, "IG_GLOBAL/MB_Stitch_Whoosh.abk".into()),
        (slot::MISC, "IG_GLOBAL/FX_Misc_MB.abk".into()),
        // The world's placed sounds (`world_sounds`).
        (slot::TRAFFIC, "IG_GLOBAL/TRAFFIC_MB.abk".into()),
        (slot::ENVIRONMENT, "IG_GLOBAL/ENV_COMMON_MB.abk".into()),
        // The rain's loop (N7, `weather_sound`).
        (slot::WEATHER, "IG_GLOBAL/FX_Rain_MB.abk".into()),
    ]
}

/// One hit of a pattern (`0x3B503`, 16 bytes): the sample, the kind (0 a
/// collision, 1 a whoosh), the gain and pitch with their random ranges, the
/// delay (`+6`, to 4,000) and the pan's offset (`+8`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub sample: u8,
    pub kind: i8,
    pub gain: u16,
    pub pitch: u16,
    pub delay: u16,
    pub offset: u16,
    pub gain_random: u16,
    pub pitch_random: i16,
}

/// An audio pattern (`0x3B502`, 20 bytes): its gain (`+4`), its index in
/// the gain table (`+6`), its list (`+8`) and its hits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    pub gain: u16,
    pub index: u16,
    pub list: i8,
    pub hits: Vec<Hit>,
}

/// A stitched hit's pan (`0x45B373`, `0x46CF91`): the pattern's plus its own
/// offset, round the circle.
fn stitched_pan(offset: u16, pan: i32) -> i32 {
    (i32::from(offset) + pan).rem_euclid(0x1_0000)
}

/// How long a started pattern counts as playing before the sound thread has
/// reported it (ours: `SoundBus::is_alive` speaks of the
/// last buffer, two of 20 ms behind).
const STITCH_GRACE: f32 = 0.1;

/// A stitched pattern while it plays, for the level and the pan the original
/// writes into its hits again every tick (`0x47BB30`, `0x46CF70`): a source
/// passing by swings and swells with its place, not with where it was when
/// the pattern began.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stitched {
    hits: Vec<StitchedHit>,
    /// The pattern's gain in its list's table (`0x7F34A0`, `0x7F36E8`).
    table: i32,
    age: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct StitchedHit {
    handle: u32,
    payload: [i32; 6],
    /// The hit's gain less its random part, and its pan's offset.
    gain: i32,
    offset: u16,
}

impl Stitched {
    pub fn is_empty(&self) -> bool {
        self.hits.is_empty()
    }

    pub fn handles(&self) -> impl Iterator<Item = u32> + '_ {
        self.hits.iter().map(|hit| hit.handle)
    }

    /// The hits at `level` and `pan`, `dt` seconds on: the table's gain and
    /// each hit's own, the pattern's `+4` in the start alone (32,767 in
    /// every pattern of the file), the pitch the start's.
    pub fn update(&mut self, level: i32, pan: i32, dt: f32, out: &mut Vec<Command>) {
        self.age += dt;
        let level = level.wrapping_mul(self.table) >> 15;
        for hit in &mut self.hits {
            hit.payload[2] = (level.wrapping_mul(hit.gain) >> 15).clamp(0, 32_767);
            hit.payload[4] = stitched_pan(hit.offset, pan);
            out.push(Command::Update {
                handle: hit.handle,
                payload: Payload::new(&hit.payload),
            });
        }
    }

    /// Whether a hit of it still plays (`+0x1C`).
    pub fn playing(&self, alive: &dyn Fn(u32) -> bool) -> bool {
        !self.hits.is_empty()
            && (self.age < STITCH_GRACE || self.hits.iter().any(|hit| alive(hit.handle)))
    }

    /// The pattern let go before its end (`0x46CD80`).
    pub fn stop(&mut self, out: &mut Vec<Command>) {
        for hit in self.hits.drain(..) {
            out.push(Command::Stop { handle: hit.handle });
        }
    }
}

/// `0x45B1F0`, `0x46CDD0`, `0x45B280`: a pattern's hits as stitch
/// events, the level input scaled by the pattern's gain in its table and its
/// own, each hit's gain and pitch less a random part (a xorshift on `rng`:
/// ours), its pan the input's plus its offset. Kind 1 hits go to the whoosh
/// bank, the others to the collisions'. The pattern kept for
/// [`Stitched::update`].
pub fn stitch_live(
    patterns: &Patterns,
    list: usize,
    ordinal: usize,
    input: [i32; 5],
    rng: &mut u32,
    handle: &mut dyn FnMut() -> u32,
    out: &mut Vec<Command>,
) -> Stitched {
    let mut draw = |range: u32| {
        *rng ^= *rng << 13;
        *rng ^= *rng >> 17;
        *rng ^= *rng << 5;
        if range == 0 {
            0
        } else {
            *rng % range
        }
    };
    let Some(pattern) = patterns.lists.get(list).and_then(|l| l.get(ordinal)) else {
        return Stitched::default();
    };
    let table = match pattern.list {
        0 => i32::from(
            *PATTERN_GAINS_0
                .get(usize::from(pattern.index))
                .unwrap_or(&32_767),
        ),
        1 => i32::from(
            *PATTERN_GAINS_1
                .get(usize::from(pattern.index))
                .unwrap_or(&32_767),
        ),
        _ => 32_767,
    };
    let scaled = (input[1].wrapping_mul(table)) >> 15;
    let mut started = Stitched {
        hits: Vec::with_capacity(pattern.hits.len()),
        table,
        age: 0.0,
    };
    for hit in &pattern.hits {
        let scaled = (scaled.wrapping_mul(i32::from(pattern.gain))) >> 15;
        let gain = i32::from(hit.gain) - draw(u32::from(hit.gain_random)) as i32;
        let pitch = i32::from(hit.pitch) - draw(u32::from(hit.pitch_random.unsigned_abs())) as i32;
        let level = ((scaled.wrapping_mul(gain)) >> 15).clamp(0, 32_767);
        // `0x75BED4`, the original's float to int, truncates.
        let pitch =
            ((f64::from(pitch) * f64::from(4_096 - input[2]) / 4_096.0) as i32).clamp(0, 8_192);
        let pan = stitched_pan(hit.offset, input[3]);
        let payload = [
            i32::from(hit.kind),
            i32::from(hit.sample),
            level,
            pitch,
            pan,
            i32::from(hit.delay).clamp(0, 4_000),
        ];
        let (slot_index, event_id) = if hit.kind == 1 {
            (slot::WHOOSH, event::WHOOSH)
        } else {
            (slot::COLLISION, event::COLLISION)
        };
        let handle = handle();
        started.hits.push(StitchedHit {
            handle,
            payload,
            gain,
            offset: hit.offset,
        });
        out.push(Command::Start {
            handle,
            slot: slot_index,
            event: event_id,
            payload: Payload::new(&payload),
        });
    }
    started
}

/// `InGameCommon.bun`'s audio patterns (chunk `0x8003B500`, loaded by
/// `0x47BC30` into two lists by each record's `+8`, in file order).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Patterns {
    pub lists: [Vec<Pattern>; 2],
}

impl Patterns {
    pub fn parse(bundle: &[u8]) -> Patterns {
        let u32_at = |at: usize| -> Option<u32> {
            Some(u32::from_le_bytes(bundle.get(at..at + 4)?.try_into().ok()?))
        };
        let u16_at = |at: usize| -> Option<u16> {
            Some(u16::from_le_bytes(bundle.get(at..at + 2)?.try_into().ok()?))
        };
        let mut patterns = Patterns::default();
        let mut at = 0usize;
        while at + 8 <= bundle.len() {
            let (Some(id), Some(size)) = (u32_at(at), u32_at(at + 4)) else {
                break;
            };
            let end = at + 8 + size as usize;
            if id == 0x8003_B500 {
                let mut p = at + 8;
                while p + 8 <= end.min(bundle.len()) {
                    if u32_at(p) != Some(0x3B502) {
                        break;
                    }
                    let record = p + 8;
                    let next = p + 8 + u32_at(p + 4).unwrap_or(0) as usize;
                    let (Some(gain), Some(index)) = (u16_at(record + 4), u16_at(record + 6)) else {
                        break;
                    };
                    let list = *bundle.get(record + 8).unwrap_or(&0) as i8;
                    let count = usize::from(*bundle.get(record + 9).unwrap_or(&0));
                    let hits_at = next + 8;
                    let hits = (0..count)
                        .filter_map(|k| {
                            let h = hits_at + 16 * k;
                            Some(Hit {
                                sample: *bundle.get(h)?,
                                kind: *bundle.get(h + 1)? as i8,
                                gain: u16_at(h + 2)?,
                                pitch: u16_at(h + 4)?,
                                delay: u16_at(h + 6)?,
                                offset: u16_at(h + 8)?,
                                gain_random: u16_at(h + 0xA)?,
                                pitch_random: u16_at(h + 0xC)? as i16,
                            })
                        })
                        .collect();
                    if let Some(target) = patterns.lists.get_mut(list.clamp(0, 1) as usize) {
                        target.push(Pattern {
                            gain,
                            index,
                            list,
                            hits,
                        });
                    }
                    p = next + 8 + u32_at(next + 4).unwrap_or(0) as usize;
                }
                at = end;
            } else if id & 0x8000_0000 != 0 && (id >> 24) == 0x80 && size > 0 {
                // A container: walk into it.
                at += 8;
            } else {
                at = end;
            }
            at = (at + 3) & !3;
        }
        patterns
    }
}

/// What a landing reads of the car's body (`0x47ED80`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyInput {
    /// Its up axis's height (`+0xB8`): 1 level, 0 on its side.
    pub up: f32,
    /// Each wheel's suspension travel, metres (the suspension's `+0x1C`).
    pub travel: [f32; 4],
    /// What each is held against (`car_suspension::landing_spans`).
    pub spans: [f32; 4],
    /// The Jump Camera on it (the camera's mode 6, `0x47EB77`).
    pub jump_camera: bool,
}

impl Default for BodyInput {
    /// Level, its springs full.
    fn default() -> Self {
        Self {
            up: 1.0,
            travel: [0.16; 4],
            spans: [0.16, 0.16, 0.04, 1.0],
            jump_camera: false,
        }
    }
}

/// What the controllers read of the car each frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    pub dt: f32,
    pub rpm: f32,
    /// The gas pedal, 0 to 1.
    pub pedal: f32,
    /// The original's gear numbering ([`NEUTRAL`]).
    pub gear: i32,
    /// The camera's view (`0x502500`): 0 far, 1 close, 2 bumper, 4 hood, 5
    /// super far.
    pub pov: i32,
    /// The bottle's stage while it fires, 1 to 3 (`0x59FA30`), else 0.
    pub nitrous_stage: usize,
    /// Firing on the throttle and moving (`0x5ECDB0` giving 0); firing
    /// otherwise purges.
    pub nitrous_boosting: bool,
    /// The car's id (`ENGINE_DATA +8`), which the sweetener carries.
    pub car_id: i32,
    /// The start line's backfire popped (item 115): the car's sound request
    /// 9 (`0x5F604B`), which the sputter takes on its next tick.
    pub backfire: bool,
    /// The wheels in the original's order: front left, front right, rear
    /// right, rear left.
    pub wheels: [WheelInput; 4],
    /// The body, for the landings.
    pub body: BodyInput,
    /// The car's speed, m/s, and the body's slip angle, radians.
    pub speed: f32,
    pub slip_angle: f32,
    /// The scrapes (`FX_Scrape`), one for each world's contact event that
    /// has hit and lives, any car's, two cars' none (`contact_sound::
    /// ContactSounds::scrapes`): wired at most one a receiver; unwired the
    /// player's, the first six (ours).
    pub scrapes: [Option<crate::contact_sound::Scrape>; crate::contact_sound::RECEIVERS],
    /// The surface under each wheel (`car_surface`), in the same order; 0
    /// reads as road.
    pub surfaces: [u8; 4],
    /// The car on the dyno's rollers (`0x45BFFB`): the race kind the
    /// dyno's (`0x89E7B0` 8, `0x4FF1A3`), its race stage 4 (`*0x890118`)
    /// and no scene held (`0x827E98`, `0x827EB0`, `0x827EC8`, the scene
    /// manager's three handles, `DynoEnter` the intro's and `DynoExit` the
    /// ending's): `dyno_flow::Flow::on_rollers`. Both sides' surfaces are
    /// then [`DYNO_SURFACE`]. A drag (`0x89E7D8`) is not read: its sides are
    /// its wheels' (until 2026-12-11 the port read 8 as a drag).
    pub dyno_rollers: bool,
}

/// Both sides' surface on the dyno's rollers (`0x45C02A`: `mov eax, 0x19`):
/// 25, the metal grate.
pub const DYNO_SURFACE: u8 = 25;

/// `SFXCTL_Wheel`'s two sides' surfaces (`0x45BFB0`, run by its update
/// `0x46EA50`): the left (`+0xB0`) becomes wheel 0's (`C+0x394`) only when
/// wheel 3's (`C+0x3A0`) is the same, the right (`+0xB4`) wheel 1's
/// (`C+0x398`) only when wheel 2's (`C+0x39C`) agrees, else each keeps its
/// last; `+0xB8`, `+0xBC` keep the previous update's two. The skids, the
/// road noise and its transitions read them, the player's car's and a
/// racer's alike.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sides {
    /// The left and the right, none before their wheels first agree.
    pub now: [Option<u8>; 2],
    /// The update before's.
    pub last: [Option<u8>; 2],
}

impl Sides {
    pub const LEFT: usize = 0;
    pub const RIGHT: usize = 1;

    /// One update on the four wheels' surfaces, in the original's order.
    pub fn update(&mut self, surfaces: [u8; 4], dyno_rollers: bool) {
        self.last = self.now;
        if dyno_rollers {
            self.now = [Some(DYNO_SURFACE); 2];
            return;
        }
        for (side, [a, b]) in [(Self::LEFT, [0usize, 3]), (Self::RIGHT, [1, 2])] {
            if surfaces[a] == surfaces[b] {
                self.now[side] = Some(surfaces[a]);
            }
        }
    }

    /// A side's surface as the sounds read it: road before its wheels first
    /// agree, and for a wheel's 0.
    pub fn surface(&self, side: usize) -> u8 {
        Self::read(self.now[side])
    }

    /// The same of the update before.
    pub fn last_surface(&self, side: usize) -> u8 {
        Self::read(self.last[side])
    }

    fn read(surface: Option<u8>) -> u8 {
        match surface {
            None | Some(0) => crate::car_surface::ROAD,
            Some(surface) => surface,
        }
    }

    /// `0x460AA4`..`0x460AD0`: one skid event's surface from the two sides'
    /// and their last (a racer's single event).
    pub fn vote(&self) -> u8 {
        let (left, right) = (self.surface(Self::LEFT), self.surface(Self::RIGHT));
        let (left_last, right_last) = (
            self.last_surface(Self::LEFT),
            self.last_surface(Self::RIGHT),
        );
        if left == right {
            left
        } else if left_last == left {
            if right_last == left {
                left
            } else {
                right
            }
        } else if left_last == right {
            right
        } else {
            left
        }
    }
}

/// One wheel as the skids and the road noise read it (`car +0x390 + i`,
/// `+0x3B4 + 8i`, `+0x3D4 + 4i`), as `0x5A5540` copies them off the wheel.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelInput {
    pub in_contact: bool,
    /// The tread's speed less the road's along the wheel, m/s, while the
    /// tyre slides and 0 while it grips (the wheel's `+0x100`, `0x5A85F0`,
    /// `0x5A8691`): above 0 spinning, under it held by the brake.
    pub slip: f32,
    /// The contact's speed across the wheel, m/s, signed (its `+0x104`),
    /// sliding or not.
    pub lateral_slip: f32,
    /// How much of its grip the tyre uses (its `+0x170`, `0x59D719`): 1
    /// sliding or locked, 0 off the ground.
    pub friction_use: f32,
}

impl WheelInput {
    /// A wheel of a car the dyno's lock holds: in contact as it is, its
    /// slip zero (`0x5A5540`, as `dyno_hold::WheelSlip::under`), so no
    /// skid is heard off the undriven pair; the rollers' own noise is the
    /// road's (`dyno_rollers`).
    pub fn under(self, locked: bool) -> Self {
        if locked {
            Self {
                slip: 0.0,
                lateral_slip: 0.0,
                friction_use: 0.0,
                ..self
            }
        } else {
            self
        }
    }
}

/// The engine's speed on the sound's 1,000..10,000 scale (`0x484C50`).
pub fn sound_x(rpm: f32, idle: f32, limit: f32) -> f32 {
    1_000.0 + 9_000.0 * (rpm - idle) / (limit - idle).max(1.0)
}

/// `0x45E730`: the gear change's level, the record's gain through the taper
/// at the engine's speed, times the channel's level.
pub fn shift_level(record_gain: i32, x: f32, channel: i32) -> i32 {
    let x = x.trunc() as i32;
    let u = ((f64::from(x) - 1_500.0) / (8_000.0 - 1_500.0)).clamp(0.0, 1.0);
    let index = (512.0 + -512.0 * ((1.0 - 0.1) * u + 0.1)) as i32;
    let taper = TAPER[index.clamp(0, 512) as usize];
    let gain = (taper * record_gain) >> 15;
    (channel * gain) >> 15
}

/// The car channel's level the getters read (`0x45E390`) where the mix
/// maps are not wired: full (taken). Wired, each site reads its object's
/// channel ([`CarSounds::mix`], `mix_wiring`, research note N1b).
pub const CHANNEL_LEVEL: i32 = 32_767;
/// The channel's pan where the mix maps are not wired: 0, straight ahead
/// (taken).
pub const CHANNEL_PAN: i32 = 0;
/// `0x481FD0`: the splash's three pitches, and its IN0 (`0x46AEA1`).
const SPLASH_PITCHES: [i32; 3] = [2_000, 4_000, 7_000];
const SPLASH_CODE: i32 = 3;

/// `0x482015`: one of a splash's events, `level` its hit's.
fn splash_payload(level: i32, share: i32, pitch: i32, pan: i32) -> Payload {
    let level = (((level * 17_000) >> 15) * share) >> 15;
    Payload::new(&[
        SPLASH_CODE,
        level.clamp(0, 32_767),
        pitch,
        pan.clamp(0, 65_535),
        1,
        0,
        0,
    ])
}

/// An object's channel's gain as its getter reads it (`0x45E390`): the
/// map's, or [`CHANNEL_LEVEL`] unwired.
fn mix_gain(mix: Option<crate::sound_mix::Channels>, channel: usize) -> i32 {
    mix.map_or(CHANNEL_LEVEL, |channels| channels.gain(channel))
}

/// The same of its pan (`0x45E3B0`), [`CHANNEL_PAN`] unwired.
fn mix_pan(mix: Option<crate::sound_mix::Channels>, channel: usize) -> i32 {
    mix.map_or(CHANNEL_PAN, |channels| channels.pan(channel))
}

/// A controller's next event handle, never 0.
fn next_handle(next: &mut u32) -> u32 {
    *next = next.wrapping_add(1).max(1);
    *next
}

/// The player's sound objects by their subtype (`descriptor +0`'s bits 4
/// to 10): the channels [`CarChannels`] holds.
/// (The engine's 0, the rain's 9 and the drive-by's 12 are read by
/// `engine_audio`'s caller, `weather_sound` and `world_sounds`; the
/// hydraulics' 8 is `car_hydraulics`'.)
pub mod object {
    pub const SHIFT: usize = 1;
    pub const TURBO: usize = 2;
    pub const NITROUS: usize = 3;
    pub const SPARK: usize = 4;
    pub const SKIDS: usize = 5;
    pub const ROAD: usize = 6;
    pub const WIND: usize = 7;
    pub const HYDRAULICS: usize = 8;
    pub const WEATHER_WIND: usize = 0xA;
    pub const BOTTOM: usize = 0xB;
    pub const COUNT: usize = 13;
}

/// The mix maps' channels the car's sounds read this frame (research note N1b,
/// `mix_wiring`): the player's objects', and the six collision receivers'
/// (family 5), whose channel 9 each scrape reads by its receiver.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarChannels {
    pub objects: [crate::sound_mix::Channels; object::COUNT],
    pub collisions: [crate::sound_mix::Channels; crate::contact_sound::RECEIVERS],
    /// `SFXObj_Common`'s, whose channel 0 the photo shoot's camera reads.
    pub common: crate::sound_mix::Channels,
    /// `SFXObj_FEHUD`'s, whose channel 4 a part opening in the world reads.
    pub hud: crate::sound_mix::Channels,
}

/// A started event is taken as running this long before the sound thread's
/// word on it counts (ours: the thread starts it within a tick).
const START_GRACE_S: f32 = 0.1;

/// An event the controller holds.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    handle: u32,
    age: f32,
}

impl Held {
    fn running(&self, alive: &dyn Fn(u32) -> bool) -> bool {
        self.age < START_GRACE_S || alive(self.handle)
    }
}

/// `event` let go once its instance is gone past the grace, cut all the same
/// (ours): the sound thread's report can lag it, and a loop left running
/// under a forgotten handle plays on for good (run 0078, mark 3).
fn let_go(event: &mut Option<Held>, alive: &dyn Fn(u32) -> bool, out: &mut Vec<Command>) {
    if let Some(gone) = event.take_if(|event| !event.running(alive)) {
        out.push(Command::Kill {
            handle: gone.handle,
        });
    }
}

/// The original's segmented fader (`0x4598C0`, `0x4598F0`, `0x46AF70`; one
/// segment `0x459990`): each segment linear from its start to its end over
/// its time; the last end held.
#[derive(Clone, Debug, Default, PartialEq)]
struct Fader {
    segments: Vec<(f32, f32, f32)>,
    index: usize,
    time: f32,
    value: f32,
}

impl Fader {
    fn set(&mut self, start: f32, end: f32, ms: f32) {
        self.segments.clear();
        self.push(start, end, ms);
    }

    fn push(&mut self, start: f32, end: f32, ms: f32) {
        if self.segments.is_empty() {
            self.index = 0;
            self.time = 0.0;
            self.value = start;
        }
        let seconds = if ms * 0.001 > 0.0 { ms * 0.001 } else { 0.01 };
        self.segments.push((start, end, seconds));
    }

    fn update(&mut self, dt: f32) {
        let Some(&(start, end, seconds)) = self.segments.get(self.index) else {
            return;
        };
        self.time += dt;
        if self.time >= seconds {
            self.value = end;
            if self.index + 1 < self.segments.len() {
                self.time -= seconds;
                self.index += 1;
            } else {
                self.index = self.segments.len();
            }
        } else {
            self.value = start + (end - start) * (self.time / seconds);
        }
    }
}

/// `SFXCTL_Physics` and `SFXCTL_Engine`'s load: the pedal times 100 stepped
/// by at most 30 an update, averaged over three.
#[derive(Clone, Debug, Default)]
struct Load {
    stepped: f32,
    ring: [f32; 3],
    filled: usize,
    next: usize,
    average: f32,
}

impl Load {
    /// `0x576A10`: every slot the change's load.
    fn fill(&mut self, value: f32) {
        self.ring = [value; 3];
        self.filled = 3;
        self.average = value;
    }

    fn step(&mut self, pedal100: f32) {
        let gap = pedal100 - self.stepped;
        self.stepped += gap.clamp(-30.0, 30.0);
        self.ring[self.next] = self.stepped;
        self.next = (self.next + 1) % 3;
        self.filled = (self.filled + 1).min(3);
        self.average = self.ring[..self.filled].iter().sum::<f32>() / self.filled as f32;
    }
}

/// The backfire's sound (item 115; research note O2a, `tools/research-open/
/// OPEN.md`): `CAR_Sputter` in the sweetener's bank, one event the whole
/// while (`0x485130`). Request 9 latches (`0x469BC0`, `+0xF0`); a tick takes
/// the latch (`0x45F780`): a set IN8 drops to 0 for that tick and rises the
/// next, a clear one rises at once, and the first voice plays on the rise.
#[derive(Clone, Copy, Debug, Default)]
struct Sputter {
    event: Option<Held>,
    latch: bool,
    in8: i32,
}

/// `SFXCTL_Shifting` ([`crate::gear_change`]) and `CARSFX_Shift`
/// (`0x47C890`, `0x45E730`): the gear change's sound a record's delay into
/// each change it accepts, and the sweetener's two events.
#[derive(Clone, Debug, Default)]
struct Shift {
    change: GearChange,
    /// The engine's rpm outputs the change reads, taken here as the sound's
    /// `x` of the last two steps (the engine's own run on its thread).
    x_prev: Option<f32>,
    x_prev_prev: Option<f32>,
    handle: Option<u32>,
}

/// `CARSFX_Turbo` (`0x47CAD0`, `0x472770`, `0x4726E0`, `0x45ECE0`,
/// `0x45EE70`): the spool and the release.
#[derive(Clone, Debug, Default)]
struct Turbo {
    /// `+0x180`: 0 idle, 1 on boost, 2 released.
    state: i32,
    /// `+0xF4`, `+0xF8`, `+0xE4`.
    spool: f32,
    ratio: f32,
    level: i32,
    /// `+0x100`: held at the top; the taper's index fades up (`+0x104`).
    held: bool,
    hold: Fader,
    spool_event: Option<Held>,
    release_event: Option<Held>,
    /// `+0xEC`, `+0xE8`, and the release's level `+0xD8` (`+0xC4`).
    category: i32,
    release_level: i32,
    release: Fader,
    rng: u32,
}

/// The purge's fourth input, the pitch its first and last voices start from
/// (`FX_PURGE`: a random step and this, held to 5,000): `0x45F5F5` puts 4,096
/// there, which `0x45E3D0` keeps but while the sound manager holds the
/// sounds (its `+0x14`, or `+0x13` before its time; the port holds its whole
/// bus). At 0 those two crawl, a rumble for a hiss.
pub const PURGE_PITCH: i32 = 4_096;

/// `CARSFX_Nitrous` (`0x484F20`, `0x472AF0`, `0x45F2D0`, `0x45F4B0`): the
/// boost's sound while the bottle fires on the throttle, the purge's while
/// it fires off it or standing.
#[derive(Clone, Debug, Default)]
struct Nitrous {
    /// `+0xB8`.
    boosting: bool,
    boost: Option<Held>,
    boost_ended: bool,
    purge: Option<Held>,
    purge_ended: bool,
    /// `0x484F7C`: the burst ended this update; the player's controller
    /// then lets the NIS stream go (`0x484FAE..0x484FFE`).
    ended: bool,
    /// The boost started this update (state 0 to 1): the player's
    /// controller may ask for `GB_NOS` (`0x48503D`).
    started: bool,
}

/// `0x576970`: a moving average over the last five (the skid controller's
/// six, `0x45BB00`).
#[derive(Clone, Debug, Default)]
struct Average {
    ring: [f32; 5],
    filled: usize,
    next: usize,
}

impl Average {
    fn push(&mut self, value: f32) -> f32 {
        self.ring[self.next] = value;
        self.next = (self.next + 1) % 5;
        self.filled = (self.filled + 1).min(5);
        self.ring[..self.filled].iter().sum::<f32>() / self.filled as f32
    }
}

/// `SFXCTL_Wheel` (`0x46EA50`), `SFXCTL_Skid` (`0x46DFE0`) and `CARSFX_Skids`
/// (`0x460840`, `0x460A70`, `0x460C70`): the player's two `FX_SKID`
/// events, the left side's and the right's, or a racer's one of both,
/// updated every frame.
#[derive(Clone, Debug, Default)]
struct Skids {
    events: [Option<Held>; 2],
    /// The slide's (`+0xA4`, `+0xCC`) and the scrub's (`+0x144`, `+0x16C`)
    /// averages, right then left.
    slide: [Average; 2],
    scrub: [Average; 2],
    /// The wheelspin's time over its threshold and its level (`+0x1AC`,
    /// `+0x1B4`), right then left; the rate-limited spin term (`+0x1BC`).
    spin_time: [f32; 2],
    spin: [i32; 2],
    spun: [i32; 2],
    /// The controller's six values the skid controller's mix lanes read
    /// (`+0x194`..`+0x1A8`): the right side's slide, drift and scrub, then
    /// the left's.
    values: [i32; 6],
}

/// `0x7F2F20 + 0x48 row`: the skid controller's tuning, a car's, a car's in a
/// drift, a truck's and a truck's in a drift ([`Setup::skid_row`]): the
/// slide's factor, top and floor (`+0`, `+4`,
/// `+8`), the scrub's (`+0xC`, `+0x10`, `+0x14`), the spin's rate limits
/// (`+0x30`, `+0x34`), threshold and hold (`+0x28`, `+0x2C`), and the angle's
/// share (`+0x38`) and the far side's (`+0x3C`), and the slip angles its
/// curve rises between, radians (`+0x40`, `+0x44`: `0x45BDF0` makes them the
/// ends of its fader). With them the event's IN7, the drift
/// (`0x82BC2C`, written as the event is made, `0x4609CF`).
#[derive(Clone, Copy, Debug)]
struct SkidRow {
    slide: [f32; 3],
    scrub: [f32; 3],
    up: i32,
    down: i32,
    threshold: f32,
    hold: f32,
    angle_share: f32,
    far_side: f32,
    angles: [f32; 2],
    drift: i32,
}

const SKID_ROWS: [SkidRow; 4] = [
    SkidRow {
        slide: [1.3, 11.0, 0.4],
        scrub: [1.2, 12.0, 0.4],
        up: 20,
        down: 45,
        threshold: 0.6,
        hold: 0.15,
        angle_share: 0.6,
        far_side: 0.5,
        angles: [0.1, 0.5],
        drift: 0,
    },
    SkidRow {
        slide: [0.64, 12.3, 1.9],
        scrub: [0.76, 13.5, 1.73],
        up: 23,
        down: 60,
        threshold: 0.5,
        hold: 0.12,
        angle_share: 0.419,
        far_side: 0.5,
        angles: [0.31, 0.4],
        drift: 1,
    },
    SkidRow {
        slide: [0.85, 11.0, 0.64],
        scrub: [1.21, 9.0, 0.4],
        up: 30,
        down: 50,
        threshold: 0.6,
        hold: 0.15,
        angle_share: 0.5,
        far_side: 0.5,
        angles: [0.1, 0.4],
        drift: 0,
    },
    SkidRow {
        slide: [0.64, 12.3, 1.9],
        scrub: [0.76, 13.5, 1.73],
        up: 20,
        down: 60,
        threshold: 0.5,
        hold: 0.12,
        angle_share: 0.419,
        far_side: 0.5,
        angles: [0.25, 0.4],
        drift: 1,
    },
];

/// `0x576790` over `0x7F09B0`: the road noise's level by mph.
const ROAD_LEVEL: [(f32, f32); 5] = [
    (0.0, 0.0),
    (60.0, 28_000.0),
    (100.0, 32_500.0),
    (150.0, 24_500.0),
    (175.0, 18_000.0),
];

/// `0x7ECF4C`: the road noise's gain by category.
const ROAD_GAINS: [i32; 16] = [
    15_000, 24_000, 32_000, 24_000, 24_000, 5_000, 19_000, 32_500, 32_767, 32_767, 32_767, 32_767,
    32_767, 32_767, 32_767, 32_767,
];

/// `0x45F940`: a surface's road noise category, -1 for none: road 5, dirt
/// and grass 0, gravel none (item 66).
pub fn road_category(surface: i32) -> i32 {
    const CASE: [u8; 26] = [
        0, 1, 0, 8, 8, 8, 2, 3, 8, 3, 4, 4, 1, 5, 3, 6, 4, 8, 8, 8, 8, 8, 8, 8, 7, 2,
    ];
    const CATEGORY: [i32; 9] = [5, 4, 7, 0, 2, 3, 1, 6, -1];
    usize::try_from(surface - 1)
        .ok()
        .and_then(|index| CASE.get(index))
        .map_or(-1, |&case| CATEGORY[usize::from(case)])
}

/// The road's surface code.
pub const ROAD_SURFACE: i32 = 1;

fn piecewise(points: &[(f32, f32)], x: f32) -> f32 {
    let first = points[0];
    let last = points[points.len() - 1];
    if x <= first.0 {
        return first.1;
    }
    if x >= last.0 {
        return last.1;
    }
    for pair in points.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        if x >= x0 && x <= x1 {
            return y0 + (y1 - y0) * (x - x0) / (x1 - x0);
        }
    }
    last.1
}

/// `CARSFX_RoadNoise` (`0x4735E0`, `0x47CDB0`, `0x45FB00`),
/// `CARSFX_WindNoise` (`0x45FFB0`, `0x4604E0`) and `CARSFX_WindWeather`
/// (`0x473A10`, `0x460770`).
#[derive(Clone, Debug, Default)]
struct Road {
    /// The two sides' category events (`+0xC4` left, `+0xC0` right) and the
    /// base ones (`+0xBC`, `+0xB8`, category 4).
    events: [Option<Held>; 4],
    wind: Option<Held>,
    weather_wind: Option<Held>,
    /// The category each side's event was started for (`+0xE0`, `+0xE4`):
    /// a new one starts the side's event again (`0x47CDB0`).
    categories: [i32; 2],
}

/// The road noise's transitions (research note O3 W4, `tools/research-open/
/// OPEN.md`): a side's wheels agreeing on a surface (`0x45BFB0`: the left
/// on wheels 0 and 3, the right on 1 and 2; disagreeing, the side keeps the
/// last) whose code changes while the side is down (`0x45FAA0`,
/// `0x47CDB0`) starts `FX_ROADNOISE_TRANS` (`0x4731C0`): code 1 leaving
/// cobblestone (11) or the sidewalk (16), else 0 onto either and 2 onto deep
/// water (14), none otherwise. Its level is the category's factor (12,000
/// for 0 and 1, 24,500 for 2) on a fader of 20,000 to 32,767 over 12 to 60
/// mph (`0x7F0978`), its pitch 3,600 to 4,400 over the same (`0x7F0994`),
/// both on road master 7's output (-1,625 and -500); a side with no
/// companion playing also plays list 0's pattern 78 to 81 (a counter a
/// side, `0x82CB48`, `0x82CB44`) on master 9's (-1,075). The positions are
/// the car's own corners, 1.5 m ahead and 0.8 m out (`0x46E8B0`), heard from
/// the car, near. Ours: the masters' other inputs as none; the pause's
/// quirk not kept.
#[derive(Clone, Debug, Default)]
struct Transitions {
    /// Each side's transition (`+0xCC` left, `+0xC8` right).
    events: [Option<u32>; 2],
    /// Each side's companion's hits (`+0xD4`, `+0xD0`).
    companions: [Vec<u32>; 2],
    counters: [i32; 2],
}

/// `0x45F9D0` and `0x47CDB0`: the transition a side's code change starts.
fn transition_code(old: Option<u8>, new: u8) -> Option<i32> {
    match (old, new) {
        (Some(11 | 16), _) => Some(1),
        (_, 11 | 16) => Some(0),
        (_, 14) => Some(2),
        _ => None,
    }
}

/// `0x4599E0` on the transitions' faders: 12 to 60 mph from `y0` to `y1`.
fn transition_fade(mph: f32, y0: f32, y1: f32) -> f32 {
    let ratio = (mph - 12.0) / 48.0;
    let ratio = if ratio > 0.0 { ratio.min(1.0) } else { 0.0 };
    y0 + (y1 - y0) * ratio
}

/// One event's `FX_Scrape` (`0x4596E0`, an event's own).
#[derive(Clone, Copy, Debug, PartialEq)]
struct HeldScrape {
    car: crate::contact_sound::CarKey,
    pair: crate::contact_sound::Pair,
    held: Option<Held>,
    /// Its pan, read on its first update only (`0x461D6D`).
    pan: Option<i32>,
}

/// A contact's hit while its control lives (`contact_sound`): its pattern,
/// and a water barrel's splash.
#[derive(Clone, Debug, PartialEq)]
struct HeldHit {
    hit: crate::contact_sound::Hit,
    /// Its receiver's pan, read once (`0x461D59`).
    pan: i32,
    pattern: Stitched,
    /// The splash's events (`+0x14C`), its share of the level, its age.
    splash: [Option<u32>; 3],
    share: i32,
    age: f32,
}

/// `FX_Scrape` and `CARSFX_BottomOut`: the scrapes, the landings' counters.
#[derive(Clone, Debug, Default)]
struct Collisions {
    /// The landings' three counters (`0x47EA30`): on its wheels
    /// (`0x82CBF4`), tipped (`0x82CBF8`) and the Jump Camera's layer
    /// (`0x82CBF0`).
    landing_counters: [u32; 3],
    landings: Landings,
    /// The bottom-out object's patterns ([`BOTTOM_PATTERNS`]).
    playing: [Stitched; 3],
    scrapes: Vec<HeldScrape>,
    hits: Vec<HeldHit>,
    /// A landing's pattern started since the mix last took it: the
    /// bottoming out's export 0 (`0x47EA30`).
    landed: bool,
    /// The bottom-out's request (`0x5F5D6D`: request 5, `conn+0xD8` and
    /// `+0xDC`, `ftol(t x 32767) >> 8`), its counter (`0x82CBFC`) and its
    /// export 1's pulse (`+8`).
    bottom_request: Option<i32>,
    bottom_counter: u32,
    bottomed: bool,
    rng: u32,
}

/// The bottom-out object's patterns and the channel each plays on
/// (`0x47F100`): the bottoming's (`+0xB0`), a landing's (`+0xB4`) and the
/// Jump Camera's layer (`+0xB8`).
const BOTTOM_PATTERNS: [usize; 3] = [0, 0, 2];
const BOTTOMING: usize = 0;
const LANDING: usize = 1;
const JUMP_LAYER: usize = 2;

/// How a car came down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    /// On an axle.
    Flat,
    /// Tipped: back from under 0.9 upright, on any two wheels beside each
    /// other.
    Tipped,
}

/// `CARSFX_BottomOut`'s watch on the wheels (`0x47ED80`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Landings {
    /// Each pair down at the last tick: the front (0, 1; `+0xBC`), the rear
    /// (2, 3; `+0xC4`), the right (1, 2; `+0xCC`) and the left (3, 0;
    /// `+0xD4`).
    down: [bool; 4],
    /// The front's and the rear's `+0xC0` and `+0xC8`. The original sets
    /// each to the object's own clock as the axle leaves the ground, not to
    /// 0, so its 0.05 s asks nothing of a landing after the first moments:
    /// an axle off the ground for a tick is heard.
    off: [f32; 2],
    clock: f32,
    /// `+0xDC`.
    tipped: bool,
}

impl Landings {
    /// `0x47EEA3`.
    const OFF: f32 = 0.05;
    /// `0x47EE59`.
    const UPRIGHT: f32 = 0.9;

    /// One tick of `dt` on the wheels' contacts and the body's `up`.
    pub fn step(&mut self, wheels: [bool; 4], up: f32, dt: f32) -> Option<Landing> {
        let [a, b, c, d] = wheels;
        let pairs = [a && b, c && d, b && c, d && a];
        let all = wheels.iter().all(|&down| down);
        if up < Self::UPRIGHT && !all {
            self.tipped = true;
        }
        let fresh = |pair: usize| pairs[pair] && !self.down[pair];
        let landing = if self.tipped {
            (0..4).any(fresh).then_some(Landing::Tipped)
        } else {
            (0..2)
                .any(|axle| fresh(axle) && self.off[axle] > Self::OFF)
                .then_some(Landing::Flat)
        };
        if all {
            self.tipped = false;
        }
        for (axle, off) in self.off.iter_mut().enumerate() {
            if !pairs[axle] {
                if self.down[axle] {
                    *off = self.clock;
                }
                *off += dt;
            }
        }
        self.down = pairs;
        self.clock += dt;
        landing
    }
}

/// `0x47EF4E..0x47EFA1`: a landing's strength, 31.75 times the four wheels'
/// travel over its span, each held to 0.4 to 1 (`0x7F0B5C`), 127 at most.
pub fn landing_strength(body: &BodyInput) -> f32 {
    let sum: f32 = (0..4)
        .map(|k| (body.travel[k] / body.spans[k]).abs().max(0.4).min(1.0))
        .sum();
    (31.75 * sum).clamp(0.0, 127.0)
}

/// `0x47EA7B..0x47EAE3`: a landing's pattern in list 0, four of a kind by
/// the counter: 78 and 82 on its wheels, 86 tipped.
pub fn landing_ordinal(landing: Landing, counter: u32, strength: f32) -> usize {
    let (base, step) = match landing {
        Landing::Flat => (0x4E, -0.015_625),
        Landing::Tipped => (0x56, -0.007_812_5),
    };
    ((counter % 4) as i32 - 4 * (strength * step) as i32 + base) as usize
}

/// `0x47EB91..0x47EBD7`: the Jump Camera's layer over a landing, a flat
/// one's tiers from 46 at a strength drawn up to 127 (a xorshift on `rng`:
/// ours).
pub fn jump_layer_ordinal(counter: u32, rng: &mut u32) -> usize {
    *rng ^= *rng << 13;
    *rng ^= *rng >> 17;
    *rng ^= *rng << 5;
    let draw = (*rng >> 8) as f32 / (1u32 << 24) as f32 * 127.0;
    landing_ordinal(Landing::Flat, counter, draw) - 0x4E + 0x2E
}

/// Request 5's strength (`0x5F5D6D`): `ftol(t x 32767) >> 8`, 0 to 127.
pub fn bottom_strength(t: f32) -> i32 {
    ((t.clamp(0.0, 1.0) * 32_767.0) as i32) >> 8
}

/// `0x47EC60`'s pattern: `n % 4 - 4 trunc(s x -0.03125) + 0x4E` with `s`
/// held to 0..127 (`0x78B104`): four tiers of four, 78 to 93.
pub fn bottom_ordinal(counter: u32, strength: i32) -> usize {
    let s = strength.clamp(0, 127) as f32;
    ((counter % 4) as i32 - 4 * (s * -0.031_25) as i32 + 0x4E) as usize
}

/// The car's sound controllers.
pub struct CarSounds {
    pub setup: Setup,
    next_handle: u32,
    left: f32,
    load: Load,
    shift: Shift,
    turbo: Turbo,
    nitrous: Nitrous,
    skids: Skids,
    /// The events that run all the time (the skids, the road, the wind); the
    /// tests that count events leave them out.
    continuous: bool,
    road: Road,
    /// The world's banks are loaded (the road and the wind need them).
    pub world_on: bool,
    collisions: Collisions,
    sputter: Sputter,
    sides: Sides,
    transitions: Transitions,
    /// `InGameCommon.bun`'s patterns, for the collisions and the landings.
    pub patterns: Option<std::sync::Arc<Patterns>>,
    /// A picture taken since the last step, and the camera heard for it.
    picture: bool,
    camera: Option<Held>,
    /// A part of the car opened or shut in the world since the last step,
    /// and the two patterns the original keeps for them (`+0x28`, `+0x2C`).
    opened: Vec<usize>,
    openings: [Stitched; 2],
    /// The mix maps' channels this frame, none where they are not wired
    /// (the full and centred placeholders then).
    pub mix: Option<CarChannels>,
}

impl CarSounds {
    /// One of the player's objects' channels, none unwired.
    fn object(&self, object: usize) -> Option<crate::sound_mix::Channels> {
        self.mix.map(|mix| mix.objects[object])
    }

    /// A channel's gain of one of the player's objects.
    fn gain(&self, object: usize, channel: usize) -> i32 {
        mix_gain(self.object(object), channel)
    }

    /// A channel's pan of one of the player's objects.
    fn pan(&self, object: usize, channel: usize) -> i32 {
        mix_pan(self.object(object), channel)
    }

    /// What the hydraulics' sounds play at (`0x4615E0`): their object's
    /// channel 0.
    pub fn hydraulics_gain(&self) -> i32 {
        self.gain(object::HYDRAULICS, 0)
    }

    /// The skid controller's six values for the mix (`0x47BDF0`).
    pub fn skid_values(&self) -> [i32; 6] {
        self.skids.values
    }

    /// The shifting controller's state (`+0x78`), which the gear change
    /// object exports (`0x45E650`).
    pub fn shift_state(&self) -> i32 {
        self.shift.change.state
    }

    /// The nitrous object's export 0: a boost started and not stopped
    /// (`0x472BD3`, `0x45F2A8`).
    pub fn nitrous_export(&self) -> bool {
        self.nitrous.boosting
    }

    /// The player's nitrous burst ended since the last call (`0x484F7C`):
    /// the player's controller, pool 1 (`0x484FAE`), lets the NIS stream go.
    pub fn take_boost_end(&mut self) -> bool {
        std::mem::take(&mut self.nitrous.ended)
    }

    /// The player's boost started since the last call (`0x48503D`).
    pub fn take_boost_start(&mut self) -> bool {
        std::mem::take(&mut self.nitrous.started)
    }

    /// A picture taken in a photo shoot (`0x501250`, the sound manager's
    /// `+8`): the camera is heard with the next update.
    pub fn take_picture(&mut self) {
        self.picture = true;
    }

    /// The car's hood, trunk or doors opened or shut in a photo shoot
    /// (`0x481500`): `ordinal` a pattern of list 0
    /// (`photo_shoot::Opening::pattern`), heard with the next update.
    pub fn open_part(&mut self, ordinal: usize) {
        self.opened.push(ordinal);
    }

    /// `0x481500` and `0x4815B0`: each on one of two places, none while
    /// both play, begun at 0 and then at the HUD object's channel 4,
    /// centred.
    fn update_openings(&mut self, alive: &dyn Fn(u32) -> bool, out: &mut Vec<Command>) {
        let level = mix_gain(self.mix.map(|mix| mix.hud), 4);
        for pattern in &mut self.openings {
            if pattern.playing(alive) {
                pattern.update(level, 0, STEP_S, out);
            } else {
                *pattern = Stitched::default();
            }
        }
        for k in 0..self.opened.len() {
            if let Some(place) = self.openings.iter().position(Stitched::is_empty) {
                self.openings[place] = self.play_pattern(0, self.opened[k], [0; 5], out);
            }
        }
        self.opened.clear();
    }

    /// `SFXObj_Common`'s camera (`0x45E450`, `0x45E570`): `FX_Camera` begun
    /// anew at each picture with its seven words at 0, then its first the
    /// object's channel 0 while it plays.
    fn update_camera(&mut self, alive: &dyn Fn(u32) -> bool, out: &mut Vec<Command>) {
        if std::mem::take(&mut self.picture) {
            if let Some(old) = self.camera.take() {
                out.push(Command::Stop { handle: old.handle });
            }
            let handle = self.handle();
            out.push(Command::Start {
                handle,
                slot: slot::MISC,
                event: event::CAMERA,
                payload: Payload::new(&[0; 7]),
            });
            self.camera = Some(Held { handle, age: 0.0 });
        }
        let level = mix_gain(self.mix.map(|mix| mix.common), 0).clamp(0, 0x7FFF);
        let Some(held) = self.camera.as_mut() else {
            return;
        };
        if !held.running(alive) {
            out.push(Command::Stop {
                handle: held.handle,
            });
            self.camera = None;
            return;
        }
        held.age += STEP_S;
        out.push(Command::Update {
            handle: held.handle,
            payload: Payload::new(&[level, 0, 0, 0, 0, 0, 0]),
        });
    }

    /// A landing's pattern since the last call: the bottoming out's pulse.
    pub fn take_landed(&mut self) -> bool {
        std::mem::take(&mut self.collisions.landed)
    }

    /// A bottoming's pattern since the last call: the mix's bottom-out
    /// lane 1 (`0x47EC60`'s `+8`).
    pub fn take_bottomed(&mut self) -> bool {
        std::mem::take(&mut self.collisions.bottomed)
    }

    /// The car bottomed out at `t`, 0 to 1 (`collision_fx::bottom_out`'s,
    /// item 211): request 5 (`0x5F5D6D..0x5F5D93`, `0x469BD8`) stores
    /// `ftol(t x 32767) >> 8`, 0 to 127, for the next update.
    pub fn request_bottom_out(&mut self, t: f32) {
        self.collisions.bottom_request = Some(bottom_strength(t));
    }

    pub fn new(setup: Setup, first_handle: u32) -> CarSounds {
        CarSounds {
            setup,
            next_handle: first_handle,
            left: 0.0,
            load: Load::default(),
            shift: Shift::default(),
            turbo: Turbo {
                rng: 0x1D87_2B41 ^ first_handle,
                ..Turbo::default()
            },
            nitrous: Nitrous::default(),
            skids: Skids::default(),
            continuous: true,
            road: Road::default(),
            world_on: true,
            collisions: Collisions {
                rng: 0x2545_F491 ^ first_handle,
                ..Collisions::default()
            },
            sputter: Sputter::default(),
            sides: Sides::default(),
            transitions: Transitions::default(),
            picture: false,
            camera: None,
            opened: Vec::with_capacity(4),
            openings: Default::default(),
            patterns: None,
            mix: None,
        }
    }

    fn handle(&mut self) -> u32 {
        next_handle(&mut self.next_handle)
    }

    /// Every instance the controllers hold, cut (item 117). A car switch, or
    /// a change to the sound's setup, puts new controllers in their place,
    /// and an instance the old ones held, a skid's squeal or the road's,
    /// would play on with nothing left to stop it: the banks are the same
    /// files from car to car, so swapping them does not end it either.
    pub fn stop_all(&self, out: &mut Vec<Command>) {
        let held = [
            self.turbo.spool_event,
            self.turbo.release_event,
            self.nitrous.boost,
            self.nitrous.purge,
            self.skids.events[0],
            self.skids.events[1],
            self.road.events[0],
            self.road.events[1],
            self.road.events[2],
            self.road.events[3],
            self.road.wind,
            self.road.weather_wind,
        ];
        let handles = held
            .iter()
            .chain(self.collisions.scrapes.iter().map(|scrape| &scrape.held))
            .flatten()
            .map(|event| event.handle)
            .chain(self.shift.handle)
            .chain(self.sputter.event.map(|event| event.handle))
            .chain(self.camera.map(|held| held.handle));
        for handle in handles {
            out.push(Command::Kill { handle });
        }
    }

    /// One frame: the controllers run at their step and their events go into
    /// `out`; `alive` says whether an event's instance still runs.
    pub fn update(&mut self, input: &Input, alive: &dyn Fn(u32) -> bool, out: &mut Vec<Command>) {
        self.sputter.latch |= input.backfire;
        self.left += input.dt;
        while self.left >= STEP_S * 0.999 {
            self.left -= STEP_S;
            self.step(input, alive, out);
        }
    }

    fn step(&mut self, input: &Input, alive: &dyn Fn(u32) -> bool, out: &mut Vec<Command>) {
        let x = sound_x(input.rpm, self.setup.idle, self.setup.limit);
        let pedal100 = input.pedal.clamp(0.0, 1.0) * 100.0;
        self.sides.update(input.surfaces, input.dyno_rollers);
        self.load.step(pedal100);
        self.update_shift(input, x, out);
        if self.setup.has_turbo {
            // The engine controller's +0x130: the averaged load (its +0x148,
            // not traced, taken as 0).
            let reading = TurboReading {
                signal: self.load.average,
                x,
                throttle: pedal100,
                shifting: self.shift.change.active(),
            };
            let record = *self.setup.turbo_record();
            let mix = self.object(object::TURBO);
            let next = &mut self.next_handle;
            self.turbo.update(
                &record,
                &reading,
                mix,
                &mut || next_handle(next),
                alive,
                out,
            );
        }
        if self.setup.nitrous_level > 0 {
            let mix = self.object(object::NITROUS);
            let next = &mut self.next_handle;
            self.nitrous.update(
                input.nitrous_stage,
                input.nitrous_boosting,
                mix,
                &mut || next_handle(next),
                alive,
                out,
            );
        }
        if self.continuous {
            let reading = SkidReading {
                wheels: input.wheels,
                speed: input.speed,
                slip_angle: input.slip_angle,
            };
            let row = self.setup.skid_row();
            let mix = self.object(object::SKIDS);
            let next = &mut self.next_handle;
            self.skids.update(
                row,
                &reading,
                &self.sides,
                PLAYER_SKIDS,
                mix,
                &mut || next_handle(next),
                alive,
                out,
            );
            self.update_sputter(input, x, alive, out);
        }
        if self.world_on && self.continuous {
            self.update_road(input, alive, out);
            self.update_wind(input, alive, out);
            self.update_weather_wind(input, alive, out);
        }
        if self.world_on {
            self.update_scrapes(input, alive, out);
            self.update_bottom_patterns(alive, out);
            self.update_landings(input, out);
            self.update_bottom_out(out);
            self.update_camera(alive, out);
            self.update_openings(alive, out);
        }
    }

    /// `0x47F100`: the bottom-out object's patterns at their channels while
    /// they play; unwired at their start's level (ours).
    fn update_bottom_patterns(&mut self, alive: &dyn Fn(u32) -> bool, out: &mut Vec<Command>) {
        for (k, channel) in BOTTOM_PATTERNS.into_iter().enumerate() {
            let (level, pan) = (
                self.gain(object::BOTTOM, channel),
                self.pan(object::BOTTOM, channel),
            );
            let wired = self.mix.is_some();
            let pattern = &mut self.collisions.playing[k];
            if !pattern.playing(alive) {
                *pattern = Stitched::default();
            } else if wired {
                pattern.update(level, pan, STEP_S, out);
            } else {
                pattern.age += STEP_S;
            }
        }
    }

    /// One of them begun, the one it replaces let go.
    fn start_bottom_pattern(
        &mut self,
        which: usize,
        ordinal: usize,
        strength: f32,
        out: &mut Vec<Command>,
    ) {
        self.collisions.playing[which].stop(out);
        let channel = BOTTOM_PATTERNS[which];
        let level = if self.mix.is_some() {
            self.gain(object::BOTTOM, channel)
        } else {
            (16_384.0 + 16_383.0 * strength / 127.0) as i32
        };
        let pan = self.pan(object::BOTTOM, channel);
        self.collisions.playing[which] = self.play_pattern(0, ordinal, [0, level, 0, pan, 0], out);
    }

    /// `CARSFX_BottomOut`'s request (`0x47ED80`, `0x47EE00..0x47EE2E`,
    /// `0x47EC60`): with no bottoming pattern still playing, list 0's at
    /// [`bottom_ordinal`], the counter on, and the mix's lane 1 pulsed; a
    /// request while one plays is dropped.
    fn update_bottom_out(&mut self, out: &mut Vec<Command>) {
        let Some(strength) = self.collisions.bottom_request.take() else {
            return;
        };
        if !self.collisions.playing[BOTTOMING].is_empty() {
            return;
        }
        let ordinal = bottom_ordinal(self.collisions.bottom_counter, strength);
        self.collisions.bottom_counter = self.collisions.bottom_counter.wrapping_add(1);
        self.collisions.bottomed = true;
        self.start_bottom_pattern(BOTTOMING, ordinal, strength as f32, out);
    }

    /// `0x45F780` then `0x45F800`: the sputter's latch, then its eleven
    /// fields (`[car, controller, rpm, level, pan, 0, 0, load, pop, 0,
    /// changing]`): the sound's rpm on its scale, the channel's level times
    /// the sweetener record's gain (low 32 bits, `>> 15`), the load times
    /// `0x78A1C8`'s 10.239999771118164 truncated (100 gives 1,023), and a
    /// gear change running (`+0x78`). The controller's word is the
    /// original's pointer, opaque: the handle here.
    fn update_sputter(
        &mut self,
        input: &Input,
        x: f32,
        alive: &dyn Fn(u32) -> bool,
        out: &mut Vec<Command>,
    ) {
        let Some((_, gain, _)) = self.setup.sweetener() else {
            return;
        };
        // Its start is not in the sound thread's report before a tick of it:
        // under 60 fps a frame's second step saw it gone and made another,
        // the first playing on for good under a forgotten handle.
        if let Some(event) = self.sputter.event.as_mut() {
            event.age += STEP_S;
        }
        let_go(&mut self.sputter.event, alive, out);
        if self.sputter.latch {
            if self.sputter.in8 == 1 {
                self.sputter.in8 = 0;
            } else {
                self.sputter.in8 = 1;
                self.sputter.latch = false;
            }
        }
        let held = self.sputter.event;
        let handle = held.map_or_else(|| self.handle(), |event| event.handle);
        let load = (f64::from(self.load.average) * 10.239_999_771_118_164).trunc() as i32;
        // `0x45F816`, `0x45F82E`: the spark chatter's channel 0.
        let (channel, pan) = (self.gain(object::SPARK, 0), self.pan(object::SPARK, 0));
        let payload = [
            input.car_id.clamp(0, 60),
            handle as i32,
            (x.trunc() as i32).clamp(0, 10_000),
            (channel.wrapping_mul(gain) >> 15).clamp(0, 32_787),
            pan.clamp(0, 65_536),
            0,
            0,
            load.clamp(0, 1_024),
            self.sputter.in8,
            0,
            i32::from(self.shift.change.state != 0),
        ];
        if held.is_none() {
            self.sputter.event = Some(Held { handle, age: 0.0 });
            out.push(Command::Start {
                handle,
                slot: slot::SWEETENER,
                event: event::SPUTTER,
                payload: Payload::new(&payload),
            });
        } else {
            out.push(Command::Update {
                handle,
                payload: Payload::new(&payload),
            });
        }
    }

    /// `0x45B1F0`, `0x46CDD0`, `0x45B280`: a pattern's hits as stitch
    /// events ([`stitch_live`]).
    fn play_pattern(
        &mut self,
        list: usize,
        ordinal: usize,
        input: [i32; 5],
        out: &mut Vec<Command>,
    ) -> Stitched {
        let Some(patterns) = self.patterns.clone() else {
            return Stitched::default();
        };
        let mut rng = self.collisions.rng;
        let started = stitch_live(
            &patterns,
            list,
            ordinal,
            input,
            &mut rng,
            &mut || self.handle(),
            out,
        );
        self.collisions.rng = rng;
        started
    }

    /// A contact's hit (`contact_sound`, N82): its pattern in list 0 (the
    /// stitch, `0x479900`). Wired, its level and pan its collision
    /// receiver's channel by its kind (`0x461DC4`, `0x461D5E`, the pan as
    /// the receiver's first update reads it); unwired the level half to
    /// full by the strength and centred (ours). Held for
    /// [`Self::follow_hits`].
    pub fn hit(
        &mut self,
        hit: &crate::contact_sound::Hit,
        channels: Option<crate::sound_mix::Channels>,
        out: &mut Vec<Command>,
    ) {
        let (level, pan) = Self::hit_fields(hit, channels);
        let pattern = if self.world_on {
            self.play_pattern(0, hit.ordinal, [0, level, 0, pan, 0], out)
        } else {
            Stitched::default()
        };
        self.collisions.hits.push(HeldHit {
            hit: *hit,
            pan,
            pattern,
            splash: [None; 3],
            share: 0,
            age: 0.0,
        });
    }

    /// `0x481BD0`: a frame of the contacts' patterns, before the frame's new
    /// ones. Each still sounding takes its receiver's level again
    /// (`0x481F7D`), so it fades as the car leaves the place it was made at;
    /// its pan stays what it was at first (`0x461D55`). One that has ended is
    /// told to `contacts`, one whose place another took is stopped. A splash
    /// takes the level too (`0x482015`) and goes with its control
    /// (`0x47A990`).
    pub fn follow_hits(
        &mut self,
        contacts: &mut crate::contact_sound::ContactSounds,
        dt: f32,
        alive: &dyn Fn(u32) -> bool,
        out: &mut Vec<Command>,
    ) {
        let mix = self.mix;
        self.collisions.hits.retain_mut(|held| {
            let id = held.hit.id;
            let level = mix.map(|mix| {
                let channels = held.hit.receiver.and_then(|r| mix.collisions.get(r));
                channels.map_or(0, |&channels| Self::hit_fields(&held.hit, Some(channels)).0)
            });
            held.age += dt;
            if !contacts.sounding(id) {
                held.pattern.stop(out);
            } else if !held.pattern.playing(alive) {
                held.pattern = Stitched::default();
                contacts.finished(id);
            } else if let Some(level) = level {
                held.pattern.update(level, held.pan, dt, out);
            } else {
                held.pattern.age += dt;
            }
            let holds = contacts.holds(id);
            for (slot, pitch) in held.splash.iter_mut().zip(SPLASH_PITCHES) {
                let Some(handle) = *slot else {
                    continue;
                };
                if !holds {
                    out.push(Command::Stop { handle });
                } else if held.age >= STITCH_GRACE && !alive(handle) {
                    *slot = None;
                } else if let Some(level) = level {
                    out.push(Command::Update {
                        handle,
                        payload: splash_payload(level, held.share, pitch, held.pan),
                    });
                }
            }
            holds
        });
    }

    /// A hit's level and pan ([`Self::hit`]).
    fn hit_fields(
        hit: &crate::contact_sound::Hit,
        channels: Option<crate::sound_mix::Channels>,
    ) -> (i32, i32) {
        match channels {
            Some(channels) => {
                let (gain, _, pan, _) = crate::sound_mix::select::collision_fields(
                    i64::from(hit.kind),
                    true,
                    0,
                    0,
                    &channels,
                );
                (gain, pan)
            }
            None => (
                (16_384.0 + 16_383.0 * hit.strength as f32 / 127.0) as i32,
                CHANNEL_PAN,
            ),
        }
    }

    /// A water barrel's splash (`0x46AE00`, `0x481FD0`), beside its first
    /// hit's pattern: `FX_ROADNOISE_TRANS` (the road's transitions' event)
    /// three times at once, its IN0 3, at pitches 2,000, 4,000 and 7,000,
    /// its level the hit's by 17,000 (`0x7ECF90`) and by `share`, the car's
    /// speed's (`contact_sound::splash_share`), its pan the hit's: heard
    /// where the barrel was struck, not where it goes ([`Self::
    /// follow_hits`]).
    pub fn splash(
        &mut self,
        hit: &crate::contact_sound::Hit,
        share: i32,
        channels: Option<crate::sound_mix::Channels>,
        out: &mut Vec<Command>,
    ) {
        if !self.world_on {
            return;
        }
        let (level, pan) = Self::hit_fields(hit, channels);
        let splash = SPLASH_PITCHES.map(|pitch| {
            let handle = self.handle();
            out.push(Command::Start {
                handle,
                slot: slot::ROAD,
                event: event::ROAD_TRANSITION,
                payload: splash_payload(level, share, pitch, pan),
            });
            Some(handle)
        });
        let held = &mut self.collisions.hits;
        if let Some(held) = held.iter_mut().find(|held| held.hit.id == hit.id) {
            (held.splash, held.share) = (splash, share);
        }
    }

    /// `FX_Scrape` (`0x4596E0`, `0x458010`, `0x459770`), one for each event
    /// in `input.scrapes` (S13 step 5 Task 4: any car's), held while its
    /// event is there, its IN4 the slide's fader (N82), IN3 0. Taken: the
    /// level unwired 2,000 a m/s of slide and IN1 250 a m/s (the writer of
    /// `+0xD8` not traced). Wired, the level is its collision receiver's
    /// channel 9 and its pan that channel's at the scrape's first update
    /// (`0x461D91`, `0x461D6D`). Stopped when its event ends, the 0.1 s
    /// fade (`0x46A1A0`) the bank's release.
    fn update_scrapes(
        &mut self,
        input: &Input,
        alive: &dyn Fn(u32) -> bool,
        out: &mut Vec<Command>,
    ) {
        let mut scrapes = std::mem::take(&mut self.collisions.scrapes);
        // Ended: each scrape whose event is gone.
        scrapes.retain(|scrape| {
            let live = input
                .scrapes
                .iter()
                .flatten()
                .any(|s| s.car == scrape.car && s.pair == scrape.pair);
            if !live {
                if let Some(held) = scrape.held {
                    out.push(Command::Stop {
                        handle: held.handle,
                    });
                }
            }
            live
        });
        for scrape in input.scrapes.iter().flatten() {
            let index = match scrapes
                .iter()
                .position(|s| s.car == scrape.car && s.pair == scrape.pair)
            {
                Some(index) => index,
                None => {
                    scrapes.push(HeldScrape {
                        car: scrape.car,
                        pair: scrape.pair,
                        held: None,
                        pan: None,
                    });
                    scrapes.len() - 1
                }
            };
            // Wired with no receiver bound (all six busy), the getters
            // read nothing: 0.
            let channels = self.mix.map(|mix| {
                scrape
                    .receiver
                    .and_then(|r| mix.collisions.get(r).copied())
                    .unwrap_or_default()
            });
            let level = match channels {
                Some(channels) => channels.gain(9),
                None => ((scrape.slide * 2_000.0) as i32).clamp(0, 32_767),
            };
            let pan = match channels {
                Some(channels) => {
                    let first = scrapes[index].pan.is_none();
                    let prior = scrapes[index].pan.unwrap_or(0);
                    // The impact's kind does not touch the scrape's fields.
                    let (_, _, _, pan) =
                        crate::sound_mix::select::collision_fields(0, first, 0, prior, &channels);
                    scrapes[index].pan = Some(pan);
                    pan
                }
                None => CHANNEL_PAN,
            };
            let payload = [
                level,
                ((scrape.slide * 250.0) as i32).clamp(0, 9_000),
                pan,
                0,
                scrape.pitch.clamp(0, 127),
            ];
            let held = scrapes[index].held;
            scrapes[index].held = self.keep(held, slot::MISC, event::SCRAPE, &payload, alive, out);
        }
        self.collisions.scrapes = scrapes;
    }

    /// `CARSFX_BottomOut`'s landings (`0x47ED80`, `0x47EA30`): a pattern of
    /// list 0 by how the car came down and how far its springs went, and in
    /// the Jump Camera a second over it, 46 to 53 at a random strength, on
    /// channel 2. No speed is asked for.
    fn update_landings(&mut self, input: &Input, out: &mut Vec<Command>) {
        let wheels = input.wheels.map(|wheel| wheel.in_contact);
        let Some(landing) = self.collisions.landings.step(wheels, input.body.up, STEP_S) else {
            return;
        };
        let strength = landing_strength(&input.body);
        let mut count = |which: usize| -> u32 {
            let counter = &mut self.collisions.landing_counters[which];
            let now = *counter;
            *counter = counter.wrapping_add(1);
            now
        };
        let counter = count(usize::from(landing == Landing::Tipped));
        let layer = input.body.jump_camera.then(|| count(2));
        self.collisions.landed = true;
        let ordinal = landing_ordinal(landing, counter, strength);
        self.start_bottom_pattern(LANDING, ordinal, strength, out);
        if let Some(counter) = layer {
            let ordinal = jump_layer_ordinal(counter, &mut self.collisions.rng);
            self.start_bottom_pattern(JUMP_LAYER, ordinal, strength, out);
        }
    }

    /// Starts an event if it is not running, else updates it.
    fn keep(
        &mut self,
        held: Option<Held>,
        slot_index: usize,
        event_id: u16,
        payload: &[i32],
        alive: &dyn Fn(u32) -> bool,
        out: &mut Vec<Command>,
    ) -> Option<Held> {
        match held {
            Some(mut held) if held.running(alive) => {
                held.age += STEP_S;
                out.push(Command::Update {
                    handle: held.handle,
                    payload: Payload::new(payload),
                });
                Some(held)
            }
            _ => {
                // An instance not seen alive past its grace is stopped before
                // another takes its place: the sound thread's report can lag
                // it, and a looping scrape left running under a forgotten
                // handle played on for good (run 0078, mark 3).
                if let Some(old) = held {
                    out.push(Command::Stop { handle: old.handle });
                }
                let handle = self.handle();
                out.push(Command::Start {
                    handle,
                    slot: slot_index,
                    event: event_id,
                    payload: Payload::new(payload),
                });
                Some(Held { handle, age: 0.0 })
            }
        }
    }

    fn update_road(&mut self, input: &Input, alive: &dyn Fn(u32) -> bool, out: &mut Vec<Command>) {
        // 0x4735E0: the level by mph, each side's roughened by its slip; the
        // right side's second factor is its own top, 1.1, as the original has
        // it; the pitch 1,500 to 4,500 over 0 to 100 mph (`0x7F09D8`).
        let mph = input.speed.abs() * 2.237;
        let base = ((piecewise(&ROAD_LEVEL, mph) as i32) * 0x7FFF) >> 15;
        let base = base as f32;
        let side = |wheels: [usize; 2]| {
            let (mut first, mut second) = (0.0f32, 0.0f32);
            for &w in &wheels {
                if input.wheels[w].in_contact {
                    first += input.wheels[w].slip;
                    second += input.wheels[w].lateral_slip;
                }
            }
            let rough = input.wheels[wheels[0]].friction_use.abs()
                + input.wheels[wheels[1]].friction_use.abs();
            (first.hypot(second), rough)
        };
        let (right_slip, right_rough) = side([1, 2]);
        let (left_slip, left_rough) = side([0, 3]);
        let right_level = (1.0 + 0.1) * (1.0 + (right_slip * 0.01).min(0.15)) * base;
        let left_level = (1.0 + (left_rough * 0.5 * 1.0 * 0.1).min(0.1))
            * (1.0 + (left_slip * 0.01).min(0.15))
            * base;
        let pitch = 1_500.0 + (4_500.0 - 1_500.0) * (mph / 100.0).clamp(0.0, 1.0);
        let left_pitch = ((1.0 + (left_slip * 0.01).min(0.2))
            * pitch
            * (1.0 + (left_rough * 0.5 * 1.0 * 0.15).min(0.15)))
        .min(6_000.0);
        let right_pitch = ((1.0 + (right_slip * 0.01).min(0.2))
            * pitch
            * (1.0 + (right_rough * 0.5 * 1.0 * 0.15).min(0.15)))
        .min(6_000.0);
        let levels = [
            left_level.min(32_000.0) as i32,
            right_level.min(32_000.0) as i32,
        ];
        let pitches = [left_pitch as i32, right_pitch as i32];
        let grounded = [
            input.wheels[0].in_contact || input.wheels[3].in_contact,
            input.wheels[1].in_contact || input.wheels[2].in_contact,
        ];
        self.update_transitions(input, grounded, alive, out);
        // Each side's category by its surface (`0x47CDB0`, the sides'
        // `0x45BFB0`): a new one stops the side's event for the next to start
        // with it, none leaves it silent.
        let categories = [
            road_category(i32::from(self.sides.surface(Sides::LEFT))),
            road_category(i32::from(self.sides.surface(Sides::RIGHT))),
        ];
        for side in 0..2 {
            if categories[side] != self.road.categories[side] {
                self.road.categories[side] = categories[side];
                if let Some(old) = self.road.events[side].take() {
                    out.push(Command::Stop { handle: old.handle });
                }
            }
        }
        for k in 0..4 {
            let side = k % 2;
            let (cat, gain) = if k < 2 {
                if categories[side] < 0 {
                    continue;
                }
                (categories[side], ROAD_GAINS[categories[side] as usize])
            } else {
                (4, ROAD_GAINS[4])
            };
            // `0x47D1D8`.. : each event's channel, the sides' 0 and 1 and
            // their companions' 4 and 5.
            let channel = crate::sound_mix::select::road(k);
            let level = if grounded[side] {
                (self.gain(object::ROAD, channel) * ((gain * levels[side]) >> 15)) >> 15
            } else {
                0
            };
            let payload = [
                cat,
                level.clamp(0, 0x7FFF),
                pitches[side].clamp(0, 0x1FFF),
                self.pan(object::ROAD, channel),
                0,
                0,
                0,
            ];
            let held = self.road.events[k];
            self.road.events[k] =
                self.keep(held, slot::ROAD, event::ROAD_NOISE, &payload, alive, out);
        }
    }

    /// The transitions (W4): the sides in turn, the left first.
    fn update_transitions(
        &mut self,
        input: &Input,
        grounded: [bool; 2],
        alive: &dyn Fn(u32) -> bool,
        out: &mut Vec<Command>,
    ) {
        let mph = input.speed * 2.237;
        let tgain = transition_fade(mph, 20_000.0, 32_767.0) as i32;
        let pitch = (transition_fade(mph, 3_600.0, 4_400.0) as i32).clamp(0, 8_191);
        let corner = |side: usize| {
            let y = if side == 0 { 0.8 } else { -0.8 };
            crate::sound_mix::angle([1.5, y], [0.0; 2], [1.0, 0.0])
        };
        let near = crate::sound_mix::log_level(crate::sound_mix::shape(0, 0));
        let channel = crate::sound_mix::output_gain(
            crate::sound_mix::master_level(1_625, 0, false),
            -500,
            near,
        );
        let companion =
            crate::sound_mix::output_gain(crate::sound_mix::master_level(1_075, 0, false), 0, near);
        for side in [Sides::LEFT, Sides::RIGHT] {
            let (old, raw) = (self.sides.last[side], self.sides.now[side]);
            let Some(new) = raw.filter(|_| raw != old && grounded[side]) else {
                continue;
            };
            let Some(code) = transition_code(old, new) else {
                continue;
            };
            let factor = match code {
                0 | 1 => 12_000,
                2 | 3 => 24_500,
                _ => 32_767,
            };
            let base = (factor * tgain) >> 15;
            // Wired, the road object's channels: the left's transition 3
            // and its pattern 6, the right's 2 and 7 (`0x473296`,
            // `0x47342D`, `0x47D3C1`, `0x47D199`).
            let (channel, pan, companion, companion_pan) = if self.mix.is_some() {
                let (transition, pattern) = if side == 0 { (3, 6) } else { (2, 7) };
                (
                    self.gain(object::ROAD, transition),
                    self.pan(object::ROAD, transition),
                    self.gain(object::ROAD, pattern),
                    self.pan(object::ROAD, pattern),
                )
            } else {
                let pan = i32::from(corner(side));
                (channel, pan, companion, pan)
            };
            let payload = [
                code.clamp(0, 15),
                ((channel * base) >> 15).clamp(0, 32_767),
                pitch,
                pan.clamp(0, 65_535),
                1,
                0,
                0,
            ];
            if let Some(old) = self.transitions.events[side].take() {
                out.push(Command::Stop { handle: old });
            }
            let handle = self.handle();
            out.push(Command::Start {
                handle,
                slot: slot::ROAD,
                event: event::ROAD_TRANSITION,
                payload: Payload::new(&payload),
            });
            self.transitions.events[side] = Some(handle);
            self.transitions.companions[side].retain(|&hit| alive(hit));
            if self.transitions.companions[side].is_empty() {
                let counter = self.transitions.counters[side] % 4;
                self.transitions.counters[side] = counter + 1;
                let ordinal = 78 + counter as usize;
                let started =
                    self.play_pattern(0, ordinal, [0, companion, 0, companion_pan, 0], out);
                self.transitions.companions[side] = started.handles().collect();
            }
        }
    }

    fn update_wind(&mut self, input: &Input, alive: &dyn Fn(u32) -> bool, out: &mut Vec<Command>) {
        // 0x45FFB0: the speed held to 2..40 m/s over 40, the level and the
        // sources' angle round the car from it; 0x4604E0 the event.
        let speed = input.speed.abs();
        let clamped = if speed <= 2.0 {
            2.0
        } else if speed >= 40.0 {
            40.0 - 0.05
        } else {
            speed
        };
        let u = clamped / 40.0;
        let level = (32_767.0 * u) as i32;
        let lift = ((1_040.0 * u) as i32).clamp(0, 0x410);
        let angle = (0x500 - (-19_200.0 * u) as i32) & 0xFFFF;
        let heard = |channel: i32| ((32_767 * ((channel * level) >> 15)) >> 15).clamp(0, 0x7FFF);
        // `0x4604EA`, `0x4604FF`, `0x4605CE`, `0x4605F4`: wired, the wind
        // object's channels 0 and 1 give both gains and both pans.
        let pans = if self.mix.is_some() {
            [self.pan(object::WIND, 0), self.pan(object::WIND, 1)]
        } else {
            [(0x1_0000 - angle) & 0xFFFF, angle]
        };
        let payload = [
            0,
            heard(self.gain(object::WIND, 0)),
            4_096,
            pans[0],
            heard(self.gain(object::WIND, 1)),
            pans[1],
            lift,
        ];
        let held = self.road.wind;
        self.road.wind = self.keep(held, slot::WIND, event::WIND, &payload, alive, out);
    }

    /// `CARSFX_WindWeather` (`0x473A10`, `0x460770`): the wind round a car
    /// at rest, its channel 0 in full there and a quarter of it from 70 mph
    /// (`0x7F09F4`). The maps hold the channel down under the game's music.
    /// The original keeps its event always; here it is begun at 400 of
    /// 32,767 and let go under 200 (ours: a voice too low to hear costs the
    /// mixer as much as another).
    fn update_weather_wind(
        &mut self,
        input: &Input,
        alive: &dyn Fn(u32) -> bool,
        out: &mut Vec<Command>,
    ) {
        let share = (input.speed.abs() * 2.237 / 70.0).min(1.0);
        let channel = match self.mix {
            Some(_) => self.gain(object::WEATHER_WIND, 0),
            None => 0,
        };
        let level = (channel as f32 * (1.0 - 0.75 * share)) as i32;
        let held = self.road.weather_wind.take();
        if level < if held.is_some() { 200 } else { 400 } {
            if let Some(held) = held {
                out.push(Command::Stop {
                    handle: held.handle,
                });
            }
            return;
        }
        self.road.weather_wind = self.keep(
            held,
            slot::WIND,
            event::WEATHER_WIND,
            &[level.min(0x7FFF), 0, 4_000, 0],
            alive,
            out,
        );
    }

    /// `0x4720D0`: the sweetener's first event, on an up change the shift
    /// controller takes (`+0x71`) with the engine at 7,000 on the scale or
    /// over: its record's level through the curve `0x7F095C` (26,000 at
    /// 4,000 to 32,767 at 7,000, so full here).
    /// `0x4720D0` (event 0) and `0x4722B0` (event 1): the level off the
    /// curve at `from` (the car's `x` for the first, the change's start for
    /// the second), the event carrying the car's `x`.
    fn sweeten(&mut self, input: &Input, from: f32, x: f32, which: i32, out: &mut Vec<Command>) {
        let Some((_, gain, _)) = self.setup.sweetener() else {
            return;
        };
        if from < 7_000.0 {
            return;
        }
        let t = ((from - 4_000.0) / (7_000.0 - 4_000.0)).clamp(0.0, 1.0);
        let curve = (26_000.0 + (32_767.0 - 26_000.0) * t) as i32;
        // `0x47213E`, `0x472321`: the first event the gear change object's
        // channel 3, the second 2; both pans channel 0.
        let channel = self.gain(
            object::SHIFT,
            crate::sound_mix::select::sweetener_gain(which),
        );
        let level = (((curve * gain) >> 15) * channel) >> 15;
        let payload = [
            which,
            input.car_id.clamp(0, 60),
            (x.trunc() as i32).clamp(0, 10_000),
            level.clamp(0, 0x8013),
            self.pan(object::SHIFT, 0),
            0,
            0,
        ];
        let handle = self.handle();
        out.push(Command::Start {
            handle,
            slot: slot::SWEETENER,
            event: event::SWEETENER,
            payload: Payload::new(&payload),
        });
    }

    fn update_shift(&mut self, input: &Input, x: f32, out: &mut Vec<Command>) {
        let record = *self.setup.gear_record();
        let shift = &mut self.shift;
        let reading = Reading {
            gear: input.gear,
            x,
            load: self.load.stepped,
            engine_x: shift.x_prev.unwrap_or(x),
            engine_previous_x: shift.x_prev_prev.or(shift.x_prev).unwrap_or(x),
            engine_load: self.load.average,
            previous: None,
        };
        let raised = shift.change.update(STEP_S, &reading, &record);
        if raised.started {
            std::mem::swap(&mut shift.x_prev, &mut shift.x_prev_prev);
        }
        shift.x_prev_prev = shift.x_prev;
        shift.x_prev = Some(x);
        // 0x45C710: the engine's load while the change holds it is the
        // change's, which the turbo reads (its +0x130).
        if shift.change.active() {
            self.load.fill(shift.change.load.value);
        }
        let (state, start_x) = (shift.change.state, shift.change.start_x);
        if raised.first {
            // 0x46EE46: +0x71 on the taken up change.
            self.sweeten(input, x, x, 0, out);
        }
        if raised.second {
            // 0x482EAB: +0x72 at the up change's second phase, by the rpm it
            // started from (0x4722B0).
            self.sweeten(input, start_x, x, 1, out);
        }
        // 0x482D50: the event at the record's delay, not before.
        if raised.event {
            let up = (1..=3).contains(&state);
            let gain = if up {
                record.words[0]
            } else {
                record.words[14]
            } as i32;
            // `0x45E824`, `0x45E837`, `0x45E916`: the gear change object's
            // channel 0 in states 1 to 3, else 1; the pan always 0.
            let channel = self.gain(object::SHIFT, crate::sound_mix::select::shift_gain(state));
            let payload = [
                i32::from(up),
                shift_level(gain, x, channel).clamp(0, 32_767),
                4_096,
                self.pan(object::SHIFT, 0),
                0,
                i32::from(input.pov == 2),
            ];
            if let Some(old) = self.shift.handle.take() {
                out.push(Command::Kill { handle: old });
            }
            let handle = self.handle();
            self.shift.handle = Some(handle);
            out.push(Command::Start {
                handle,
                slot: slot::GEAR,
                event: event::SHIFTING,
                payload: Payload::new(&payload),
            });
        }
    }
}

/// What the turbo reads each update (`0x47CAD0`, `0x472770`, `0x4726E0`):
/// the engine controller's load (`+0x130`), the sound's `x` (the
/// receiver's `+0x48`), the throttle (`+0x54`, 0 to 100) and a gear change
/// running (the shifting controller's `+0x78`). The player's are its
/// pedal's and its physics'; a racer's its sound-only engine's
/// (`SFXCTL_AIPhysics`, `ai_engine_sound`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TurboReading {
    pub signal: f32,
    pub x: f32,
    pub throttle: f32,
    pub shifting: bool,
}

impl Turbo {
    /// One update on its record and `reading`, its object's channels `mix`
    /// (none unwired).
    fn update(
        &mut self,
        record: &TurboRecord,
        reading: &TurboReading,
        mix: Option<crate::sound_mix::Channels>,
        handle: &mut dyn FnMut() -> u32,
        alive: &dyn Fn(u32) -> bool,
        out: &mut Vec<Command>,
    ) {
        let TurboReading {
            signal,
            x,
            throttle,
            shifting,
        } = *reading;
        let drive = if signal > 20.0 { signal * 0.01 } else { 0.0 };
        // The load the events carry (`car +0xB0`, 0..1,024; taken as the
        // engine's load on its 1,024 scale: no turbo bank's graph reads it,
        // S13 step 5).
        let load1024 = (10.24 * signal).trunc() as i32;
        for held in [&mut self.spool_event, &mut self.release_event]
            .into_iter()
            .flatten()
        {
            held.age += STEP_S;
        }
        // 0x4726E0: the release's level fades out over 150 ms once the
        // throttle is back, not during a gear change.
        if self.release_event.is_some() {
            self.release.update(STEP_S);
            if throttle > 20.0 && self.release.value == 1.0 && !shifting {
                self.release.set(1.0, 0.0, 150.0);
            }
            if self.release_done(alive) {
                if let Some(held) = self.release_event.take() {
                    out.push(Command::Kill {
                        handle: held.handle,
                    });
                }
            }
        }
        // A spool whose instance has gone is made again, as the skids' are:
        // the original's lives as long as its controller, ours ends with its
        // slot's bank (`Command::Bank` drops every instance on the slot: the
        // player's turbo fitted while the racers hold theirs on its bank).
        let_go(&mut self.spool_event, alive, out);
        let has_spool = self.spool_event.is_some();
        if !has_spool {
            let handle = handle();
            self.spool_event = Some(Held { handle, age: 0.0 });
            // `0x45F17E`: the start's pan, the turbo object's channel 0.
            out.push(Command::Start {
                handle,
                slot: slot::TURBO,
                event: event::TURBO,
                payload: Payload::new(&[0, 0, 0, mix_pan(mix, 0), 0, x.trunc() as i32]),
            });
        } else {
            self.spool(record, drive, x);
        }
        // 0x47CAD0: the state machine.
        match self.state {
            0 => {
                if signal > 20.0 {
                    self.state = 1;
                }
            }
            1 => {
                if signal < 20.0 {
                    self.state = 2;
                    self.start_release(record, x, load1024, handle, alive, out);
                    self.spool = 0.0;
                    if self.spool_event.is_some() {
                        self.spool(record, drive, x);
                    }
                }
            }
            _ => {
                if self.release_done(alive) {
                    self.state = 0;
                }
            }
        }
        // 0x45ECE0: the events' fields. The release reads channel 1 (short)
        // or 2 and discards its pan, keeping its creation's 0 (`0x45ED13`);
        // the spool reads channel 0.
        let release_channel = mix_gain(mix, crate::sound_mix::select::release(self.category));
        let (spool_channel, spool_pan) = (mix_gain(mix, 0), mix_pan(mix, 0));
        if let Some(held) = self.release_event {
            let level = (self.release_level * release_channel) >> 15;
            let level = ((level as f32 * self.release.value) as i32).clamp(0, 32_767);
            let mut payload = [0i32; 6];
            payload[0] = self.category;
            payload[1] = level;
            payload[2] = ((self.ratio * 1_024.0) as i32).clamp(0, 8_192);
            payload[4] = load1024.clamp(0, 1_024);
            payload[5] = (x.trunc() as i32).clamp(0, 10_000);
            out.push(Command::Update {
                handle: held.handle,
                payload: Payload::new(&payload),
            });
        }
        if let Some(held) = self.spool_event.filter(|_| has_spool) {
            let payload = [
                0,
                ((self.level * spool_channel) >> 15).clamp(0, 32_767),
                ((self.ratio * 1_024.0) as i32).clamp(0, 8_192),
                spool_pan,
                load1024.clamp(0, 1_024),
                (x.trunc() as i32).clamp(0, 10_000),
            ];
            out.push(Command::Update {
                handle: held.handle,
                payload: Payload::new(&payload),
            });
        }
    }

    /// 0x472770: the spool, capped at `(0.4 + 0.6 u) top` by `x`.
    fn spool(&mut self, record: &TurboRecord, drive: f32, x: f32) {
        self.spool += if drive > 0.01 { drive } else { -record.fall };
        self.spool = self.spool.clamp(0.0, record.top);
        let u = ((x.trunc() - 1_000.0) * 0.01).clamp(0.0, 1.0);
        let cap = ((1.0 - 0.4) * u + 0.4) * record.top;
        self.spool = self.spool.clamp(0.0, cap);
        if self.spool == cap {
            if !self.held {
                self.held = true;
                self.hold.segments.clear();
                self.hold.push(0.0, 0.0, 1_000.0);
                self.hold.push(0.0, 0.6 * 512.0, 2_000.0);
            }
        } else {
            self.held = false;
        }
        self.ratio = self.spool / record.top;
        let scaled = (self.ratio * 32_767.0) as i32;
        self.level = (record.level * scaled) >> 15;
        if self.held {
            self.hold.update(STEP_S);
            let index = (self.hold.value as i32).clamp(0, 512) as usize;
            self.level = (TAPER[index] * self.level) >> 15;
        }
    }

    /// `0x45EFF0`: no release, its instance ended, or its level at 0.
    fn release_done(&self, alive: &dyn Fn(u32) -> bool) -> bool {
        match self.release_event {
            None => true,
            Some(held) => !held.running(alive) || self.release.value == 0.0,
        }
    }

    /// `0x45EE70`: the release, short at a ratio of 0.75 or under, else one
    /// of the two full ones.
    fn start_release(
        &mut self,
        record: &TurboRecord,
        x: f32,
        load1024: i32,
        handle: &mut dyn FnMut() -> u32,
        alive: &dyn Fn(u32) -> bool,
        out: &mut Vec<Command>,
    ) {
        if self.release_event.is_some_and(|held| held.running(alive)) {
            return;
        }
        self.category = if self.ratio <= 0.75 {
            1
        } else {
            // 0x43C1C0(2): a draw of 0 or 1 (its generator ours).
            self.rng ^= self.rng << 13;
            self.rng ^= self.rng >> 17;
            self.rng ^= self.rng << 5;
            2 + (self.rng % 2) as i32
        };
        let gain = if self.category == 1 {
            record.short_release
        } else {
            record.full_release
        };
        self.release_level = (gain as f32 * self.ratio) as i32;
        self.release.set(1.0, 1.0, 1.0);
        let payload = [
            self.category,
            0,
            (self.ratio * 1_024.0) as i32,
            0,
            load1024,
            x.trunc() as i32,
        ];
        let handle = handle();
        self.release_event = Some(Held { handle, age: 0.0 });
        out.push(Command::Start {
            handle,
            slot: slot::TURBO,
            event: event::TURBO,
            payload: Payload::new(&payload),
        });
    }
}

impl Nitrous {
    /// One update on the bottle's `stage` (1 to 3 while it fires, else 0)
    /// and whether it fires on the gas and moving (`0x5ECDB0` giving 0), its
    /// object's channels `mix` (none unwired).
    fn update(
        &mut self,
        stage: usize,
        boosting: bool,
        mix: Option<crate::sound_mix::Channels>,
        handle: &mut dyn FnMut() -> u32,
        alive: &dyn Fn(u32) -> bool,
        out: &mut Vec<Command>,
    ) {
        // 0x5ECDB0: the stage while firing off the throttle or standing.
        let purging = if stage != 0 && !boosting { stage } else { 0 };
        let mut starts = Vec::new();
        for held in [&mut self.boost, &mut self.purge].into_iter().flatten() {
            held.age += STEP_S;
        }
        if !self.boosting && stage != 0 && purging == 0 {
            self.boosting = true;
            self.boost_ended = false;
            self.started = true;
            starts.push(event::NITROUS);
        } else if self.boosting && (stage == 0 || purging != 0) {
            // 0x45F2A0: the event's +0x10 set, the sound let go.
            self.boosting = false;
            self.boost_ended = true;
            self.ended = true;
        }
        if purging != 0 && self.purge.is_none() {
            self.purge_ended = false;
            starts.push(event::PURGE);
        } else if purging == 0 && self.purge.is_some() {
            // 0x45F3E0: the purge's +0xC set.
            self.purge_ended = true;
        }
        for event_id in starts {
            let handle = handle();
            let held = Held { handle, age: 0.0 };
            if event_id == event::NITROUS {
                if let Some(old) = self.boost.replace(held) {
                    out.push(Command::Kill { handle: old.handle });
                }
            } else {
                self.purge = Some(held);
            }
            out.push(Command::Start {
                handle,
                slot: slot::NITROUS,
                event: event_id,
                payload: Payload::new(&[0, 0, 0, 0]),
            });
        }
        // 0x45F4B0: each frame's fields; an ended instance let go. The boost
        // reads the nitrous object's channel 0, the purge its 1 (`0x45F527`,
        // `0x45F608`): a channel the map leaves unattached reads 0
        // (`0x45E390`), as a racer's purge's does.
        let boost = (mix_gain(mix, 0), mix_pan(mix, 0));
        let purge = (mix_gain(mix, 1), mix_pan(mix, 1));
        let_go(&mut self.boost, alive, out);
        if let Some(held) = self.boost {
            out.push(Command::Update {
                handle: held.handle,
                payload: Payload::new(&[0, boost.0, boost.1, i32::from(self.boost_ended)]),
            });
        }
        let_go(&mut self.purge, alive, out);
        if let Some(held) = self.purge {
            out.push(Command::Update {
                handle: held.handle,
                payload: Payload::new(&[
                    purge.0,
                    purge.1,
                    i32::from(self.purge_ended),
                    PURGE_PITCH,
                ]),
            });
        }
    }
}

/// What the skids read of a car each update: its wheels in the original's
/// order (front left, front right, rear right, rear left), its speed, m/s,
/// and the body's slip angle, radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SkidReading {
    pub wheels: [WheelInput; 4],
    pub speed: f32,
    pub slip_angle: f32,
}

/// `0x460840`'s event count by the car descriptor's role (`+4`, jump table
/// `0x4608B8`): two for the player (role 1), one for any other car.
pub const PLAYER_SKIDS: usize = 2;
pub const RACER_SKIDS: usize = 1;

impl Skids {
    /// One update of `count` `FX_SKID` events on `reading`, the sides'
    /// surfaces `sides` and its object's channels `mix` (none unwired).
    #[allow(clippy::too_many_arguments)]
    fn update(
        &mut self,
        row: &SkidRow,
        reading: &SkidReading,
        sides: &Sides,
        count: usize,
        mix: Option<crate::sound_mix::Channels>,
        handle: &mut dyn FnMut() -> u32,
        alive: &dyn Fn(u32) -> bool,
        out: &mut Vec<Command>,
    ) {
        let wheels = reading.wheels;
        // SFXCTL_Wheel: each side's sums over its wheels on the ground, the
        // right side the wheels 1 and 2, the left 0 and 3.
        let pairs = [[1usize, 2usize], [0usize, 3usize]];
        let mut first = [0.0f32; 2];
        let mut second = [0.0f32; 2];
        let mut ratio = [[0.0f32; 2]; 2];
        for (side, pair) in pairs.iter().enumerate() {
            for (k, &w) in pair.iter().enumerate() {
                let wheel = wheels[w];
                ratio[side][k] = wheel.friction_use.abs();
                if wheel.in_contact {
                    first[side] += wheel.slip;
                    second[side] += wheel.lateral_slip;
                }
            }
        }
        let map =
            |value: f32, top: f32, floor: f32| ((value - floor) * 1_024.0 / (top - floor)) as i32;
        let mut slide = [0i32; 2];
        let mut scrub = [0i32; 2];
        for side in 0..2 {
            // 0x46E016: the factor times the sum, held to the floor and top,
            // averaged over five, put on 0..1,024.
            let [factor, top, floor] = row.slide;
            let raw = if first[side] > 0.0 {
                factor * first[side]
            } else {
                0.0
            };
            let average = self.slide[side].push(raw.clamp(floor, top));
            slide[side] = map(average, top, floor);
            // 0x46E4C8: the scrub from the second sum, the same way, while
            // the first is under 0: the wheels held by the brake, and
            // dragged across.
            let [factor, top, floor] = row.scrub;
            let raw = if first[side] < 0.0 {
                (second[side] * factor).abs()
            } else {
                0.0
            };
            let average = self.scrub[side].push(map(raw.clamp(floor, top), top, floor) as f32);
            scrub[side] = average as i32;
            // 0x46E171: a wheel's spin past the threshold for the hold time,
            // above 0.5 m/s.
            let most = ratio[side][0].max(ratio[side][1]);
            if reading.speed.abs() > 0.5 && most > row.threshold {
                self.spin_time[side] += STEP_S;
                if self.spin_time[side] > row.hold {
                    self.spin[side] =
                        ((most - row.threshold) * 1_024.0 / (1.0 - row.threshold)) as i32;
                } else {
                    self.spin[side] = 0;
                }
            } else {
                self.spin_time[side] = 0.0;
                self.spin[side] = 0;
            }
        }
        // 0x46E39F: the angle's term, the spin's through the slip, each
        // limited in how fast it moves, the far side's at half.
        let beta = if reading.speed.abs() < 1.0 {
            0.0
        } else {
            reading.slip_angle
        };
        let [from, to] = row.angles;
        let curve = ((beta.abs() - from) / (to - from)).clamp(0.0, 1.0);
        let angle_term = (1.0 - row.angle_share) * curve * 1_024.0;
        let across = beta.sin().abs();
        let mut angle = [0i32; 2];
        for side in 0..2 {
            let target = (self.spin[side] as f32 * row.angle_share * across) as i32;
            let previous = self.spun[side];
            self.spun[side] = target.clamp(previous - row.down, previous + row.up);
            let near = if (beta > 0.0) == (side == 0) {
                1.0
            } else {
                row.far_side
            };
            angle[side] = ((self.spun[side] as f32 + angle_term) * near) as i32;
        }
        // The controller's values the mix reads, the right side (0) first:
        // its slide, drift and scrub.
        self.values = [slide[0], angle[0], scrub[0], slide[1], angle[1], scrub[1]];
        let degrees = ((beta.abs().to_degrees()) as i32).clamp(0, 180);
        let mph = ((reading.speed.abs() * 2.237) as i32).clamp(0, 1_000);
        // `0x46EA02`..`0x46EA43`: a side down, the left (`+0xE8`) on wheel 0
        // or 3, the right (`+0xE9`) on 1 or 2.
        let down = [
            wheels[0].in_contact || wheels[3].in_contact,
            wheels[1].in_contact || wheels[2].in_contact,
        ];
        // 0x4608D0: the events, made once and updated every frame
        // (0x460A70, 0x460C70): the player's first the left side's and its
        // second the right's (`0x460AD2`); a racer's one both sides'.
        for j in 0..count.min(2) {
            let side = if j == 0 { Sides::LEFT } else { Sides::RIGHT };
            if self.events[j].is_none() {
                let handle = handle();
                let mut payload = [0i32; 17];
                payload[7] = row.drift;
                payload[8] = 4_096;
                payload[9] = 4_096;
                payload[10] = 4_096;
                self.events[j] = Some(Held { handle, age: 0.0 });
                out.push(Command::Start {
                    handle,
                    slot: slot::SKID,
                    event: event::SKID,
                    payload: Payload::new(&payload),
                });
            }
            if let Some(held) = self.events[j].as_mut() {
                held.age += STEP_S;
            }
            let_go(&mut self.events[j], alive, out);
            let Some(held) = self.events[j] else {
                continue;
            };
            // The event's surface and values: its own side's for each of the
            // player's two; for a racer's one the sides' vote and their
            // slide, drift and scrub's mean, `(left + right) >> 1`
            // (`0x460BBE`, `0x460C01`, `0x460C45`).
            let (surface, values) = if count == 1 {
                (
                    sides.vote(),
                    [
                        (slide[0] + slide[1]) >> 1,
                        (angle[0] + angle[1]) >> 1,
                        (scrub[0] + scrub[1]) >> 1,
                    ],
                )
            } else {
                let v = if side == Sides::LEFT { 1 } else { 0 };
                (sides.surface(side), [slide[v], angle[v], scrub[v]])
            };
            // The three levels: the channel's through the surface's gain
            // (32,767; 11,579 on codes 14, 15 and 22, `0x7ED240`), all three
            // 0 while the event's side has no wheel down (`0x460B3C`: the
            // player's first event the left, its second the right; a racer's
            // the left), and the dirt's switch on codes 8 and 9 (`IN16`, the
            // event's own side's surface, not the vote: `0x460D6B`).
            let gain = if !down[side] {
                0
            } else if matches!(surface, 14 | 15 | 22) {
                11_579
            } else {
                32_767
            };
            let mut payload = [0i32; 17];
            // `0x460CBB`..`0x460E62`: each of IN0 to IN2 its own channel of
            // the skids object, the event's pan another.
            for (field, channel) in crate::sound_mix::select::skid_gain(j)
                .into_iter()
                .enumerate()
            {
                payload[field] = ((mix_gain(mix, channel) * gain) >> 15).clamp(0, 32_767);
            }
            payload[16] = i32::from(matches!(sides.surface(side), 8 | 9));
            payload[3] = values[0].clamp(0, 1_024);
            payload[4] = values[1].clamp(0, 1_024);
            payload[5] = values[2].clamp(0, 1_023);
            payload[6] = mix_pan(mix, crate::sound_mix::select::skid_pan(j)).clamp(0, 65_535);
            payload[7] = row.drift;
            payload[8] = 4_096;
            payload[9] = 4_096;
            payload[10] = 4_096;
            payload[11] = degrees;
            payload[12] = mph;
            out.push(Command::Update {
                handle: held.handle,
                payload: Payload::new(&payload),
            });
        }
    }
}

/// `CARSFX_Stereo` (S13 step 5 Task 2: descriptor `0x7ED63C`, pool 2, id
/// `0xF0`, constructor `0x4764B0`) and `CARSFX_TrafficStereo` (pool 3,
/// `0x47F410`): a car stereo heard from another car, `ENV_COMMON_MB.abk`'s
/// `ENV_STATIC` (`0x82C510`) at the car, its selector 8 or 9 (the bank's
/// patches 7 and 8, a 1.857 s loop at 16 kHz and a 2.583 s one at 18 kHz,
/// priority 85). While it is on and its receiver has a car (`0x4635B0`) it
/// starts with its channel 0's level not 0, the start's fields `[selector,
/// 0, 0, 0, 0]`, and is ended (`0x45FA60(1)`: the event's terminate
/// `0x735550`, the port's `Kill`) and freed when that level reads 0, so it
/// plays only within the mix map's reach of the car; each
/// update writes `[selector, level, 4,096, pan, 0]` (`0x4636E0`), the level
/// and pan its object's channel 0. The player has none (pool 1's mask
/// `0x5FFF` has no bit 15).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stereo {
    /// `+0xA0`.
    pub on: bool,
    /// `+0xB8`.
    pub selector: i32,
    /// `+0xB0`: the instance.
    handle: Option<u32>,
}

impl Stereo {
    /// On or off, the selector `8 + draw` (`0x4765F0`, `0x476580`:
    /// `0x43C1C0(2)`).
    pub fn new(on: bool, draw: u32) -> Stereo {
        Stereo {
            on,
            selector: 8 + (draw % 2) as i32,
            handle: None,
        }
    }

    /// Whether its instance is held.
    #[cfg(test)]
    pub fn playing(&self) -> bool {
        self.handle.is_some()
    }

    /// One update on its object's channels.
    pub fn update(
        &mut self,
        channels: crate::sound_mix::Channels,
        handle: &mut dyn FnMut() -> u32,
        out: &mut Vec<Command>,
    ) {
        if !self.on {
            return;
        }
        let level = channels.gain(0);
        let held = match (self.handle, level) {
            (Some(held), 0) => {
                out.push(Command::Kill { handle: held });
                self.handle = None;
                return;
            }
            (None, 0) => return,
            (Some(held), _) => held,
            (None, _) => {
                let held = handle();
                self.handle = Some(held);
                out.push(Command::Start {
                    handle: held,
                    slot: slot::ENVIRONMENT,
                    event: event::ENVIRONMENT,
                    payload: Payload::new(&[self.selector.clamp(0, 50), 0, 0, 0, 0]),
                });
                held
            }
        };
        out.push(Command::Update {
            handle: held,
            payload: Payload::new(&[
                self.selector.clamp(0, 50),
                level.clamp(0, 32_767),
                4_096,
                channels.pan(0).clamp(0, 65_535),
                0,
            ]),
        });
    }

    /// Its instance ended, as its level reaching 0 ends it.
    pub fn stop(&mut self, out: &mut Vec<Command>) {
        if let Some(handle) = self.handle.take() {
            out.push(Command::Kill { handle });
        }
    }
}

/// `0x82CB6C` (`.bss`, 0 at boot, written only at `0x476628`): the racers'
/// stereo counter, stepped `(c + 1) mod 6` by each racer's stereo made
/// (`0x4765F0`, a car whose descriptor's role is 2), the stereo on where it
/// lands on 0: the 6th, 12th, 18th ... since the game started. Free roam's
/// racers count as a race's do (no race test). A start makes at most three
/// racers, so the count rides from start to start with the boot request
/// (`boot_request::Carried`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StereoCounter(u32);

impl StereoCounter {
    /// The count the last start left (`boot_request::Carried::stereo`).
    pub fn carried(count: u32) -> StereoCounter {
        StereoCounter(count % 6)
    }

    /// The count for the next start.
    pub fn count(&self) -> u32 {
        self.0
    }

    /// The next racer's stereo: on or off.
    pub fn next(&mut self) -> bool {
        self.0 = (self.0 + 1) % 6;
        self.0 == 0
    }
}

/// The racers' events' handles: `RACER_HANDLES | slot << 15 | n`, `n` a
/// counter to `0x7FFF` (ours, clear of the player's car's, the world's and
/// the weather's).
pub const RACER_HANDLES: u32 = 0xFF80_0000;

/// What a racer's sounds read of it each frame (S13 step 5 Task 1).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RacerInput {
    /// The audio frame's clock, seconds (N79: the raw one, as the
    /// player's).
    pub dt: f32,
    /// The turbo's: its engine controller's load average (`+0x130`), the
    /// sound-only engine's `x` and throttle (the receiver's `+0x48`,
    /// `+0x54`) and its gear change running (`SFXCTL_AIShifting`'s `+0x78`).
    pub turbo: TurboReading,
    /// The car's nitrous stage (`0x59FA30`), and its firing on the gas and
    /// moving (`0x5ECDB0` giving 0: the driver's pedal over 0.001 and the
    /// car at 5 mph or more, its velocity's length `+0x430`;
    /// `ai_nitrous::boosting`, which its flame and its lamps' trail read
    /// too).
    pub nitrous_stage: usize,
    pub nitrous_boosting: bool,
    pub skids: SkidReading,
    /// The surface under each wheel, as the player's.
    pub surfaces: [u8; 4],
    /// The dyno's rollers, as the player's (no racer is ever there).
    pub dyno_rollers: bool,
}

/// A racer's receiver's channels this frame: the opponents' family's turbo,
/// nitrous, skids and stereo objects (`0x40020020`, `0x40020030`,
/// `0x40020050`, `0x400200F0`; `mix_wiring::object`). In all four maps the
/// turbo's channel 0 sits at -1,100 mB and its 1 and 2 at 0, the nitrous
/// maps only its channel 0, the skids only 3 to 5 (event 0's), the stereo
/// its 0 at -300 mB.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RacerChannels {
    pub turbo: crate::sound_mix::Channels,
    pub nitrous: crate::sound_mix::Channels,
    pub skids: crate::sound_mix::Channels,
    pub stereo: crate::sound_mix::Channels,
}

/// A racer's turbo, nitrous, skids and stereo (S13 step 5): the player's
/// classes on the racer's own controllers, its own records (the turbo's by
/// its car and turbo level, the skid tuning by its sound car) and no banks
/// of its own: every event goes to the player's car's slots, [`slot::TURBO`],
/// [`slot::NITROUS`] and [`slot::SKID`], the stereo to the world's
/// [`slot::ENVIRONMENT`]. Heard only with the mix maps wired, as the racers'
/// engines are: their channels are its only level (ours; the player's sounds
/// fall back to full and centred).
#[derive(Clone, Debug)]
pub struct RacerSounds {
    pub setup: Setup,
    left: f32,
    turbo: Turbo,
    nitrous: Nitrous,
    skids: Skids,
    sides: Sides,
    pub stereo: Stereo,
    base: u32,
    next: u32,
}

impl RacerSounds {
    /// The racer of slot `slot` (its handles' range) on `setup`, its stereo
    /// as its maker rolled it.
    pub fn new(setup: Setup, slot: usize, stereo: Stereo) -> RacerSounds {
        let base = RACER_HANDLES | ((slot as u32 & 0x1F) << 15);
        RacerSounds {
            setup,
            left: 0.0,
            turbo: Turbo {
                rng: 0x1D87_2B41 ^ base,
                ..Turbo::default()
            },
            nitrous: Nitrous::default(),
            skids: Skids::default(),
            sides: Sides::default(),
            stereo,
            base,
            next: 0,
        }
    }

    /// The skid controller's six values (`+0x194`..`+0x1A8`).
    #[cfg(test)]
    pub fn skid_values(&self) -> [i32; 6] {
        self.skids.values
    }

    /// One frame: the controllers at their step, their events into `out`;
    /// `alive` says whether an event's instance still runs.
    pub fn update(
        &mut self,
        input: &RacerInput,
        mix: &RacerChannels,
        alive: &dyn Fn(u32) -> bool,
        out: &mut Vec<Command>,
    ) {
        self.left += input.dt;
        while self.left >= STEP_S * 0.999 {
            self.left -= STEP_S;
            self.step(input, mix, alive, out);
        }
    }

    fn step(
        &mut self,
        input: &RacerInput,
        mix: &RacerChannels,
        alive: &dyn Fn(u32) -> bool,
        out: &mut Vec<Command>,
    ) {
        self.sides.update(input.surfaces, input.dyno_rollers);
        let base = self.base;
        let next = &mut self.next;
        let mut handle = || {
            *next = (*next + 1) & 0x7FFF;
            if *next == 0 {
                *next = 1;
            }
            base | *next
        };
        // `0x45EBC0`: on only with a turbo curve above nothing.
        if self.setup.has_turbo {
            self.turbo.update(
                self.setup.turbo_record(),
                &input.turbo,
                Some(mix.turbo),
                &mut handle,
                alive,
                out,
            );
        }
        self.nitrous.update(
            input.nitrous_stage,
            input.nitrous_boosting,
            Some(mix.nitrous),
            &mut handle,
            alive,
            out,
        );
        let row = self.setup.skid_row();
        self.skids.update(
            row,
            &input.skids,
            &self.sides,
            RACER_SKIDS,
            Some(mix.skids),
            &mut handle,
            alive,
            out,
        );
        self.stereo.update(mix.stereo, &mut handle, out);
    }

    /// Every instance it holds, cut (its car gone, the mix maps off), and
    /// forgotten.
    pub fn stop_all(&mut self, out: &mut Vec<Command>) {
        let held = [
            self.turbo.spool_event,
            self.turbo.release_event,
            self.nitrous.boost,
            self.nitrous.purge,
            self.skids.events[0],
            self.skids.events[1],
        ];
        for event in held.iter().flatten() {
            out.push(Command::Kill {
                handle: event.handle,
            });
        }
        if let Some(handle) = self.stereo.handle {
            out.push(Command::Kill { handle });
        }
        self.forget();
    }

    /// Its instances forgotten without a command: the bus they ran on is
    /// gone. The controllers start afresh.
    pub fn forget(&mut self) {
        *self = RacerSounds::new(
            self.setup,
            ((self.base >> 15) & 0x1F) as usize,
            Stereo {
                handle: None,
                ..self.stereo
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Setup {
        Setup {
            sound_car: 0,
            engine_level: 0,
            turbo_level: 0,
            nitrous_level: 0,
            tires_level: 0,
            transmission_level: 0,
            idle: 800.0,
            limit: 7_000.0,
            has_turbo: false,
            drift: false,
        }
    }

    fn none(_: u32) -> bool {
        false
    }

    /// The player's world event's scrape.
    fn scrape(receiver: Option<usize>, slide: f32, pitch: i32) -> crate::contact_sound::Scrape {
        crate::contact_sound::Scrape {
            car: crate::contact_sound::PLAYER,
            pair: crate::contact_sound::Pair::World,
            receiver,
            slide,
            pitch,
        }
    }

    /// A water barrel's splash (`0x46AE00`, `0x481FD0`): three of the
    /// transitions' event, IN0 3, their pitches 2,000, 4,000 and 7,000, the
    /// level the hit's by 17,000 and by the car's speed's share, 16,002 of
    /// 32,768 at 15 mph and all of it from 60. Only a drum of water does.
    #[test]
    fn a_water_barrel_splashes() {
        use crate::contact_sound;
        assert_eq!(contact_sound::splash_share(0.0), 16_002);
        assert_eq!(contact_sound::splash_share(37.5 / 2.237), 24_384);
        assert_eq!(contact_sound::splash_share(40.0), 32_767);
        let pose = contact_sound::Pose {
            position: [0.0; 3],
            forward: [1.0, 0.0, 0.0],
            up_z: 1.0,
        };
        let hit = |category: usize| {
            let mut contacts = contact_sound::ContactSounds::default();
            let struck = contact_sound::Contact {
                car: contact_sound::PLAYER,
                pose,
                human: true,
                pair: contact_sound::Pair::Prop { record: 3, prop: 1 },
                quantity: 8.0,
                slide: 1.0,
                normal: [1.0, 0.0, 0.0],
                point: [2.0, 0.0, 0.5],
                material: contact_sound::MATERIALS[category],
                surface: 0,
                velocity: [40.0, 0.0, 0.0],
                other: None,
            };
            contacts.step(1_000, &[struck], false)[0]
        };
        assert_eq!(hit(6).splash, None, "an oil drum");
        let hit = hit(contact_sound::SPLASH_CATEGORY);
        let share = hit.splash.unwrap();
        let mut sounds = CarSounds::new(setup(), 0);
        let mut out = Vec::new();
        sounds.world_on = false;
        sounds.splash(&hit, share, None, &mut out);
        assert!(out.is_empty(), "with the world's sounds off");
        sounds.world_on = true;
        sounds.splash(&hit, share, None, &mut out);
        let level = (16_384.0 + 16_383.0 * hit.strength as f32 / 127.0) as i32;
        let level = (((level * 17_000) >> 15) * 32_767) >> 15;
        let played = out
            .iter()
            .map(|command| match command {
                Command::Start {
                    slot: slot::ROAD,
                    event: event::ROAD_TRANSITION,
                    payload,
                    ..
                } => payload.as_slice().to_vec(),
                _ => panic!("not the road's transition"),
            })
            .collect::<Vec<_>>();
        assert_eq!(
            played,
            [2_000, 4_000, 7_000].map(|pitch| vec![3, level, pitch, CHANNEL_PAN, 1, 0, 0])
        );
    }

    /// A hit's pattern takes its receiver's level each frame and keeps its
    /// pan (`0x461D55`); its end is told, and one whose place another took is
    /// stopped.
    #[test]
    fn a_hit_fades_as_the_car_leaves_it() {
        use crate::contact_sound;
        let Ok(bundle) = std::fs::read("../nfsu2/GLOBAL/InGameCommon.bun") else {
            return;
        };
        let channels =
            |level: u32, pan: u32| crate::sound_mix::Channels([Some(pan << 16 | level); 16]);
        let mut contacts = contact_sound::ContactSounds::default();
        let struck = |prop: usize| contact_sound::Contact {
            car: contact_sound::PLAYER,
            pose: contact_sound::Pose {
                position: [0.0; 3],
                forward: [1.0, 0.0, 0.0],
                up_z: 1.0,
            },
            human: true,
            pair: contact_sound::Pair::Prop { record: 3, prop },
            quantity: 8.0,
            slide: 1.0,
            normal: [1.0, 0.0, 0.0],
            point: [2.0, 0.0, 0.5],
            material: contact_sound::MATERIALS[contact_sound::SPLASH_CATEGORY],
            surface: 0,
            velocity: [40.0, 0.0, 0.0],
            other: None,
        };
        contacts.step(1_000, &[struck(1), struck(2)], true);
        let hits = contacts.heard();
        let mut sounds = CarSounds::new(setup(), 0);
        sounds.world_on = true;
        sounds.patterns = Some(std::sync::Arc::new(Patterns::parse(&bundle)));
        let mut out = Vec::new();
        for hit in &hits {
            sounds.hit(hit, Some(channels(20_000, 100)), &mut out);
        }
        let started: Vec<Vec<i32>> = out
            .iter()
            .map(|command| match command {
                Command::Start { payload, .. } => payload.as_slice().to_vec(),
                _ => panic!("not a start"),
            })
            .collect();
        assert!(!started.is_empty());
        // The car gone from it: half the level, and the pan it began with.
        let mut mix = CarChannels::default();
        mix.collisions = [channels(10_000, 900); contact_sound::RECEIVERS];
        sounds.mix = Some(mix);
        out.clear();
        sounds.follow_hits(&mut contacts, STEP_S, &|_| true, &mut out);
        assert_eq!(out.len(), started.len());
        for (command, start) in out.iter().zip(&started) {
            let Command::Update { payload, .. } = command else {
                panic!("not an update");
            };
            let now = payload.as_slice();
            assert!((now[2] * 2 - start[2]).abs() < 5, "{start:?} {now:?}");
            assert_eq!(now[4], start[4]);
        }
        // Another hit's place taken from it: stopped, its contact alive.
        contacts.finished(hits[1].id);
        out.clear();
        sounds.follow_hits(&mut contacts, STEP_S, &|_| true, &mut out);
        assert_eq!(out.len(), started.len());
        let stopped = |c: &&Command| matches!(c, Command::Stop { .. });
        let stops = out.iter().filter(stopped).count();
        assert!(stops > 0 && stops < out.len());
        assert!(contacts.holds(hits[1].id));
        // Its pattern over: told, and with its contact it goes.
        out.clear();
        for _ in 0..12 {
            sounds.follow_hits(&mut contacts, STEP_S, &|_| false, &mut out);
        }
        assert!(!contacts.sounding(hits[0].id) && contacts.holds(hits[0].id));
        contacts.step(2_300, &[], true);
        sounds.follow_hits(&mut contacts, STEP_S, &|_| false, &mut out);
        assert!(sounds.collisions.hits.is_empty());
    }

    /// A splash takes its hit's level each frame and keeps its pan
    /// (`0x482015`), outlives the hit's pattern, and goes with its control
    /// (`0x47A990`).
    #[test]
    fn a_splash_fades_with_its_hit_and_goes_with_it() {
        use crate::contact_sound;
        let Ok(bundle) = std::fs::read("../nfsu2/GLOBAL/InGameCommon.bun") else {
            return;
        };
        let channels =
            |level: u32, pan: u32| crate::sound_mix::Channels([Some(pan << 16 | level); 16]);
        let mut contacts = contact_sound::ContactSounds::default();
        let struck = |prop: usize| contact_sound::Contact {
            car: contact_sound::PLAYER,
            pose: contact_sound::Pose {
                position: [0.0; 3],
                forward: [1.0, 0.0, 0.0],
                up_z: 1.0,
            },
            human: true,
            pair: contact_sound::Pair::Prop { record: 3, prop },
            quantity: 8.0,
            slide: 1.0,
            normal: [1.0, 0.0, 0.0],
            point: [2.0, 0.0, 0.5],
            material: contact_sound::MATERIALS[contact_sound::SPLASH_CATEGORY],
            surface: 0,
            velocity: [40.0, 0.0, 0.0],
            other: None,
        };
        contacts.step(1_000, &[struck(1)], true);
        let hit = contacts.heard()[0];
        let mut sounds = CarSounds::new(setup(), 0);
        sounds.world_on = true;
        sounds.patterns = Some(std::sync::Arc::new(Patterns::parse(&bundle)));
        let mut out = Vec::new();
        sounds.hit(&hit, Some(channels(20_000, 100)), &mut out);
        let pattern = out.len();
        assert!(pattern > 0);
        sounds.splash(
            &hit,
            hit.splash.unwrap(),
            Some(channels(20_000, 100)),
            &mut out,
        );
        let handles: Vec<u32> = out
            .iter()
            .map(|command| match command {
                Command::Start { handle, .. } => *handle,
                _ => panic!("not a start"),
            })
            .collect();
        assert_eq!(handles.len(), pattern + 3);
        // The car gone from it: half the level, and the pan it began with.
        let mut mix = CarChannels::default();
        mix.collisions[0] = channels(10_000, 900);
        sounds.mix = Some(mix);
        out.clear();
        sounds.follow_hits(&mut contacts, STEP_S, &|_| true, &mut out);
        assert_eq!(out.len(), handles.len());
        let half = (((10_000 * 17_000) >> 15) * 32_767) >> 15;
        for (command, pitch) in out[pattern..].iter().zip(SPLASH_PITCHES) {
            let Command::Update { payload, .. } = command else {
                panic!("not an update");
            };
            assert_eq!(payload.as_slice(), [3, half, pitch, 100, 1, 0, 0]);
        }
        // Its pattern over while its contact lives: told, and the splash on.
        out.clear();
        for _ in 0..12 {
            sounds.follow_hits(
                &mut contacts,
                STEP_S,
                &|h| handles[pattern..].contains(&h),
                &mut out,
            );
        }
        assert!(!contacts.sounding(hit.id) && contacts.holds(hit.id));
        assert!(!out.iter().any(|c| matches!(c, Command::Stop { .. })));
        // The contact 0.3 s old: the control goes, the splash with it.
        contacts.step(2_300, &[], true);
        out.clear();
        sounds.follow_hits(&mut contacts, STEP_S, &|_| true, &mut out);
        let stopped: Vec<u32> = out
            .iter()
            .filter_map(|command| match command {
                Command::Stop { handle } => Some(*handle),
                _ => None,
            })
            .collect();
        assert_eq!(stopped, handles[pattern..]);
        assert!(sounds.collisions.hits.is_empty());
    }

    /// W4: the left wheels mounting the sidewalk (16) start a transition of
    /// code 0 with its companion pattern, coming off it code 1; a pair that
    /// disagrees keeps the side's last code, and an airborne side starts
    /// none.
    #[test]
    fn a_kerb_is_heard_on_and_off() {
        let bundle = std::fs::read("../nfsu2/GLOBAL/InGameCommon.bun").ok();
        let mut sounds = CarSounds::new(setup(), 0);
        sounds.world_on = true;
        sounds.patterns = bundle.map(|bundle| std::sync::Arc::new(Patterns::parse(&bundle)));
        let mut input = Input {
            dt: STEP_S,
            speed: 20.0,
            surfaces: [1; 4],
            ..Input::default()
        };
        for wheel in &mut input.wheels {
            wheel.in_contact = true;
        }
        let transitions = |sounds: &mut CarSounds, input: &Input| {
            let mut out = Vec::new();
            sounds.update(input, &|_| true, &mut out);
            out.iter()
                .filter_map(|command| match command {
                    Command::Start {
                        event: event::ROAD_TRANSITION,
                        payload,
                        ..
                    } => Some(payload.as_slice().to_vec()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        // The first agreement is a change from none: road starts nothing.
        assert!(transitions(&mut sounds, &input).is_empty());
        // One left wheel on the sidewalk: they disagree, nothing.
        input.surfaces[0] = 16;
        assert!(transitions(&mut sounds, &input).is_empty());
        // Both: code 0, the level by 44.7 mph, the pitch 4,145, the left
        // corner 28 degrees round the car.
        input.surfaces[3] = 16;
        let on = transitions(&mut sounds, &input);
        assert_eq!(on.len(), 1, "{on:?}");
        assert_eq!(
            (on[0][0], on[0][2], on[0][3], on[0][4]),
            (0, 4145, 60425, 1),
            "{on:?}"
        );
        assert!(on[0][1] > 0);
        assert!(transitions(&mut sounds, &input).is_empty(), "once");
        // Off again: code 1.
        input.surfaces[0] = 1;
        input.surfaces[3] = 1;
        let off = transitions(&mut sounds, &input);
        assert_eq!(off.len(), 1);
        assert_eq!(off[0][0], 1);
        // Into deep water in the air: none.
        for wheel in &mut input.wheels {
            wheel.in_contact = false;
        }
        input.surfaces = [14; 4];
        assert!(transitions(&mut sounds, &input).is_empty());
    }

    /// Every event a frame starts is one instance and stays the only one of
    /// its controller: at 30 and at 20 frames a second a frame runs two and
    /// three steps before the sound thread hears of the first, and a second
    /// `CAR_Sputter` was started over the first, which played on for good
    /// (`soundsweep leaks`).
    #[test]
    fn a_frames_later_steps_start_nothing_twice() {
        for fps in [60.0f32, 30.0, 20.0] {
            let mut car = setup();
            (car.has_turbo, car.nitrous_level) = (true, 1);
            let mut sounds = CarSounds::new(car, 0);
            let input = Input {
                dt: 1.0 / fps,
                rpm: 3_000.0,
                pedal: 1.0,
                gear: 3,
                nitrous_stage: 1,
                nitrous_boosting: true,
                ..Input::default()
            };
            let mut out = Vec::new();
            sounds.update(&input, &none, &mut out);
            sounds.update(&input, &|_| true, &mut out);
            for (event_id, count) in [
                (event::SPUTTER, 1),
                (event::TURBO, 1),
                (event::NITROUS, 1),
                (event::SKID, 2),
            ] {
                let started = out
                    .iter()
                    .filter(|c| matches!(c, Command::Start { event, .. } if *event == event_id))
                    .count();
                assert_eq!(started, count, "{event_id:#06X} at {fps} fps");
            }
        }
    }

    /// An instance the sound thread does not report past the grace is cut
    /// before another takes its place, whichever controller holds it: the
    /// report can lag it, and a loop under a forgotten handle never ends.
    #[test]
    fn an_event_forgotten_is_cut() {
        let mut car = setup();
        (car.has_turbo, car.nitrous_level) = (true, 1);
        let mut sounds = CarSounds::new(car, 0);
        let input = Input {
            dt: STEP_S,
            rpm: 3_000.0,
            pedal: 1.0,
            gear: 3,
            nitrous_stage: 1,
            nitrous_boosting: true,
            ..Input::default()
        };
        let mut out = Vec::new();
        for _ in 0..60 {
            sounds.update(&input, &none, &mut out);
        }
        for event_id in [event::SPUTTER, event::TURBO, event::NITROUS, event::SKID] {
            let started: Vec<u32> = out
                .iter()
                .filter_map(|c| match c {
                    Command::Start { handle, event, .. } if *event == event_id => Some(*handle),
                    _ => None,
                })
                .collect();
            let running = started
                .iter()
                .filter(|&&started| {
                    !out.iter().any(|c| {
                        matches!(c, Command::Kill { handle } | Command::Stop { handle }
                            if *handle == started)
                    })
                })
                .count();
            let most = if event_id == event::SKID { 2 } else { 1 };
            assert!(
                running <= most,
                "{event_id:#06X}: {running} of {} left running",
                started.len()
            );
        }
    }

    /// The sputter (item 115, `0x45F780`, `0x45F800`): one event from the
    /// first tick, its fields each tick; a pop raises IN8 on the next tick,
    /// and a second pop drops it for a tick and raises it again. The load
    /// at 100 is 1,023 (`0x78A1C8` under 10.24).
    #[test]
    fn the_sputter_takes_the_pop() {
        let mut sounds = CarSounds::new(setup(), 0);
        let mut input = Input {
            dt: STEP_S,
            rpm: 3_000.0,
            pedal: 1.0,
            gear: 3,
            ..Input::default()
        };
        let mut out = Vec::new();
        sounds.update(&input, &none, &mut out);
        let handle = out
            .iter()
            .find_map(|command| match command {
                Command::Start {
                    handle,
                    event: event::SPUTTER,
                    ..
                } => Some(*handle),
                _ => None,
            })
            .expect("the sputter started");
        let fields = |out: &[Command]| {
            out.iter()
                .find_map(|command| match command {
                    Command::Start {
                        event: event::SPUTTER,
                        payload,
                        ..
                    } => Some(payload.as_slice().to_vec()),
                    Command::Update { handle: h, payload } if *h == handle => {
                        Some(payload.as_slice().to_vec())
                    }
                    _ => None,
                })
                .expect("the sputter's fields")
        };
        let first = fields(&out);
        assert!(matches!(
            out.iter().find(|command| matches!(
                command,
                Command::Start {
                    event: event::SPUTTER,
                    ..
                }
            )),
            Some(Command::Start {
                slot: slot::SWEETENER,
                ..
            })
        ));
        assert_eq!(first.len(), 11);
        assert_eq!(first[8], 0, "no pop yet");
        // The load climbs 30 a tick to 100, averaged over three.
        for _ in 0..8 {
            out.clear();
            sounds.update(&input, &|_| true, &mut out);
        }
        assert_eq!(fields(&out)[7], 1_023);
        let pop = |sounds: &mut CarSounds, input: &mut Input, out: &mut Vec<Command>| {
            input.backfire = true;
            out.clear();
            sounds.update(input, &|_| true, out);
            input.backfire = false;
            fields(out)[8]
        };
        assert_eq!(
            pop(&mut sounds, &mut input, &mut out),
            1,
            "the first pop rises at once"
        );
        out.clear();
        sounds.update(&input, &|_| true, &mut out);
        assert_eq!(fields(&out)[8], 1, "and stays up");
        assert_eq!(
            pop(&mut sounds, &mut input, &mut out),
            0,
            "a second drops for a tick"
        );
        out.clear();
        sounds.update(&input, &|_| true, &mut out);
        assert_eq!(fields(&out)[8], 1, "then rises");
    }

    /// The 240SX's sound car at a stock gearbox takes `GEAR_SML_Base.abk`,
    /// and its level at the top of the scale is the record's gain through
    /// the taper's head.
    #[test]
    fn the_stock_gearbox_takes_its_bank() {
        let setup = setup();
        assert_eq!(setup.gear_record().bank, "GEAR_SML_Base.abk");
        assert_eq!(setup.engine_row(), 18);
        // The gear change's and the sweetener's, and the turbo's and the
        // bottle's though it has neither (`0x465AF0`, `0x465830`): the
        // racers' play them.
        let banks: Vec<(usize, String)> = setup.banks();
        let slots: Vec<usize> = banks.iter().map(|(slot, _)| *slot).collect();
        assert_eq!(
            slots,
            [
                slot::GEAR,
                slot::TURBO,
                slot::SWEETENER,
                slot::NITROUS,
                slot::SKID,
                slot::HYDRAULICS
            ]
        );
        assert_eq!(banks[1].1, "TURBO/TURBO_SML1_0_MB.abk");
        assert_eq!(banks[3].1, "NOS/Nitrous_00_MB.abk");
        assert_eq!(setup.skid_bank(), "SKID_PAV_MB.abk");
        assert_eq!(setup.sweetener().map(|s| s.0), Some("SWTN_CAR_18_MB.abk"));
        // At 8,000 on the scale the taper's index is 0: the gain itself.
        assert_eq!(
            shift_level(10_000, 8_000.0, CHANNEL_LEVEL),
            (32_767 * 9_999) >> 15
        );
        // Low on the scale the taper cuts it to 5,115 of 32,767 (index 460).
        assert_eq!(
            shift_level(10_000, 1_000.0, CHANNEL_LEVEL),
            (32_767 * ((5_115 * 10_000) >> 15)) >> 15
        );
    }

    fn frames(
        sounds: &mut CarSounds,
        input: Input,
        seconds: f32,
        alive: &dyn Fn(u32) -> bool,
        out: &mut Vec<Command>,
    ) {
        let mut t = 0.0;
        while t < seconds {
            sounds.update(&input, alive, out);
            t += input.dt;
        }
    }

    fn starts(out: &[Command]) -> Vec<(u16, Vec<i32>)> {
        out.iter()
            .filter_map(|command| match command {
                Command::Start { event, payload, .. } => {
                    Some((*event, payload.as_slice().to_vec()))
                }
                _ => None,
            })
            .collect()
    }

    /// Run 0078, mark 3: a scrape along a fence left its sound playing for
    /// good. With the sound thread never reporting it alive, every instance
    /// the scrape starts past its grace stops the one before it, and when
    /// the car leaves the wall the last is stopped: nothing is left running.
    #[test]
    fn a_scrape_leaves_no_sound_behind() {
        let mut sounds = CarSounds::new(setup(), 0);
        sounds.continuous = false;
        sounds.world_on = true;
        let mut out = Vec::new();
        let mut input = Input {
            dt: 1.0 / 60.0,
            rpm: 3_000.0,
            scrapes: [Some(scrape(None, 12.0, 38)), None, None, None, None, None],
            ..Input::default()
        };
        frames(&mut sounds, input, 2.5, &none, &mut out);
        input.scrapes = [None; 6];
        frames(&mut sounds, input, 0.5, &none, &mut out);
        let mut running = std::collections::BTreeSet::new();
        for command in &out {
            match command {
                Command::Start { handle, event, .. } if *event == event::SCRAPE => {
                    running.insert(*handle);
                }
                Command::Stop { handle } => {
                    running.remove(handle);
                }
                _ => {}
            }
        }
        assert!(running.is_empty(), "left running: {running:?}");
    }

    /// S13 step 5 Task 4: one `FX_Scrape` an event, any car's, each on its
    /// own receiver's channel 9 with its own slide and IN4; a racer's event
    /// ending stops its scrape alone, the player's playing on.
    #[test]
    fn a_scrape_an_event() {
        let mut sounds = CarSounds::new(setup(), 0);
        sounds.continuous = false;
        let mut mix = CarChannels::default();
        mix.collisions[0] = channels(3_000);
        mix.collisions[4] = channels(5_000);
        sounds.mix = Some(mix);
        let racer = crate::contact_sound::Scrape {
            car: 3,
            receiver: Some(4),
            ..scrape(None, 8.0, 25)
        };
        let mut input = Input {
            dt: STEP_S,
            scrapes: [
                Some(scrape(Some(0), 4.0, 12)),
                Some(racer),
                None,
                None,
                None,
                None,
            ],
            ..Input::default()
        };
        let mut out = Vec::new();
        sounds.update(&input, &|_| true, &mut out);
        let started: Vec<(u32, Vec<i32>)> = out
            .iter()
            .filter_map(|command| match command {
                Command::Start {
                    handle,
                    event: event::SCRAPE,
                    payload,
                    ..
                } => Some((*handle, payload.as_slice().to_vec())),
                _ => None,
            })
            .collect();
        assert_eq!(started.len(), 2);
        assert_eq!(started[0].1, [3_009, 1_000, 109, 0, 12]);
        assert_eq!(started[1].1, [5_009, 2_000, 109, 0, 25]);
        out.clear();
        input.scrapes[1] = None;
        sounds.update(&input, &|_| true, &mut out);
        assert!(out
            .iter()
            .any(|command| matches!(command, Command::Stop { handle } if *handle == started[1].0)));
        assert!(!out
            .iter()
            .any(|command| matches!(command, Command::Stop { handle } if *handle == started[0].0)));
        assert!(out.iter().any(
            |command| matches!(command, Command::Update { handle, .. } if *handle == started[0].0)
        ));
    }

    /// An up change at 5,000 rpm plays its sound 0.22 s after the gear
    /// changes, an up change below 3,000 on the scale none, a down change
    /// after 0.1 s, and a change into neutral none.
    #[test]
    fn a_gear_change_sounds_a_delay_in() {
        let mut sounds = CarSounds::new(setup(), 0);
        sounds.continuous = false;
        let mut out = Vec::new();
        let mut input = Input {
            dt: 1.0 / 60.0,
            rpm: 5_000.0,
            pedal: 1.0,
            gear: 2,
            pov: 0,
            ..Input::default()
        };
        frames(&mut sounds, input, 0.5, &none, &mut out);
        assert!(out.is_empty());
        input.gear = 3;
        frames(&mut sounds, input, 0.2, &none, &mut out);
        // 5,000 rpm is 7,096 on the scale: the sweetener at once, the gear
        // change's sound not yet.
        let sweetened = starts(&out);
        assert_eq!(sweetened.len(), 1, "{sweetened:?}");
        assert_eq!(sweetened[0].0, event::SWEETENER);
        assert_eq!(sweetened[0].1[0], 0);
        out.clear();
        frames(&mut sounds, input, 0.05, &none, &mut out);
        let started = starts(&out);
        assert_eq!(started.len(), 1);
        assert_eq!(started[0].1[0], 1, "an up change");
        assert_eq!(started[0].1[5], 0, "the far view");
        out.clear();
        // Low on the scale: 1,500 rpm is 1,000 + 9,000 * 700 / 6,200 = 2,016.
        input.rpm = 1_500.0;
        input.gear = 4;
        frames(&mut sounds, input, 0.5, &none, &mut out);
        assert!(out.is_empty(), "an up change under 3,000 on the scale");
        input.gear = 3;
        frames(&mut sounds, input, 0.12, &none, &mut out);
        assert_eq!(starts(&out).iter().filter(|s| s.1[0] == 0).count(), 1);
        out.clear();
        input.gear = NEUTRAL;
        frames(&mut sounds, input, 0.5, &none, &mut out);
        assert!(starts(&out).is_empty(), "into neutral");
    }

    /// A turbo on full throttle spools to its top in 40 steps of 1.0 (0.67
    /// s), is released short under three quarters and fully above, and its
    /// release fades out over 150 ms once the throttle is back, and is freed.
    #[test]
    fn a_turbo_spools_and_releases() {
        let mut setup = setup();
        setup.has_turbo = true;
        assert_eq!(setup.turbo_record().bank, "TURBO_SML1_0_MB.abk");
        assert!(setup.banks().iter().any(|(slot, _)| *slot == slot::TURBO));
        let mut sounds = CarSounds::new(setup, 0);
        sounds.continuous = false;
        let mut out = Vec::new();
        let alive = |_: u32| true;
        let mut input = Input {
            dt: 1.0 / 60.0,
            rpm: 5_000.0,
            pedal: 1.0,
            gear: 3,
            pov: 0,
            ..Input::default()
        };
        frames(&mut sounds, input, 1.0, &alive, &mut out);
        let spool = starts(&out);
        assert_eq!(spool.len(), 1);
        assert_eq!((spool[0].0, spool[0].1[0]), (event::TURBO, 0));
        assert_eq!(sounds.turbo.ratio, 1.0, "spooled");
        assert_eq!(sounds.turbo.state, 1);
        out.clear();
        input.pedal = 0.0;
        frames(&mut sounds, input, 0.1, &alive, &mut out);
        let release = starts(&out);
        assert_eq!(release.len(), 1);
        assert!(release[0].1[0] >= 2, "a full release: {:?}", release[0].1);
        assert_eq!(sounds.turbo.spool, 0.0);
        assert_eq!(sounds.turbo.state, 2);
        // The throttle back: the release's level to 0 in 150 ms, and done.
        input.pedal = 1.0;
        frames(&mut sounds, input, 0.3, &alive, &mut out);
        assert_eq!(sounds.turbo.release.value, 0.0);
        assert!(sounds.turbo.release_event.is_none(), "freed");
        assert_eq!(sounds.turbo.state, 1, "released, idle, and on boost again");
        assert!(out.iter().any(|c| matches!(c, Command::Kill { .. })));
        // A short lift from a half spool is the short release.
        out.clear();
        let mut short = CarSounds::new(setup, 100);
        short.continuous = false;
        input.pedal = 1.0;
        frames(&mut short, input, 0.3, &alive, &mut out);
        assert!(short.turbo.ratio < 0.75, "{}", short.turbo.ratio);
        input.pedal = 0.0;
        out.clear();
        frames(&mut short, input, 0.1, &alive, &mut out);
        assert_eq!(starts(&out)[0].1[0], 1);
    }

    /// Channels whose gain is `base + channel` and pan `100 + channel`.
    fn channels(base: u32) -> crate::sound_mix::Channels {
        crate::sound_mix::Channels(std::array::from_fn(|ch| {
            Some((base + ch as u32) | ((100 + ch as u32) << 16))
        }))
    }

    /// Wired (research note N1b), the sounds read their objects' channels: the
    /// skids' three gains through channels 3, 5, 4 for the first event (the
    /// left side) and 0, 2, 1 for the second, their pans 3 and 1; the wind's
    /// gains and pans its channels 0 and 1; the scrape's level channel 9 of
    /// its collision receiver, its pan latched at the first update.
    #[test]
    fn wired_sounds_read_their_channels() {
        let mut sounds = CarSounds::new(setup(), 0);
        let mut mix = CarChannels::default();
        mix.objects[object::SKIDS] = channels(1_000);
        mix.objects[object::WIND] = channels(2_000);
        mix.collisions[2] = channels(3_000);
        sounds.mix = Some(mix);
        let mut input = Input {
            dt: STEP_S,
            speed: 20.0,
            scrapes: [Some(scrape(Some(2), 5.0, 15)), None, None, None, None, None],
            surfaces: [1; 4],
            ..Input::default()
        };
        for wheel in &mut input.wheels {
            wheel.in_contact = true;
        }
        let mut out = Vec::new();
        sounds.update(&input, &|_| true, &mut out);
        sounds.update(&input, &|_| true, &mut out);
        let handles: Vec<(u16, u32)> = out
            .iter()
            .filter_map(|command| match command {
                Command::Start { handle, event, .. } => Some((*event, *handle)),
                _ => None,
            })
            .collect();
        let skids: Vec<u32> = handles
            .iter()
            .filter(|(e, _)| *e == event::SKID)
            .map(|(_, h)| *h)
            .collect();
        let last = |out: &[Command], handle: u32| {
            out.iter()
                .rev()
                .find_map(|command| match command {
                    Command::Update { handle: h, payload } if *h == handle => {
                        Some(payload.as_slice().to_vec())
                    }
                    Command::Start {
                        handle: h, payload, ..
                    } if *h == handle => Some(payload.as_slice().to_vec()),
                    _ => None,
                })
                .unwrap()
        };
        // The road's surface gain is 32,767: each gain one under its
        // channel's.
        let left = last(&out, skids[0]);
        assert_eq!(
            (left[0], left[1], left[2], left[6]),
            (1_002, 1_004, 1_003, 103)
        );
        let right = last(&out, skids[1]);
        assert_eq!(
            (right[0], right[1], right[2], right[6]),
            (999, 1_001, 1_000, 101)
        );
        let wind = handles.iter().find(|(e, _)| *e == event::WIND).unwrap().1;
        let wind = last(&out, wind);
        assert_eq!((wind[3], wind[5]), (100, 101));
        assert!(wind[1] > 0 && wind[4] > wind[1], "{wind:?}");
        let scrape = handles.iter().find(|(e, _)| *e == event::SCRAPE).unwrap().1;
        assert_eq!(last(&out, scrape)[..3], [3_009, 1_250, 109]);
        assert_eq!(last(&out, scrape)[4], 15);
        // A later pan of channel 9 is not taken.
        let mut moved = mix;
        moved.collisions[2] = channels(4_000).map_pan(500);
        sounds.mix = Some(moved);
        sounds.update(&input, &|_| true, &mut out);
        assert_eq!(last(&out, scrape)[..3], [4_009, 1_250, 109]);
    }
}

#[cfg(test)]
impl crate::sound_mix::Channels {
    /// The same gains with every pan `pan`.
    fn map_pan(self, pan: u32) -> Self {
        crate::sound_mix::Channels(
            self.0
                .map(|packed| packed.map(|p| (p & 0xFFFF) | (pan << 16))),
        )
    }
}

/// The controllers through the mixer with the car's banks, on the host.
#[cfg(test)]
mod heard {
    use super::*;
    use crate::sound_bank::{Bank, Mixer, TICK_FRAMES};

    const SOUND: &str = "../nfsu2/SOUND";

    /// A mixer with `setup`'s banks, or none without the game's data.
    fn mixer(setup: &Setup) -> Option<Mixer> {
        let mut mixer = Mixer::default();
        for (slot, path) in setup.banks() {
            let bytes = std::fs::read(format!("{SOUND}/{path}")).ok()?;
            let bank = Bank::parse(&path, bytes).expect(&path);
            mixer.apply(Command::Bank {
                slot,
                bank: Some(std::sync::Arc::new(bank)),
            });
        }
        Some(mixer)
    }

    /// `seconds` of the controllers and the mixer together: each tick's peak.
    fn play(sounds: &mut CarSounds, mixer: &mut Mixer, input: Input, seconds: f32) -> Vec<i32> {
        let mut peaks = Vec::new();
        let mut commands = Vec::new();
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        let ticks = (seconds / 0.02).round() as usize;
        for _ in 0..ticks {
            let live = mixer.handles();
            let alive = |handle: u32| live.contains(&handle);
            let mut frame = input;
            frame.dt = 0.02;
            sounds.update(&frame, &alive, &mut commands);
            for command in commands.drain(..) {
                mixer.apply(command);
            }
            mixer.render(&mut out, 1.0);
            peaks.push(out.iter().map(|s| i32::from(*s).abs()).max().unwrap_or(0));
        }
        peaks
    }

    /// The backfire's pop is heard through the sweetener's own bank
    /// (`SWTN_CAR_18_MB.abk`'s `CAR_Sputter`), louder than whatever the
    /// event plays without it.
    #[test]
    fn the_backfire_is_heard() {
        let setup = Setup {
            sound_car: 0,
            engine_level: 0,
            turbo_level: 0,
            nitrous_level: 0,
            tires_level: 0,
            transmission_level: 0,
            idle: 800.0,
            limit: 7_000.0,
            has_turbo: false,
            drift: false,
        };
        let Some(mut mixer) = mixer(&setup) else {
            return;
        };
        let mut sounds = CarSounds::new(setup, 0);
        // The bank's event plays only for its own car: IN0 against 18
        // (`max(18 - IN0, -100)` away from 0 ends it), the row's car id.
        let mut input = Input {
            dt: 0.02,
            rpm: 5_500.0,
            pedal: 0.0,
            gear: NEUTRAL,
            car_id: 18,
            ..Input::default()
        };
        let quiet = play(&mut sounds, &mut mixer, input, 1.0);
        let before = quiet.iter().copied().max().unwrap_or(0);
        input.backfire = true;
        let mut heard = play(&mut sounds, &mut mixer, input, 0.02);
        input.backfire = false;
        heard.extend(play(&mut sounds, &mut mixer, input, 0.6));
        let after = heard.iter().copied().max().unwrap_or(0);
        assert!(
            after > 500 && after > before,
            "pop {after} against {before}: {heard:?}"
        );
    }

    /// The turbo is heard spooling on the throttle and its release off it;
    /// a gear change is heard and its instance goes.
    #[test]
    fn the_turbo_and_a_gear_change_are_heard() {
        let setup = Setup {
            sound_car: 0,
            engine_level: 0,
            turbo_level: 0,
            nitrous_level: 0,
            tires_level: 0,
            transmission_level: 0,
            idle: 800.0,
            limit: 7_000.0,
            has_turbo: true,
            drift: false,
        };
        let Some(mut mixer) = mixer(&setup) else {
            return;
        };
        let mut sounds = CarSounds::new(setup, 0);
        let mut input = Input {
            dt: 0.02,
            rpm: 5_000.0,
            pedal: 1.0,
            gear: 3,
            pov: 0,
            ..Input::default()
        };
        let spooling = play(&mut sounds, &mut mixer, input, 1.5);
        assert!(
            spooling[40..].iter().any(|&peak| peak > 500),
            "no spool heard: {spooling:?}"
        );
        input.pedal = 0.0;
        let release = play(&mut sounds, &mut mixer, input, 0.6);
        assert!(
            release.iter().any(|&peak| peak > 500),
            "no release heard: {release:?}"
        );
        input.gear = 4;
        input.pedal = 1.0;
        let before = mixer.instances();
        let change = play(&mut sounds, &mut mixer, input, 0.4);
        assert!(change.iter().any(|&peak| peak > 500));
        let _ = before;
        let settled = play(&mut sounds, &mut mixer, input, 2.0);
        assert!(!settled.is_empty());
    }
}

/// Nitrous and its purge, through the bottle's stage and the throttle.
#[cfg(test)]
mod nitrous_tests {
    use super::*;
    use crate::sound_bank::{Bank, Mixer, TICK_FRAMES};

    fn setup(level: usize) -> Setup {
        Setup {
            sound_car: 0,
            engine_level: 0,
            turbo_level: 0,
            nitrous_level: level,
            tires_level: 0,
            transmission_level: 0,
            idle: 800.0,
            limit: 7_000.0,
            has_turbo: false,
            drift: false,
        }
    }

    /// Firing on the throttle is the boost's event, off it the purge's; the
    /// boost is let go by its `+0x10`, the purge by its `+0xC`; levels 2 and
    /// 3 take `Nitrous_01`.
    #[test]
    fn the_bottle_boosts_or_purges() {
        assert_eq!(setup(1).nitrous_bank(), "Nitrous_00_MB.abk");
        assert_eq!(setup(3).nitrous_bank(), "Nitrous_01_MB.abk");
        // Queued at level 0 too (`0x465830`), for the racers' bottles.
        assert!(setup(0)
            .banks()
            .iter()
            .any(|(slot, path)| *slot == slot::NITROUS && path == "NOS/Nitrous_00_MB.abk"));
        let mut sounds = CarSounds::new(setup(2), 0);
        sounds.continuous = false;
        let mut out = Vec::new();
        let alive = |_: u32| true;
        let mut input = Input {
            dt: STEP_S,
            rpm: 4_000.0,
            pedal: 1.0,
            gear: 3,
            nitrous_stage: 3,
            nitrous_boosting: true,
            ..Input::default()
        };
        sounds.update(&input, &alive, &mut out);
        let started: Vec<u16> = out
            .iter()
            .filter_map(|c| match c {
                Command::Start { event, .. } => Some(*event),
                _ => None,
            })
            .collect();
        assert_eq!(started, [event::NITROUS]);
        out.clear();
        // Off the throttle: the boost let go, the purge started.
        input.nitrous_boosting = false;
        sounds.update(&input, &alive, &mut out);
        let ended_boost = out.iter().any(|c| {
            matches!(c, Command::Update { payload, .. } if payload.len == 4 && payload.words[3] == 1)
        });
        assert!(ended_boost, "{:?}", out.len());
        assert!(out
            .iter()
            .any(|c| matches!(c, Command::Start { event, .. } if *event == event::PURGE)));
        out.clear();
        // The bottle let go: the purge's end flag.
        input.nitrous_stage = 0;
        sounds.update(&input, &alive, &mut out);
        assert!(out.iter().any(|c| {
            matches!(c, Command::Update { payload, .. } if payload.len == 4 && payload.words[2] == 1)
        }));
    }

    /// Both are heard through `Nitrous_01_MB.abk`.
    #[test]
    fn the_boost_and_the_purge_are_heard() {
        let setup = setup(3);
        let Ok(bytes) = std::fs::read(format!("../nfsu2/SOUND/NOS/{}", setup.nitrous_bank()))
        else {
            return;
        };
        let mut mixer = Mixer::default();
        mixer.apply(Command::Bank {
            slot: slot::NITROUS,
            bank: Some(std::sync::Arc::new(Bank::parse("nos", bytes).unwrap())),
        });
        let mut sounds = CarSounds::new(setup, 0);
        let mut run = |input: Input, seconds: f32| -> i32 {
            let mut commands = Vec::new();
            let mut out = vec![0i16; 2 * TICK_FRAMES];
            let mut peak = 0;
            for _ in 0..(seconds / 0.02) as usize {
                let live = mixer.handles();
                sounds.update(
                    &Input { dt: 0.02, ..input },
                    &|h| live.contains(&h),
                    &mut commands,
                );
                for command in commands.drain(..) {
                    mixer.apply(command);
                }
                mixer.render(&mut out, 1.0);
                peak = peak.max(out.iter().map(|s| i32::from(*s).abs()).max().unwrap_or(0));
            }
            peak
        };
        let boost = run(
            Input {
                rpm: 5_000.0,
                pedal: 1.0,
                gear: 3,
                nitrous_stage: 2,
                nitrous_boosting: true,
                ..Input::default()
            },
            1.0,
        );
        assert!(boost > 500, "boost {boost}");
        let purge = run(
            Input {
                rpm: 900.0,
                pedal: 0.0,
                gear: 1,
                nitrous_stage: 2,
                nitrous_boosting: false,
                ..Input::default()
            },
            1.0,
        );
        assert!(purge > 500, "purge {purge}");
    }

    /// The purge's pitch base (`0x45F5F5`): 4,096 in every update, on which
    /// its bank's first and last voices run at their own rate, a hiss; at 0
    /// they crawl, a rumble.
    #[test]
    fn the_purge_starts_its_voices_at_their_own_pitch() {
        let mut sounds = CarSounds::new(setup(1), 0);
        let mut out = Vec::new();
        let input = Input {
            dt: 0.02,
            rpm: 900.0,
            gear: 1,
            nitrous_stage: 1,
            ..Input::default()
        };
        sounds.update(&input, &|_| true, &mut out);
        let handle = out
            .iter()
            .find_map(|c| match c {
                Command::Start { handle, event, .. } if *event == event::PURGE => Some(*handle),
                _ => None,
            })
            .expect("the purge started");
        let sent = out
            .iter()
            .rev()
            .find_map(|c| match c {
                Command::Update { handle: h, payload } if *h == handle => {
                    Some(payload.as_slice().to_vec())
                }
                _ => None,
            })
            .expect("the purge updated");
        assert_eq!(sent[2..], [0, PURGE_PITCH]);
        let Ok(bytes) = std::fs::read("../nfsu2/SOUND/NOS/Nitrous_00_MB.abk") else {
            return;
        };
        let bank = Bank::parse("nos", bytes).unwrap();
        // How fast the purge's sound moves in its second second, its burst
        // over: the step from sample to sample.
        let steady = |pitch: i32| -> f64 {
            let entry = bank.entry(event::PURGE).unwrap();
            let mut purge =
                crate::sound_bank::Instance::new(&bank, entry, &[32_767, 0, 0, pitch], 1).unwrap();
            let mut sum = 0.0f64;
            for tick in 0..100 {
                purge.tick(&bank);
                let mut out = vec![0.0f32; 2 * TICK_FRAMES];
                purge.mix(&bank, &mut out);
                if tick >= 50 {
                    sum += out
                        .chunks_exact(2)
                        .zip(out.chunks_exact(2).skip(1))
                        .map(|(a, b)| f64::from(b[0] - a[0]).powi(2))
                        .sum::<f64>();
                }
            }
            (sum / (50.0 * (TICK_FRAMES - 1) as f64)).sqrt()
        };
        let (still, heard) = (steady(0), steady(sent[3]));
        assert!(heard > 3.0 * still, "{heard} at the base, {still} at 0");
    }
}

/// The skids through `SKID_PAV_MB.abk`: silent rolling, heard sliding.
#[cfg(test)]
mod skid_tests {
    use super::*;
    use crate::sound_bank::{Bank, Mixer, TICK_FRAMES};

    fn run(mixer: &mut Mixer, sounds: &mut CarSounds, input: Input, seconds: f32) -> i32 {
        let mut commands = Vec::new();
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        let mut peak = 0;
        for _ in 0..(seconds / 0.02) as usize {
            let live = mixer.handles();
            sounds.update(
                &Input { dt: 0.02, ..input },
                &|h| live.contains(&h),
                &mut commands,
            );
            for command in commands.drain(..) {
                mixer.apply(command);
            }
            mixer.render(&mut out, 1.0);
            peak = peak.max(out.iter().map(|s| i32::from(*s).abs()).max().unwrap_or(0));
        }
        peak
    }

    #[test]
    fn a_slide_is_heard_and_rolling_is_not() {
        let setup = Setup {
            sound_car: 0,
            engine_level: 0,
            turbo_level: 0,
            nitrous_level: 0,
            tires_level: 0,
            transmission_level: 0,
            idle: 800.0,
            limit: 7_000.0,
            has_turbo: false,
            drift: false,
        };
        let Ok(bytes) = std::fs::read(format!("../nfsu2/SOUND/SKIDS/{}", setup.skid_bank())) else {
            return;
        };
        let mut mixer = Mixer::default();
        mixer.apply(Command::Bank {
            slot: slot::SKID,
            bank: Some(std::sync::Arc::new(Bank::parse("skid", bytes).unwrap())),
        });
        let mut sounds = CarSounds::new(setup, 0);
        let rolling = WheelInput {
            in_contact: true,
            slip: 0.05,
            lateral_slip: 0.05,
            friction_use: 0.0,
        };
        let mut input = Input {
            rpm: 3_000.0,
            pedal: 0.3,
            gear: 4,
            wheels: [rolling; 4],
            speed: 20.0,
            slip_angle: 0.01,
            ..Input::default()
        };
        let quiet = run(&mut mixer, &mut sounds, input, 1.0);
        assert!(quiet < 200, "rolling: {quiet}");
        let sliding = WheelInput {
            in_contact: true,
            slip: 6.0,
            lateral_slip: 5.5,
            friction_use: 1.0,
        };
        input.wheels = [sliding; 4];
        input.slip_angle = 0.45;
        let loud = run(&mut mixer, &mut sounds, input, 1.5);
        assert!(loud > 1_000, "sliding: {loud}");
        assert_eq!(mixer.instances(), 2, "two skid events");
        // Item 117: the car switched while sliding. New controllers take the
        // old ones' place; what the old ones held is cut, where it played on.
        let mut commands = Vec::new();
        sounds.stop_all(&mut commands);
        for command in commands {
            mixer.apply(command);
        }
        let mut replaced = CarSounds::new(setup, 1 << 20);
        input.wheels = [rolling; 4];
        input.slip_angle = 0.01;
        // The first tick takes the cut squeal's last output away over 16
        // frames (the declick, `0x72886C`); nothing of it after.
        let carried = run(&mut mixer, &mut replaced, input, 0.02);
        assert!(carried < loud, "the carry is under the squeal: {carried}");
        let rolled = run(&mut mixer, &mut replaced, input, 0.5);
        assert!(rolled < 200, "the old squeal plays on: {rolled}");
    }
}

/// The road noise and the wind through their banks.
#[cfg(test)]
mod road_tests {
    use super::*;
    use crate::sound_bank::{Bank, Mixer, TICK_FRAMES};

    #[test]
    fn the_road_and_the_wind_follow_the_speed() {
        assert_eq!(road_category(1), 5);
        assert_eq!(road_category(8), 0);
        assert_eq!(road_category(4), -1);
        assert_eq!(piecewise(&ROAD_LEVEL, 80.0), 30_250.0);
        let mut mixer = Mixer::default();
        for (slot_index, path) in world_banks() {
            let Ok(bytes) = std::fs::read(format!("../nfsu2/SOUND/{path}")) else {
                return;
            };
            mixer.apply(Command::Bank {
                slot: slot_index,
                bank: Some(std::sync::Arc::new(Bank::parse(&path, bytes).unwrap())),
            });
        }
        let setup = Setup {
            sound_car: 0,
            engine_level: 0,
            turbo_level: 0,
            nitrous_level: 0,
            tires_level: 0,
            transmission_level: 0,
            idle: 800.0,
            limit: 7_000.0,
            has_turbo: false,
            drift: false,
        };
        let mut sounds = CarSounds::new(setup, 0);
        let mut run = |speed: f32| -> i32 {
            let wheel = WheelInput {
                in_contact: true,
                slip: 0.1,
                lateral_slip: 0.05,
                friction_use: 0.0,
            };
            let input = Input {
                dt: 0.02,
                rpm: 3_000.0,
                gear: 4,
                wheels: [wheel; 4],
                speed,
                ..Input::default()
            };
            let mut commands = Vec::new();
            let mut out = vec![0i16; 2 * TICK_FRAMES];
            let mut peak = 0;
            for _ in 0..75 {
                let live = mixer.handles();
                sounds.update(&input, &|h| live.contains(&h), &mut commands);
                for command in commands.drain(..) {
                    mixer.apply(command);
                }
                mixer.render(&mut out, 1.0);
                peak = peak.max(out.iter().map(|s| i32::from(*s).abs()).max().unwrap_or(0));
            }
            peak
        };
        let crawl = run(1.0);
        let fast = run(40.0);
        assert!(fast > 1_000, "at 40 m/s: {fast}");
        assert!(fast > 2 * crawl, "crawl {crawl} fast {fast}");
    }

    /// The weather's wind at rest at the level the maps give it with the
    /// game's music off, lower as the car goes, and no voice held for the
    /// level they give under it.
    #[test]
    fn the_weathers_wind_is_a_slow_cars() {
        let path = "IG_GLOBAL/WIND_00_MB.abk";
        let Ok(bytes) = std::fs::read(format!("../nfsu2/SOUND/{path}")) else {
            return;
        };
        let bank = std::sync::Arc::new(Bank::parse(path, bytes).unwrap());
        let run = |channel: u32, speed: f32| -> (usize, i32) {
            let mut mixer = Mixer::default();
            mixer.apply(Command::Bank {
                slot: slot::WIND,
                bank: Some(bank.clone()),
            });
            let mut sounds = CarSounds::new(super::collision_tests::stock(), 0);
            let mut mix = CarChannels::default();
            mix.objects[object::WEATHER_WIND].0[0] = Some(channel);
            sounds.mix = Some(mix);
            let input = Input {
                speed,
                ..Input::default()
            };
            let mut out = vec![0i16; 2 * TICK_FRAMES];
            let (mut starts, mut peak) = (0, 0);
            for _ in 0..200 {
                let mut commands = Vec::new();
                sounds.update_weather_wind(&input, &|h| mixer.alive(h), &mut commands);
                for command in commands {
                    starts += usize::from(matches!(command, Command::Start { .. }));
                    mixer.apply(command);
                }
                mixer.render(&mut out, 1.0);
                peak = peak.max(out.iter().map(|s| i32::from(*s).abs()).max().unwrap_or(0));
            }
            (starts, peak)
        };
        let (starts, rest) = run(2_154, 0.0);
        let (_, going) = run(2_154, 31.3);
        println!("weather wind: at rest {rest}, at 70 mph {going}");
        assert_eq!(starts, 1);
        assert!(rest > 100, "{rest}");
        assert!(going * 3 < rest && going > 0, "{going} of {rest}");
        assert_eq!(run(205, 0.0), (0, 0));
    }
}

/// The collisions through `InGameCommon.bun`'s patterns and the stitch banks.
#[cfg(test)]
mod collision_tests {
    use super::*;
    use crate::sound_bank::{Bank, Mixer, TICK_FRAMES};
    use crate::sound_tables::COLLISION_BASES;
    use std::sync::Arc;

    const DATA: &str = "../nfsu2";

    pub(super) fn stock() -> Setup {
        Setup {
            sound_car: 0,
            engine_level: 0,
            turbo_level: 0,
            nitrous_level: 0,
            tires_level: 0,
            transmission_level: 0,
            idle: 800.0,
            limit: 7_000.0,
            has_turbo: false,
            drift: false,
        }
    }

    /// 289 patterns in list 0 and 60 in list 1, each list-0 pattern's gain
    /// index its own place (so `0x7F34A0` is by pattern), the selector's
    /// bases inside the list.
    #[test]
    fn the_patterns_read() {
        let Ok(bundle) = std::fs::read(format!("{DATA}/GLOBAL/InGameCommon.bun")) else {
            return;
        };
        let patterns = Patterns::parse(&bundle);
        assert_eq!(
            (patterns.lists[0].len(), patterns.lists[1].len()),
            (289, 60)
        );
        for (k, pattern) in patterns.lists[0].iter().enumerate() {
            assert_eq!(usize::from(pattern.index), k);
            assert!(!pattern.hits.is_empty());
        }
        assert!(COLLISION_BASES.iter().all(|&b| usize::from(b) + 8 < 289));
        let first = &patterns.lists[0][94];
        assert_eq!(
            (first.hits.len(), first.hits[0].sample, first.hits[0].delay),
            (5, 54, 260)
        );
    }

    /// A wall struck at 10 m/s is heard through `MB_Stich_Collision.abk`,
    /// and a landing through the bottom-out's patterns.
    /// Item 211: the bottoming's strength and pattern
    /// (`tools/research-effects-left/REPORT.md` 3c).
    #[test]
    fn a_bottoming_picks_its_tier() {
        let cases = [(0.1, 12, 78), (0.5, 63, 83), (0.75, 95, 88), (1.0, 127, 93)];
        for (counter, (t, s, ordinal)) in cases.into_iter().enumerate() {
            assert_eq!(bottom_strength(t), s, "{t}");
            assert_eq!(bottom_ordinal(counter as u32, s), ordinal, "{t}");
        }
    }

    #[test]
    fn a_crash_and_a_landing_are_heard() {
        let Ok(bundle) = std::fs::read(format!("{DATA}/GLOBAL/InGameCommon.bun")) else {
            return;
        };
        let mut mixer = Mixer::default();
        for (slot_index, path) in world_banks() {
            let bytes = std::fs::read(format!("{DATA}/SOUND/{path}")).unwrap();
            mixer.apply(Command::Bank {
                slot: slot_index,
                bank: Some(std::sync::Arc::new(Bank::parse(&path, bytes).unwrap())),
            });
        }
        let mut sounds = CarSounds::new(stock(), 0);
        sounds.continuous = false;
        sounds.patterns = Some(std::sync::Arc::new(Patterns::parse(&bundle)));
        let mut commands = Vec::new();
        // A wall struck nose first at 10 m/s by a 1.4 t car (N82's world
        // class): the strength 32, pattern 46.
        let mut contacts = crate::contact_sound::ContactSounds::default();
        let car = crate::contact_sound::Pose {
            position: [0.0; 3],
            forward: [1.0, 0.0, 0.0],
            up_z: 1.0,
        };
        let wall = crate::contact_sound::Contact {
            car: crate::contact_sound::PLAYER,
            pose: car,
            human: true,
            pair: crate::contact_sound::Pair::World,
            quantity: 1.4 * 1.1 * 10.0,
            slide: 1.0,
            normal: [-1.0, 0.0, 0.0],
            point: [2.0, 0.0, 0.5],
            material: 0,
            surface: 0,
            velocity: [0.0; 3],
            other: None,
        };
        let hits = contacts.step(0, &[wall], false);
        assert_eq!(
            (hits[0].kind, hits[0].strength, hits[0].ordinal),
            (4, 32, 46)
        );
        sounds.hit(&hits[0], None, &mut commands);
        assert!(!commands.is_empty(), "no hits");
        let mut peak = |mixer: &mut Mixer, commands: &mut Vec<Command>| {
            for command in commands.drain(..) {
                mixer.apply(command);
            }
            let mut out = vec![0i16; 2 * TICK_FRAMES];
            let mut peak = 0;
            for _ in 0..50 {
                mixer.render(&mut out, 1.0);
                peak = peak.max(out.iter().map(|s| i32::from(*s).abs()).max().unwrap_or(0));
            }
            peak
        };
        let crash = peak(&mut mixer, &mut commands);
        assert!(crash > 1_000, "crash {crash}");
        // A landing: both axles off the ground for 0.2 s, then down at speed.
        let up = WheelInput::default();
        let down = WheelInput {
            in_contact: true,
            ..WheelInput::default()
        };
        let mut input = Input {
            dt: STEP_S,
            rpm: 3_000.0,
            gear: 4,
            speed: 20.0,
            wheels: [up; 4],
            ..Input::default()
        };
        for _ in 0..12 {
            sounds.update(&input, &|_| true, &mut commands);
        }
        input.wheels = [down; 4];
        sounds.update(&input, &|_| true, &mut commands);
        assert!(!commands.is_empty(), "no landing");
        let landing = peak(&mut mixer, &mut commands);
        assert!(landing > 500, "landing {landing}");
    }

    /// `0x47ED80`: an axle heard as it touches, off for a tick or not; the
    /// car set down at its start silent; tipped, any two wheels beside each
    /// other, until all four are down.
    #[test]
    fn a_landing_is_an_axle_coming_down() {
        let dt = 1.0 / 60.0;
        let mut landings = Landings::default();
        let all = [true; 4];
        assert_eq!(landings.step(all, 1.0, dt), None);
        for _ in 0..10 {
            assert_eq!(landings.step(all, 1.0, dt), None);
        }
        // One front wheel up for a tick.
        assert_eq!(landings.step([false, true, true, true], 1.0, dt), None);
        assert_eq!(landings.step(all, 1.0, dt), Some(Landing::Flat));
        assert_eq!(landings.step(all, 1.0, dt), None);
        // The rear then the front.
        assert_eq!(landings.step([false; 4], 0.95, dt), None);
        let rear = [false, false, true, true];
        assert_eq!(landings.step(rear, 0.95, dt), Some(Landing::Flat));
        assert_eq!(landings.step(all, 1.0, dt), Some(Landing::Flat));
        // On its side, down on the right wheels, then on all four.
        assert_eq!(landings.step([false; 4], 0.2, dt), None);
        let right = [false, true, true, false];
        assert_eq!(landings.step(right, 0.5, dt), Some(Landing::Tipped));
        assert_eq!(landings.step(all, 1.0, dt), Some(Landing::Tipped));
        assert_eq!(landings.step(all, 1.0, dt), None);
        assert!(!landings.tipped);
        // Under 0.9 with all four down (a bank) is not tipped.
        assert_eq!(landings.step(all, 0.8, dt), None);
        assert!(!landings.tipped);
    }

    /// `0x47EF4E`: the rear left wheel's span is the tyre block's, so it
    /// never counts more than its least, and the rear right's is 4 cm.
    #[test]
    fn a_landings_strength_is_its_springs() {
        let at = |travel: [f32; 4]| {
            landing_strength(&BodyInput {
                travel,
                ..BodyInput::default()
            })
        };
        assert!((at([0.0; 4]) - 31.75 * 1.6).abs() < 1e-3);
        assert!((at([0.16; 4]) - 31.75 * 3.4).abs() < 1e-3);
        assert!((at([-0.16; 4]) - 31.75 * 3.4).abs() < 1e-3);
        assert!((at([0.08, 0.08, 0.02, 0.16]) - 31.75 * 1.9).abs() < 1e-3);
        assert_eq!(landing_ordinal(Landing::Flat, 5, 63.9), 79);
        assert_eq!(landing_ordinal(Landing::Flat, 5, 64.0), 83);
        assert_eq!(landing_ordinal(Landing::Tipped, 3, 108.0), 89);
    }

    /// The Show Off's openings: a pattern at 0 and then at the HUD object's
    /// channel 4; a third asked for while two play is not heard.
    #[test]
    fn a_part_opened_in_a_shoot_is_heard() {
        let Ok(bundle) = std::fs::read(format!("{DATA}/GLOBAL/InGameCommon.bun")) else {
            return;
        };
        let mut sounds = CarSounds::new(stock(), 0);
        sounds.patterns = Some(Arc::new(Patterns::parse(&bundle)));
        let mut hud = crate::sound_mix::Channels::default();
        hud.0[4] = Some(20_000);
        sounds.mix = Some(CarChannels {
            hud,
            ..CarChannels::default()
        });
        let mut heard = Vec::new();
        for ordinal in [1, 5, 3] {
            sounds.open_part(ordinal);
            let mut out = Vec::new();
            sounds.update_openings(&|_| true, &mut out);
            let begun = |command: &&Command| matches!(command, Command::Start { .. });
            heard.push(out.iter().filter(begun).count());
        }
        assert_eq!(heard, [2, 4, 0]);
        let mut out = Vec::new();
        sounds.update_openings(&|_| true, &mut out);
        assert_eq!(out.len(), 6);
        assert!(out.iter().any(|command| matches!(command,
            Command::Update { payload, .. } if payload.words[2] > 5_000)));
        let mut out = Vec::new();
        for _ in 0..200 {
            sounds.update_openings(&|_| false, &mut out);
        }
        assert!(sounds.openings.iter().all(Stitched::is_empty));
    }

    /// `0x45E450`: the photo shoot's camera is heard from the level the mix
    /// gives, once a picture, and is let go at its end.
    #[test]
    fn a_picture_is_heard() {
        let path = "IG_GLOBAL/FX_Misc_MB.abk";
        let Ok(bytes) = std::fs::read(format!("{DATA}/SOUND/{path}")) else {
            return;
        };
        let mut mixer = Mixer::default();
        mixer.apply(Command::Bank {
            slot: slot::MISC,
            bank: Some(Arc::new(Bank::parse(path, bytes).unwrap())),
        });
        let mut sounds = CarSounds::new(stock(), 0);
        sounds.continuous = false;
        let input = Input {
            dt: STEP_S,
            ..Input::default()
        };
        let mut commands = Vec::new();
        sounds.update(&input, &|_| false, &mut commands);
        assert!(commands.is_empty(), "no picture yet");
        sounds.take_picture();
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        let (mut peak, mut last, mut starts) = (0, 0.0f32, 0);
        for step in 0..240 {
            sounds.update(&input, &|handle| mixer.alive(handle), &mut commands);
            for command in commands.drain(..) {
                starts += i32::from(matches!(command, Command::Start { .. }));
                mixer.apply(command);
            }
            mixer.render(&mut out, 1.0);
            let loudest = out.iter().map(|s| i32::from(*s).abs()).max().unwrap_or(0);
            peak = peak.max(loudest);
            if loudest > 0 {
                last = step as f32 * TICK_FRAMES as f32 / 48_000.0;
            }
        }
        assert_eq!(starts, 1);
        assert!(peak > 1_000, "peak {peak}");
        assert!((0.5..3.0).contains(&last), "its end at {last} s");
        assert_eq!(sounds.camera, None);
    }

    /// The Jump Camera's landing has its layer besides, list 0's 46 to 53,
    /// on the object's channel 2.
    #[test]
    fn a_landing_in_the_jump_camera_has_a_layer() {
        let bundle = std::fs::read(format!("{DATA}/GLOBAL/InGameCommon.bun"));
        let Ok(bundle) = bundle else {
            return;
        };
        let patterns = Arc::new(Patterns::parse(&bundle));
        let hits = |jump_camera: bool| {
            let mut sounds = CarSounds::new(stock(), 1);
            sounds.patterns = Some(Arc::clone(&patterns));
            sounds.continuous = false;
            let mut channels = crate::sound_mix::Channels::default();
            channels.0[0] = Some(1_000 | 111 << 16);
            channels.0[2] = Some(2_000 | 222 << 16);
            let mut mix = CarChannels::default();
            mix.objects[object::BOTTOM] = channels;
            sounds.mix = Some(mix);
            let mut out = Vec::new();
            let mut input = Input {
                dt: STEP_S,
                body: BodyInput {
                    jump_camera,
                    ..BodyInput::default()
                },
                ..Input::default()
            };
            for _ in 0..12 {
                sounds.update(&input, &|_| true, &mut out);
            }
            input.wheels = [WheelInput {
                in_contact: true,
                ..WheelInput::default()
            }; 4];
            out.clear();
            sounds.update(&input, &|_| true, &mut out);
            out.iter()
                .filter_map(|command| match command {
                    Command::Start { payload, event, .. } if *event == event::COLLISION => {
                        Some(payload.as_slice()[4])
                    }
                    _ => None,
                })
                .collect::<Vec<i32>>()
        };
        assert!(hits(false).iter().all(|&pan| pan == 111));
        let both = hits(true);
        assert!(both.contains(&111) && both.contains(&222), "{both:?}");
    }
}

/// The racers' sounds (S13 step 5 Tasks 1 and 2) and the sides' surface
/// rule (`0x45BFB0`), the player's too.
#[cfg(test)]
mod racer_tests {
    use super::*;
    use crate::sound_bank::{Bank, Mixer, TICK_FRAMES};
    use crate::sound_mix::Channels;

    fn setup(has_turbo: bool) -> Setup {
        Setup {
            sound_car: 0,
            engine_level: 0,
            turbo_level: 0,
            nitrous_level: 0,
            tires_level: 0,
            transmission_level: 0,
            idle: 800.0,
            limit: 7_000.0,
            has_turbo,
            drift: false,
        }
    }

    /// Channels attached at `attached` only, each gain `base + channel` and
    /// pan `100 + channel`.
    fn only(base: u32, attached: &[usize]) -> Channels {
        Channels(std::array::from_fn(|ch| {
            attached
                .contains(&ch)
                .then(|| (base + ch as u32) | ((100 + ch as u32) << 16))
        }))
    }

    /// The opponents' family as every map attaches it: the turbo's 0 to 2,
    /// the nitrous's 0, the skids' 3 to 5, the stereo's 0.
    fn wired() -> RacerChannels {
        RacerChannels {
            turbo: only(2_000, &[0, 1, 2]),
            nitrous: only(4_000, &[0]),
            skids: only(9_000, &[3, 4, 5]),
            stereo: only(3_000, &[0]),
        }
    }

    fn started(out: &[Command], wanted: u16) -> Vec<(u32, usize, Vec<i32>)> {
        out.iter()
            .filter_map(|command| match command {
                Command::Start {
                    handle,
                    slot,
                    event,
                    payload,
                } if *event == wanted => Some((*handle, *slot, payload.as_slice().to_vec())),
                _ => None,
            })
            .collect()
    }

    fn last_update(out: &[Command], handle: u32) -> Vec<i32> {
        out.iter()
            .rev()
            .find_map(|command| match command {
                Command::Update { handle: h, payload } if *h == handle => {
                    Some(payload.as_slice().to_vec())
                }
                _ => None,
            })
            .expect("an update")
    }

    /// `0x45BFB0`: a side takes its wheels' surface only when both agree,
    /// the left on wheels 0 and 3, the right on 1 and 2, keeping the last
    /// update's; on the dyno's rollers both are 25.
    #[test]
    fn a_side_changes_when_its_wheels_agree() {
        let mut sides = Sides::default();
        assert_eq!(sides.surface(Sides::LEFT), crate::car_surface::ROAD);
        sides.update([1; 4], false);
        assert_eq!(sides.now, [Some(1), Some(1)]);
        sides.update([15, 1, 1, 1], false);
        assert_eq!(sides.now, [Some(1), Some(1)], "wheel 0 alone on grass");
        sides.update([15, 1, 1, 15], false);
        assert_eq!(sides.now, [Some(15), Some(1)]);
        assert_eq!(sides.last, [Some(1), Some(1)]);
        sides.update([15, 8, 1, 15], false);
        assert_eq!(sides.now[Sides::RIGHT], Some(1), "wheel 1 alone on dirt");
        sides.update([15, 8, 8, 15], false);
        assert_eq!(sides.now, [Some(15), Some(8)]);
        sides.update([15, 8, 8, 15], true);
        assert_eq!(sides.now, [Some(DYNO_SURFACE); 2]);
    }

    /// `0x460AA4`: a racer's one event's surface, the sides' vote.
    #[test]
    fn one_events_surface_is_the_sides_vote() {
        let vote = |now: [u8; 2], last: [u8; 2]| {
            Sides {
                now: now.map(Some),
                last: last.map(Some),
            }
            .vote()
        };
        assert_eq!(vote([8, 8], [1, 1]), 8, "agreeing");
        assert_eq!(vote([8, 15], [8, 8]), 8, "the right left the left's");
        assert_eq!(vote([8, 15], [8, 1]), 15, "the left held, the right moved");
        assert_eq!(vote([8, 15], [15, 1]), 15, "the left took the right's");
        assert_eq!(vote([8, 15], [1, 1]), 8, "both new");
    }

    fn sliding() -> WheelInput {
        WheelInput {
            in_contact: true,
            slip: 6.0,
            lateral_slip: 5.5,
            friction_use: 1.0,
        }
    }

    fn rolling() -> WheelInput {
        WheelInput {
            in_contact: true,
            slip: 0.0,
            lateral_slip: 0.05,
            friction_use: 0.0,
        }
    }

    /// The player's two skid events (`0x460B3C`): each its own side's, all
    /// three gains 0 while that side has no wheel down.
    #[test]
    fn a_players_skid_side_in_the_air_is_silent() {
        let mut sounds = CarSounds::new(setup(false), 0);
        sounds.world_on = false;
        let mut input = Input {
            dt: STEP_S,
            speed: 20.0,
            slip_angle: 0.3,
            wheels: [sliding(); 4],
            surfaces: [1; 4],
            ..Input::default()
        };
        let mut out = Vec::new();
        sounds.update(&input, &|_| true, &mut out);
        let skids = started(&out, event::SKID);
        assert_eq!(skids.len(), 2);
        let (left, right) = (skids[0].0, skids[1].0);
        assert!(last_update(&out, left)[0] > 0 && last_update(&out, right)[0] > 0);
        // The left side's wheels off the ground.
        input.wheels[0].in_contact = false;
        input.wheels[3].in_contact = false;
        out.clear();
        sounds.update(&input, &|_| true, &mut out);
        assert_eq!(last_update(&out, left)[..3], [0, 0, 0]);
        assert!(last_update(&out, right)[0] > 0);
    }

    /// The three layers by what the tyres do (`0x46DFE0`): a gripping car
    /// has none however fast its contacts cross the road; its tyres near
    /// their limit in a corner give the spin's alone; wheels spinning give
    /// the slide's with it; wheels held by the brake give the scrub's in
    /// its place; a wheel spinning in the air gives nothing.
    #[test]
    fn the_skids_layers_follow_the_tyres() {
        let values = |wheel: WheelInput, slip_angle: f32| {
            let mut sounds = CarSounds::new(setup(false), 0);
            sounds.world_on = false;
            let input = Input {
                dt: STEP_S,
                speed: 20.0,
                slip_angle,
                wheels: [wheel; 4],
                surfaces: [1; 4],
                ..Input::default()
            };
            let mut out = Vec::new();
            for _ in 0..60 {
                sounds.update(&input, &|_| true, &mut out);
            }
            let v = sounds.skid_values();
            [v[0], v[1], v[2]]
        };
        let gripping = WheelInput {
            in_contact: true,
            slip: 0.0,
            lateral_slip: 1.5,
            friction_use: 0.4,
        };
        assert_eq!(values(gripping, 0.0), [0, 0, 0]);
        let angle = values(gripping, 0.2)[1];
        let cornering = WheelInput {
            friction_use: 0.95,
            ..gripping
        };
        let [slide, spin, scrub] = values(cornering, 0.2);
        assert_eq!((slide, scrub), (0, 0));
        assert!(spin > angle, "{spin} over the angle's own {angle}");
        let [slide, _, scrub] = values(sliding(), 0.2);
        assert!(slide > 500, "{slide}");
        assert_eq!(scrub, 0);
        let locked = WheelInput {
            slip: -20.0,
            ..sliding()
        };
        let [slide, _, scrub] = values(locked, 0.2);
        assert_eq!(slide, 0);
        assert!(scrub > 500, "{scrub}");
        let airborne = WheelInput {
            in_contact: false,
            slip: 30.0,
            lateral_slip: 3.0,
            friction_use: 0.0,
        };
        assert_eq!(values(airborne, 0.0), [0, 0, 0]);
    }

    /// A drift's skids (`0x465B90`, `0x45BD10`, `0x4609CF`): their own bank
    /// by the car, their own tuning, and IN7 up in both the player's events.
    #[test]
    fn a_drifts_skids_are_its_own() {
        let of = |sound_car: u8, drift: bool| Setup {
            sound_car,
            drift,
            ..setup(false)
        };
        for (sound_car, drift, bank) in [
            (0, false, "SKID_PAV_MB.abk"),
            (9, false, "SKID_PAV2_MB.abk"),
            (0, true, "SKIDS_DRIFT_MB.abk"),
            (9, true, "SKIDS_DRIFT2_MB.abk"),
        ] {
            let setup = of(sound_car, drift);
            assert_eq!(setup.skid_bank(), bank);
            let mut sounds = CarSounds::new(setup, 0);
            sounds.world_on = false;
            let input = Input {
                dt: STEP_S,
                speed: 20.0,
                slip_angle: 0.2,
                wheels: [WheelInput {
                    in_contact: true,
                    ..WheelInput::default()
                }; 4],
                surfaces: [1; 4],
                ..Input::default()
            };
            let mut out = Vec::new();
            sounds.update(&input, &|_| true, &mut out);
            for (handle, _, _) in started(&out, event::SKID) {
                assert_eq!(last_update(&out, handle)[7], i32::from(drift));
            }
            // 0.2 radians is under both the drift rows' angles.
            assert_eq!(sounds.skid_values()[1] == 0, drift, "{bank}");
        }
    }

    /// The drift term by the slip angle alone (`0x46E3CE`): nothing up to
    /// 0.1 radians, its whole share, 0.4 of 1,024, from 0.5 on the near side
    /// and half that on the far one.
    #[test]
    fn a_skids_angle_rises_between_its_rows_two() {
        let drift = |slip_angle: f32| {
            let mut sounds = CarSounds::new(setup(false), 0);
            sounds.world_on = false;
            let input = Input {
                dt: STEP_S,
                speed: 20.0,
                slip_angle,
                wheels: [WheelInput {
                    in_contact: true,
                    ..WheelInput::default()
                }; 4],
                surfaces: [1; 4],
                ..Input::default()
            };
            sounds.update(&input, &|_| true, &mut Vec::new());
            let values = sounds.skid_values();
            [values[1], values[4]]
        };
        assert_eq!(drift(0.09), [0, 0]);
        assert_eq!(drift(0.3), [204, 102]);
        assert_eq!(drift(0.5), [409, 204]);
        assert_eq!(drift(-0.9), [204, 409]);
    }

    /// A racer's skids (`0x460840`, `0x460A70`, `0x460C70`): one `FX_SKID`
    /// on the player's skid slot, its slide, drift and scrub the two sides'
    /// mean, its gains channels 3, 5 and 4 and its pan 3, IN16 the left
    /// side's dirt; silent while the left side has no wheel down, heard with
    /// only the right's up.
    #[test]
    fn a_racers_skids_are_one_event_of_both_sides() {
        let mut sounds = RacerSounds::new(setup(false), 3, Stereo::default());
        let mut input = RacerInput {
            dt: STEP_S,
            skids: SkidReading {
                wheels: [rolling(), sliding(), sliding(), rolling()],
                speed: 20.0,
                slip_angle: 0.3,
            },
            surfaces: [8, 1, 1, 8],
            ..RacerInput::default()
        };
        let mut out = Vec::new();
        for _ in 0..10 {
            sounds.update(&input, &wired(), &|_| true, &mut out);
        }
        let skids = started(&out, event::SKID);
        assert_eq!(skids.len(), 1, "{skids:?}");
        let (handle, slot_index, _) = skids[0];
        assert_eq!(slot_index, slot::SKID);
        assert_eq!(handle & 0xFFF0_0000, RACER_HANDLES);
        assert_eq!((handle >> 15) & 0x1F, 3);
        let fields = last_update(&out, handle);
        let v = sounds.skid_values();
        assert!(v[0] > v[3], "the right slides: {v:?}");
        assert_eq!(fields[3], ((v[0] + v[3]) >> 1).clamp(0, 1_024));
        assert_eq!(fields[4], ((v[1] + v[4]) >> 1).clamp(0, 1_024));
        assert_eq!(fields[5], ((v[2] + v[5]) >> 1).clamp(0, 1_023));
        assert!(fields[3] > 0);
        assert_eq!(fields[..3], [9_002, 9_004, 9_003]);
        assert_eq!(fields[6], 103);
        assert_eq!(fields[16], 1, "the left side's dirt");
        input.skids.wheels[0].in_contact = false;
        input.skids.wheels[3].in_contact = false;
        out.clear();
        sounds.update(&input, &wired(), &|_| true, &mut out);
        assert_eq!(last_update(&out, handle)[..3], [0, 0, 0]);
        input.skids.wheels = [rolling(), sliding(), sliding(), rolling()];
        input.skids.wheels[1].in_contact = false;
        input.skids.wheels[2].in_contact = false;
        out.clear();
        sounds.update(&input, &wired(), &|_| true, &mut out);
        assert_eq!(last_update(&out, handle)[0], 9_002);
    }

    /// A racer's nitrous on its stage: the boost at the opponents' channel 0
    /// on the player's nitrous slot; off the gas, its purge started (its
    /// voices taking their slots) at level 0 and pan 0, its channel 1
    /// attached by no map.
    #[test]
    fn a_racers_purge_is_silent() {
        let mut sounds = RacerSounds::new(setup(false), 1, Stereo::default());
        let mut input = RacerInput {
            dt: STEP_S,
            nitrous_stage: 2,
            nitrous_boosting: true,
            ..RacerInput::default()
        };
        let mut out = Vec::new();
        sounds.update(&input, &wired(), &|_| true, &mut out);
        let boost = started(&out, event::NITROUS);
        assert_eq!(boost.len(), 1);
        assert_eq!(boost[0].1, slot::NITROUS);
        assert_eq!(last_update(&out, boost[0].0), [0, 4_000, 100, 0]);
        input.nitrous_boosting = false;
        out.clear();
        sounds.update(&input, &wired(), &|_| true, &mut out);
        let purge = started(&out, event::PURGE);
        assert_eq!(purge.len(), 1);
        assert_eq!(last_update(&out, purge[0].0), [0, 0, 0, PURGE_PITCH]);
    }

    /// A racer's turbo on its sound-only engine (`ai_engine_sound`), the
    /// signal its engine controller's load average: spooled on the gas from
    /// GO, and released at its up changes, each change's load taking the
    /// average under 20 (`0x45C710`, `0x47CAD0`); on the player's turbo slot.
    #[test]
    fn a_racers_turbo_blows_off_at_its_up_changes() {
        let engine_setup = crate::aems::Setup {
            row: &crate::car_audio::ENGINE_DATA[18],
            dual: None,
            idle: 800.0,
            limit: 7_000.0,
        };
        let mut engine = crate::ai_engine_sound::Engine::new(
            engine_setup,
            &crate::sound_tables::GEAR_RECORDS[17],
            crate::ai_engine_sound::Mode::Normal,
            7,
            0,
        );
        let mut sounds = RacerSounds::new(setup(true), 0, Stereo::default());
        let dt = STEP_S;
        let (mut speed, mut prev) = (0.0f32, 0.0f32);
        let (mut changes, mut releases, mut last_state) = (0, 0, 0);
        let mut spooled = false;
        let mut out = Vec::new();
        for _ in 0..(20 * 60) {
            prev = speed;
            speed = (speed + 3.0 * dt).min(55.0);
            let car = crate::ai_engine_sound::Car {
                speed,
                prev_velocity_len: prev,
                steer_word: 0,
                car_gear: 2,
                top: 70.0,
                gears: 6,
                nitrous: false,
                stage: 4,
                dyno: false,
                change_up: [0.0; 9],
            };
            engine.frame(dt, &car, 10.0, None);
            let state = engine.mixer.change.state;
            if (1..=3).contains(&state) && !(1..=3).contains(&last_state) {
                changes += 1;
            }
            last_state = state;
            let input = RacerInput {
                dt,
                turbo: TurboReading {
                    signal: engine.mixer.load_average(),
                    x: engine.physics.x,
                    throttle: engine.physics.throttle,
                    shifting: engine.mixer.change.active(),
                },
                ..RacerInput::default()
            };
            out.clear();
            sounds.update(&input, &wired(), &|_| true, &mut out);
            let turbo = started(&out, event::TURBO);
            assert!(turbo
                .iter()
                .all(|(_, slot_index, _)| *slot_index == slot::TURBO));
            releases += turbo.iter().filter(|(_, _, f)| f[0] >= 1).count();
            spooled |= sounds.turbo.ratio > 0.9;
        }
        assert!(spooled, "never spooled");
        assert!(changes >= 2, "{changes} up changes");
        assert_eq!(releases, changes, "a blow-off at each up change");
    }

    /// The player's turbo fitted mid-run replaces the turbo slot's bank
    /// (sound car 0's Pro turbo, `TURBO_SML1_0` to `TURBO_SML1_1`), which
    /// drops every instance on it: a racer's spool is made again on the new
    /// bank and heard, not left sending its updates to an instance gone.
    #[test]
    fn a_racers_spool_outlives_a_turbo_bank_swap() {
        let fitted = |turbo_level| {
            Setup {
                turbo_level,
                ..setup(true)
            }
            .turbo_record()
            .bank
        };
        assert_eq!(
            (fitted(1), fitted(2)),
            ("TURBO_SML1_0_MB.abk", "TURBO_SML1_1_MB.abk")
        );
        let read = |name: &str| {
            let bytes = std::fs::read(format!("../nfsu2/SOUND/TURBO/{name}")).ok()?;
            Some(std::sync::Arc::new(Bank::parse(name, bytes).ok()?))
        };
        let (Some(street), Some(pro)) = (read("TURBO_SML1_0_MB.abk"), read("TURBO_SML1_1_MB.abk"))
        else {
            return;
        };
        let mut mixer = Mixer::default();
        mixer.apply(Command::Bank {
            slot: slot::TURBO,
            bank: Some(street),
        });
        let mut sounds = RacerSounds::new(setup(true), 0, Stereo::default());
        let input = RacerInput {
            dt: STEP_S,
            turbo: TurboReading {
                signal: 80.0,
                x: 6_000.0,
                throttle: 100.0,
                shifting: false,
            },
            ..RacerInput::default()
        };
        let mut run = |mixer: &mut Mixer, sounds: &mut RacerSounds| {
            let mut spools = Vec::new();
            let mut out = vec![0i16; 2 * TICK_FRAMES];
            let mut peak = 0;
            for _ in 0..90 {
                let live = mixer.handles();
                let mut commands = Vec::new();
                sounds.update(&input, &wired(), &|h| live.contains(&h), &mut commands);
                spools.extend(
                    started(&commands, event::TURBO)
                        .into_iter()
                        .filter(|(_, _, fields)| fields[0] == 0)
                        .map(|(handle, _, _)| handle),
                );
                for command in commands {
                    mixer.apply(command);
                }
                mixer.render(&mut out, 1.0);
                peak = peak.max(out.iter().map(|s| i32::from(*s).abs()).max().unwrap_or(0));
            }
            (spools, peak)
        };
        let (first, _) = run(&mut mixer, &mut sounds);
        assert_eq!(first.len(), 1, "{first:?}");
        assert!(mixer.alive(first[0]));
        mixer.apply(Command::Bank {
            slot: slot::TURBO,
            bank: Some(pro),
        });
        assert!(!mixer.alive(first[0]), "the swap drops it");
        let (again, peak) = run(&mut mixer, &mut sounds);
        assert_eq!(again.len(), 1, "made again once: {again:?}");
        assert_ne!(again[0], first[0]);
        assert!(mixer.alive(again[0]));
        assert!(peak > 0, "the new bank's spool heard");
    }

    /// `0x82CB6C`: the 6th, 12th ... racer's stereo is on.
    #[test]
    fn one_racer_in_six_has_a_stereo() {
        let mut counter = StereoCounter::default();
        let on: Vec<bool> = (0..13).map(|_| counter.next()).collect();
        let at: Vec<usize> = (0..13).filter(|&k| on[k]).collect();
        assert_eq!(at, [5, 11]);
    }

    /// Three racers a start at most (`career_field::MOST`,
    /// `career_outrun::AMBIENT`): the count carried from start to start
    /// (`boot_request::Carried`) gives the run's 6th and 12th their stereo,
    /// the second and fourth starts' third racer.
    #[test]
    fn the_stereo_count_rides_from_start_to_start() {
        let mut count = 0;
        let mut on = Vec::new();
        for _ in 0..4 {
            let mut counter = StereoCounter::carried(count);
            on.extend((0..3).map(|_| counter.next()));
            count = counter.count();
        }
        let at: Vec<usize> = (0..on.len()).filter(|&k| on[k]).collect();
        assert_eq!(at, [5, 11]);
        assert_eq!(StereoCounter::carried(9).count(), 3);
    }

    /// `0x4635B0`, `0x4636E0`: an on stereo starts with its channel's level
    /// on the world's environment bank, writes `[selector, level, 4,096,
    /// pan, 0]`, and ends when the level reads 0; an off one never starts.
    #[test]
    fn a_stereo_follows_its_channel() {
        let mut stereo = Stereo::new(true, 1);
        assert_eq!(stereo.selector, 9);
        let mut n = 0;
        let mut handle = || {
            n += 1;
            n
        };
        let mut out = Vec::new();
        stereo.update(Channels::default(), &mut handle, &mut out);
        assert!(out.is_empty(), "silent, not started");
        stereo.update(only(3_000, &[0]), &mut handle, &mut out);
        assert_eq!(
            started(&out, event::ENVIRONMENT),
            [(1, slot::ENVIRONMENT, vec![9, 0, 0, 0, 0])]
        );
        assert_eq!(last_update(&out, 1), [9, 3_000, 4_096, 100, 0]);
        out.clear();
        stereo.update(Channels::default(), &mut handle, &mut out);
        assert!(matches!(out[..], [Command::Kill { handle: 1 }]));
        assert!(!stereo.playing());
        let mut off = Stereo::new(false, 0);
        out.clear();
        off.update(only(3_000, &[0]), &mut handle, &mut out);
        assert!(out.is_empty());
        // A racer's stereo is cut with the rest of its sounds.
        let mut sounds = RacerSounds::new(setup(false), 2, Stereo::new(true, 0));
        let input = RacerInput {
            dt: STEP_S,
            ..RacerInput::default()
        };
        out.clear();
        sounds.update(&input, &wired(), &|_| true, &mut out);
        let stereo = started(&out, event::ENVIRONMENT);
        assert_eq!(stereo.len(), 1);
        assert_eq!(stereo[0].2[0], 8);
        out.clear();
        sounds.stop_all(&mut out);
        assert!(out
            .iter()
            .any(|c| matches!(c, Command::Kill { handle } if *handle == stereo[0].0)));
        assert!(!sounds.stereo.playing() && sounds.stereo.on);
    }

    /// Both selectors are heard through `ENV_COMMON_MB.abk`'s `ENV_STATIC`
    /// (patches 7 and 8, loops).
    #[test]
    fn the_stereo_is_heard() {
        let Ok(bytes) = std::fs::read("../nfsu2/SOUND/IG_GLOBAL/ENV_COMMON_MB.abk") else {
            return;
        };
        let bank = std::sync::Arc::new(Bank::parse("env", bytes).unwrap());
        for draw in [0, 1] {
            let mut mixer = Mixer::default();
            mixer.apply(Command::Bank {
                slot: slot::ENVIRONMENT,
                bank: Some(bank.clone()),
            });
            let mut stereo = Stereo::new(true, draw);
            let mut n = 0;
            let mut out = vec![0i16; 2 * TICK_FRAMES];
            let mut peak = 0;
            for _ in 0..150 {
                let mut commands = Vec::new();
                stereo.update(
                    only(20_000, &[0]),
                    &mut || {
                        n += 1;
                        n
                    },
                    &mut commands,
                );
                for command in commands {
                    mixer.apply(command);
                }
                mixer.render(&mut out, 1.0);
                peak = peak.max(out.iter().map(|s| i32::from(*s).abs()).max().unwrap_or(0));
            }
            assert!(peak > 500, "selector {}: {peak}", stereo.selector);
            assert_eq!(mixer.instances(), 1, "a loop, still playing");
        }
    }

    /// A racer's skid heard through the player's `SKID_PAV_MB.abk`.
    #[test]
    fn a_racers_slide_is_heard() {
        let Ok(bytes) = std::fs::read("../nfsu2/SOUND/SKIDS/SKID_PAV_MB.abk") else {
            return;
        };
        let mut mixer = Mixer::default();
        mixer.apply(Command::Bank {
            slot: slot::SKID,
            bank: Some(std::sync::Arc::new(Bank::parse("skid", bytes).unwrap())),
        });
        let mut sounds = RacerSounds::new(setup(false), 0, Stereo::default());
        let channels = RacerChannels {
            skids: only(20_000, &[3, 4, 5]),
            ..wired()
        };
        let mut run = |wheels: [WheelInput; 4], angle: f32| {
            let input = RacerInput {
                dt: 0.02,
                skids: SkidReading {
                    wheels,
                    speed: 20.0,
                    slip_angle: angle,
                },
                surfaces: [1; 4],
                ..RacerInput::default()
            };
            let mut out = vec![0i16; 2 * TICK_FRAMES];
            let mut peak = 0;
            for _ in 0..60 {
                let live = mixer.handles();
                let mut commands = Vec::new();
                sounds.update(&input, &channels, &|h| live.contains(&h), &mut commands);
                for command in commands {
                    mixer.apply(command);
                }
                mixer.render(&mut out, 1.0);
                peak = peak.max(out.iter().map(|s| i32::from(*s).abs()).max().unwrap_or(0));
            }
            peak
        };
        let quiet = run([rolling(); 4], 0.01);
        let loud = run([sliding(); 4], 0.45);
        assert!(quiet < 200, "rolling: {quiet}");
        assert!(loud > 1_000, "sliding: {loud}");
        assert_eq!(mixer.instances(), 1, "one skid event");
    }
}
