//! The original's chase camera: the car's own views, and how the camera
//! follows the car in them (item 67, `tools/research-run43/FOLLOWUP.md`
//! section 2).
//!
//! `TrackCarCameraMover` (constructor `0x451660`, update `0x453570`) puts the
//! eye at an offset the car's record gives per view, in a frame whose origin is
//! the car's model origin, taken each frame with no lag, and whose forward
//! axis is a heading that springs from the car's nose to its direction of
//! travel. The car's acceleration pushes the eye and the look-at along that
//! axis and leans the up vector. Each of those moves through a `0x5749E0`
//! channel: a cubic Hermite from the channel's value and rate to its target,
//! arriving at rest, planned again every frame and stepped `dt / T` along.
//!
//! Addresses are virtual addresses in `SPEED2.EXE`, logic and compiled
//! constants; the views are each car's record in `GLOBALB.BUN`.
//!
//! The bumper and hood views (POVs 2 and 4) sit in the car's own frame
//! ([`car_frame_shot`]); they fall back to Far while a segment 2 m up the
//! car's up axis from its model's centre crosses the world
//! (`camera_constraint::roofed`, `0x5D39F0` from `0x453570`).
//!
//! The field of view is each POV's stored angle (`0x7EB5B4`): 71.52 degrees
//! for the chase views, 78.67 across at any aspect (`FOLLOWUP.md` 2.3), whose
//! height at the Vita's 960 by 544 is 63.16 degrees by default (the 4:3
//! picture's width kept, Hor+); 90 for the bumper, the cockpit and the hood, 99 across,
//! taken by the same rule ([`pov_fov_y`]).
//!
//! The shake is `camera_shake`'s (`0x452ED0`), the push out of the world
//! `camera_constraint`'s (`0x444530`, the chase views only, as `0x453570`
//! runs it).
//!
//! **Held** (`0x445AC0`, [`Car::held`]): on a chase view, while the car's
//! hydraulics move (`0x5ED290`, `0x5ED300`) or its crash state (`+0x38`,
//! `car_contact::crash_state`) is set with two wheels down or fewer
//! (`+0x424`), the heading's target is kept (`0x445C20` returns), the eye's
//! offset is 1.3 times the record's (`0x44DE90`, `0x787210`) and the eye's
//! channel runs at its time over 1.3 (`0x4537F9`). The offset goes through
//! the eye's channel with the acceleration's term, so it eases out.
//!
//! **Look Back** ([`Rig::look_back`], event `0x7E`, the mover's `+0x51`):
//! every view of the car's drawn with its offsets along and across its frame
//! negated (`0x453570`), the channels running on underneath.
//!
//! Look Back's state is its latch (`+0x249`), which `racer_look_back` also
//! clears when the racer it chased falls out of reach.
//!
//! **A take over** ([`Rig::take_over`]): after the racer's camera
//! (`racer_look_back`), `0x5FA820(0)` builds a new mover (`0x451660`) from
//! the camera as it stands: its eye's and look-at's channels start there,
//! in its frame, moving as it moved against the car (`0x444980`,
//! `0x444A70`), and its field of view's from the last one over
//! [`FOV_TIME`] (`0x444910`); past [`TAKE_OVER_SNAP`] everything snaps.
//!
//! The hood (POV 4) moves through its own channels, 0.6 s, in the car's
//! frame ([`Rig::step_in_car`], [`HOOD_TUNING`]): the eye back along the car
//! under its acceleration and the look-at aside into a turn; the bumper's
//! (POV 2) snap, all its gains 0.
//!
//! Not built: the cockpit view (POV 3, which no option offers); the in-car
//! views' two other falls back in `0x453570`, `0x445FC0`'s eye query (the
//! eye inside another car, `0x5F14F0`) and the car's `+0x30` virtual
//! `+0x54`.

/// The one-player table: its count at `+0x720`, six 16-byte entries at
/// `+0x730` (`0x441140`; split screen's is at `+0x790`).
const COUNT_AT: usize = 0x720;
const TABLE_AT: usize = 0x730;
const ENTRY_BYTES: usize = 16;
const MAX_ENTRIES: usize = 6;

/// The chase views, by POV: Far is the options' default as far as read
/// (`0x53FEB0`), Close the next nearer, and Super Far the drift races' view.
pub const FAR: u16 = 0;
pub const CLOSE: u16 = 1;
pub const SUPER_FAR: u16 = 5;
/// The views in the car's own frame (`OPT_PLAYER_CAM_BUMPER` and `_HOOD`,
/// options 0 and 1, which `0x502500` maps to POVs 2 and 4).
pub const BUMPER: u16 = 2;
pub const HOOD: u16 = 4;

/// Whether a POV sits in the car's own frame rather than the chase's
/// (`0x445E00`).
pub fn in_car_frame(pov: u16) -> bool {
    pov == BUMPER || pov == HOOD
}

/// The player's camera option (`0x83AA74`, `OPT_PLAYER_CAM_*`, `0x4B77B0`):
/// 0 Bumper, 1 Hood, 2 Close, 3 Far, 4 Super Far.
pub const OPTION_FAR: u8 = 3;
pub const OPTION_SUPER_FAR: u8 = 4;

/// An option's POV (`0x502500`): anything past Super Far is Far's.
pub fn option_pov(option: u8) -> u16 {
    match option {
        0 => BUMPER,
        1 => HOOD,
        2 => CLOSE,
        4 => SUPER_FAR,
        _ => FAR,
    }
}

/// A POV's option, the inverse of [`option_pov`]; the cockpit (POV 3) has
/// none.
pub fn pov_option(pov: u16) -> Option<u8> {
    (0..=OPTION_SUPER_FAR).find(|&option| option_pov(option) == pov && pov != 3)
}

/// The downhill drifts' tracks, 4174 to 4179 (`0x502540`'s `0x104D` and
/// `0x1054`, exclusive).
pub fn downhill_drift_track(track: u32) -> bool {
    (0x104E..0x1054).contains(&track)
}

/// The option the camera button moves to (`0x602BD0`'s event `0x7D`,
/// `JOY_EVENT_CAMERA_POV_CHANGE`, through `0x5F2FA0` and `0x502540` at +1):
/// the next option, wrapping to Bumper after Far, or after Super Far in a
/// drift race (`0x89E7D9`) or on a downhill drift's track. Outside those
/// Super Far is not in the cycle: from it the button goes to Bumper.
pub fn next_option(option: u8, super_far_cycles: bool) -> u8 {
    let last = if super_far_cycles {
        OPTION_SUPER_FAR
    } else {
        OPTION_FAR
    };
    let next = option.saturating_add(1);
    if next > last {
        0
    } else {
        next
    }
}

/// A POV's stored field of view, degrees (`0x7EB5B4`, `SPEED2.EXE`'s `.data`,
/// read back by `tools/research-turbo/povfov.py`): `0x32DC` for the chase
/// views 0, 1 and 5, `0x4000` for the bumper, cockpit and hood, 2 to 4.
pub fn stored_fov_degrees(pov: u16) -> f32 {
    if (2..=4).contains(&pov) {
        90.0
    } else {
        71.52
    }
}

/// The vertical field of view a stored angle of `degrees` is drawn at,
/// radians, by [`pov_fov_y`]'s rule.
pub fn fov_y(degrees: f32, chase: f32) -> f32 {
    let half_across = |degrees: f32| (1.1 * degrees).to_radians() * 0.5;
    let ratio = half_across(degrees).tan() / half_across(71.52).tan();
    2.0 * ((chase * 0.5).tan() * ratio).atan()
}

/// The vertical field of view `pov` is drawn at, radians, given the chase
/// views' (`chase`, 63.2 degrees by default, the original's 71.52 at its 4:3 width): `0x5C7EC0` spans
/// 1.1 times the stored angle across, so the POV's width's tangent over the
/// chase's scales the height's tangent, which keeps the port's rule for the
/// screen's shape. The hood's 90 degrees is 82.6 high at the default,
/// where the chase's 71.52 is 63.16 (item 103: "barely see the hood").
pub fn pov_fov_y(pov: u16, chase: f32) -> f32 {
    fov_y(stored_fov_degrees(pov), chase)
}

