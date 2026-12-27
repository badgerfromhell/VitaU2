//! The Car Specialties shop's Hydraulics (`tools/research-specialties/
//! HYDRAULICS.md`, built on research note N22): the buttons' controls, the
//! lift each corner slews to, the bounce's push, and the garage's preview.
//!
//! - **The level** (car slot 161, the descriptor's `+0x581`) does not
//!   scale the lift (`0x61BCD0`): 0 ignores every event, 1 to 3 lift alike,
//!   and 2 or 3 take the pressure's second axis (`0x4079A2`).
//! - **The controls** (`0x4078A0`, `0x407400`, `0x407370`): Bounce
//!   (`0xA5`) or Pressure (`0xAA`) held over 0.22 s enters its mode, only at
//!   or under 10 mph to start and 30 to keep; the direction past 0.8 picks
//!   the pair of corners: bounce their amplitude, pressure their target.
//! - **The lift** (`0x5A51B0`): each corner's extension slews at 0.5 a
//!   second to `target x 0.2`, at least 0.2 on a bouncing pair; the body
//!   stands that much taller there (`0x59E0C0`). While anything touches the
//!   body, and 0.3 s after ([`Lift::touch`]), nothing moves and nothing
//!   pushes.
//! - **The push**: once the pair is up, each bouncing wheel on the ground
//!   is pushed up `(0.9 - 0.3 v_up) x amplitude x mass` (`0x7FC094`).
//!
//! - **The garage's preview** (`0x4A6030`, `0x4A6670`): while the
//!   Hydraulics list is open the turntable car's corners hop by the
//!   browsed level's pattern out of `.data` (`0x7F6864 + 0x114 L`), the
//!   body on the plane through them and each wheel lowered in the body,
//!   with the front end's samples `0x59..0x5D`.
//!
//! Corners are 0 front left, 1 front right, 2 rear right, 3 rear left as
//! the masks read (0 and 1 the front, 2 and 3 the rear).

/// The events (`0x7FB090`): the two buttons and their axes.
pub const BOUNCE: u8 = 0xA5;
pub const PRESSURE: u8 = 0xAA;
/// Over this long held, a button enters its mode (`0x783B10`), seconds.
pub const HOLD_S: f32 = 0.22;
/// A direction past this picks its corners (`0x783B08`).
pub const PICK: f32 = 0.8;
/// Under this both pressure axes clear the latch (`0x783B0C`).
pub const LATCH_CLEAR: f32 = 0.2;
/// Miles an hour: a mode starts at or under 10 and holds at or under 30.
pub const START_MPH: f32 = 10.0;
pub const KEEP_MPH: f32 = 30.0;
const MPH_PER_MS: f32 = 2.237;
/// The lift: its rate a second (`0x7FC098`), the target's scale
/// (`0x7FC09C`) and a bouncing pair's floor (`0x7FC08C`).
pub const SLEW: f32 = 0.5;
pub const TARGET_SCALE: f32 = 0.2;
pub const PAIR_FLOOR: f32 = 0.2;
/// A wheel's ground field under this stops every push (`0x7FC090`).
pub const GROUND_MIN: f32 = -0.01;

/// The player's buttons and what they set (`driver+0x2F9..0x310`, the
/// car's `+0x1EC` bounce and `+0x1FC` pressure).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Controls {
    /// The fitted part's level, 0 none.
    pub level: u8,
    held: u8,
    pub mode: u8,
    start: f32,
    /// `+0x304` X and `+0x308` Y for the bounce, `+0x30C` and `+0x310` for
    /// the pressure.
    pub axes: [f32; 4],
    latch: i8,
    pub bounce: [f32; 4],
    pub pressure: [f32; 4],
    /// The two buttons, Bounce and Pressure, as last held ([`Self::press`]),
    /// and the seconds the hold is timed on.
    was: [bool; 2],
    clock: f32,
}

impl Controls {
    /// The fitted part's `level`. With none nothing is held, asked for or
    /// raised: the original's controls are the driver's and its lift the
    /// car's, both new with a car, where the port's outlive its change.
    pub fn fit(&mut self, level: u8, lift: &mut Lift) {
        self.level = level;
        if level == 0 {
            *self = Controls {
                was: self.was,
                clock: self.clock,
                ..Controls::default()
            };
            *lift = Lift::default();
        }
    }

    /// The two buttons held this frame, `dt` seconds after the last, and the
    /// stick while a pad is there (x right, y forward, as the PC's `_SEL`
    /// axes; I): their events.
    pub fn press(&mut self, held: [bool; 2], stick: Option<[f32; 2]>, dt: f32) {
        self.clock += dt;
        let now = self.clock;
        for (k, id) in [BOUNCE, PRESSURE].into_iter().enumerate() {
            if held[k] != self.was[k] {
                self.event(id, u8::from(held[k]), now);
            }
        }
        self.was = held;
        if let Some([x, y]) = stick.filter(|_| held.contains(&true)) {
            let byte = |axis: f32| (128.0 - 128.0 * axis).clamp(0.0, 255.0) as u8;
            let (x_id, y_id) = if held[0] { (0xA9, 0xA8) } else { (0xAD, 0xAE) };
            self.event(x_id, byte(x), now);
            self.event(y_id, byte(y), now);
        }
    }

    /// An event (`0x4078EB`): a button pressed (`value` non-zero) or let go
    /// at `now` seconds, or an axis byte `u` (`(u - 128) x -1/128`).
    pub fn event(&mut self, id: u8, value: u8, now: f32) {
        if self.level == 0 {
            return;
        }
        let axis = (f32::from(value) - 128.0) * (-1.0 / 128.0);
        match id {
            BOUNCE | PRESSURE => {
                if value != 0 {
                    if self.held == 0 {
                        self.start = now;
                    }
                    self.held = id;
                } else {
                    if self.mode != 0 {
                        self.mode = 0;
                        self.start = 0.0;
                    }
                    self.held = 0;
                }
            }
            0xA6 | 0xA8 => self.axes[1] = axis,
            0xA7 | 0xA9 => self.axes[0] = axis,
            0xAB | 0xAD => {
                self.axes[3] = axis;
                self.clear_latch();
            }
            0xAC | 0xAE if self.level > 1 => {
                self.axes[2] = axis;
                self.clear_latch();
            }
            _ => {}
        }
    }

