//! The intro's event actions, applied (item 157, research note N49, its third
//! build step; O7's events packet, `o7_events_spec.json`, and
//! `OPEN.md`'s dispatcher finding).
//!
//! `nis_events` ticks a scene's records and hands back what each one asks of
//! the runtime ([`Action`]) and the persistent effects asked again this tick.
//! This takes them in record order, as the dispatcher (`0x4392E0`) calls its
//! adapters, and keeps what the original's adapters keep:
//!
//! - **Effects** (`CAR_TRIGGER_EFFECT`, and the nitro sequence's records):
//!   every tick each mapped car's positive triples, effects 10 to 13 in that
//!   order, go to `0x61FB00`; the race draws them ([`Effect`]). Effect 10 is
//!   the boost's flame at the exhausts, 13 the purge with 14 after it
//!   (`SHOPS2.md` 2.1); 11 and 12 are lists the car builds from
//!   `CARFX_EXHAUST_SMOKE` and `CARFX_EXHAUST_BLOWOFF`, which no definition
//!   in `GLOBALB.BUN` carries, so the original draws nothing for them either.
//! - **The car's sound** (`CAR_AUDIO_PATTERN`, `CAR_AUDIO_REV`): the request
//!   `[7, pattern, value]` or `[8, count, rate]` to the car sound's receiver
//!   (`0x459550`), which the scene's sound control plays (`0x46FA30`,
//!   [`RevControl`]): a pattern is a table of revs and throttle in the
//!   executable's data (`0x7F0070` to `0x7F0968`), one row every fourth
//!   call; a rev climbs by 9 times its rate a call for its count of calls;
//!   between them the revs fall by 500 and the throttle by 15 a call.
//! - **The scripted car** (`CAR_BRAKE_LOCK`, `CAR_BURNOUT_ADDITIVE`,
//!   `CAR_ENGINE_TORQUE`: `0x598ED0`, `0x598EE0`, `0x5A4080`) and **the
//!   hydraulics** (`CAR_HYDRAULIC_BOUNCE`, `_EXTEND`: the wheel words
//!   `+0x1EC`, `+0x1FC`): stored as the original stores them ([`Stores`]).
//!   The scripted car's rows go out in the frame ([`Frame::vehicle`]) to
//!   the car's mover (`nis_mover`: the brake lock and the burnout on the
//!   wheels' spin, the torque on the body); the hydraulics' words each
//!   frame ([`Frame::hydraulics`]) to the car's lift (`car_hydraulics`,
//!   the secondary mover's `0x5A2FD0`).
//! - **`SCREEN_FLASH`**: counted for each live player (`0x5DBD70(1)`): the
//!   race applies the screen effects' flash, preset 1 (`screen_fx`, N60).
//!
//! What is not applied is counted by name for the scene's log line.
//!
//! Ours: the sound control is called 60 times a second (the original calls
//! it once a frame, `0x47C490`). It runs for every mapped car, as the
//! dispatcher sends the requests to every race car's sound with no test of
//! which car it is (`0x439547` .. `0x4395D9`); the player's engine plays it
//! until the release, and each racer's sound-only engine
//! (`ai_engine_sound::Physics::scene`) until the go.

use std::collections::BTreeMap;

use crate::nis_events::{Action, Ticked, EFFECTS, KINDS};

/// The effects the dispatcher keeps (`0x785F08` to `0x785F48`).
pub const CARFX_NITRO: i32 = 10;
pub const CARFX_EXHAUST_SMOKE: i32 = 11;
pub const CARFX_EXHAUST_BLOWOFF: i32 = 12;
pub const CARFX_NOS_BLOWOFF: i32 = 13;

/// Ours: the sound control's calls a second.
pub const SOUND_RATE: f32 = 60.0;

/// The race cars with an engine voice when no racer has one: the player's
/// alone (the dyno's scenes, and a scene before the race says otherwise).
pub const PLAYER_VOICE: [bool; 8] = [true, false, false, false, false, false, false, false];

/// A car effect asked this tick (`0x61FB00(effect, intensity, parameter,
/// 0)`), for the race's car `car` (0 the player).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effect {
    pub car: usize,
    pub effect: i32,
    pub intensity: f32,
    pub parameter: i32,
}

/// What the scripted car's adapters store (the mover `+0x24`'s `+0x250`,
/// `+0x254`, `+0x258` and `+0x25C`; the wheel words `+0x1EC` and `+0x1FC`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stores {
    pub brake_lock: f32,
    pub burnout: f32,
    pub torque: [f32; 2],
    pub bounce: [u32; 4],
    pub extend: [u32; 4],
}

/// `0x78454C`: 2^32, which makes a negative word's float unsigned.
fn unsigned(word: i32) -> f32 {
    let value = word as f32;
    if word < 0 {
        value + 4_294_967_296.0
    } else {
        value
    }
}

/// `0x75BED4`: a float to an integer toward zero; out of range, the x87's
/// integer indefinite.
fn truncate(value: f32) -> i32 {
    let value = f64::from(value).trunc();
    if value >= -2_147_483_648.0 && value < 2_147_483_648.0 {
        value as i32
    } else {
        i32::MIN
    }
}

