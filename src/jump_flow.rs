//! The Jump Camera's lifecycle: how it is entered, how long it lasts, how it
//! ends and what comes back (item 56, research note N9 steps 4, 7, 8 and 9,
//! `n9_flow_spec.json`; `0x604740`, `0x6022E0`, `0x59FB70`, `0x5A0085`,
//! `0x5EA280`, `0x5EA360`, `0x5EA2B0`, `0x5FFE70`, `0x5FFDD0`, `0x5F1FD0`,
//! `0x5F6BE0`).
//!
//! - **Entry** (step 4). An ordinary start (`jump_trigger::start_gate`) and
//!   an alternate one from a hard enough contact (`0x5A0085`: not a drift,
//!   `0x89E7D9` and `0x890104` clear, a strength of 30 or more from a pair of dynamic bodies, an
//!   actual mover of kind 1 with its byte 900 clear, no jump already, and a
//!   recorded route) both come to [`admission`] (`0x6022E0`): the stamp,
//!   state-4, player-count and option gates, the cancellation of modes 1 and
//!   2 BEFORE the scan for another busy player, then the stamp, the slow
//!   time guard, the camera request (15) and the player flags.
//! - **Time** (step 7). The guard (`0x5EA280`) is 0.4 for 8 seconds of
//!   UNSCALED time: `0x5EA360` counts it down by the raw clock's seconds
//!   ([`raw_time`]), restores full speed and calls `0x6022D0` (which cancels)
//!   when the wide remainder is `<= 0`. The independent `FC` guard
//!   (`0x5EA2B0`) counts scaled time and also fires at `<= 0`.
//! - **Landing and the second phase** (step 8, [`update`]): landing is
//!   checked first. A car in full physics (`car+38 == 1`) lands at contacts 4
//!   and a stored stamp older than half a second; any other mover at any
//!   contact. Every eighth frame, in mode 6, the phase-16 camera replaces the
//!   first: the full-physics car after the stamp is older than 3 seconds, any
//!   other after the predicted switch time and a new one-second prediction
//!   with more than half a second in the air. Both cancel (restoring the
//!   chase) BEFORE the late gates, so a refusal leaves the player normal.
//! - **Return** (step 9). [`cancel`] ends the mode (`0x5FFE70`: restore the
//!   retained camera unless the game state is 5, speed and guards back,
//!   the prior mode kept); [`retain`] and [`restore`] move the camera slots
//!   (`238` current, `23C` retained, `240` older); a chase camera comes
//!   back at the saved view (`0x50252C`: the options' indices 0 to 4 are
//!   the views 2, 4, 1, 0, 5).
//!
//! The events are logged as the strings the packet uses so a caller can
//! match them to what it does; the state is the packet's.

use crate::jump_options::factor as option_factor;
use crate::jump_trigger::{predict, Geometry, Prediction, Terrain, STAMP_SCALE};

/// The raw clock's tick scale (`0x7A0618`), the stamp ticks' (`0x784268`,
/// [`STAMP_SCALE`]), the guard's factor and length (`0x7A5524`, `0x7A54F8`),
/// the two cooldowns (`0x7A550C`, `0x7A5510`), the contact strength cap and
/// minimum (`0x7A1858`, `0x7A1864`) and the switch time's two terms
/// (`0x7843E8`, `0x7A5614`).
pub const RAW_SCALE: f32 = 0.000_555_555_569_007_992_7;
pub const GUARD_FACTOR: f32 = 0.400_000_005_960_464_5;
pub const GUARD_SECONDS: f32 = 8.0;
pub const COOLDOWN_ORDINARY: f64 = 5.0;
pub const COOLDOWN_GENERIC: f64 = 0.100_000_001_490_116_12;
pub const STRENGTH_CAP: f64 = 40.0;
pub const STRENGTH_MIN: f64 = 30.0;
pub const SWITCH_SHORT: f64 = 5.0;
pub const SWITCH_SCALE: f64 = 0.5;
/// Landing, in stamp seconds, for the full-physics branch; the phase-16
/// switch for it.
pub const LANDING_AGE: f64 = 0.5;
pub const PHASE_AGE: f64 = 3.0;
/// The one-second prediction's air time the other branches need.
pub const PHASE_AIR: f64 = 0.5;