    fn clear_latch(&mut self) {
        if self.axes[3].abs() < LATCH_CLEAR && self.axes[2].abs() < LATCH_CLEAR {
            self.latch = 0;
        }
    }

    /// Whether the car may use them (`0x407370`): at or under 30 mph held,
    /// 10 to start.
    pub fn eligible(&self, speed_ms: f32) -> bool {
        let mph = speed_ms.abs() * MPH_PER_MS;
        mph <= if self.mode != 0 { KEEP_MPH } else { START_MPH }
    }

    /// A frame (`0x407400`): the mode by the button held, and what it sets;
    /// `status` the corners' lift states ([`Lift::status`]).
    pub fn frame(&mut self, speed_ms: f32, status: [u8; 4]) {
        self.update(self.clock, speed_ms, status);
    }

    /// [`Self::frame`] at `now` seconds.
    pub fn update(&mut self, now: f32, speed_ms: f32, status: [u8; 4]) {
        if self.level == 0 {
            return;
        }
        if !self.eligible(speed_ms) {
            self.bounce = [0.0; 4];
            self.pressure = [0.0; 4];
            self.mode = 0;
            self.axes[0] = 0.0;
            self.axes[1] = 0.0;
            self.axes[3] = 0.0;
            return;
        }
        if self.held != 0 && self.mode == 0 && now - self.start > HOLD_S {
            self.mode = if self.held == PRESSURE { 1 } else { 2 };
        }
        match self.mode {
            2 => {
                self.bounce = [0.0; 4];
                let (x, y) = (self.axes[0], self.axes[1]);
                let (corners, size) = if y < -PICK {
                    ([2, 3], -y)
                } else if y > PICK {
                    ([0, 1], y)
                } else if x < -PICK {
                    ([1, 2], -x)
                } else if x > PICK {
                    ([0, 3], x)
                } else {
                    return;
                };
                for corner in corners {
                    self.bounce[corner] = size;
                }
            }
            1 => {
                let mask: u8 = if self.axes[3] < -PICK {
                    0xC
                } else if self.axes[3] > PICK {
                    0x3
                } else if self.axes[2] < -PICK {
                    0x6
                } else if self.axes[2] > PICK {
                    0x9
                } else {
                    return;
                };
                let chosen = |corner: usize| mask & (1 << corner) != 0;
                if self.latch == 0 {
                    let any_down = (0..4).any(|corner| chosen(corner) && status[corner] == 0);
                    let any_up = (0..4).any(|corner| chosen(corner) && status[corner] == 1);
                    if any_down {
                        self.latch = 1;
                    } else if any_up {
                        self.latch = -1;
                    }
                }
                if self.latch != 0 {
                    for corner in (0..4).filter(|&corner| chosen(corner)) {
                        self.pressure[corner] = if self.latch > 0 { 1.0 } else { 0.0 };
                    }
                }
            }
            _ => {}
        }
    }
}

/// The corners' lift (`0x5A51B0`, the full mover).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lift {
    /// Each corner's extension, metres, subtracted from its wheel's local
    /// height.
    pub extension: [f32; 4],
    /// 0 at rest, 1 up at its target, 2 rising, 3 falling.
    pub status: [u8; 4],
    /// The seconds its body's last touch still holds it.
    touched: f32,
}

/// How long a contact's event outlives its last touch, seconds
/// (`0x592BD0`).
const TOUCH_S: f32 = 0.3;

/// The pair a bounce lifts (`0x5A52C0`): front, rear, or a diagonal.
pub fn pair_mask(bounce: [f32; 4]) -> u8 {
    let on = |corner: usize| bounce[corner] != 0.0;
    if on(0) || on(1) {
        0xC
    } else if on(2) || on(3) {
        0x3
    } else if on(1) && on(2) || on(0) && on(3) {
        0x20
    } else {
        0
    }
}

impl Lift {
    /// The body touched the world, a prop or another car (its byte `+0x18`,
    /// up with each contact's event, down at its end; `0x5A51C3`).
    pub fn touch(&mut self) {
        self.touched = TOUCH_S;
    }

    /// A physics step of `dt` seconds; whether a bounce may push (the pair
    /// set and every masked corner up at the floor). Held by a touch, every
    /// corner stays where it is and none pushes.
    pub fn step(&mut self, dt: f32, bounce: [f32; 4], pressure: [f32; 4]) -> bool {
        if self.touched > 0.0 {
            self.touched -= dt;
            return false;
        }
        let mask = pair_mask(bounce);
        for corner in 0..4 {
            let mut target = pressure[corner] * TARGET_SCALE;
            if mask & (1 << corner) != 0 {
                target = target.max(PAIR_FLOOR);
            }
            let current = self.extension[corner];
            if current < target {
                self.extension[corner] = (current + dt * SLEW).min(target);
                self.status[corner] = 2;
            } else if current > target {
                self.extension[corner] = (current - dt * SLEW).max(0.0).max(target.min(0.0));
                self.status[corner] = 3;
            }
            if self.extension[corner] == target {
                self.status[corner] = u8::from(target > 0.0);
            }
        }
        mask != 0
            && (0..4)
                .filter(|corner| mask & (1 << corner) != 0)
                .all(|corner| self.extension[corner] >= PAIR_FLOOR)
    }
}