/// A view in the car's own frame (`0x445E00`: the anchor's matrix, the
/// origin its `+0x50`): the eye at the view's offset along the car's
/// forward, left and up axes, and the look-at 1 m ahead of it at the view's
/// height less `tan(pitch)` (`0x44DE90`), the up the car's. Every channel
/// snaps, as the bumper's do.
pub fn car_frame_shot(
    view: View,
    origin: [f32; 3],
    forward: [f32; 3],
    left: [f32; 3],
    up: [f32; 3],
) -> Shot {
    let place = |fore: f32, lateral: f32, height: f32| {
        add(
            origin,
            add(
                add(scale(forward, fore), scale(left, lateral)),
                scale(up, height),
            ),
        )
    };
    Shot {
        eye: place(view.fore, view.lateral, view.height),
        look_at: place(
            view.fore + 1.0,
            view.lateral,
            view.height - view.pitch.tan(),
        ),
        up: unit(up, [0.0, 0.0, 1.0]),
    }
}

/// The heading follows the car's nose below this speed, m/s, and its
/// direction of travel above [`TRAVEL_ABOVE`] (the table at `0x7EC420`).
pub const NOSE_BELOW: f32 = 8.0;
pub const TRAVEL_ABOVE: f32 = 13.0;

/// How long the heading keeps the slope after the car leaves the ground,
/// seconds (`0x784268`, `0x787158`).
const SLOPE_FADE: f32 = 2.0;

/// Frames the acceleration is averaged over (`0x446F10`).
const ACCELERATION_FRAMES: usize = 4;

/// A channel's time at or under which it snaps (`0x5749E0`).
const SNAP_TIME: f32 = 1e-5;

/// `0x787210`: the held eye's reach and its channel's speed.
pub const HELD_STRETCH: f32 = 1.3;

/// A frame's move past which the rig starts again where the car is, metres:
/// a teleport or a race's start, not driving. Ours; the original builds a
/// new mover for those. A reset settles instead ([`Rig::settle`]).
const JUMP_DISTANCE: f32 = 10.0;

/// One view out of a car's record: `u16 POV, s16 pitch (65536 = one turn),
/// f32 fore, f32 height, f32 lateral`, metres in the camera's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub pov: u16,
    /// Radians, positive down.
    pub pitch: f32,
    pub fore: f32,
    pub height: f32,
    pub lateral: f32,
}

impl View {
    /// Where the chase views look: straight above the origin, at the height
    /// the view's pitch reaches there (`0x44DE90`).
    pub fn look_height(&self) -> f32 {
        self.height + self.fore * self.pitch.tan()
    }
}

/// A car's views.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Views {
    pub entries: Vec<View>,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn f32_at(bytes: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

impl Views {
    /// The one-player table out of a car's record in an uncompressed
    /// `GLOBALB.BUN`, or out of `car_upgrades::upgraded_bundle`'s bundle.
    pub fn find(globalb: &[u8], car_name: &str) -> Option<Self> {
        let record = crate::car_suspension::find_record(globalb, car_name)?;
        let count = (u32_at(globalb, record + COUNT_AT)? as usize).min(MAX_ENTRIES);
        let mut entries = Vec::with_capacity(count);
        for index in 0..count {
            let at = record + TABLE_AT + index * ENTRY_BYTES;
            let pitch = u16_at(globalb, at + 2)? as i16;
            let view = View {
                pov: u16_at(globalb, at)?,
                pitch: f32::from(pitch) * std::f32::consts::TAU / 65536.0,
                fore: f32_at(globalb, at + 4)?,
                height: f32_at(globalb, at + 8)?,
                lateral: f32_at(globalb, at + 12)?,
            };
            if !(view.fore.is_finite() && view.height.is_finite() && view.lateral.is_finite()) {
                return None;
            }
            entries.push(view);
        }
        (!entries.is_empty()).then_some(Self { entries })
    }

    /// `pov`'s entry, or POV 0's when the car has none, as `0x5ECCA0` falls
    /// back.
    pub fn view(&self, pov: u16) -> Option<View> {
        let find = |pov: u16| self.entries.iter().copied().find(|view| view.pov == pov);
        find(pov).or_else(|| find(FAR))
    }
}

/// A chase view's tuning: the table at `0x7EC610 + 20 POV`, which `0x446DC0`
/// samples halfway (`0x787154`, 0.5) between its two records of 44 floats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    /// The channels' times, seconds (floats 0, 1 and 3; 40 to 42).
    pub eye_time: f32,
    pub look_time: f32,
    pub up_time: f32,
    pub heading_time: [f32; 3],
    /// The up vector's gain on the acceleration in world x and y (floats 4
    /// and 5), clamped to +-1 (8 to 14).
    pub up_gain: f32,
    /// The eye's gain along the camera's forward axis and its clamp (floats
    /// 16, 20 and 24).
    pub eye_gain: f32,
    pub eye_clamp: [f32; 2],
    /// The look-at's (floats 28, 32 and 36).
    pub look_gain: f32,
    pub look_clamp: [f32; 2],
}

/// Far's and Super Far's.
pub const FAR_TUNING: Tuning = Tuning {
    eye_time: 1.0,
    look_time: 0.35,
    up_time: 0.75,
    heading_time: [0.3, 0.3, 0.55],
    up_gain: 0.004,
    eye_gain: -0.15,
    eye_clamp: [-1.5, 1.25],
    look_gain: -0.06,
    look_clamp: [-1.25, 1.25],
};

/// Close's.
pub const CLOSE_TUNING: Tuning = Tuning {
    eye_time: 1.0,
    look_time: 0.35,
    up_time: 0.5,
    heading_time: [0.3, 0.3, 0.5],
    up_gain: 0.003,
    eye_gain: -0.125,
    eye_clamp: [-1.25, 1.0],
    look_gain: -0.06,
    look_clamp: [-1.25, 1.25],
};

/// The hood's (POV 4, `0x7EC610 + 80`): the eye's x on the acceleration
/// along the car (floats 16, 20, 24) and the look-at's y on the lateral
/// (29, 33, 37), every channel 0.6 s (0, 1, 3); the heading is not used.
pub const HOOD_TUNING: Tuning = Tuning {
    eye_time: 0.6,
    look_time: 0.6,
    up_time: 0.6,
    heading_time: [0.3, 0.3, 0.3],
    up_gain: 0.0,
    eye_gain: -0.01,
    eye_clamp: [-0.1, 0.2],
    look_gain: 0.005,
    look_clamp: [-0.08, 0.08],
};

pub fn tuning(pov: u16) -> Tuning {
    if pov == CLOSE {
        CLOSE_TUNING
    } else {
        FAR_TUNING
    }
}

/// One axis of a `0x5749E0` channel.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Channel {
    pub value: f32,
    /// Per unit of the curve's parameter, which runs 0 to 1 over the time.
    rate: f32,
    /// The target it was last stepped to (the channel's `[2]`).
    target: f32,
}

impl Channel {
    pub fn at(value: f32) -> Self {
        Self {
            value,
            rate: 0.0,
            target: value,
        }
    }

    /// A channel under way (`0x444980`'s start): at `value`, moving
    /// `velocity` a second, on a plan of `time` seconds.
    pub fn moving(value: f32, velocity: f32, time: f32) -> Self {
        Self {
            value,
            rate: velocity * time,
            target: value,
        }
    }

    /// `0x445B20` on one channel: its value its last target and its rate
    /// the target's rate, which is 0 (each plan arrives at rest).
    pub fn settle(&mut self) {
        *self = Self::at(self.target);
    }

    /// Plans the Hermite from the value and rate to `target`, arriving at
    /// rest, `(v - 2d, 3d - 2v, v, x)` with `d = target - x`, and steps
    /// `dt / time` along it. Planned every frame, it is the spring
    /// `x'' = 6 (target - x) / T^2 - 4 x' / T`: omega `2.45 / T`, damping
    /// 0.82.
    pub fn step(&mut self, target: f32, time: f32, dt: f32) {
        self.target = target;
        if time <= SNAP_TIME {
            *self = Self::at(target);
            return;
        }
        let s = (dt / time).clamp(0.0, 1.0);
        let d = target - self.value;
        let v = self.rate;
        let a = v - 2.0 * d;
        let b = 3.0 * d - 2.0 * v;
        self.value += ((a * s + b) * s + v) * s;
        self.rate = (3.0 * a * s + 2.0 * b) * s + v;
    }
}