/// The saved view an options index restores (`0x50252C`): indices 0 to 4 are
/// the views bumper, hood, close, far and super far; any other signed value
/// is 0.
pub fn pov_choice(index: i32) -> u16 {
    match index {
        0 => 2,
        1 => 4,
        2 => 1,
        3 => 0,
        4 => 5,
        _ => 0,
    }
}

/// `0x576CE0`: the raw clock's signed ticks as seconds, stored as a float.
pub fn raw_time(ticks: i32) -> f32 {
    (f64::from(ticks) * f64::from(RAW_SCALE)) as f32
}

/// The age of a stamp in seconds, wide: the signed difference of the 32-bit
/// ticks.
pub fn age(now: u32, stamp: u32) -> f64 {
    f64::from(now.wrapping_sub(stamp) as i32) * f64::from(STAMP_SCALE)
}

/// A cooldown: a stamp of 0 or `0x7FFFFFFF` is none, otherwise the age must
/// reach the bound.
pub fn cooldown(now: u32, stamp: u32, bound: f64) -> bool {
    stamp == 0 || stamp == 0x7FFF_FFFF || age(now, stamp) >= bound
}

/// `0x59FB70`: a contact's strength, the impulse's length capped at 40.
pub fn contact_strength(impulse: [f32; 3]) -> f32 {
    let (x, y, z) = (
        f64::from(impulse[0]),
        f64::from(impulse[1]),
        f64::from(impulse[2]),
    );
    (((x * x + y * y) + z * z).sqrt().min(STRENGTH_CAP)) as f32
}

/// `0x604A61..604A72` and `0x604E88`: the phase-16 prediction of a mover not
/// in full physics. The caller seeds the air-time output with the option's
/// byte factor, and a sample count below one leaves it: so a slow car with
/// the option on passes the half-second test.
#[derive(Clone, Debug, PartialEq)]
pub struct PhasePrediction {
    pub factor: u8,
    pub prediction: Prediction,
    pub air_gate: bool,
}

pub fn phase_prediction(option: f32, speed: f32, terrain: &dyn Terrain) -> PhasePrediction {
    let factor = option_factor(option);
    let prediction = predict(
        speed,
        1.0,
        [0.0; 3],
        [speed, 0.0, 0.0],
        Geometry {
            rolling_a: 0.0,
            rolling_b: 0.0,
            mass: 1.0,
        },
        terrain,
        true,
        (0.0, f32::from(factor)),
    );
    let air_gate = f64::from(prediction.airtime) > PHASE_AIR;
    PhasePrediction {
        factor,
        prediction,
        air_gate,
    }
}

/// The guard (`0x5EA360`).
#[derive(Clone, Debug, PartialEq)]
pub struct Guard {
    pub remaining: f32,
    /// The collection's time factor (`+108`).
    pub factor: f32,
    pub expired: bool,
    pub events: Vec<&'static str>,
    /// The scaled step: wide, and as the float passed on (`0x5813C4`).
    pub scaled_dt_wide: f64,
    pub scaled_dt_argument: f32,
}

/// One step of the unscaled guard: counts down by `dt`, expires at a wide
/// remainder of `<= 0`: the factor back to 1 first, then the callback
/// (`0x6022D0`, only if there is one), then the callback fields cleared.
pub fn guard(remaining: f32, dt: f32, factor: f32, callback: bool) -> Guard {
    let (mut remaining, mut factor) = (remaining, factor);
    let mut expired = false;
    let mut events = Vec::new();
    if remaining > 0.0 {
        let wide = f64::from(remaining) - f64::from(dt);
        remaining = wide as f32;
        if wide <= 0.0 {
            expired = true;
            remaining = 0.0;
            factor = 1.0;
            events.push("clear guard and restore factor1");
            if callback {
                events.push("6022D0 ->5FFE70(player,1)");
            }
            events.push("clear callback110/argument114");
        }
    }
    Guard {
        remaining,
        factor,
        expired,
        events,
        scaled_dt_wide: f64::from(dt) * f64::from(factor),
        scaled_dt_argument: (f64::from(dt) * f64::from(factor)) as f32,
    }
}