/// The push at each bouncing wheel (`0x5A5384..`): `ground` each wheel's
/// ground field, `v_up` its point's speed along the ground's normal,
/// `mass` the body's; none if any bouncing wheel's ground is under
/// [`GROUND_MIN`], none at a wheel moving down or already up past 3 m/s,
/// where the push would pull. A wheel pushed marks its corner for the
/// frame (`+0x408..0x40B`): the bounce's sound and its style points.
pub fn pushes(bounce: [f32; 4], ground: [f32; 4], v_up: [f32; 4], mass: f32) -> [Option<f32>; 4] {
    let bouncing = |corner: usize| bounce[corner] != 0.0;
    if (0..4).any(|corner| bouncing(corner) && ground[corner] < GROUND_MIN) {
        return [None; 4];
    }
    std::array::from_fn(|corner| {
        (bouncing(corner) && v_up[corner] >= 0.0)
            .then(|| (0.9 - 0.3 * v_up[corner]) * bounce[corner] * mass)
            .filter(|&push| push > 0.0)
    })
}

/// `0x5ED290`: a corner is asked to bounce.
pub fn bouncing(bounce: [f32; 4]) -> bool {
    bounce.iter().any(|&amplitude| amplitude > 0.0)
}

/// `0x5ED300`: a corner stands raised (`+0x3F8..0x404`) or its pressure
/// asks it to.
pub fn raised(extension: [f32; 4], pressure: [f32; 4]) -> bool {
    extension
        .iter()
        .chain(&pressure)
        .any(|&corner| corner > 0.0)
}

/// The hydraulics' sounds (`CARSFX_Hydraulics`, `0x47DD40`), the player's
/// car's, out of `SOUND/NOS/Hydraulics_00_MB.abk`: per corner
/// `FX_Hydraulic` as its extension starts rising (IN3 1) or falling (IN3
/// 2), ended when it settles; one `FX_Hydr_Bounce` a push while none plays.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sounds {
    corners: [Option<u32>; 4],
    last: [u8; 4],
    /// The bounce's handle and the seconds since its start.
    bounce: Option<(u32, f32)>,
    next: u32,
}

/// The bank's slot (`car_sounds::slot::HYDRAULICS`) and its two events.
pub const FX_HYDRAULIC: u16 = 0x6508;
pub const FX_HYDR_BOUNCE: u16 = 0x6048;
const HANDLE_BASE: u32 = 0xFFD0_0000;
/// A bounce counts as playing this long before the sound thread's word on it
/// does (ours: the thread starts it within a tick).
const START_GRACE_S: f32 = 0.1;

impl Sounds {
    fn handle(&mut self) -> u32 {
        self.next = (self.next + 1) & 0xF_FFFF;
        HANDLE_BASE | self.next.max(1)
    }

    /// A frame of `dt` seconds: the corners' lift states, whether a bounce
    /// pushed, and `gain`, channel 0's of the hydraulics' own sound object
    /// (`0x10080`), into `out`. `0x4615E0` writes it into every sound held
    /// each update, held to 0..0x7FFF: a corner's IN4, the bounce's IN2 (the
    /// 28,500 of its start, `0x47DEC1`, is over before it is heard). The
    /// pan, IN5, stays the 0 it is made with.
    pub fn update(
        &mut self,
        slot: usize,
        status: [u8; 4],
        pushed: bool,
        gain: i32,
        dt: f32,
        alive: &dyn Fn(u32) -> bool,
        out: &mut Vec<crate::sound_bank::Command>,
    ) {
        use crate::sound_bank::{Command, Payload};
        let gain = gain.clamp(0, 0x7FFF);
        for corner in 0..4 {
            if let Some(handle) = self.corners[corner] {
                if !alive(handle) && self.last[corner] < 2 {
                    self.corners[corner] = None;
                }
            }
        }
        if let Some((handle, age)) = self.bounce.as_mut() {
            *age += dt;
            if *age >= START_GRACE_S && !alive(*handle) {
                self.bounce = None;
            }
        }
        let bounce = Payload::new(&[0, 0, gain, 0]);
        match self.bounce {
            Some((handle, _)) => out.push(Command::Update {
                handle,
                payload: bounce,
            }),
            None if pushed => {
                let handle = self.handle();
                self.bounce = Some((handle, 0.0));
                out.push(Command::Start {
                    handle,
                    slot,
                    event: FX_HYDR_BOUNCE,
                    payload: bounce,
                });
            }
            None => {}
        }
        for corner in 0..4 {
            let now = status[corner];
            if now != self.last[corner] {
                // Ended at once (`0x735550`): asked to stop, the event hisses
                // on for another 0.8 s.
                if let Some(old) = self.corners[corner].take() {
                    out.push(Command::Kill { handle: old });
                }
                if now >= 2 {
                    let handle = self.handle();
                    self.corners[corner] = Some(handle);
                    out.push(Command::Start {
                        handle,
                        slot,
                        event: FX_HYDRAULIC,
                        payload: Payload::new(&[0, 0, 0, i32::from(now - 1), gain, 0]),
                    });
                }
                self.last[corner] = now;
            } else if let Some(handle) = self.corners[corner] {
                out.push(Command::Update {
                    handle,
                    payload: Payload::new(&[0, 0, 0, i32::from(now.max(2) - 1), gain, 0]),
                });
            }
        }
    }

    /// Every sound cut (a car switch, the part taken off).
    pub fn stop_all(&mut self, out: &mut Vec<crate::sound_bank::Command>) {
        for handle in self.corners.iter_mut().filter_map(Option::take) {
            out.push(crate::sound_bank::Command::Kill { handle });
        }
        if let Some((handle, _)) = self.bounce.take() {
            out.push(crate::sound_bank::Command::Kill { handle });
        }
        self.last = [0; 4];
    }
}