/// The car sound's scripted control during a scene (`0x46FA30`), with the
/// receiver's fields it reads (`0x459550`).
#[derive(Clone, Debug, PartialEq)]
pub struct RevControl {
    /// `+0xDC`: 1 idle, 2 a rev, 3 a pattern.
    pub state: u32,
    /// `+0xD4`: a rev's calls left.
    countdown: i32,
    /// `+0xE0`: calls on the pattern's row, to 4.
    step: i32,
    /// `+0xE4`: the pattern's rows left.
    remaining: i32,
    pattern: &'static [[u16; 2]],
    row: usize,
    /// `+0xEC` and `+0xF0`: the revs (1000 to 10000) and the throttle (0 to
    /// 100).
    pub rpm: f32,
    pub throttle: f32,
    /// The receiver's `+0xC0`, `+0xC4`, `+0xC8`: a pattern asked for.
    pattern_asked: bool,
    pattern_id: i32,
    pattern_value: f32,
    /// `+0xB4`, `+0xB8`, `+0xBC`: a rev asked for.
    rev_asked: bool,
    rev_count: f32,
    rev_rate: f32,
}

impl Default for RevControl {
    fn default() -> Self {
        Self::new()
    }
}

impl RevControl {
    /// Out of a scene `0x47C490` holds the control idle at 1000 revs and no
    /// throttle, which is where a scene finds it.
    pub fn new() -> RevControl {
        RevControl {
            state: 1,
            countdown: 0,
            step: 0,
            remaining: 0,
            pattern: &[],
            row: 0,
            rpm: 1000.0,
            throttle: 0.0,
            pattern_asked: false,
            pattern_id: 0,
            pattern_value: 0.0,
            rev_asked: false,
            rev_count: 0.0,
            rev_rate: 0.0,
        }
    }

    /// `0x459550`: requests 7 (a pattern) and 8 (a rev); the rest change
    /// nothing.
    pub fn request(&mut self, args: [i32; 3]) {
        match args[0] {
            7 => {
                self.pattern_asked = true;
                self.pattern_id = args[1];
                self.pattern_value = unsigned(args[2]);
            }
            8 => {
                self.rev_asked = true;
                self.rev_count = unsigned(args[1]);
                self.rev_rate = unsigned(args[2]);
            }
            _ => {}
        }
    }

    /// The pattern request's value (`+0xC8`), which the control hands the
    /// sound unread (`+0x50`).
    pub fn pattern_value(&self) -> f32 {
        self.pattern_value
    }

    fn show_row(&mut self) {
        let [rpm, throttle] = self.pattern[self.row];
        self.rpm = f32::from(rpm);
        self.throttle = f32::from(throttle as u8);
    }

    /// `0x46FA30`: one call. The interpolators it sets each row (`0x46B240`
    /// from the row to the next over 4) are read at 0 (`0x4599E0`), which is
    /// the row.
    pub fn tick(&mut self) {
        if self.state == 1 && self.rev_asked {
            self.state = 2;
            self.rev_asked = false;
            self.countdown = truncate(self.rev_count).wrapping_add(1);
        }
        if self.pattern_asked {
            self.pattern_asked = false;
            self.state = 1;
            self.pattern = pattern(self.pattern_id);
            self.remaining = self.pattern.len() as i32;
            self.row = 0;
            self.state = 3;
            self.step = 0;
            self.show_row();
        }
        match self.state {
            2 => {
                self.countdown = self.countdown.wrapping_sub(1).max(0);
                if self.countdown == 0 {
                    self.state = 1;
                } else {
                    self.rpm = (900.0 * f64::from(self.rev_rate) * f64::from(0.01f32)
                        + f64::from(self.rpm)) as f32;
                    self.throttle = (f64::from(self.throttle) + 15.0) as f32;
                }
            }
            3 => {
                self.step += 1;
                if self.step == 4 {
                    self.remaining -= 1;
                    self.step = 0;
                    if self.remaining == 0 {
                        self.state = 1;
                    } else {
                        self.row += 1;
                    }
                }
                if self.state != 1 {
                    self.show_row();
                }
            }
            _ => {
                self.rpm = (f64::from(self.rpm) - 500.0) as f32;
                self.throttle = (f64::from(self.throttle) - 15.0) as f32;
            }
        }
        self.rpm = if self.rpm > 1000.0 {
            self.rpm.min(10_000.0)
        } else {
            1000.0
        };
        self.throttle = if self.throttle > 0.0 {
            self.throttle.min(100.0)
        } else {
            0.0
        };
    }
}

/// What a tick of the scene gives the race.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// The car effects, in the order the original asks for them.
    pub effects: Vec<Effect>,
    /// `0x5DBD70(1)` calls: the flash, preset 1 of the screen effects
    /// (`screen_fx`, applied by the race).
    pub flashes: usize,
    /// Each mapped car's sound control: the race's car, the revs and the
    /// throttle (0 to 100).
    pub engines: Vec<(usize, f32, f32)>,
    /// The scripted car's rows in record order (`0x598ED0`, `0x598EE0`,
    /// `0x5A4080`): the race's car, the call (4 the brake lock, 5 the
    /// burnout, 6 the engine torque) and its values, for the car's mover
    /// (`nis_mover::NisMover::write`).
    pub vehicle: Vec<(usize, u32, [f32; 2])>,
    /// Each mapped car's hydraulics as stored (`+0x1EC` the bounce, `+0x1FC`
    /// the extension's target, by wheel), when any is set: the race's car.
    pub hydraulics: Vec<(usize, [f32; 4], [f32; 4])>,
}

impl Frame {
    /// A skip's frame and the step's after it, as one.
    pub fn merge(&mut self, later: Frame) {
        self.effects.extend(later.effects);
        self.flashes += later.flashes;
        self.engines = later.engines;
        self.vehicle.extend(later.vehicle);
        self.hydraulics = later.hydraulics;
    }