/// The independent scaled guard (`0x5EA2B0`, `FC`): also fires at `<= 0`.
pub fn scaled_guard(remaining: f32, dt: f32) -> (f32, bool) {
    if remaining <= 0.0 {
        return (remaining, false);
    }
    let wide = f64::from(remaining) - f64::from(dt);
    if wide <= 0.0 {
        (0.0, true)
    } else {
        (wide as f32, false)
    }
}

/// `car + 544`: the stamp seconds at which the other branches may switch to
/// phase 16, the predicted air time scaled (or 5 seconds when it is under
/// one) past now.
pub fn switch_time(now: u32, predicted_air: f32) -> f32 {
    let seconds = f64::from(now as i32) * f64::from(STAMP_SCALE);
    let extra = if f64::from(predicted_air) < 1.0 {
        SWITCH_SHORT
    } else {
        SWITCH_SCALE * f64::from(predicted_air)
    };
    (seconds + extra) as f32
}

/// The late gates the ordinary start and the second phase share.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LateGate {
    pub option: f32,
    pub stamp: u32,
    pub state: u32,
    pub count: u32,
    /// `0x89E7D9` or `0x890104`, a drift race or the drift test run (N9's
    /// packets named them `replay` and `debug`).
    pub drift: bool,
    pub other_busy: bool,
}

impl Default for LateGate {
    fn default() -> Self {
        Self {
            option: 127.0,
            stamp: 0,
            state: 4,
            count: 1,
            drift: false,
            other_busy: false,
        }
    }
}

pub fn late_gate(now: u32, g: &LateGate) -> bool {
    !g.drift
        && cooldown(now, g.stamp, COOLDOWN_ORDINARY)
        && g.state == 4
        && g.count != 2
        && g.option != 0.0
        && !g.other_busy
}

/// What one update frame reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UpdateInputs {
    pub mode: u8,
    /// `car + 38 == 1`: the full-physics branch.
    pub branch38: u32,
    pub contacts: u32,
    pub now: u32,
    /// `car + 548`: the branch's stored stamp.
    pub stamp548: u32,
    pub frame: i32,
    /// `car + 544`: the predicted switch time.
    pub predicted_switch: f32,
    pub predicted_air: f32,
    /// The car's vertical velocity and height, and `player + 298`.
    pub vz: f32,
    pub car_z: f32,
    pub stored_z: f32,
    pub gate: LateGate,
}

impl Default for UpdateInputs {
    fn default() -> Self {
        Self {
            mode: 6,
            branch38: 0,
            contacts: 0,
            now: 100_000,
            stamp548: 0,
            frame: 5,
            predicted_switch: 99.0,
            predicted_air: 1.0,
            vz: -1.0,
            car_z: 3.0,
            stored_z: 2.0,
            gate: LateGate::default(),
        }
    }
}

/// An update's result.
#[derive(Clone, Debug, PartialEq)]
pub struct Updated {
    pub old_mode: u8,
    pub mode: u8,
    pub stored_z: f32,
    pub sampled: bool,
    pub events: Vec<&'static str>,
}