/// The original's sine (`0x43C350`): the angle in radians turned into a
/// 16-bit angle (`x 10430.378`, `0x78423C`, truncated, `0x75BED4`), folded
/// into a quarter turn and summed by the odd series to the ninth power
/// (`0x43C2B0`, `0x786D88..0x786D94`). HYDRAULICS.md read it as a cosine;
/// the series starts at `x`, so it is a sine.
pub fn sine(radians: f32) -> f32 {
    let angle = ((radians * 10430.378) as i64) as u16;
    let mut x = f32::from(angle) * 9.587_38e-5;
    let mut sign = 1.0;
    if x >= 4.712_389 {
        x -= std::f32::consts::TAU;
    } else if x >= std::f32::consts::FRAC_PI_2 {
        x -= std::f32::consts::PI;
        sign = -1.0;
    }
    let x2 = x * x;
    let x5 = x2 * x * x2;
    let x7 = x5 * x2;
    (x7 * x2 * 2.755_73e-6 + (x5 * 0.008_333_33 + (x - x2 * x * 0.166_667)) - x7 * 1.984_13e-4)
        * sign
}

/// One term of a corner's pattern (`B + 0x24 + 20 (3k + j)`): on, its
/// amplitude, its rate on the clock, its phase and its offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Term {
    pub on: bool,
    pub amplitude: f32,
    pub rate: f32,
    pub phase: f32,
    pub offset: f32,
}

const NO_TERM: Term = Term {
    on: false,
    amplitude: 0.0,
    rate: 0.0,
    phase: 0.0,
    offset: 0.0,
};

const fn term(on: bool, amplitude: f32, rate: f32, phase: f32, offset: f32) -> Term {
    Term {
        on,
        amplitude,
        rate,
        phase,
        offset,
    }
}

/// A level's preview record (`0x7F6864 + 0x114 L`, `.data` of
/// `SPEED2.EXE`, decoded offline by
/// `tools/research-specialties/scratch/hydpreview.py`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreviewLevel {
    /// `+0x00`: the clock's rate.
    pub clock_rate: f32,
    /// `+0x04` and `+0x08`: the slew's rate and scale (a frame's step is
    /// `dt x scale x rate`); the scale is also the targets'.
    pub slew_rate: f32,
    pub scale: f32,
    /// `+0x0C`: the most a wheel drops in the body (`+0x178`, less the
    /// base).
    pub top: f32,
    /// `+0x10`: every corner's base height.
    pub base: f32,
    /// `+0x14`: the pitch's scale (`+0x17C`), 0 at every level.
    pub pitch_scale: f32,
    /// `+0x18`, `+0x1C`: a corner's state held to these.
    pub low: f32,
    pub high: f32,
    /// `+0x20`: 0 makes each state 0 or 1.
    pub continuous: bool,
    pub terms: [[Term; 3]; 4],
}

/// Levels 1, 2 and 3 (`0x7F6978`, `0x7F6A8C`, `0x7F6BA0`).
pub const PREVIEW_LEVELS: [PreviewLevel; 3] = [
    PreviewLevel {
        clock_rate: 4.0,
        slew_rate: 4.0,
        scale: 0.1,
        top: 1.0,
        base: 0.01,
        pitch_scale: 0.0,
        low: 0.0,
        high: 1.0,
        continuous: false,
        terms: [
            [
                term(true, 1.0, 0.5, 0.0, -0.25),
                term(true, 1.0, 2.123, 40.0, 0.0),
                NO_TERM,
            ],
            [
                term(true, 1.0, 0.678, 40.0, -0.25),
                term(true, 1.0, 2.0, 0.0, 0.0),
                NO_TERM,
            ],
            [NO_TERM; 3],
            [NO_TERM; 3],
        ],
    },
    PreviewLevel {
        clock_rate: 5.0,
        slew_rate: 4.0,
        scale: 0.1,
        top: 1.0,
        base: 0.01,
        pitch_scale: 0.0,
        low: 0.0,
        high: 1.0,
        continuous: false,
        terms: [
            [
                term(true, 1.0, 0.9, 0.0, -0.15),
                term(true, 1.0, 0.5, 36.0, 0.0),
                term(true, -1.0, 0.4, 0.0, -1.0),
            ],
            [
                term(true, 1.0, 0.9, 40.0, -0.15),
                term(true, 1.0, 0.5, 10.0, 0.0),
                term(true, -1.0, 0.4, 0.0, -1.0),
            ],
            [
                term(true, 1.0, 0.8, 40.0, 0.0),
                term(false, 1.0, 0.5, 36.0, 0.0),
                term(true, 1.0, 0.4, 0.0, -1.0),
            ],
            [
                term(true, 1.0, 0.8, 0.0, 0.0),
                term(false, 1.0, 0.5, 10.0, 0.0),
                term(true, 1.0, 0.4, 0.0, -1.0),
            ],
        ],
    },
    PreviewLevel {
        clock_rate: 4.0,
        slew_rate: 4.0,
        scale: 0.5,
        top: 0.15,
        base: 0.0,
        pitch_scale: 0.0,
        low: 0.0,
        high: 0.0,
        continuous: false,
        terms: [[NO_TERM; 3]; 4],
    },
];

/// Outside a level (`0x4A6030`'s defaults): the slew's rate
/// (`0x78E014`) and scale, the drop's top; a snap's rate (`0x78E018`,
/// `0x78E01C`) and, but into level 3, its top (`0x78E024`); the
/// diagonal coupling (`0x78E010`); the clock's wrap (`0x78E020`).
pub const PREVIEW_IDLE_RATE: f32 = 2.5;
pub const PREVIEW_IDLE_SCALE: f32 = 0.1;
pub const PREVIEW_IDLE_TOP: f32 = 10.0;
pub const PREVIEW_SNAP_RATE: f32 = 20.0;
pub const PREVIEW_SNAP_TOP: f32 = 0.15;
pub const PREVIEW_COUPLING: f32 = 0.1;
pub const PREVIEW_CLOCK_WRAP: f32 = 1e13;

/// The front end's samples the preview plays (`0x458520`): a level 1 even
/// corner rising and falling, a level 2 odd corner's, and the rear's and
/// the front's settling (only after a corner passed its top, which no
/// level's heights reach).
pub const SOUND_L1_RISE: i32 = 0x59;
pub const SOUND_L1_FALL: i32 = 0x5A;
pub const SOUND_L2_RISE: i32 = 0x5B;
pub const SOUND_L2_FALL: i32 = 0x5D;
pub const SOUND_REAR_REST: i32 = 0x58;
pub const SOUND_FRONT_REST: i32 = 0x5C;