    /// The race's car `car`'s hydraulics this frame: its bounce and its
    /// extension's target by wheel, if the scene set any.
    pub fn hydraulics_of(&self, car: usize) -> Option<([f32; 4], [f32; 4])> {
        self.hydraulics
            .iter()
            .find(|row| row.0 == car)
            .map(|row| (row.1, row.2))
    }

    /// The race's car `car`'s sound control, its revs and throttle (0 to
    /// 100), if a scene car is that car: a racer's sound-only engine takes
    /// them as they are (`ai_engine_sound::Physics::scene`).
    pub fn engine_of(&self, car: usize) -> Option<(f32, f32)> {
        self.engines
            .iter()
            .find(|engine| engine.0 == car)
            .map(|&(_, rpm, throttle)| (rpm, throttle))
    }

    /// The player's engine, revs and throttle 0 to 1, if a scene car is the
    /// player's.
    pub fn player_engine(&self) -> Option<(f32, f32)> {
        self.engine_of(0)
            .map(|(rpm, throttle)| (rpm, throttle / 100.0))
    }
}

/// A scene's adapters.
#[derive(Clone, Debug)]
pub struct Actions {
    /// Scene car `n` (one-based) is the race's car `cars[n - 1]` (the
    /// slot table, `0x827BA8 + 20 * (n - 1)`).
    cars: [Option<usize>; 8],
    /// By race car (0 the player): whether it has an engine voice to play
    /// its sound control, for the tally.
    voiced: [bool; 8],
    pub stores: [Stores; 8],
    pub revs: [RevControl; 8],
    /// Seconds toward the sound control's next call.
    owed: f32,
    pub applied: BTreeMap<&'static str, usize>,
    pub not_applied: BTreeMap<&'static str, usize>,
}

fn kind_name(kind: u32) -> &'static str {
    KINDS
        .get(kind.wrapping_sub(1) as usize)
        .copied()
        .unwrap_or("?")
}

fn effect_name(effect: i32) -> &'static str {
    EFFECTS
        .get((effect - CARFX_NITRO) as usize)
        .copied()
        .unwrap_or("?")
}

impl Actions {
    /// The adapters for the slot table `cars`, with `voiced` the race cars
    /// that have an engine voice (the player's always has).
    pub fn new(cars: [Option<usize>; 8], voiced: [bool; 8]) -> Actions {
        let mut voiced = voiced;
        voiced[0] = true;
        Actions {
            cars,
            voiced,
            stores: [Stores::default(); 8],
            revs: std::array::from_fn(|_| RevControl::new()),
            owed: 0.0,
            applied: BTreeMap::new(),
            not_applied: BTreeMap::new(),
        }
    }

    fn slot(car: i32) -> Option<usize> {
        (1..=8).contains(&car).then(|| car as usize - 1)
    }

    /// A tick's actions in record order, then its persistent effects, then
    /// `dt` seconds of the sound controls.
    pub fn apply(&mut self, ticked: &Ticked, dt: f32) -> Frame {
        let mut frame = Frame::default();
        for action in &ticked.actions {
            match *action {
                Action::InvalidCar(_) => {
                    *self.not_applied.entry("a car outside 1 to 8").or_default() += 1;
                }
                Action::Wheel {
                    car,
                    wheel,
                    raw,
                    extend,
                } => {
                    if let (Some(slot), Ok(wheel @ 0..=3)) =
                        (Self::slot(car), usize::try_from(wheel))
                    {
                        let stores = &mut self.stores[slot];
                        if extend {
                            stores.extend[wheel] = raw;
                        } else {
                            stores.bounce[wheel] = raw;
                        }
                    }
                    *self
                        .applied
                        .entry(kind_name(if extend { 3 } else { 2 }))
                        .or_default() += 1;
                }
                Action::Vehicle {
                    call, car, args, ..
                } => {
                    if let Some(slot) = Self::slot(car) {
                        let stores = &mut self.stores[slot];
                        match call {
                            4 => stores.brake_lock = args[0],
                            5 => stores.burnout = args[0],
                            _ => stores.torque = args,
                        }
                        if let Some(race_car) = self.cars[slot] {
                            frame.vehicle.push((race_car, call, args));
                        }
                    }
                    // The car's mover takes them (`nis_mover`); the count is
                    // of the rows asked.
                    *self.applied.entry(kind_name(call)).or_default() += 1;
                }
                Action::Audio { car, args } => {
                    let name = kind_name(if args[0] == 7 { 13 } else { 14 });
                    if let Some(slot) = Self::slot(car) {
                        self.revs[slot].request(args);
                        let voiced = self.cars[slot]
                            .and_then(|race_car| self.voiced.get(race_car).copied())
                            .unwrap_or(false);
                        if voiced {
                            *self.applied.entry(name).or_default() += 1;
                        } else {
                            let unvoiced = if args[0] == 7 {
                                "CAR_AUDIO_PATTERN on a car with no engine voice"
                            } else {
                                "CAR_AUDIO_REV on a car with no engine voice"
                            };
                            *self.not_applied.entry(unvoiced).or_default() += 1;
                        }
                    }
                }
                Action::ScreenFlash { .. } => {
                    frame.flashes += 1;
                    *self.applied.entry(kind_name(10)).or_default() += 1;
                }
                Action::World { .. } => {
                    *self.not_applied.entry(kind_name(12)).or_default() += 1;
                }
            }
        }
        for &(car, effect, intensity, parameter) in &ticked.reissued {
            let Some(race_car) = Self::slot(car).and_then(|slot| self.cars[slot]) else {
                continue;
            };
            frame.effects.push(Effect {
                car: race_car,
                effect,
                intensity,
                parameter,
            });
            *self.applied.entry(effect_name(effect)).or_default() += 1;
        }
        self.owed += dt.max(0.0);
        let call = 1.0 / SOUND_RATE;
        while self.owed >= call {
            self.owed -= call;
            for slot in 0..8 {
                if self.cars[slot].is_some() {
                    self.revs[slot].tick();
                }
            }
        }
        for slot in 0..8 {
            if let Some(car) = self.cars[slot] {
                let rev = &self.revs[slot];
                frame.engines.push((car, rev.rpm, rev.throttle));
                let stores = &self.stores[slot];
                if stores
                    .bounce
                    .iter()
                    .chain(&stores.extend)
                    .any(|&word| word != 0)
                {
                    frame.hydraulics.push((
                        car,
                        stores.bounce.map(f32::from_bits),
                        stores.extend.map(f32::from_bits),
                    ));
                }
            }
        }
        frame
    }