/// `0x604740`'s landing and phase test.
pub fn update(i: &UpdateInputs) -> Updated {
    let mut events = Vec::new();
    let mut mode = i.mode;
    let mut z = i.stored_z;
    if mode == 6 || mode == 7 {
        let landing = if i.branch38 == 1 {
            i.contacts == 4 && age(i.now, i.stamp548) > LANDING_AGE
        } else {
            i.contacts > 0
        };
        if landing {
            events.push("landing:5FFE70(1)");
            mode = 0;
        }
    }
    let sampled = i.frame.wrapping_add(3) % 8 == 0;
    if sampled && mode == 6 {
        if i.vz < 0.0 && i.car_z > z {
            z = i.car_z;
        }
        let eligible = if i.branch38 == 1 {
            age(i.now, i.stamp548) > PHASE_AGE
        } else {
            f64::from(i.now as i32) * f64::from(STAMP_SCALE) > f64::from(i.predicted_switch)
        };
        if eligible {
            events.push("phase boundary:5FFE70(0) before later tests");
            mode = 0;
            let predictor_ok = i.branch38 == 1 || f64::from(i.predicted_air) > PHASE_AIR;
            if predictor_ok && late_gate(i.now, &i.gate) {
                events.extend([
                    "stamp84=now and98=8651AC",
                    "5EA280(.4,8,6022D0,player)",
                    "5F1FD0(16,retain1) unless game-state5",
                    "set225/90=1,58=7,94=0",
                ]);
                mode = 7;
            }
        }
    }
    Updated {
        old_mode: i.mode,
        mode,
        stored_z: z,
        sampled,
        events,
    }
}

/// `0x5F6BE0`: the branch flag's writer. For argument 1 the stored stamp
/// (`+548`) is taken from now only for an actual mover of kind 1 whose byte
/// 900 is clear; `+54C` is cleared for argument 1.
pub fn stamp_write(
    argument: u32,
    kind: u32,
    flag900: bool,
    old_stamp: u32,
    now: u32,
) -> (u32, u32, bool) {
    let stamp = if argument == 1 && kind == 1 && !flag900 {
        now
    } else {
        old_stamp
    };
    (argument, stamp, argument == 1)
}

/// A camera object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Camera {
    Chase1,
    Jump7,
    Normal1,
    Normal20,
    /// Any other kind.
    Other(u8),
}

/// The player's three camera slots: `238` current, `23C` retained, `240`
/// older.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Slots {
    pub current: Option<Camera>,
    pub retained: Option<Camera>,
    pub older: Option<Camera>,
}

/// `0x5F1FD0`: a jump camera request. With the special byte (`85EF6C`) set
/// only request 20 is allowed and the call returns before touching a slot.
/// Otherwise a current camera is suspended and pushed to retained, the old
/// retained to older, and the new jump camera becomes current (or the slot
/// stays null when the allocation fails).
pub fn retain(
    slots: Slots,
    special_byte: bool,
    allocation: bool,
    request: u32,
) -> (Slots, Vec<&'static str>) {
    if special_byte && request != 20 {
        return (slots, vec!["factory returns before changing slots"]);
    }
    let mut s = slots;
    let mut events = Vec::new();
    if s.current.is_some() {
        s.older = s.retained;
        s.retained = s.current;
        s.current = None;
        events.push("old camera VT40 suspend;push retained slots");
    }
    s.current = allocation.then_some(Camera::Jump7);
    events.push(if allocation {
        "install camera/player link"
    } else {
        "allocation null leaves camera238 null"
    });
    (s, events)
}

/// `0x5FFDD0`: restores the retained camera. With none a normal camera is
/// made (`0x5FA820`, kind 1, or the special 20); a kind-1 camera, restored or
/// new, reapplies the saved view and the player's flag, and any resumes.
pub fn restore(
    slots: Slots,
    special_byte: bool,
    saved_index: i32,
    player249: u32,
) -> (Slots, Vec<String>) {
    let mut s = slots;
    let mut events: Vec<String> = Vec::new();
    match s.retained {
        None => {
            s.current = Some(if special_byte {
                Camera::Normal20
            } else {
                Camera::Normal1
            });
            events.push("5FA820(0) ->normal factory".to_string());
        }
        Some(retained) => {
            if s.current.is_some() {
                events.push("destroy current238 viaVT0(1)".to_string());
            }
            s.current = Some(retained);
            s.retained = s.older;
            s.older = None;
        }
    }
    if matches!(s.current, Some(Camera::Chase1 | Camera::Normal1)) {
        events.push(format!(
            "reapply saved camera index:{saved_index} ->POV:{}",
            pov_choice(saved_index)
        ));
        events.push(format!("reapply player249:{player249}"));
    }
    events.push("restored camera VT3C resume".to_string());
    (s, events)
}