/// The garage's preview of the Hydraulics list (`0x4A6030`, run by
/// GarageMain's update `0x4D82D0`): the turntable car's four corner
/// heights hopping by the browsed level's pattern. Its fields are
/// GarageMain's `+0x174..+0x1B0`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Preview {
    /// `+0x174`: the level the pattern last ran.
    pub level: u8,
    /// `+0x178`: how far a wheel may drop in the body.
    pub top: f32,
    /// `+0x17C`: the pitch, `((h0 + h1) - (h2 + h3)) / 2 x` the level's
    /// pitch scale (0 at every level).
    pub pitch: f32,
    /// `+0x180`: the pattern's clock.
    pub clock: f32,
    /// `+0x184`: each corner's height, metres.
    pub heights: [f32; 4],
    /// `+0x194`: a corner has passed its top since it last rested.
    over: [bool; 4],
    /// `+0x1A4`: 0 resting, 1 at its full height, 2 rising, 3 falling or
    /// held.
    pub states: [u8; 4],
}

impl Preview {
    /// A frame of `dt` seconds. `level` is the browsed part's (slot 161,
    /// the part's byte 5 >> 5) while the Hydraulics list is open
    /// (`0x8363F8`) and the car is ready, else 0; `suspension` is lane 0
    /// of the fitted suspension times the stock record's `+0x714` (front)
    /// and `+0x718` (rear), or zeros when nothing is fitted
    /// (`0x5A6580(5)`). The front end's samples go to `sounds`.
    pub fn update(&mut self, level: u8, suspension: [f32; 2], dt: f32, sounds: &mut Vec<i32>) {
        let mut top = PREVIEW_IDLE_TOP;
        let mut rate = PREVIEW_IDLE_RATE;
        let mut scale = PREVIEW_IDLE_SCALE;
        let mut pitch_scale = 0.0;
        let mut base = [0.0f32; 4];
        let mut state = [0.0f32; 4];
        // A change of level restarts the clock; one to or from 3 snaps,
        // the bases taken from level 3 this frame, and none at all for the
        // frame of any other change (`0x4A60C1..0x4A60EE`).
        let mut snap = false;
        let mut bases_of = level;
        if self.level != level {
            bases_of = 0;
            if self.level == 3 || level == 3 {
                bases_of = 3;
                snap = true;
            }
            self.clock = 0.0;
        }
        if (1..=3).contains(&bases_of) {
            base = [PREVIEW_LEVELS[usize::from(bases_of) - 1].base; 4];
            if suspension != [0.0; 2] {
                base[0] += suspension[0];
                base[1] += suspension[0];
                base[2] += suspension[1];
                base[3] += suspension[1];
            }
        }
        // A snap runs until every corner is at its base (`0x4A61AF`).
        let snapping = snap && (0..4).any(|k| self.heights[k] != base[k]);
        if snapping {
            rate = PREVIEW_SNAP_RATE;
            if level != 3 {
                top = PREVIEW_SNAP_TOP;
            }
        } else if !(1..=3).contains(&level) {
            self.level = 0;
        } else {
            let table = &PREVIEW_LEVELS[usize::from(level) - 1];
            for (k, terms) in table.terms.iter().enumerate() {
                let mut s = 0.0f32;
                for t in terms.iter().filter(|t| t.on) {
                    s += sine(self.clock * t.rate + t.phase) * t.amplitude + t.offset;
                }
                if !table.continuous {
                    s = if s <= 0.0 { 0.0 } else { 1.0 };
                }
                let held = if table.low < s { s } else { table.low };
                state[k] = if table.high < held { table.high } else { held };
            }
            rate = table.slew_rate;
            scale = table.scale;
            top = table.top;
            pitch_scale = table.pitch_scale;
            self.clock += dt * table.clock_rate;
            if self.clock > PREVIEW_CLOCK_WRAP {
                self.clock = 0.0;
            }
            self.level = level;
        }
        // The targets: each corner by itself and its diagonal, less a
        // tenth of the other two, at most 1 (`0x4A6350..0x4A6408`).
        let c = PREVIEW_COUPLING;
        let mix = |a: f32, b: f32| (a - c * b).min(1.0);
        let targets = [
            mix(state[2] + state[0], state[3] + state[1]) * scale + base[0],
            mix(state[3] + state[0], state[2] + state[1]) * scale + base[1],
            mix(state[3] + state[1], state[2] + state[0]) * scale + base[2],
            mix(state[2] + state[1], state[3] + state[0]) * scale + base[3],
        ];
        self.top = top + base.iter().copied().fold(f32::MIN, f32::max);
        let step = dt * scale * rate;
        for k in 0..4 {
            let was = self.heights[k];
            let h = &mut self.heights[k];
            if (*h - targets[k]).abs() < step {
                *h = targets[k];
            } else if *h > targets[k] {
                *h -= step;
            } else if *h < targets[k] {
                *h += step;
            }
            let h = *h;
            let even = k % 2 == 0;
            let old = self.states[k];
            let new = if h <= base[k] {
                if self.over[k] && even {
                    sounds.push(if k / 2 != 0 {
                        SOUND_REAR_REST
                    } else {
                        SOUND_FRONT_REST
                    });
                }
                self.over[k] = false;
                0
            } else if h > self.top {
                self.over[k] = true;
                0
            } else if base[k] + scale <= h {
                1
            } else if h <= was {
                if old != 3 {
                    match level {
                        1 if even => sounds.push(SOUND_L1_FALL),
                        2 if !even => sounds.push(SOUND_L2_FALL),
                        _ => {}
                    }
                }
                3
            } else {
                if old != 2 {
                    match level {
                        1 if even => sounds.push(SOUND_L1_RISE),
                        2 if !even => sounds.push(SOUND_L2_RISE),
                        _ => {}
                    }
                }
                2
            };
            self.states[k] = new;
        }
        let [h0, h1, h2, h3] = self.heights;
        self.pitch = ((h1 + h0) * 0.5 - (h3 + h2) * 0.5) * pitch_scale;
    }