    /// The scene's tally for the log: what went to the race, and what had
    /// nothing to go to.
    pub fn describe(&self) -> String {
        let list = |map: &BTreeMap<&'static str, usize>| {
            if map.is_empty() {
                "none".to_string()
            } else {
                map.iter()
                    .map(|(name, count)| format!("{name} {count}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        };
        format!(
            "applied: {}; not applied: {}",
            list(&self.applied),
            list(&self.not_applied)
        )
    }
}

/// The pattern `0x46FA30` plays for an id: 2 to 15 their own, any other the
/// first table.
pub fn pattern(id: i32) -> &'static [[u16; 2]] {
    match id {
        2 => &P2,
        3 => &P3,
        4 => &P4,
        5 => &P5,
        6 => &P6,
        7 => &P7,
        8 => &P8,
        9 => &P9,
        10 => &P10,
        11 => &P11,
        12 => &P12,
        13 => &P13,
        14 => &P14,
        15 => &P15,
        _ => &DEFAULT,
    }
}

/// The patterns' addresses and rows, as `0x46FA30`'s switch names them.
pub const PATTERN_TABLES: [(i32, u32, usize); 15] = [
    (0, 0x7F_0070, 0x48),
    (2, 0x7F_0198, 0x27),
    (3, 0x7F_0238, 0x1A),
    (4, 0x7F_02A8, 0x1E),
    (5, 0x7F_0328, 0x1B),
    (6, 0x7F_0398, 0x16),
    (7, 0x7F_03F8, 0x13),
    (8, 0x7F_0448, 0x43),
    (9, 0x7F_0558, 0x38),
    (10, 0x7F_0640, 0x22),
    (11, 0x7F_06D0, 0x1E),
    (12, 0x7F_0750, 0x1D),
    (13, 0x7F_07C8, 0x2F),
    (14, 0x7F_0888, 0x1B),
    (15, 0x7F_08F8, 0x18),
];

// The rows: revs, and the throttle in the second word's low byte. Read from
// `SPEED2.EXE`'s `.data`, decoded offline.
/// `0x7F0070`, 72 entries.
const DEFAULT: [[u16; 2]; 72] = [
    [4988, 0],
    [4958, 40],
    [4957, 46],
    [4957, 46],
    [4962, 50],
    [4969, 50],
    [4977, 49],
    [4984, 50],
    [4991, 50],
    [4999, 50],
    [5007, 50],
    [5014, 50],
    [5022, 50],
    [5018, 38],
    [4995, 28],
    [4963, 17],
    [4900, 0],
    [4834, 0],
    [4768, 0],
    [4703, 0],
    [4637, 0],
    [4573, 0],
    [4509, 0],
    [4445, 0],
    [4398, 0],
    [4212, 0],
    [4072, 0],
    [6233, 61],
    [6826, 100],
    [6725, 37],
    [6429, 0],
    [6257, 0],
    [5993, 0],
    [5695, 0],
    [5358, 0],
    [4981, 0],
    [4572, 0],
    [4372, 0],
    [4185, 0],
    [6326, 30],
    [7708, 100],
    [7609, 37],
    [7315, 0],
    [7054, 0],
    [6620, 0],
    [6093, 0],
    [5467, 0],
    [4754, 0],
    [4053, 60],
    [4312, 100],
    [4808, 100],
    [5303, 100],
    [5735, 90],
    [5533, 3],
    [5236, 0],
    [4941, 0],
    [4654, 0],
    [4380, 0],
    [4103, 0],
    [3832, 0],
    [3566, 0],
    [3305, 0],
    [3051, 0],
    [2800, 0],
    [2555, 0],
    [2316, 0],
    [2080, 0],
    [1849, 0],
    [1625, 0],
    [1385, 0],
    [1145, 0],
    [1006, 0],
];
/// `0x7F0198`, 39 entries.
const P2: [[u16; 2]; 39] = [
    [5917, 97],
    [6300, 75],
    [6437, 50],
    [6587, 71],
    [7129, 100],
    [7611, 69],
    [7443, 0],
    [7161, 0],
    [6871, 0],
    [6580, 0],
    [6232, 0],
    [5887, 16],
    [5891, 51],
    [6142, 82],
    [6711, 89],
    [7338, 89],
    [7805, 52],
    [7622, 0],
    [7341, 0],
    [6739, 0],
    [6024, 0],
    [5333, 0],
    [4692, 0],
    [4353, 0],
    [4076, 0],
    [3786, 0],
    [3340, 0],
    [3063, 0],
    [3249, 83],
    [3731, 100],
    [4215, 100],
    [4706, 100],
    [5209, 100],
    [5728, 100],
    [6267, 100],
    [6840, 100],
    [7454, 100],
    [8114, 100],
    [8825, 100],
];
/// `0x7F0238`, 26 entries.
const P3: [[u16; 2]; 26] = [
    [1043, 30],
    [2001, 100],
    [3655, 100],
    [4835, 100],
    [4770, 100],
    [4414, 100],
    [4190, 100],
    [4109, 100],
    [4168, 100],
    [4376, 100],
    [4737, 100],
    [5253, 100],
    [5823, 100],
    [6056, 40],
    [5799, 0],
    [5503, 0],
    [5208, 0],
    [4915, 0],
    [4628, 0],
    [4347, 0],
    [4069, 0],
    [3795, 0],
    [3527, 0],
    [3262, 0],
    [3002, 0],
    [2746, 0],
];
/// `0x7F02A8`, 30 entries.
const P4: [[u16; 2]; 30] = [
    [3682, 48],
    [3711, 48],
    [3746, 49],
    [3782, 49],
    [3819, 49],
    [3845, 45],
    [3833, 40],
    [3805, 39],
    [3776, 39],
    [3711, 26],
    [3557, 16],
    [3364, 5],
    [3107, 0],
    [2850, 0],
    [2600, 0],
    [2357, 0],
    [2117, 0],
    [1989, 27],
    [2019, 42],
    [2059, 42],
    [2099, 42],
    [2140, 42],
    [2179, 23],
    [2217, 23],
    [2114, 0],
    [1874, 0],
    [1634, 0],
    [1394, 0],
    [1154, 0],
    [1001, 0],
];
/// `0x7F0328`, 27 entries.
const P5: [[u16; 2]; 27] = [
    [1000, 0],
    [1631, 83],
    [2833, 100],
    [4250, 100],
    [5856, 100],
    [6746, 70],
    [6098, 0],
    [5970, 30],
    [7556, 100],
    [9337, 100],
    [9939, 100],
    [9946, 100],
    [9964, 100],
    [9906, 100],
    [9348, 16],
    [8678, 0],
    [7979, 0],
    [7267, 0],
    [6551, 0],
    [5830, 0],
    [5111, 0],
    [4395, 0],
    [3676, 0],
    [2959, 0],
    [2377, 0],
    [2137, 0],
    [1897, 0],
];
/// `0x7F0398`, 22 entries.
const P6: [[u16; 2]; 22] = [
    [1000, 0],
    [1052, 10],
    [2010, 96],
    [3285, 100],
    [4770, 100],
    [6427, 100],
    [7965, 90],
    [7571, 3],
    [6864, 0],
    [6219, 10],
    [7544, 96],
    [9154, 90],
    [8831, 3],
    [8154, 0],
    [7443, 0],
    [6727, 0],
    [6008, 0],
    [5291, 0],
    [4572, 0],
    [3853, 0],
    [3137, 0],
    [2433, 0],
];
/// `0x7F03F8`, 19 entries.
const P7: [[u16; 2]; 19] = [
    [1037, 47],
    [1192, 54],
    [1674, 72],
    [2496, 85],
    [3506, 87],
    [4960, 100],
    [6634, 100],
    [8375, 97],
    [8146, 12],
    [7455, 0],
    [6741, 0],
    [6022, 0],
    [5304, 0],
    [4591, 0],
    [3872, 0],
    [3272, 20],
    [2823, 6],
    [2302, 0],
    [2062, 0],
];
/// `0x7F0448`, 67 entries.
const P8: [[u16; 2]; 67] = [
    [2476, 100],
    [2714, 100],
    [2763, 100],
    [2747, 100],
    [2944, 100],
    [3093, 100],
    [3240, 100],
    [3393, 100],
    [3550, 100],
    [3707, 100],
    [3868, 100],
    [4031, 100],
    [4197, 100],
    [4365, 100],
    [4535, 100],
    [4707, 100],
    [4882, 100],
    [5058, 100],
    [5230, 100],
    [5409, 100],
    [5591, 100],
    [5773, 100],
    [5958, 100],
    [6144, 100],
    [6330, 100],
    [6518, 100],
    [6542, 16],
    [6430, 0],
    [6328, 14],
    [6359, 76],
    [6538, 100],
    [6727, 100],
    [6916, 100],
    [7105, 100],
    [7295, 100],
    [7485, 100],
    [7675, 100],
    [7866, 100],
    [8058, 100],
    [8234, 90],
    [8048, 3],
    [7614, 0],
    [7136, 0],
    [6689, 0],
    [6246, 0],
    [5909, 0],
    [5722, 0],
    [5582, 0],
    [8915, 62],
    [9083, 68],
    [8884, 6],
    [8618, 0],
    [8182, 0],
    [7646, 0],
    [7014, 0],
    [6275, 0],
    [5443, 0],
    [4696, 0],
    [4412, 0],
    [4134, 0],
    [3862, 0],
    [3595, 0],
    [3335, 0],
    [3079, 0],
    [2829, 0],
    [2582, 0],
    [2342, 0],
];
/// `0x7F0558`, 56 entries.
const P9: [[u16; 2]; 56] = [
    [1588, 0],
    [1546, 49],
    [1580, 50],
    [1701, 76],
    [1983, 94],
    [2410, 100],
    [2856, 100],
    [3318, 100],
    [3785, 100],
    [4266, 100],
    [4759, 100],
    [5266, 100],
    [5597, 70],
    [5379, 0],
    [5193, 28],
    [5612, 100],
    [6160, 100],
    [6729, 100],
    [7335, 100],
    [7977, 94],
    [7922, 7],
    [7648, 0],
    [7363, 0],
    [7294, 30],
    [7890, 100],
    [8600, 100],
    [9347, 100],
    [9884, 90],
    [9648, 3],
    [9380, 0],
    [8849, 0],
    [8384, 0],
    [7958, 0],
    [7550, 0],
    [7170, 0],
    [6808, 0],
    [6460, 0],
    [6132, 0],
    [5827, 0],
    [5105, 0],
    [4390, 0],
    [3671, 0],
    [3038, 0],
    [3339, 0],
    [3644, 0],
    [3558, 0],
    [3305, 0],
    [3049, 0],
    [2799, 0],
    [2553, 0],
    [2313, 0],
    [2077, 0],
    [1847, 0],
    [1612, 0],
    [1372, 0],
    [1132, 0],
];
/// `0x7F0640`, 34 entries.
const P10: [[u16; 2]; 34] = [
    [1864, 96],
    [3111, 100],
    [4570, 100],
    [6211, 100],
    [7707, 81],
    [8127, 47],
    [8455, 49],
    [8571, 38],
    [8611, 38],
    [8650, 38],
    [8689, 38],
    [8731, 38],
    [8629, 24],
    [8023, 0],
    [7315, 0],
    [6590, 0],
    [5879, 0],
    [5290, 21],
    [6618, 100],
    [6547, 16],
    [5839, 0],
    [7064, 83],
    [7489, 37],
    [6814, 0],
    [6098, 0],
    [5376, 0],
    [4663, 0],
    [3947, 0],
    [3227, 0],
    [2525, 0],
    [2187, 0],
    [1947, 0],
    [1707, 0],
    [1467, 0],
];
/// `0x7F06D0`, 30 entries.
const P11: [[u16; 2]; 30] = [
    [1148, 30],
    [2207, 100],
    [3517, 100],
    [5035, 100],
    [6716, 100],
    [8489, 100],
    [9788, 100],
    [9508, 16],
    [8852, 0],
    [8161, 0],
    [7450, 0],
    [6733, 0],
    [6013, 0],
    [6603, 60],
    [8317, 100],
    [8107, 16],
    [7414, 0],
    [7371, 30],
    [9029, 100],
    [9892, 100],
    [9783, 70],
    [9170, 0],
    [8492, 0],
    [7793, 0],
    [7077, 0],
    [6360, 0],
    [5646, 0],
    [4927, 0],
    [4209, 0],
    [3496, 0],
];
/// `0x7F0750`, 29 entries.
const P12: [[u16; 2]; 29] = [
    [1220, 30],
    [2300, 100],
    [3634, 100],
    [5163, 100],
    [6849, 100],
    [7537, 42],
    [7288, 21],
    [6711, 0],
    [5991, 0],
    [6775, 83],
    [8390, 90],
    [8085, 3],
    [8402, 60],
    [9433, 70],
    [9375, 30],
    [9824, 70],
    [9844, 30],
    [9837, 70],
    [9919, 70],
    [9644, 40],
    [9840, 60],
    [9784, 70],
    [9172, 0],
    [8492, 0],
    [7795, 0],
    [7079, 0],
    [6360, 0],
    [5649, 0],
    [4927, 0],
];
/// `0x7F07C8`, 47 entries.
const P13: [[u16; 2]; 47] = [
    [6230, 49],
    [6269, 27],
    [5963, 0],
    [5620, 0],
    [5284, 0],
    [5007, 10],
    [5317, 96],
    [5831, 100],
    [6381, 100],
    [6964, 100],
    [7588, 100],
    [8260, 100],
    [8906, 100],
    [9285, 100],
    [9675, 100],
    [9929, 100],
    [9923, 100],
    [9908, 100],
    [9921, 100],
    [9745, 100],
    [9275, 100],
    [8958, 90],
    [8241, 3],
    [7522, 0],
    [6921, 83],
    [7575, 100],
    [8484, 100],
    [9623, 100],
    [9896, 100],
    [9169, 16],
    [9481, 83],
    [9876, 100],
    [9884, 100],
    [9875, 100],
    [9924, 100],
    [8914, 16],
    [7840, 0],
    [6766, 30],
    [6916, 100],
    [8171, 100],
    [8087, 40],
    [7013, 0],
    [5939, 0],
    [4865, 0],
    [3791, 0],
    [2717, 0],
    [2269, 0],
];
/// `0x7F0888`, 27 entries.
const P14: [[u16; 2]; 27] = [
    [1964, 83],
    [2215, 83],
    [2472, 83],
    [2739, 82],
    [3007, 82],
    [3283, 82],
    [3565, 82],
    [3883, 82],
    [4237, 82],
    [4639, 82],
    [5135, 83],
    [5358, 26],
    [5101, 0],
    [4811, 0],
    [4525, 0],
    [4245, 0],
    [3972, 0],
    [3703, 0],
    [3440, 0],
    [3190, 0],
    [2937, 0],
    [2690, 0],
    [2448, 0],
    [2209, 0],
    [1977, 0],
    [1746, 0],
    [1507, 0],
];
/// `0x7F08F8`, 24 entries.
const P15: [[u16; 2]; 24] = [
    [5570, 100],
    [5753, 100],
    [5937, 100],
    [6122, 100],
    [6308, 100],
    [6495, 100],
    [6684, 100],
    [6873, 100],
    [7060, 98],
    [7028, 12],
    [6873, 0],
    [6500, 0],
    [6054, 0],
    [5617, 0],
    [5169, 0],
    [4725, 0],
    [4284, 0],
    [3849, 0],
    [3420, 0],
    [3003, 0],
    [2597, 0],
    [2323, 0],
    [2222, 0],
    [2132, 0],
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nis_bundle::game_file;
    use crate::nis_events::{self, Env, Track};

    #[test]
    fn a_pattern_plays_a_row_every_fourth_call_then_falls() {
        let mut rev = RevControl::new();
        rev.request([7, 7, 1]);
        let rows = pattern(7);
        let mut seen = Vec::new();
        for _ in 0..(rows.len() * 4 + 2) {
            rev.tick();
            seen.push((rev.state, rev.rpm, rev.throttle));
        }
        // The request's call is the first row's first: three calls on it.
        for call in 0..3 {
            assert_eq!(seen[call].1, f32::from(rows[0][0]));
        }
        assert_eq!(seen[3].1, f32::from(rows[1][0]));
        assert_eq!(seen[6].1, f32::from(rows[1][0]));
        assert_eq!(seen[7].1, f32::from(rows[2][0]));
        // The last row's fourth call ends it, held; the next falls.
        let last = rows.len() * 4 - 1;
        assert_eq!(seen[last - 1].0, 3);
        assert_eq!(seen[last].0, 1);
        assert_eq!(seen[last].1, f32::from(rows[rows.len() - 1][0]));
        let fallen = (f32::from(rows[rows.len() - 1][0]) - 500.0).max(1000.0);
        assert_eq!(seen[last + 1].1, fallen);
        assert_eq!(seen[last + 1].2, 0.0);
    }

    #[test]
    fn a_rev_climbs_for_its_count_and_waits_for_a_pattern() {
        let mut rev = RevControl::new();
        rev.request([8, 3, 100]);
        let mut seen = Vec::new();
        for _ in 0..5 {
            rev.tick();
            seen.push((rev.state, rev.rpm, rev.throttle));
        }
        assert_eq!(
            seen,
            vec![
                (2, 1900.0, 15.0),
                (2, 2800.0, 30.0),
                (2, 3700.0, 45.0),
                (1, 3700.0, 45.0),
                (1, 3200.0, 30.0),
            ]
        );
        // A rev asked during a pattern waits for it to end.
        let mut rev = RevControl::new();
        rev.request([7, 2, 1]);
        rev.tick();
        rev.request([8, 1, 50]);
        rev.tick();
        assert_eq!(rev.state, 3);
        // A pattern's value and an unknown request change nothing it plays.
        rev.request([9, 0, 0]);
        assert_eq!(rev.pattern_value(), 1.0);
    }

    /// The scripted car's rows go to the race's car its slot holds, for its
    /// mover (`nis_mover`), in the records' order (the heapsort's, which is
    /// not stable: the two rows of one frame come out swapped).
    #[test]
    fn the_vehicle_rows_reach_the_race_car() {
        let mut cars = [None; 8];
        cars[0] = Some(0);
        cars[1] = Some(2);
        let text = "EVENT: 0.0f CAR_BRAKE_LOCK 2 0.20
                    EVENT: 0.0f CAR_BURNOUT_ADDITIVE 2 2.5
                    EVENT: 0.0f CAR_BURNOUT_ADDITIVE 3 1.0
";
        let mut env = Env::standard();
        env.mapping = [0, 2, -1, -1, -1, -1, -1, -1];
        let mut track = Track::new(nis_events::load(text));
        let mut actions = Actions::new(cars, PLAYER_VOICE);
        let frame = actions.apply(&track.tick(1.0 / 30.0, &env), 1.0 / 30.0);
        assert_eq!(
            frame.vehicle,
            vec![(2, 5, [2.5, 0.0]), (2, 4, [0.2, 0.0])],
            "{:?}",
            frame.vehicle
        );
        assert_eq!(actions.stores[1].brake_lock, 0.2);
        assert_eq!(actions.applied.get("CAR_BRAKE_LOCK"), Some(&1));
    }

    /// The dispatcher's slot table (`0x827BA8`): each scene car's rows go to
    /// the race car its slot holds, the sound control's to every car alike
    /// (`0x439547` .. `0x4395D9`); a racer's counted as applied when it has
    /// an engine voice to play them.
    #[test]
    fn the_scene_cars_are_the_race_cars_their_slots_hold() {
        // Scene car 1 the player, 2 the first racer, 3 none.
        let mut cars = [None; 8];
        cars[0] = Some(0);
        cars[1] = Some(1);
        let text = "EVENT: 0.0f CAR_TRIGGER_EFFECT 2 CARFX_NITRO 2.0f 3\n\
                    EVENT: 0.0f CAR_TRIGGER_EFFECT 1 CARFX_NOS_BLOWOFF 1.0f 0\n\
                    EVENT: 0.0f CAR_AUDIO_PATTERN 1 5 1.0f\n\
                    EVENT: 0.0f CAR_AUDIO_PATTERN 2 6 1.0f\n\
                    EVENT: 0.0f SCREEN_FLASH 1 1.0f\n\
                    EVENT: 0.0f CAR_HYDRAULIC_EXTEND 1 CAR_WHEEL_RR 1.0f\n";
        let mut env = Env::standard();
        env.mapping = [0, 1, -1, -1, -1, -1, -1, -1];
        env.players = [true, false];
        for racer_voiced in [true, false] {
            let mut voiced = PLAYER_VOICE;
            voiced[1] = racer_voiced;
            let mut track = Track::new(nis_events::load(text));
            let mut actions = Actions::new(cars, voiced);
            let ticked = track.tick(1.0 / 30.0, &env);
            let frame = actions.apply(&ticked, 1.0 / 30.0);
            // Car 1 before car 2; on each, effects 10 to 13 in order.
            assert_eq!(
                frame.effects,
                vec![
                    Effect {
                        car: 0,
                        effect: CARFX_NOS_BLOWOFF,
                        intensity: 1.0,
                        parameter: 0
                    },
                    Effect {
                        car: 1,
                        effect: CARFX_NITRO,
                        intensity: 2.0,
                        parameter: 3
                    },
                ]
            );
            assert_eq!(frame.flashes, 1);
            // Two calls of the sound control at 60 a second: each pattern's
            // first row, the player's throttle 0 to 1 for its voice, the
            // racer's 0 to 100 for its sound-only engine.
            let (rpm, throttle) = frame.player_engine().expect("player");
            assert_eq!(rpm, f32::from(pattern(5)[0][0]));
            assert_eq!(throttle, f32::from(pattern(5)[0][1] as u8) / 100.0);
            let row = |id: i32, k: usize| {
                let [rpm, throttle] = pattern(id)[k];
                (f32::from(rpm), f32::from(throttle as u8))
            };
            assert_eq!(frame.engine_of(1), Some(row(6, 0)));
            assert_eq!(frame.engine_of(2), None, "no scene car is race car 2");
            assert_eq!(actions.stores[0].extend[2], 1.0f32.to_bits());
            let no_voice = "CAR_AUDIO_PATTERN on a car with no engine voice";
            if racer_voiced {
                assert_eq!(actions.applied.get("CAR_AUDIO_PATTERN"), Some(&2));
                assert_eq!(actions.not_applied.get(no_voice), None);
            } else {
                assert_eq!(actions.applied.get("CAR_AUDIO_PATTERN"), Some(&1));
                assert_eq!(actions.not_applied.get(no_voice), Some(&1));
            }
            assert_eq!(actions.applied.get("SCREEN_FLASH"), Some(&1));
            assert_eq!(actions.not_applied.get("SCREEN_FLASH"), None);
            assert_eq!(actions.applied.get("CAR_HYDRAULIC_EXTEND"), Some(&1));
            assert_eq!(
                frame.hydraulics_of(0),
                Some(([0.0; 4], [0.0, 0.0, 1.0, 0.0])),
                "scene car 1 is the player"
            );
            // The effects are asked again every tick until set to 0.
            let again = actions.apply(&track.tick(1.0 / 30.0, &env), 1.0 / 30.0);
            assert_eq!(again.effects.len(), 2);
            // Ten calls in, a row every fourth: each car on its pattern's
            // third row, whether or not the racer has a voice.
            let later = actions.apply(&track.tick(6.0 / 60.0, &env), 6.0 / 60.0);
            assert_eq!(later.engine_of(1), Some(row(6, 2)), "{racer_voiced}");
            assert_eq!(later.engine_of(0), Some(row(5, 2)));
            let (rpm, throttle) = row(5, 2);
            assert_eq!(later.player_engine(), Some((rpm, throttle / 100.0)));
        }
    }

    #[test]
    fn every_intro_applies_its_rows() {
        let (mut scenes, mut all_effects, mut patterns) = (0, 0, 0);
        for scene in 1..=27 {
            let Some(path) = game_file(&format!("NIS/Scene_IntroNis{scene:02}_EvtTrk.txt")) else {
                continue;
            };
            let text = std::fs::read_to_string(path).expect("events");
            let mut track = Track::new(nis_events::load(&text));
            let mut env = Env::standard();
            env.mapping = [0, 1, 2, 3, -1, -1, -1, -1];
            env.players = [true, false];
            let mut cars = [None; 8];
            for (slot, car) in cars.iter_mut().take(4).enumerate() {
                *car = Some(slot);
            }
            let mut actions = Actions::new(cars, PLAYER_VOICE);
            let mut effects = 0;
            for _ in 0..(30 * 20) {
                let frame = actions.apply(&track.tick(1.0 / 30.0, &env), 1.0 / 30.0);
                effects += frame.effects.len();
                for (_, rpm, throttle) in frame.engines {
                    assert!((1000.0..=10_000.0).contains(&rpm));
                    assert!((0.0..=100.0).contains(&throttle));
                }
            }
            assert_eq!(track.index, track.records.len(), "IntroNis{scene:02}");
            all_effects += effects;
            patterns += actions
                .applied
                .get("CAR_AUDIO_PATTERN")
                .copied()
                .unwrap_or(0);
            scenes += 1;
        }
        if scenes == 0 {
            eprintln!("skipped: no game files");
            return;
        }
        // The flames and purges, and the player's car's patterns, are there.
        assert!(all_effects > 0 && patterns > 0, "{all_effects} {patterns}");
    }
}