/// What the rig reads of the car each frame, in world axes, z up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Car {
    /// The model origin, where the car is drawn (the anchor's `+0x50`).
    pub origin: [f32; 3],
    /// The car's nose (`+0x90`).
    pub forward: [f32; 3],
    /// Metres a second (`+0x70`).
    pub velocity: [f32; 3],
    /// Wheels on the ground. The heading keeps the slope while more than one
    /// is (`+0x424 > 1`, read as the count: inferred).
    pub wheels_down: usize,
    /// `0x445AC0` (the module's "Held").
    pub held: bool,
}

/// Where the camera is and what it looks at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub eye: [f32; 3],
    pub look_at: [f32; 3],
    /// Unit length; leans with the car's acceleration.
    pub up: [f32; 3],
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

fn unit(a: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let l = length(a);
    if l > 1e-6 {
        scale(a, 1.0 / l)
    } else {
        fallback
    }
}

/// The heading's target (`0x445C20`): the direction of travel blended in over
/// the nose from 8 to 13 m/s, mirrored into the front half when the car goes
/// backwards, so the camera never swings round in reverse.
pub fn heading_target(forward: [f32; 3], velocity: [f32; 3]) -> [f32; 3] {
    let nose = unit(forward, [1.0, 0.0, 0.0]);
    let speed = length(velocity);
    let blend = ((speed - NOSE_BELOW) / (TRAVEL_ABOVE - NOSE_BELOW)).clamp(0.0, 1.0);
    if blend <= 0.0 {
        return nose;
    }
    let mut travel = scale(velocity, 1.0 / speed);
    let along = dot(travel, nose);
    if along < 0.0 {
        travel = sub(travel, scale(nose, 2.0 * along));
    }
    add(scale(travel, blend), scale(nose, 1.0 - blend))
}

/// The chase camera's state for one view.
#[derive(Clone, Debug)]
pub struct Rig {
    pub pov: u16,
    /// Look Back held (event `0x7E`, the mover's `+0x51` through
    /// `0x445A30`): the eye's and the look-at's offsets along and across the
    /// view's frame are drawn negated (`0x453570`, `0x7842A0`'s -1), so a
    /// chase view stands in front of the car looking back over it and an
    /// in-car view looks out of the car's back. The original's other case,
    /// a player whose `+0x2B` is clear (`0x5EB520`, an eye at `0x7EC400`),
    /// is no single player's: its constructor sets the byte (`0x5F1670`, I).
    pub look_back: bool,
    /// A drift race (`0x89E7D9`, `0x890104`): every view's eye gains on the
    /// acceleration are 0 (`0x453739` clears the sampled tuning's floats 16
    /// to 18), so the eye neither drops back nor closes in; the look-at's
    /// and the up's terms stay.
    pub drift: bool,
    /// The POV stepped last frame: a change, the in-car views' fall back to
    /// Far and back, snaps every channel (`0x453570` sets `+0x52`).
    last_view: Option<u16>,
    /// A switch asked of the rig (`0x445B10`: the POV at `+0x48` and
    /// `+0x52`), snapping every channel on the next step.
    snap_next: bool,
    heading: [Channel; 3],
    eye: Channel,
    /// The eye's offset over the record's: 1, or [`HELD_STRETCH`] held.
    stretch: Channel,
    /// The heading's last target, which a held frame keeps.
    heading_goal: [f32; 3],
    look: Channel,
    up: [Channel; 2],
    accelerations: [[f32; 3]; ACCELERATION_FRAMES],
    next_acceleration: usize,
    last_velocity: Option<[f32; 3]>,
    last_origin: Option<[f32; 3]>,
    /// Seconds since more than one wheel was down.
    airborne: f32,
    /// [`Rig::settle`] asked: the next step keeps the rig through the car's
    /// jump.
    settled: bool,
    /// The camera a new rig takes over from ([`Rig::take_over`]), on its
    /// first step.
    taking_over: Option<TakeOver>,
    /// What it took over: the eye's and the look-at's offsets from the
    /// rig's own along its frame's axes, and the field of view's from the
    /// POV's, degrees, each easing to nothing.
    blend_eye: [Channel; 3],
    blend_look: [Channel; 3],
    blend_fov: Channel,
}

/// A camera a new mover starts from (`0x451660`'s `0x444980`, `0x444A70`
/// and `0x444910`): where it stands and how it moves, world axes, and its
/// field of view, degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TakeOver {
    pub shot: Shot,
    pub eye_velocity: [f32; 3],
    pub look_velocity: [f32; 3],
    pub fov: f32,
}

/// `0x78714C`: an eye this far from the new mover's target snaps every
/// channel instead.
pub const TAKE_OVER_SNAP: f32 = 20.0;
/// The field of view's channel time, the chase views' float 2 sampled
/// halfway (1 and 0.5; the eye's is float 0, the look-at's float 1).
pub const FOV_TIME: f32 = 0.75;

impl Rig {
    pub fn new(pov: u16) -> Self {
        Self {
            pov,
            look_back: false,
            drift: false,
            last_view: None,
            snap_next: false,
            heading: [Channel::default(); 3],
            eye: Channel::default(),
            stretch: Channel::at(1.0),
            heading_goal: [1.0, 0.0, 0.0],
            look: Channel::default(),
            up: [Channel::default(); 2],
            accelerations: [[0.0; 3]; ACCELERATION_FRAMES],
            next_acceleration: 0,
            last_velocity: None,
            last_origin: None,
            airborne: 0.0,
            settled: false,
            taking_over: None,
            blend_eye: [Channel::default(); 3],
            blend_look: [Channel::default(); 3],
            blend_fov: Channel::default(),
        }
    }

    /// A new rig taking over from the camera as it stands (`0x5FA820(0)`
    /// after the racer's camera, `0x451660`): each channel starts from it
    /// in the rig's frame, moving as it moved against the car, and eases to
    /// the rig's own over its time; the field of view over [`FOV_TIME`].
    /// An eye more than [`TAKE_OVER_SNAP`] from the rig's snaps.
    pub fn take_over(&mut self, from: TakeOver) {
        self.restart();
        self.taking_over = Some(from);
    }

    /// The field of view drawn, degrees: the POV's, and what a take over
    /// left of the last camera's.
    pub fn fov_degrees(&self, pov: u16) -> f32 {
        stored_fov_degrees(pov) + self.blend_fov.value
    }

    /// The take over's offsets on the rig's own eye and look-at: started
    /// on the first step, then eased by `times` (the eye's, the look-at's);
    /// `axes` the frame they are kept along.
    fn blended(
        &mut self,
        shot: Shot,
        axes: [[f32; 3]; 3],
        car_velocity: [f32; 3],
        pov: u16,
        times: [f32; 2],
        dt: f32,
    ) -> Shot {
        if let Some(from) = self.taking_over.take() {
            let eye = sub(from.shot.eye, shot.eye);
            if length(eye) > TAKE_OVER_SNAP || times[0] <= SNAP_TIME {
                return shot;
            }
            let look = sub(from.shot.look_at, shot.look_at);
            let eye_speed = sub(from.eye_velocity, car_velocity);
            let look_speed = sub(from.look_velocity, car_velocity);
            for axis in 0..3 {
                self.blend_eye[axis] =
                    Channel::moving(dot(eye, axes[axis]), dot(eye_speed, axes[axis]), times[0]);
                self.blend_look[axis] =
                    Channel::moving(dot(look, axes[axis]), dot(look_speed, axes[axis]), times[1]);
            }
            self.blend_fov = Channel::at(from.fov - stored_fov_degrees(pov));
        } else {
            for axis in 0..3 {
                self.blend_eye[axis].step(0.0, times[0], dt);
                self.blend_look[axis].step(0.0, times[1], dt);
            }
            self.blend_fov.step(0.0, FOV_TIME, dt);
        }
        let offset = |channels: &[Channel; 3]| {
            (0..3).fold([0.0; 3], |sum, axis| {
                add(sum, scale(axes[axis], channels[axis].value))
            })
        };
        Shot {
            eye: add(shot.eye, offset(&self.blend_eye)),
            look_at: add(shot.look_at, offset(&self.blend_look)),
            up: shot.up,
        }
    }