    /// Whether the turntable car stands as it would without it.
    pub fn is_flat(&self) -> bool {
        self.heights == [0.0; 4]
    }
}

/// What the preview's heights do to the turntable car (`0x4A6670`), as a
/// change to its pose: the body on the plane through its four corners'
/// heights over the disc, and each wheel lowered in the body by its
/// corner's height, at most [`Preview::top`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stance {
    /// Metres up.
    pub lift: f32,
    /// Radians, nose up and left side up positive, as
    /// `chassis_ground::place_car_point` takes them.
    pub pitch: f32,
    pub roll: f32,
    /// Metres each wheel goes down in the body.
    pub drop: [f32; 4],
}

/// The stance of `heights` (`0x4A6670`): `wheels` each wheel's forward and
/// left offset in the body, `rest` the four wheels' mean of radius less
/// their mount's height, which the original stands the body on and
/// divides by the plane's up (`0x4A6670`'s `+0x20 - +0x18`).
///
/// The original builds the body's rows from the two diagonals' sums,
/// forward `(P1 - P2) + (P0 - P3)` and left `(P0 - P1) + (P3 - P2)`, each
/// made a unit, up their cross; here those two give the pitch and the
/// roll.
pub fn stance(heights: [f32; 4], top: f32, wheels: [[f32; 2]; 4], rest: f32) -> Stance {
    let p = |k: usize| [wheels[k][0], wheels[k][1], heights[k]];
    let sum = |a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]| {
        [
            a[0] - b[0] + c[0] - d[0],
            a[1] - b[1] + c[1] - d[1],
            a[2] - b[2] + c[2] - d[2],
        ]
    };
    let unit = |v: [f32; 3]| {
        let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if n > 0.0 {
            [v[0] / n, v[1] / n, v[2] / n]
        } else {
            v
        }
    };
    let forward = unit(sum(p(1), p(2), p(0), p(3)));
    let left = unit(sum(p(0), p(1), p(3), p(2)));
    let up_z = forward[0] * left[1] - forward[1] * left[0];
    // Whichever way round the wheels are listed, nose up and left up are
    // positive.
    let pitch = (forward[2] * forward[0].signum()).atan2(forward[0].abs());
    let roll = (left[2] * left[1].signum()).atan2(left[1].abs());
    let mean = heights.iter().sum::<f32>() * 0.25;
    let lift = if up_z.abs() > 0.0 {
        mean + rest * (1.0 / up_z.abs() - 1.0)
    } else {
        mean
    };
    Stance {
        lift,
        pitch,
        roll,
        drop: heights.map(|h| h.min(top)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(controls: &mut Controls, id: u8, held_s: f32) {
        controls.event(id, 1, 0.0);
        controls.update(held_s, 0.0, [0; 4]);
    }

    /// A car raised and bouncing, the button still held, changed for one with
    /// no hydraulics: it stands level at once and nothing is asked of it,
    /// nor when the part comes back before the button is pressed again.
    #[test]
    fn no_part_leaves_nothing_raised() {
        let mut controls = Controls::default();
        let mut lift = Lift::default();
        controls.fit(2, &mut lift);
        let run = |controls: &mut Controls, lift: &mut Lift, held: [bool; 2]| {
            for _ in 0..60 {
                controls.press(held, Some([0.0, 1.0]), 1.0 / 60.0);
                controls.frame(2.0, lift.status);
                lift.step(1.0 / 60.0, controls.bounce, controls.pressure);
            }
        };
        run(&mut controls, &mut lift, [false, true]);
        assert!(controls.pressure.contains(&1.0) && raised(lift.extension, controls.pressure));
        run(&mut controls, &mut lift, [false, false]);
        run(&mut controls, &mut lift, [true, false]);
        assert!(bouncing(controls.bounce));
        controls.fit(0, &mut lift);
        assert_eq!(lift, Lift::default());
        assert!(!bouncing(controls.bounce) && !raised(lift.extension, controls.pressure));
        assert_eq!(controls.mode, 0);
        run(&mut controls, &mut lift, [true, false]);
        assert_eq!(lift, Lift::default());
        controls.fit(2, &mut lift);
        run(&mut controls, &mut lift, [true, false]);
        assert_eq!((controls.mode, lift.extension), (0, [0.0; 4]));
        run(&mut controls, &mut lift, [false, false]);
        run(&mut controls, &mut lift, [true, false]);
        assert_eq!(controls.mode, 2);
    }

    /// HYDRAULICS.md's tests: the level gates; 0.21 s no mode, 0.23 s the
    /// button's; the speeds; the bounce's corners.
    #[test]
    fn the_controls_follow_the_original() {
        let mut none = Controls::default();
        press(&mut none, BOUNCE, 1.0);
        assert_eq!(none.mode, 0);

        let mut one = Controls {
            level: 1,
            ..Controls::default()
        };
        one.event(0xAC, 0, 0.0);
        assert_eq!(one.axes[2], 0.0, "level 1 ignores the second axis");
        let mut two = Controls {
            level: 2,
            ..Controls::default()
        };
        two.event(0xAC, 0, 0.0);
        assert_eq!(two.axes[2], 1.0);

        let mut c = Controls {
            level: 1,
            ..Controls::default()
        };
        press(&mut c, BOUNCE, 0.21);
        assert_eq!(c.mode, 0);
        c.update(0.23, 0.0, [0; 4]);
        assert_eq!(c.mode, 2);
        let mut p = Controls {
            level: 1,
            ..Controls::default()
        };
        press(&mut p, PRESSURE, 0.23);
        assert_eq!(p.mode, 1);

        // 11 mph: no start; 25 mph held; 31 drops and clears.
        let mut s = Controls {
            level: 1,
            ..Controls::default()
        };
        s.event(BOUNCE, 1, 0.0);
        s.update(0.3, 11.0 / MPH_PER_MS, [0; 4]);
        assert_eq!(s.mode, 0);
        s.update(0.3, 0.0, [0; 4]);
        assert_eq!(s.mode, 2);
        s.update(0.4, 25.0 / MPH_PER_MS, [0; 4]);
        assert_eq!(s.mode, 2);
        s.axes[2] = 0.5;
        s.update(0.5, 31.0 / MPH_PER_MS, [0; 4]);
        assert_eq!(s.mode, 0);
        assert_eq!(s.axes[2], 0.5, "+0x30C survives");

        // The bounce's corners by the stick.
        let mut b = Controls {
            level: 1,
            ..Controls::default()
        };
        press(&mut b, BOUNCE, 0.3);
        b.axes[1] = 0.9;
        b.update(0.4, 0.0, [0; 4]);
        assert_eq!(b.bounce, [0.9, 0.9, 0.0, 0.0]);
        b.axes[1] = -0.9;
        b.update(0.5, 0.0, [0; 4]);
        assert_eq!(b.bounce, [0.0, 0.0, 0.9, 0.9]);
        b.axes[1] = 0.0;
        b.axes[0] = -0.85;
        b.update(0.6, 0.0, [0; 4]);
        assert_eq!(b.bounce, [0.0, 0.85, 0.85, 0.0]);

        // The pressure's latch raises a pair at rest.
        let mut q = Controls {
            level: 1,
            ..Controls::default()
        };
        press(&mut q, PRESSURE, 0.3);
        q.axes[3] = 0.9;
        q.update(0.4, 0.0, [0; 4]);
        assert_eq!(q.pressure, [1.0, 1.0, 0.0, 0.0]);
    }

    /// The lift: 0 to 0.2 at 0.01 s a step in 40 steps, rising then up; back
    /// down falling then at rest; a bouncing pair floored at 0.2.
    #[test]
    fn the_lift_slews_at_half_a_metre_a_second() {
        let mut lift = Lift::default();
        let pressure = [1.0, 0.0, 0.0, 0.0];
        // Forty steps of 0.005, the last landing on the target (41 in f32).
        let mut steps = 0;
        while lift.status[0] != 1 && steps < 50 {
            lift.step(0.01, [0.0; 4], pressure);
            steps += 1;
            if lift.status[0] != 1 {
                assert_eq!(lift.status[0], 2, "{steps}");
            }
        }
        assert!((40..=41).contains(&steps), "{steps}");
        assert!((lift.extension[0] - 0.2).abs() < 1e-5);
        lift.step(0.01, [0.0; 4], [0.0; 4]);
        assert_eq!(lift.status[0], 3);
        for _ in 0..41 {
            lift.step(0.01, [0.0; 4], [0.0; 4]);
        }
        assert_eq!((lift.extension[0], lift.status[0]), (0.0, 0));
        let mut pair = Lift::default();
        let mut ready = false;
        for _ in 0..42 {
            ready = pair.step(0.01, [0.5, 0.5, 0.0, 0.0], [0.0; 4]);
        }
        assert!(ready);
        assert!(
            pair.extension[2] >= PAIR_FLOOR - 1e-5,
            "the mask is the other pair"
        );
    }

    /// `0x5A51C3`: against a wall a rising corner stops where it is, still
    /// rising by its state, a pair that is up does not push, and both go on
    /// 0.3 s after the wall was last touched.
    #[test]
    fn a_touch_holds_the_lift() {
        let bounce = [0.5, 0.5, 0.0, 0.0];
        let mut lift = Lift::default();
        for _ in 0..10 {
            lift.step(0.01, bounce, [0.0; 4]);
        }
        let held = lift;
        assert_eq!(held.status[2], 2);
        // Touched for a fifth of a second, then let go.
        for step in 0..48 {
            if step < 20 {
                lift.touch();
            }
            assert!(!lift.step(0.01, bounce, [1.0; 4]));
            assert_eq!((lift.extension, lift.status), (held.extension, held.status));
        }
        for _ in 0..42 {
            lift.step(0.01, bounce, [0.0; 4]);
        }
        assert!(lift.step(0.01, bounce, [0.0; 4]));
        lift.touch();
        assert!(!lift.step(0.01, bounce, [0.0; 4]));
    }

    /// The sounds: a corner rising starts `FX_Hydraulic` with IN3 1, its
    /// settling ends it at once; a fall IN3 2; a push one bounce while it
    /// plays, each held one at its channel's level this frame.
    #[test]
    fn each_corners_move_hisses() {
        use crate::sound_bank::Command;
        let mut sounds = Sounds::default();
        let mut out = Vec::new();
        let alive = |_: u32| true;
        let dt = 1.0 / 30.0;
        sounds.update(15, [2, 0, 0, 0], false, 20_000, dt, &alive, &mut out);
        assert!(matches!(
            out.as_slice(),
            [Command::Start { event: FX_HYDRAULIC, payload, .. }] if payload.words[3] == 1
        ));
        out.clear();
        sounds.update(15, [2, 0, 0, 0], false, 5_000, dt, &alive, &mut out);
        assert!(matches!(
            out.as_slice(),
            [Command::Update { payload, .. }] if payload.words[3..6] == [1, 5_000, 0]
        ));
        out.clear();
        sounds.update(15, [1, 0, 0, 0], true, 20_000, dt, &alive, &mut out);
        assert!(out.iter().any(|c| matches!(c, Command::Kill { .. })));
        assert!(out.iter().any(|c| matches!(
            c,
            Command::Start {
                event: FX_HYDR_BOUNCE,
                ..
            }
        )));
        // Pushed again before the sound thread has told of the first.
        out.clear();
        sounds.update(15, [1, 0, 0, 0], true, 7_000, dt, &|_| false, &mut out);
        assert!(matches!(
            out.as_slice(),
            [Command::Update { payload, .. }] if payload.words[..4] == [0, 0, 7_000, 0]
        ));
        out.clear();
        sounds.update(15, [3, 0, 0, 0], true, 20_000, dt, &alive, &mut out);
        assert!(!out.iter().any(|c| matches!(
            c,
            Command::Start {
                event: FX_HYDR_BOUNCE,
                ..
            }
        )));
        assert!(out.iter().any(
            |c| matches!(c, Command::Start { event: FX_HYDRAULIC, payload, .. } if payload.words[3] == 2)
        ));
    }

    /// The push: `(0.9 - 0.3) x 0.5 x 1.2`; none moving down; none at all
    /// with a bouncing wheel off the ground.
    #[test]
    fn the_bounce_pushes_each_wheel_on_the_ground() {
        let bounce = [0.5, 0.5, 0.0, 0.0];
        let push = pushes(bounce, [0.0; 4], [1.0, -0.1, 0.0, 0.0], 1.2);
        assert!((push[0].unwrap() - 0.36).abs() < 1e-6);
        assert_eq!(push[1], None);
        assert_eq!(push[2], None);
        assert_eq!(
            pushes(bounce, [0.0, -0.02, 0.0, 0.0], [1.0; 4], 1.2),
            [None; 4]
        );
    }

    /// `0x43C350` is a sine of the 16-bit angle, not a cosine.
    #[test]
    fn the_angle_helper_is_a_sine() {
        for r in [0.0f32, 0.3, 1.0, 2.0, 3.5, 5.0, 40.0, -1.2] {
            assert!(
                (sine(r) - r.sin()).abs() < 2e-3,
                "{r}: {} {}",
                sine(r),
                r.sin()
            );
        }
    }

    /// Level 1 from rest: the first frame's bases are 0 (a change of
    /// level), both front states on, so every corner's target is
    /// `(1 - 0.1) x 0.1`; the step is `dt x 0.1 x 4`; the even corners
    /// play the rise once.
    #[test]
    fn level_one_lifts_from_rest() {
        let mut p = Preview::default();
        let mut sounds = Vec::new();
        p.update(1, [0.0; 2], 0.01, &mut sounds);
        assert_eq!(p.level, 1);
        for h in p.heights {
            assert!((h - 0.004).abs() < 1e-6, "{h}");
        }
        assert_eq!(p.states, [2; 4]);
        assert_eq!(sounds, vec![SOUND_L1_RISE, SOUND_L1_RISE]);
        sounds.clear();
        p.update(1, [0.0; 2], 0.01, &mut sounds);
        assert!(sounds.is_empty(), "a rise sounds once");
        assert!((p.top - 1.01).abs() < 1e-6);
        // It settles at the target with the base back: 0.09 + 0.01.
        for _ in 0..100 {
            p.update(1, [0.0; 2], 0.01, &mut sounds);
            p.clock = 0.0;
        }
        for h in p.heights {
            assert!((h - 0.1).abs() < 1e-5, "{h}");
        }
        // Under its base and scale (0.11) a corner reads as held.
        assert_eq!(p.states, [3; 4]);
    }

    /// Off the list the corners fall back at `0.1 x 2.5` a second.
    #[test]
    fn off_the_list_the_car_settles() {
        let mut p = Preview {
            level: 1,
            heights: [0.1; 4],
            ..Preview::default()
        };
        let mut sounds = Vec::new();
        p.update(0, [0.0; 2], 0.1, &mut sounds);
        assert_eq!(p.level, 0);
        for h in p.heights {
            assert!((h - 0.075).abs() < 1e-6, "{h}");
        }
        assert_eq!(p.top, PREVIEW_IDLE_TOP);
        for _ in 0..10 {
            p.update(0, [0.0; 2], 0.1, &mut sounds);
        }
        assert!(p.is_flat());
        assert_eq!(p.states, [0; 4]);
    }

    /// Into level 3 the corners snap to its bases at 20 x 0.1 a second
    /// before the level is taken; the suspension's lane moves the bases.
    #[test]
    fn level_three_snaps_to_its_bases() {
        let mut p = Preview {
            level: 1,
            heights: [0.1; 4],
            ..Preview::default()
        };
        let mut sounds = Vec::new();
        p.update(3, [-0.02, -0.03], 0.01, &mut sounds);
        assert_eq!(p.level, 1, "still snapping");
        assert!((p.heights[0] - 0.08).abs() < 1e-6);
        assert_eq!(p.top, PREVIEW_IDLE_TOP - 0.02);
        for _ in 0..20 {
            p.update(3, [-0.02, -0.03], 0.01, &mut sounds);
        }
        assert_eq!(p.level, 3);
        assert!((p.heights[0] + 0.02).abs() < 1e-6);
        assert!((p.heights[3] + 0.03).abs() < 1e-6);
        assert!((p.top - (0.15 - 0.02)).abs() < 1e-6);
    }

    /// The stance: the front up 0.1 pitches the nose by the wheelbase, no
    /// roll; each wheel drops by its corner, at most the top.
    #[test]
    fn the_stance_is_the_plane_through_the_corners() {
        let wheels = [[1.3, 0.75], [1.3, -0.75], [-1.2, -0.75], [-1.2, 0.75]];
        let s = stance([0.1, 0.1, 0.0, 0.0], 0.05, wheels, 0.0);
        assert!((s.pitch - (0.1f32).atan2(2.5)).abs() < 1e-5, "{}", s.pitch);
        assert!(s.roll.abs() < 1e-6);
        assert!((s.lift - 0.05).abs() < 1e-6);
        assert_eq!(s.drop, [0.05, 0.05, 0.0, 0.0]);
        let side = stance([0.1, 0.0, 0.0, 0.1], 1.0, wheels, 0.3);
        assert!(side.roll > 0.0 && side.pitch.abs() < 1e-6);
        assert!(side.lift > 0.05, "the rest over the plane's up");
        assert_eq!(stance([0.0; 4], 10.0, wheels, 0.3), Stance::default());
    }
}