/// What `0x5FFE70` did.
#[derive(Clone, Debug, PartialEq)]
pub struct Cancelled {
    pub mode: u8,
    pub old_mode: u8,
    pub events: Vec<&'static str>,
    /// The generic stamp (`player + 68`) written, for modes 1, 2, 6 and 7
    /// while `890084` is clear, even in game state 5.
    pub generic_stamp: Option<u32>,
}

/// The fields a cancel clears or restores: `225`, `58`, `90` to 0, `94` to 0,
/// the collection's `108` to 1 and `10C`, `FC` to 0, the callback `110` and
/// its argument `114` to 0.
pub const CANCEL_CHANGES: &str = "225=0,58=0,90=0,94=0,108=1,10C=0,FC=0,110=0,114=0";

/// `0x5FFE70`. Does nothing in mode 0. Its "HUD refresh if car958" event,
/// kept under the packet's string for the fixtures, is `0x5FFECC..0x5FFEE8`'s
/// repair of the player's damage (`0x637D70`, `0x63A4B0(0)`), which
/// `jump_cam` acts on.
pub fn cancel(mode: u8, game_state: u32, global_890084: u32, now: u32) -> Cancelled {
    if mode == 0 {
        return Cancelled {
            mode: 0,
            old_mode: 0,
            events: Vec::new(),
            generic_stamp: None,
        };
    }
    let mut events = Vec::new();
    let mut generic_stamp = None;
    if matches!(mode, 1 | 2 | 6 | 7) {
        if global_890084 == 0 {
            generic_stamp = Some(now);
        }
        if game_state != 5 {
            events.push("5FFDD0 camera restore");
        }
    }
    events.extend(["HUD refresh if car958", "5EA650 normal player mode"]);
    Cancelled {
        mode: 0,
        old_mode: mode,
        events,
        generic_stamp,
    }
}

/// What `0x6022E0` reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Admission {
    /// 6 or 7: the first or the second camera.
    pub request: u32,
    /// Nonzero uses the generic stamp and its shorter cooldown.
    pub arg2: u32,
    pub stamp: u32,
    pub generic_stamp: u32,
    pub now: u32,
    pub option: f32,
    pub state: u32,
    pub count: u32,
    /// `0x89E7D9` or `0x890104`, a drift race or the drift test run (N9's
    /// packets named them `replay` and `debug`).
    pub drift: bool,
    pub current_mode: u8,
    pub other_busy: bool,
    pub game_state: u32,
    pub arg4: u32,
}

impl Default for Admission {
    fn default() -> Self {
        Self {
            request: 6,
            arg2: 0,
            stamp: 0,
            generic_stamp: 0,
            now: 100_000,
            option: 127.0,
            state: 4,
            count: 1,
            drift: false,
            current_mode: 0,
            other_busy: false,
            game_state: 4,
            arg4: 1,
        }
    }
}

/// The admission's result.
#[derive(Clone, Debug, PartialEq)]
pub struct Admitted {
    pub ok: bool,
    pub events: Vec<String>,
    /// `90`, the low byte of arg4, and `94` (0 for a nonzero byte, else 1).
    pub byte90: Option<u32>,
    pub float94: Option<f32>,
}