    /// Starts again where the car is on the next step, still looking back
    /// if it was.
    pub fn restart(&mut self) {
        *self = Self {
            look_back: self.look_back,
            drift: self.drift,
            ..Self::new(self.pov)
        };
    }

    /// The camera button's switch to `pov` (`0x5F2FA0` calling the mover's
    /// `0x445B10`): the same mover, its acceleration's history and time in
    /// the air kept, every channel snapped to its target on the next step
    /// (`0x44DE90` with `+0x52`, as `0x445B20` does).
    pub fn switch(&mut self, pov: u16) {
        self.pov = pov;
        self.snap_next = true;
    }

    /// A reset of the car (`0x5F52C0`, the placement `0x6009A0`'s pause
    /// menu and automatic resets end in, for the player's car with
    /// `0x82A3A4` under 1): the same mover kept, its `+0x38` (`0x445B20`)
    /// putting every channel at its last target at rest. The frame's origin
    /// is the car, so the eye stands where it stood about the car; the
    /// heading's channel then swings from the old heading to the new one
    /// over its time, and the acceleration takes no sample across the move
    /// (the car's `+0x520` is stored as its step begins, `0x5FBBE0`, after
    /// the placement). The next step keeps the rig through the jump that
    /// [`Rig::restart`] would take.
    pub fn settle(&mut self) {
        for channel in self
            .heading
            .iter_mut()
            .chain([&mut self.eye, &mut self.stretch, &mut self.look])
            .chain(self.up.iter_mut())
        {
            channel.settle();
        }
        self.last_velocity = None;
        self.settled = true;
    }

    /// Whether this frame snaps every channel: a new rig, a switch asked, or
    /// the view's POV not last frame's (`+0x52`).
    fn snaps(&mut self, pov: u16, first: bool) -> bool {
        let switched = self.last_view.is_some_and(|last| last != pov);
        self.last_view = Some(pov);
        first || switched || std::mem::take(&mut self.snap_next)
    }

    /// The eye's gain on the acceleration, 0 in a drift (`0x453739`).
    fn eye_gain(&self, tuning: &Tuning) -> f32 {
        if self.drift {
            0.0
        } else {
            tuning.eye_gain
        }
    }

    /// The sign the offsets along and across the frame take (`0x453570`).
    fn facing(&self) -> f32 {
        if self.look_back {
            -1.0
        } else {
            1.0
        }
    }

    /// The acceleration averaged over the last four frames, world axes.
    pub fn acceleration(&self) -> [f32; 3] {
        let mut sum = [0.0; 3];
        for sample in &self.accelerations {
            sum = add(sum, *sample);
        }
        scale(sum, 1.0 / ACCELERATION_FRAMES as f32)
    }

    /// The eye's and the look-at's offsets along the camera's forward axis,
    /// metres; negative is back.
    #[cfg(test)]
    pub fn offsets(&self) -> (f32, f32) {
        (self.eye.value, self.look.value)
    }

    /// One frame: moves the channels on by `dt` and places the camera.
    /// Takes the car's move and velocity for the frame: starts again after
    /// a jump, keeps the last four accelerations and the time in the air.
    /// Whether this is the rig's first frame.
    fn observe(&mut self, car: &Car, dt: f32) -> bool {
        let settled = std::mem::take(&mut self.settled);
        let jumped = !settled
            && self
                .last_origin
                .is_some_and(|last| length(sub(car.origin, last)) > JUMP_DISTANCE);
        if jumped {
            self.restart();
        }
        let first = self.last_origin.is_none();
        self.last_origin = Some(car.origin);

        if dt > 0.0 {
            if let Some(last) = self.last_velocity {
                self.accelerations[self.next_acceleration] =
                    scale(sub(car.velocity, last), 1.0 / dt);
                self.next_acceleration = (self.next_acceleration + 1) % ACCELERATION_FRAMES;
            }
            self.last_velocity = Some(car.velocity);
            if car.wheels_down > 1 {
                self.airborne = 0.0;
            } else {
                self.airborne += dt;
            }
        }
        first
    }

    /// One frame of an in-car view (`0x44DE90`): the hood's acceleration
    /// terms through its channels in the car's frame, the bumper's
    /// snapped, about [`car_frame_shot`].
    pub fn step_in_car(
        &mut self,
        view: View,
        car: &Car,
        left: [f32; 3],
        up: [f32; 3],
        dt: f32,
    ) -> Shot {
        let first = self.observe(car, dt);
        let first = self.snaps(view.pov, first);
        let forward = unit(car.forward, [1.0, 0.0, 0.0]);
        let acceleration = self.acceleration();
        let (eye_target, look_target, time) = if view.pov == HOOD {
            let t = HOOD_TUNING;
            (
                (self.eye_gain(&t) * dot(acceleration, forward))
                    .clamp(t.eye_clamp[0], t.eye_clamp[1]),
                (t.look_gain * dot(acceleration, left)).clamp(t.look_clamp[0], t.look_clamp[1]),
                t.eye_time,
            )
        } else {
            (0.0, 0.0, 0.0)
        };
        if first {
            self.eye = Channel::at(eye_target);
            self.look = Channel::at(look_target);
        } else {
            self.eye.step(eye_target, time, dt);
            self.look.step(look_target, time, dt);
        }
        let axes = [
            forward,
            unit(left, [0.0, 1.0, 0.0]),
            unit(up, [0.0, 0.0, 1.0]),
        ];
        if !self.look_back {
            let shot = car_frame_shot(view, car.origin, forward, left, up);
            let shot = Shot {
                eye: add(shot.eye, scale(forward, self.eye.value)),
                look_at: add(
                    shot.look_at,
                    scale(unit(left, [0.0, 1.0, 0.0]), self.look.value),
                ),
                up: shot.up,
            };
            return self.blended(shot, axes, car.velocity, view.pov, [time, time], dt);
        }
        // Looking back: the eye's channel (the view's offset and the hood's
        // term) and the look-at's (a metre ahead of it, the hood's lateral)
        // negated along and across the car, the heights kept.
        let sign = self.facing();
        let left = unit(left, [0.0, 1.0, 0.0]);
        let place = |fore: f32, lateral: f32, height: f32| {
            add(
                car.origin,
                add(
                    add(scale(forward, sign * fore), scale(left, sign * lateral)),
                    scale(up, height),
                ),
            )
        };
        let shot = Shot {
            eye: place(view.fore + self.eye.value, view.lateral, view.height),
            look_at: place(
                view.fore + 1.0,
                view.lateral + self.look.value,
                view.height - view.pitch.tan(),
            ),
            up: unit(up, [0.0, 0.0, 1.0]),
        };
        self.blended(shot, axes, car.velocity, view.pov, [time, time], dt)
    }

    /// One frame: moves the channels on by `dt` and places the camera.
    pub fn step(&mut self, view: View, car: &Car, dt: f32) -> Shot {
        let tuning = tuning(view.pov);
        let first = self.observe(car, dt);
        // A new rig, a switch or a fall back snaps every channel to its
        // target (`0x44DE90`'s `+0x52`, `0x445C20`'s heading with it).
        let first = self.snaps(view.pov, first);

        let target = if car.held && !first {
            self.heading_goal
        } else {
            let mut target = heading_target(car.forward, car.velocity);
            target[2] *= (1.0 - self.airborne / SLOPE_FADE).clamp(0.0, 1.0);
            target
        };
        self.heading_goal = target;
        let acceleration = self.acceleration();

        if first {
            for (channel, value) in self.heading.iter_mut().zip(target) {
                *channel = Channel::at(value);
            }
        } else {
            for axis in 0..3 {
                self.heading[axis].step(target[axis], tuning.heading_time[axis], dt);
            }
        }

        // The frame: x the heading, z up, y to the left.
        let nose = unit(car.forward, [1.0, 0.0, 0.0]);
        let x = unit(self.heading.map(|channel| channel.value), nose);
        let y = unit(cross([0.0, 0.0, 1.0], x), [0.0, 1.0, 0.0]);
        let z = cross(x, y);

        let along = dot(acceleration, x);
        let eye_target =
            (self.eye_gain(&tuning) * along).clamp(tuning.eye_clamp[0], tuning.eye_clamp[1]);
        let look_target =
            (tuning.look_gain * along).clamp(tuning.look_clamp[0], tuning.look_clamp[1]);
        let (stretch, eye_time) = if car.held {
            (HELD_STRETCH, tuning.eye_time / HELD_STRETCH)
        } else {
            (1.0, tuning.eye_time)
        };
        let leans = [0, 1].map(|axis| (tuning.up_gain * acceleration[axis]).clamp(-1.0, 1.0));
        if first {
            self.eye = Channel::at(eye_target);
            self.stretch = Channel::at(stretch);
            self.look = Channel::at(look_target);
            self.up = leans.map(Channel::at);
        } else {
            self.eye.step(eye_target, eye_time, dt);
            self.stretch.step(stretch, eye_time, dt);
            self.look.step(look_target, tuning.look_time, dt);
            for (channel, lean) in self.up.iter_mut().zip(leans) {
                channel.step(lean, tuning.up_time, dt);
            }
        }
        let reach = self.stretch.value;

        let place = |local: [f32; 3]| {
            add(
                car.origin,
                add(
                    add(scale(x, local[0]), scale(y, local[1])),
                    scale(z, local[2]),
                ),
            )
        };
        let sign = self.facing();
        let shot = Shot {
            eye: place([
                sign * (view.fore * reach + self.eye.value),
                sign * view.lateral * reach,
                view.height * reach,
            ]),
            look_at: place([sign * self.look.value, 0.0, view.look_height()]),
            up: unit([self.up[0].value, self.up[1].value, 1.0], [0.0, 0.0, 1.0]),
        };
        self.blended(
            shot,
            [x, y, z],
            car.velocity,
            view.pov,
            [eye_time, tuning.look_time],
            dt,
        )
    }
}

/// The right stick's look round a chase view, ours: the eye turned about the
/// look-at by `yaw` round the vertical and `pitch` up, radians.
pub fn look_round(shot: Shot, yaw: f32, pitch: f32) -> Shot {
    if yaw == 0.0 && pitch == 0.0 {
        return shot;
    }
    let arm = sub(shot.eye, shot.look_at);
    let reach = length(arm);
    let flat = arm[0].hypot(arm[1]);
    let heading = arm[1].atan2(arm[0]) + yaw;
    let elevation = (arm[2].atan2(flat) + pitch).clamp(-1.2, 1.4);
    let arm = [
        reach * elevation.cos() * heading.cos(),
        reach * elevation.cos() * heading.sin(),
        reach * elevation.sin(),
    ];
    Shot {
        eye: add(shot.look_at, arm),
        ..shot
    }
}