/// `0x6022E0`'s Jump Camera cases (request 6 the first camera, 7 the second).
pub fn admission(a: &Admission) -> Admitted {
    let refuse = |events: Vec<String>| Admitted {
        ok: false,
        events,
        byte90: None,
        float94: None,
    };
    if a.drift {
        return refuse(Vec::new());
    }
    let (checked, bound) = if a.arg2 != 0 {
        (a.generic_stamp, COOLDOWN_GENERIC)
    } else {
        (a.stamp, COOLDOWN_ORDINARY)
    };
    if !cooldown(a.now, checked, bound)
        || a.state != 4
        || a.request > 7
        || a.count == 2
        || a.option == 0.0
    {
        return refuse(Vec::new());
    }
    let mut events = Vec::new();
    if crate::jump_trigger::CANCEL_CURRENT
        .get(usize::from(a.current_mode))
        .copied()
        .unwrap_or(false)
    {
        events.push("cancel current before busy-player scan".to_string());
    }
    if a.other_busy {
        return refuse(events);
    }
    events.push("stamp98=8651AC".to_string());
    if a.arg2 == 0 {
        events.push(format!("stamp{:#x}=now", 0x68 + 4 * a.request));
    }
    events.push("5EA280(.4,8,6022D0,player)".to_string());
    if a.game_state != 5 {
        events.push(format!("5F1FD0({},retain1)", a.request + 9));
    }
    if a.request == 6 {
        events.push("clear644/648=-1".to_string());
    }
    let byte = a.arg4 & 255;
    events.push(format!(
        "225=1,58=request,90={byte},94={}",
        u32::from(byte == 0)
    ));
    Admitted {
        ok: true,
        events,
        byte90: Some(byte),
        float94: Some(if byte != 0 { 0.0 } else { 1.0 }),
    }
}

/// What the contact entry reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactEntry {
    pub impulse: f32,
    pub dynamic_pair: bool,
    /// The actual mover's kind and its byte 900.
    pub kind: u32,
    pub flag900: bool,
    pub mode: u8,
    pub route: bool,
    /// `0x89E7D9` or `0x890104`, a drift race or the drift test run (N9's
    /// packets named them `replay` and `debug`).
    pub drift: bool,
    pub admission: Admission,
}

impl Default for ContactEntry {
    fn default() -> Self {
        Self {
            impulse: 30.0,
            dynamic_pair: true,
            kind: 1,
            flag900: false,
            mode: 0,
            route: true,
            drift: false,
            admission: Admission::default(),
        }
    }
}

/// The contact entry's result.
#[derive(Clone, Debug, PartialEq)]
pub struct Contact {
    pub ok: bool,
    pub events: Vec<String>,
    pub route_attempt: bool,
    /// `0x5EA640` after a refusal that came past the route.
    pub reject_cleanup: Option<&'static str>,
}

/// `0x5A0085` through `0x5A00F5`, with `0x6022E0(6, 0, 1, 1)`.
pub fn contact_entry(c: &ContactEntry) -> Contact {
    let eligible = !c.drift
        && c.dynamic_pair
        && f64::from(c.impulse).min(STRENGTH_CAP) >= STRENGTH_MIN
        && c.kind == 1
        && !c.flag900
        && c.mode != 6
        && c.mode != 7;
    if !eligible {
        return Contact {
            ok: false,
            events: Vec::new(),
            route_attempt: false,
            reject_cleanup: None,
        };
    }
    let mut events = vec!["5F1EE0 reset indices and try recorded route".to_string()];
    if !c.route {
        return Contact {
            ok: false,
            events,
            route_attempt: true,
            reject_cleanup: None,
        };
    }
    let a = Admission {
        drift: c.drift,
        current_mode: c.mode,
        ..c.admission
    };
    let out = admission(&a);
    events.extend(out.events);
    Contact {
        ok: out.ok,
        events,
        route_attempt: true,
        reject_cleanup: (!out.ok).then_some("5EA640"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Flat;

    impl Terrain for Flat {
        fn at(&self, _: [f32; 3]) -> (f64, [f32; 3]) {
            (0.0, [0.0, 0.0, 1.0])
        }
    }

    /// A drift refuses both the admission and the hit's entry, the entry
    /// before `0x5F1EE0`'s indices.
    #[test]
    fn a_drift_refuses_every_start() {
        assert!(admission(&Admission::default()).ok);
        let refused = admission(&Admission {
            drift: true,
            ..Admission::default()
        });
        assert!(!refused.ok);
        assert!(contact_entry(&ContactEntry::default()).ok);
        let hit = contact_entry(&ContactEntry {
            drift: true,
            ..ContactEntry::default()
        });
        assert!(!hit.ok && hit.events.is_empty() && !hit.route_attempt);
    }
}