/// A shake put on a shot (`0x441340`, `camera_shake`): the view moved
/// `right` and `up`, metres, and turned `pitch` degrees about its right and
/// then `yaw` about its up.
pub fn shaken(shot: Shot, right: f32, up: f32, pitch: f32, yaw: f32) -> Shot {
    let reach = length(sub(shot.look_at, shot.eye));
    let forward = unit(sub(shot.look_at, shot.eye), [1.0, 0.0, 0.0]);
    let side = unit(cross(forward, shot.up), [0.0, -1.0, 0.0]);
    let above = cross(side, forward);
    let (pitch_sin, pitch_cos) = pitch.to_radians().sin_cos();
    let (yaw_sin, yaw_cos) = yaw.to_radians().sin_cos();
    let raised = add(scale(forward, pitch_cos), scale(above, pitch_sin));
    let above = sub(scale(above, pitch_cos), scale(forward, pitch_sin));
    let turned = add(scale(raised, yaw_cos), scale(side, yaw_sin));
    let eye = add(shot.eye, add(scale(side, right), scale(above, up)));
    Shot {
        eye,
        look_at: add(eye, scale(turned, reach)),
        up: above,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    /// No shake leaves the shot; a turn keeps its reach and turns by its
    /// angle.
    #[test]
    fn a_shake_turns_the_shot_by_its_angle() {
        let shot = Shot {
            eye: [0.0, 0.0, 1.7],
            look_at: [10.0, 0.0, 1.7],
            up: [0.0, 0.0, 1.0],
        };
        let still = shaken(shot, 0.0, 0.0, 0.0, 0.0);
        for axis in 0..3 {
            assert!((still.eye[axis] - shot.eye[axis]).abs() < 1e-6);
            assert!((still.look_at[axis] - shot.look_at[axis]).abs() < 1e-5);
        }
        let turned = shaken(shot, 0.0, 0.0, 1.0, 0.0);
        let rise = (turned.look_at[2] - 1.7)
            .atan2(turned.look_at[0])
            .to_degrees();
        assert!((rise - 1.0).abs() < 1e-3, "{rise}");
        let moved = shaken(shot, 0.0, 0.01, 0.0, 0.0);
        assert!((moved.eye[2] - 1.71).abs() < 1e-6);
    }

    fn near(a: f32, b: f32, tolerance: f32) -> bool {
        (a - b).abs() <= tolerance
    }

    fn far_view() -> View {
        View {
            pov: FAR,
            pitch: 0.0,
            fore: -5.8,
            height: 1.7,
            lateral: 0.0,
        }
    }

    fn car(origin: [f32; 3], forward: [f32; 3], velocity: [f32; 3]) -> Car {
        Car {
            origin,
            forward,
            velocity,
            wheels_down: 4,
            held: false,
        }
    }

    /// The 240SX's chase views, and the Hummer's own, as `camtable.py`
    /// dumps them.
    #[test]
    fn the_views_are_the_records() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let views = Views::find(&globalb, "240SX").expect("240SX");
        assert_eq!(views.entries.len(), 6);
        let far = views.view(FAR).unwrap();
        assert!(near(far.fore, -5.8, 1e-4) && near(far.height, 1.7, 1e-4));
        assert!(near(far.pitch, 0.0, 1e-6) && near(far.look_height(), 1.7, 1e-4));
        let close = views.view(CLOSE).unwrap();
        assert!(near(close.fore, -4.7, 1e-4) && near(close.height, 1.7, 1e-4));
        let super_far = views.view(SUPER_FAR).unwrap();
        assert!(near(super_far.height, 3.45, 1e-4));
        assert!(near(super_far.pitch.to_degrees(), 16.70, 0.01));
        assert!(near(super_far.look_height(), 1.71, 0.01));

        let hummer = Views::find(&globalb, "HUMMER").expect("HUMMER");
        let far = hummer.view(FAR).unwrap();
        assert!(near(far.fore, -6.7, 1e-4) && near(far.height, 2.3, 1e-4));
        let close = hummer.view(CLOSE).unwrap();
        assert!(near(close.fore, -5.5, 1e-4) && near(close.height, 1.9, 1e-4));
    }

    /// The camera button's cycle (`0x502540` at +1, `0x502500`): Bumper,
    /// Hood, Close, Far and round again; Super Far after Far only in a drift
    /// race or on a downhill drift's track, and Bumper after it always.
    #[test]
    fn the_camera_button_cycles_as_the_original() {
        let cycle = |start: u16, super_far: bool| {
            let mut pov = start;
            let mut seen = vec![pov];
            for _ in 0..6 {
                pov = option_pov(next_option(pov_option(pov).unwrap(), super_far));
                seen.push(pov);
            }
            seen
        };
        assert_eq!(
            cycle(FAR, false),
            [FAR, BUMPER, HOOD, CLOSE, FAR, BUMPER, HOOD]
        );
        assert_eq!(
            cycle(FAR, true),
            [FAR, SUPER_FAR, BUMPER, HOOD, CLOSE, FAR, SUPER_FAR]
        );
        // A Super Far kept outside a drift goes on to Bumper.
        assert_eq!(cycle(SUPER_FAR, false)[1], BUMPER);
        assert_eq!(pov_option(3), None);
        assert_eq!(option_pov(7), FAR);
        assert!(downhill_drift_track(4174) && downhill_drift_track(4179));
        assert!(!downhill_drift_track(4173) && !downhill_drift_track(4180));
    }

    #[test]
    fn a_missing_view_falls_back_to_far() {
        let views = Views {
            entries: vec![far_view()],
        };
        assert_eq!(views.view(CLOSE), Some(far_view()));
    }

    /// Planned every frame, the channel settles on its target in about three
    /// of its times and overshoots by about 1%, as damping 0.82 does.
    #[test]
    fn a_channel_springs_to_its_target() {
        let mut channel = Channel::at(0.0);
        let mut peak = 0.0f32;
        let dt = 1.0 / 60.0;
        let mut settled_at = None;
        for frame in 0..240 {
            channel.step(1.0, 0.3, dt);
            peak = peak.max(channel.value);
            if settled_at.is_none() && (channel.value - 1.0).abs() < 0.02 {
                settled_at = Some(frame as f32 * dt);
            }
        }
        let settled_at = settled_at.expect("settles");
        assert!(settled_at > 0.3 && settled_at < 0.9, "{settled_at}");
        assert!(peak < 1.02, "overshoot {peak}");
        assert!(near(channel.value, 1.0, 1e-3));
        // A time at or under 1e-5 s snaps.
        channel.step(5.0, 0.0, dt);
        assert_eq!(channel, Channel::at(5.0));
    }

    /// At constant velocity the eye rides with the car, 5.8 m behind and
    /// 1.7 m up, looking level at 1.7 m over the origin: no position lag.
    #[test]
    fn the_far_view_rides_with_the_car() {
        let mut rig = Rig::new(FAR);
        let dt = 1.0 / 30.0;
        let mut shot = None;
        for frame in 0..90 {
            let origin = [frame as f32 * 20.0 * dt, 5.0, 2.0];
            shot = Some(rig.step(
                far_view(),
                &car(origin, [1.0, 0.0, 0.0], [20.0, 0.0, 0.0]),
                dt,
            ));
        }
        let shot = shot.unwrap();
        let origin = [89.0 * 20.0 * dt, 5.0, 2.0];
        let arm = sub(shot.eye, origin);
        assert!(near(arm[0], -5.8, 1e-3) && near(arm[1], 0.0, 1e-3) && near(arm[2], 1.7, 1e-3));
        assert!(near(shot.look_at[2], 3.7, 1e-3) && near(shot.look_at[0], origin[0], 1e-3));
        assert!(near(shot.up[2], 1.0, 1e-6));
    }

    /// Below 8 m/s the camera sits behind the nose, above 13 behind the
    /// direction of travel; reversing never swings it round.
    #[test]
    fn the_heading_follows_the_nose_then_the_travel() {
        let nose = [1.0, 0.0, 0.0];
        let (sin, cos) = 30f32.to_radians().sin_cos();
        let slow = heading_target(nose, [5.0 * cos, 5.0 * sin, 0.0]);
        assert!(near(slow[0], 1.0, 1e-6) && near(slow[1], 0.0, 1e-6));
        let fast = heading_target(nose, [20.0 * cos, 20.0 * sin, 0.0]);
        assert!(near(fast[0], cos, 1e-5) && near(fast[1], sin, 1e-5));
        let half = heading_target(nose, [10.5 * cos, 10.5 * sin, 0.0]);
        assert!(near(half[1], 0.5 * sin, 1e-5));
        let reversing = heading_target(nose, [-20.0, 0.0, 0.0]);
        assert!(near(reversing[0], 1.0, 1e-6));
        // Sliding backwards at an angle: mirrored into the front half.
        let back = heading_target(nose, [-20.0 * cos, 20.0 * sin, 0.0]);
        assert!(back[0] > 0.0 && near(back[1], sin, 1e-5));
    }

    /// A drift at speed swings the camera round to the travel within a
    /// second and a half, the 0.3 s spring.
    #[test]
    fn the_heading_springs_round() {
        let mut rig = Rig::new(FAR);
        let dt = 1.0 / 30.0;
        let (sin, cos) = 40f32.to_radians().sin_cos();
        let velocity = [20.0 * cos, 20.0 * sin, 0.0];
        rig.step(
            far_view(),
            &car([0.0; 3], [1.0, 0.0, 0.0], [20.0, 0.0, 0.0]),
            dt,
        );
        let mut last = None;
        for _ in 0..45 {
            last = Some(rig.step(far_view(), &car([0.0; 3], [1.0, 0.0, 0.0], velocity), dt));
        }
        let arm = sub(last.unwrap().eye, [0.0; 3]);
        let bearing = (-arm[1]).atan2(-arm[0]).to_degrees();
        assert!(near(bearing, 40.0, 1.0), "{bearing}");
    }

    /// Under steady acceleration the eye drops back by 0.15 m per m/s2 of
    /// it, at most 1.5 m, and closes in under braking by at most 1.25.
    #[test]
    fn the_eye_drops_back_under_acceleration() {
        let run = |acceleration: f32| {
            let mut rig = Rig::new(FAR);
            let dt = 1.0 / 30.0;
            let mut speed = 20.0;
            for _ in 0..240 {
                speed += acceleration * dt;
                rig.step(
                    far_view(),
                    &car([0.0; 3], [1.0, 0.0, 0.0], [speed, 0.0, 0.0]),
                    dt,
                );
            }
            rig.offsets()
        };
        let (eye, look) = run(5.0);
        assert!(
            near(eye, -0.75, 0.01) && near(look, -0.30, 0.01),
            "{eye} {look}"
        );
        assert!(near(run(20.0).0, -1.5, 1e-3));
        assert!(near(run(-15.0).0, 1.25, 1e-3));
    }

    /// In a drift race the eye's gain is 0 (`0x453739`): no drop-back under
    /// acceleration, the look-at's still there; the hood's eye too.
    #[test]
    fn a_drift_holds_the_eye() {
        let dt = 1.0 / 30.0;
        let mut rig = Rig::new(SUPER_FAR);
        rig.drift = true;
        let mut speed = 20.0;
        for _ in 0..240 {
            speed += 5.0 * dt;
            rig.step(
                far_view(),
                &car([0.0; 3], [1.0, 0.0, 0.0], [speed, 0.0, 0.0]),
                dt,
            );
        }
        let (eye, look) = rig.offsets();
        assert_eq!(eye, 0.0);
        assert!(near(look, -0.30, 0.01), "{look}");
        let hood = View {
            pov: HOOD,
            pitch: 0.0,
            fore: 0.5,
            height: 1.2,
            lateral: 0.0,
        };
        let mut rig = Rig::new(HOOD);
        rig.drift = true;
        let mut speed = 40.0;
        let mut shot = None;
        for _ in 0..150 {
            speed -= 20.0 * dt;
            shot = Some(rig.step_in_car(
                hood,
                &car([0.0; 3], [1.0, 0.0, 0.0], [speed, 0.0, 0.0]),
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                dt,
            ));
        }
        assert!(near(shot.unwrap().eye[0], 0.5, 1e-6));
    }

    /// The camera button keeps the mover and snaps it (`0x445B10`): under
    /// steady acceleration a switch from Far to Close puts the eye at Close's
    /// drop-back at once; a fall back from the hood to Far snaps the heading
    /// behind the car.
    #[test]
    fn a_switch_snaps_to_the_new_view() {
        let dt = 1.0 / 30.0;
        let mut rig = Rig::new(FAR);
        let mut speed = 20.0;
        let mut drive = |rig: &mut Rig, view: View| {
            speed += 5.0 * dt;
            rig.step(view, &car([0.0; 3], [1.0, 0.0, 0.0], [speed, 0.0, 0.0]), dt)
        };
        for _ in 0..240 {
            drive(&mut rig, far_view());
        }
        assert!(near(rig.offsets().0, -0.75, 0.01));
        rig.switch(CLOSE);
        let close = View {
            pov: CLOSE,
            fore: -4.7,
            ..far_view()
        };
        drive(&mut rig, close);
        assert!(near(rig.offsets().0, -0.625, 0.01), "{:?}", rig.offsets());
        assert!(near(rig.offsets().1, -0.30, 0.01), "{:?}", rig.offsets());

        let hood = View {
            pov: HOOD,
            pitch: 0.0,
            fore: 0.5,
            height: 1.2,
            lateral: 0.0,
        };
        let mut rig = Rig::new(HOOD);
        let facing_y = car([0.0; 3], [0.0, 1.0, 0.0], [0.0, 20.0, 0.0]);
        for _ in 0..10 {
            rig.step_in_car(hood, &facing_y, [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], dt);
        }
        let shot = rig.step(far_view(), &facing_y, dt);
        assert!(near(shot.eye[1], -5.8, 1e-3) && near(shot.eye[0], 0.0, 1e-3));
    }

    /// Cornering leans the up vector into the turn, 0.004 per m/s2.
    #[test]
    fn the_up_vector_leans_with_the_turn() {
        let mut rig = Rig::new(FAR);
        let dt = 1.0 / 30.0;
        let mut shot = None;
        // 10 m/s2 to the left, as a steady corner gives.
        let mut velocity_y = 0.0;
        for _ in 0..120 {
            velocity_y += 10.0 * dt;
            shot = Some(rig.step(
                far_view(),
                &car([0.0; 3], [1.0, 0.0, 0.0], [20.0, velocity_y, 0.0]),
                dt,
            ));
        }
        let up = shot.unwrap().up;
        assert!(near(up[1], 0.04, 0.002), "{up:?}");
    }

    /// A jump of more than 10 m, a teleport, starts the rig again where the
    /// car is, with no swing and no drop-back from the reset.
    #[test]
    fn a_teleport_starts_again() {
        let mut rig = Rig::new(FAR);
        let dt = 1.0 / 30.0;
        for _ in 0..30 {
            rig.step(
                far_view(),
                &car([0.0; 3], [1.0, 0.0, 0.0], [30.0, 0.0, 0.0]),
                dt,
            );
        }
        let shot = rig.step(
            far_view(),
            &car([500.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0; 3]),
            dt,
        );
        assert!(near(shot.eye[0], 500.0, 1e-3) && near(shot.eye[1], -5.8, 1e-3));
        assert_eq!(rig.offsets(), (0.0, 0.0));
    }

    /// A reset (`0x445B20`): the rig kept through the car's move, the eye
    /// where it stood about the car with the old heading, then swung round
    /// behind the new one by the heading's channel; no acceleration taken
    /// from the speed the reset gave.
    #[test]
    fn a_reset_settles_and_swings_round() {
        let mut rig = Rig::new(FAR);
        let dt = 1.0 / 30.0;
        let mut before = None;
        for _ in 0..60 {
            before = Some(rig.step(
                far_view(),
                &car([0.0; 3], [1.0, 0.0, 0.0], [30.0, 0.0, 0.0]),
                dt,
            ));
        }
        let before = before.expect("stepped");
        let (eye_before, _) = rig.offsets();
        let moved = car([0.0, 300.0, 0.0], [0.0, 1.0, 0.0], [0.0, 25.0, 0.0]);
        rig.settle();
        let shot = rig.step(far_view(), &moved, dt);
        // The heading's first frame of 0.3 s from rest: a few degrees.
        let arm = sub(shot.eye, moved.origin);
        assert!(
            length(sub(arm, before.eye)) < 0.4 && arm[0] < -5.5,
            "{arm:?} against {:?}",
            before.eye
        );
        assert!(
            near(rig.offsets().0, eye_before, 1e-4),
            "no acceleration taken"
        );
        for _ in 0..45 {
            rig.step(far_view(), &moved, dt);
        }
        let shot = rig.step(far_view(), &moved, dt);
        assert!(
            near(shot.eye[0], 0.0, 0.1) && near(shot.eye[1], 300.0 - 5.8, 0.1),
            "{:?}",
            shot.eye
        );
    }

    /// A new rig taking over from another camera starts where it stood
    /// and eases to its own; one more than 20 m off snaps; the field of
    /// view eases from the last camera's.
    #[test]
    fn a_take_over_eases_from_the_last_camera() {
        let dt = 1.0 / 30.0;
        let moving = car([0.0; 3], [1.0, 0.0, 0.0], [20.0, 0.0, 0.0]);
        let mut own = Rig::new(FAR);
        let settled = own.step(far_view(), &moving, dt);
        let from = TakeOver {
            shot: Shot {
                eye: add(settled.eye, [-8.0, 3.0, 1.0]),
                look_at: settled.look_at,
                up: settled.up,
            },
            eye_velocity: [20.0, 0.0, 0.0],
            look_velocity: [20.0, 0.0, 0.0],
            fov: 40.0,
        };
        let mut rig = Rig::new(FAR);
        rig.take_over(from);
        let shot = rig.step(far_view(), &moving, dt);
        assert!(length(sub(shot.eye, from.shot.eye)) < 1e-3, "{shot:?}");
        assert!(near(rig.fov_degrees(FAR), 40.0, 1e-3));
        let mut last = shot;
        for _ in 0..150 {
            last = rig.step(far_view(), &moving, dt);
        }
        assert!(length(sub(last.eye, settled.eye)) < 0.01, "{last:?}");
        assert!(near(rig.fov_degrees(FAR), stored_fov_degrees(FAR), 0.01));
        let mut far = Rig::new(FAR);
        far.take_over(TakeOver {
            shot: Shot {
                eye: add(settled.eye, [-25.0, 0.0, 0.0]),
                ..from.shot
            },
            ..from
        });
        let shot = far.step(far_view(), &moving, dt);
        assert!(length(sub(shot.eye, settled.eye)) < 1e-3, "snapped");
        assert_eq!(far.fov_degrees(FAR), stored_fov_degrees(FAR));
    }

    /// A channel settled stands at its last target, at rest.
    #[test]
    fn a_settled_channel_is_at_its_target() {
        let mut channel = Channel::at(0.0);
        channel.step(3.0, 1.0, 0.1);
        assert!(channel.value > 0.0 && channel.value < 3.0);
        channel.settle();
        assert_eq!(channel, Channel::at(3.0));
    }

    /// In the air the heading lets go of the slope over 2 s.
    #[test]
    fn the_heading_levels_out_in_the_air() {
        let mut rig = Rig::new(FAR);
        let dt = 1.0 / 30.0;
        let (sin, cos) = 10f32.to_radians().sin_cos();
        let nose = [cos, 0.0, sin];
        let mut shot = None;
        for _ in 0..60 {
            shot = Some(rig.step(far_view(), &car([0.0; 3], nose, [0.0; 3]), dt));
        }
        // On the ground, pitched up 10 degrees: the eye sits lower.
        assert!(shot.unwrap().eye[2] < 1.7 - 0.5);
        for _ in 0..120 {
            shot = Some(rig.step(
                far_view(),
                &Car {
                    wheels_down: 0,
                    ..car([0.0; 3], nose, [0.0; 3])
                },
                dt,
            ));
        }
        assert!(near(shot.unwrap().eye[2], 1.7, 0.01));
    }

    #[test]
    fn looking_round_keeps_the_reach() {
        let shot = Shot {
            eye: [-5.8, 0.0, 1.7],
            look_at: [0.0, 0.0, 1.7],
            up: [0.0, 0.0, 1.0],
        };
        let turned = look_round(shot, std::f32::consts::FRAC_PI_2, 0.0);
        assert!(near(turned.eye[0], 0.0, 1e-4) && near(turned.eye[1], -5.8, 1e-4));
        assert_eq!(look_round(shot, 0.0, 0.0), shot);
    }

    /// The 240SX's bumper and hood views out of its record, where the
    /// report reads them: the bumper 0.961 m ahead and 1.03 up, pitched
    /// 2.75 degrees down; the hood 0.555 and 1.24. Placed in the car's own
    /// frame, the bumper's look-at sits a metre ahead and 4.8 cm lower.
    #[test]
    fn the_bumper_and_hood_sit_on_the_car() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let views = Views::find(&globalb, "240SX").expect("views");
        let bumper = views.view(BUMPER).expect("a bumper view");
        assert_eq!(bumper.pov, BUMPER);
        assert!((bumper.fore - 0.961).abs() < 1e-3 && (bumper.height - 1.03).abs() < 1e-3);
        assert!(
            (bumper.pitch.to_degrees() - 2.75).abs() < 0.05,
            "{}",
            bumper.pitch.to_degrees()
        );
        let hood = views.view(HOOD).expect("a hood view");
        assert!((hood.fore - 0.555).abs() < 1e-3 && (hood.height - 1.24).abs() < 1e-3);
        // A car facing +y: the eye ahead of the origin along +y.
        let shot = car_frame_shot(
            bumper,
            [10.0, 20.0, 0.0],
            [0.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        );
        assert!((shot.eye[1] - (20.0 + 0.961)).abs() < 1e-4 && (shot.eye[2] - 1.03).abs() < 1e-4);
        assert!((shot.look_at[1] - shot.eye[1] - 1.0).abs() < 1e-4);
        assert!((shot.eye[2] - shot.look_at[2] - 2.75f32.to_radians().tan()).abs() < 1e-3);
        assert!(in_car_frame(HOOD) && !in_car_frame(FAR));
    }

    /// The hood's channels: braking hard moves the eye forward, its clamp
    /// 0.2 at -20 m/s2, over about its 0.6 s; a left turn looks left; the
    /// bumper stays on its entry.
    #[test]
    fn the_hood_eases_with_the_car() {
        let hood = View {
            pov: HOOD,
            pitch: 0.0,
            fore: 0.5,
            height: 1.2,
            lateral: 0.0,
        };
        let left = [0.0, 1.0, 0.0];
        let up = [0.0, 0.0, 1.0];
        let dt = 1.0 / 60.0;
        let mut rig = Rig::new(HOOD);
        let mut speed = 40.0;
        let mut shot = rig.step_in_car(
            hood,
            &car([0.0; 3], [1.0, 0.0, 0.0], [speed, 0.0, 0.0]),
            left,
            up,
            dt,
        );
        assert!(near(shot.eye[0], 0.5, 1e-5));
        for frame in 0..150 {
            speed -= 20.0 * dt;
            shot = rig.step_in_car(
                hood,
                &car([0.0; 3], [1.0, 0.0, 0.0], [speed, 0.0, 0.0]),
                left,
                up,
                dt,
            );
            if frame == 5 {
                assert!(shot.eye[0] > 0.5 && shot.eye[0] < 0.6, "{:?}", shot.eye);
            }
        }
        assert!(near(shot.eye[0], 0.7, 0.01), "{:?}", shot.eye);
        // A steady left turn: 10 m/s2 towards +y.
        let mut rig = Rig::new(HOOD);
        let mut vy = 0.0;
        for _ in 0..120 {
            vy += 10.0 * dt;
            shot = rig.step_in_car(
                hood,
                &car([0.0; 3], [1.0, 0.0, 0.0], [20.0, vy, 0.0]),
                left,
                up,
                dt,
            );
        }
        assert!(near(shot.look_at[1], 0.05, 0.005), "{:?}", shot.look_at);
        let bumper = View {
            pov: BUMPER,
            ..hood
        };
        let mut rig = Rig::new(BUMPER);
        for _ in 0..30 {
            vy += 10.0 * dt;
            shot = rig.step_in_car(
                bumper,
                &car([0.0; 3], [1.0, 0.0, 0.0], [20.0, vy, 0.0]),
                left,
                up,
                dt,
            );
        }
        assert!(near(shot.look_at[1], 0.0, 1e-6) && near(shot.eye[0], 0.5, 1e-6));
    }

    /// Item 103: the hood and bumper views are drawn at their own stored 90
    /// degrees, 84 high where the chase's 71.52 is the port's 64.4, and
    /// the Miata's hood, whose eye sits over the windscreen's foot, fills
    /// the lower quarter of the screen rather than the lower sixth.
    #[test]
    fn the_in_car_views_are_wider() {
        let chase = 64.4f32.to_radians();
        assert!((pov_fov_y(FAR, chase) - chase).abs() < 1e-6);
        let hood = pov_fov_y(HOOD, chase).to_degrees();
        assert!((hood - 84.0).abs() < 0.5, "{hood}");
        assert_eq!(pov_fov_y(BUMPER, chase), pov_fov_y(HOOD, chase));
        // The Miata's hood's front edge, 1.37 m ahead of the eye and 0.56 m
        // under it (`hoodview`), from the screen's middle to its bottom.
        let edge = (0.56f32 / 1.37).atan();
        let share = |fov: f32| 0.5 * (1.0 - edge.tan() / (fov * 0.5).tan());
        assert!((share(chase) - 0.176).abs() < 0.01, "{}", share(chase));
        assert!(share(pov_fov_y(HOOD, chase)) > 0.27);
    }

    /// Look Back (`0x453570`'s -1): Far's eye 5.8 m in front of the car at
    /// its height, looking back at the point over the origin, the drop-back
    /// mirrored with it; the bumper's eye at the car's back, a metre behind
    /// it the look-at, the heights and pitch kept.
    #[test]
    fn looking_back_mirrors_the_view() {
        let mut rig = Rig::new(FAR);
        let dt = 1.0 / 30.0;
        let mut speed = 20.0;
        let mut shot = None;
        for frame in 0..240 {
            rig.look_back = frame >= 200;
            speed += 5.0 * dt;
            shot = Some(rig.step(
                far_view(),
                &car([0.0; 3], [1.0, 0.0, 0.0], [speed, 0.0, 0.0]),
                dt,
            ));
        }
        let shot = shot.unwrap();
        let (eye, look) = rig.offsets();
        assert!(eye < -0.5 && look < -0.2, "{eye} {look}");
        assert!(near(shot.eye[0], 5.8 - eye, 1e-3), "{:?}", shot.eye);
        assert!(near(shot.eye[1], 0.0, 1e-4) && near(shot.eye[2], 1.7, 1e-4));
        assert!(near(shot.look_at[0], -look, 1e-4) && near(shot.look_at[2], 1.7, 1e-4));
        // Let go, it is behind the car again the next frame.
        rig.look_back = false;
        let shot = rig.step(
            far_view(),
            &car([0.0; 3], [1.0, 0.0, 0.0], [speed, 0.0, 0.0]),
            dt,
        );
        assert!(shot.eye[0] < -5.8, "{:?}", shot.eye);

        let bumper = View {
            pov: BUMPER,
            pitch: 2.75f32.to_radians(),
            fore: 0.961,
            height: 1.03,
            lateral: 0.0,
        };
        let mut rig = Rig::new(BUMPER);
        rig.look_back = true;
        let shot = rig.step_in_car(
            bumper,
            &car([10.0, 20.0, 0.0], [0.0, 1.0, 0.0], [0.0, 20.0, 0.0]),
            [-1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            dt,
        );
        assert!(near(shot.eye[1], 20.0 - 0.961, 1e-4) && near(shot.eye[2], 1.03, 1e-4));
        assert!(near(shot.look_at[1], 20.0 - 1.961, 1e-4) && near(shot.eye[0], 10.0, 1e-4));
        assert!(near(
            shot.eye[2] - shot.look_at[2],
            2.75f32.to_radians().tan(),
            1e-4
        ));
    }

    /// Held (`0x445AC0`): the heading keeps its target while the car turns,
    /// and the eye eases out to 1.3 times its offset, faster than its time.
    #[test]
    fn a_held_car_keeps_the_heading_and_pulls_out() {
        let view = far_view();
        let mut rig = Rig::new(FAR);
        let dt = 1.0 / 60.0;
        let mut held = car([0.0; 3], [1.0, 0.0, 0.0], [20.0, 0.0, 0.0]);
        for _ in 0..60 {
            rig.step(view, &held, dt);
        }
        let before = rig.step(view, &held, dt);
        held.held = true;
        held.wheels_down = 2;
        held.forward = [0.0, 1.0, 0.0];
        held.velocity = [0.0, 20.0, 0.0];
        let mut shot = before;
        for _ in 0..120 {
            shot = rig.step(view, &held, dt);
        }
        // Still behind along x: the heading did not follow the turn.
        assert!(
            shot.eye[0] < -1.0 && shot.eye[1].abs() < 0.5,
            "{:?}",
            shot.eye
        );
        let reach = |s: Shot| (s.eye[0].powi(2) + s.eye[2].powi(2)).sqrt();
        assert!(
            near(reach(shot), reach(before) * HELD_STRETCH, 0.05),
            "{} {}",
            reach(shot),
            reach(before)
        );
        // Let go, it turns with the car and comes back in.
        held.held = false;
        for _ in 0..300 {
            shot = rig.step(view, &held, dt);
        }
        assert!(shot.eye[1] < -1.0, "{:?}", shot.eye);
    }
}
