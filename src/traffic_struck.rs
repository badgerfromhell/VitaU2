//! A struck traffic car (items 97 and 142; research note N80,
//! `tools/research-next/N80_TRAFFIC.md` and its hand-over
//! `n80_handover_spec.json` with the components `n80_controller_spec.json`,
//! `n80_lamps_spec.json` and `n80_admission_spec.json`; the recycler's
//! services are N44's, `n44_traffic_spec.json`).
//!
//! **The original's**:
//! - **The wake** (`0x593940 -> 0x5F4960 -> 0x408ED0`): a touch asks a
//!   traffic car with a physics model (`car+0x5CC`) for mover 3, `MeloMvr`
//!   ([`wake`]); the pair's response then takes the car's own record, its
//!   mass and tensor (the TAXI 1.8 t, the BUS 6.5 t). There is no timed
//!   return to mover 2: only a placement (`0x42C950`) gives it back.
//! - **Its controller** keeps running on mover 3: the think on its turn,
//!   the lane's actions and the shared driver (R4) on the mellow body. Each
//!   frame `0x408DE0` ([`contact_stop`]) looks at the body's contact
//!   records (`+0x18` of them): one whose severity (`+0x60`, the applied
//!   impulses' lengths summed) is past 30, or the car under 1 m/s (`+0x430`)
//!   with its driver's target speed (`D+0x230`) over 1, stops it: the
//!   driver's target one metre ahead (`0x4023E0`), its controls set to
//!   target 0, enabled (`0x4054A0`), and `+0x710`. A stopped car is not
//!   parked or hidden; each think after holds it so (`0x429F2B`) until it
//!   is placed again.
//! - **The driver** turns a target under 2 into no gas and the full pedal
//!   brake with a wheel down (R4's gear law), and the brake lamp
//!   ([`brake_lamp`], `0x5F62B0`) is the pedal past 0.05. The headlamps are
//!   on whenever nothing asks a pulse ([`head_lamp`], `0x5F6190`); nothing
//!   in the executable asks one of a traffic car.
//! - **The recycler** (`0x417BB0`, [`recycle_candidate`]): a car parked
//!   (`+0x77C`), or allowed (`+0x798`) with no slow player near
//!   ([`no_slow_near`], `0x4094A0`), or 250 m of road from every player
//!   ([`near_route`], `0x409800`). A placement that fails hides the car once
//!   ([`hide`], `0x4020D0`); one that succeeds activates it ([`activate`],
//!   `0x42A050`).
//! - **The broad phase** (`0x5B24A4 .. 0x5B258D`, [`admit`]) has no
//!   exclusion by descriptor or mover: traffic meets traffic.
//!
//! **Ours**: the body's world record, which the port's racers keep for
//! their controller (`main.rs`'s `face_record`), counts among the records
//! with a severity of 0 (the world's response is not read as summing into
//! one); `+0x798` is never set (its setter `0x410620` reads the car's
//! emitter, which the port has none of); the route distance is measured
//! straight, as the rest of the port's traffic.

use crate::ai_mellow::{Ground, Mellow, MellowSpec};
use crate::car_hull::{Mat, RigidBody};
use crate::chassis_contact::CarState;

/// The traffic mover (`TrafficMover`) and the mellow mover (`MeloMvr`).
pub const KINEMATIC: u8 = 2;
pub const MELLOW: u8 = 3;
/// `0x783B8C`: a record's severity past which the car stops.
pub const STOP_SEVERITY: f32 = 30.0;
/// `0x784250`: under this speed, with a target over it, a car in contact
/// stops.
pub const STOP_SPEED: f32 = 1.0;
/// `0x783BC0`, `0x783BC4`: a player under this speed within this much road
/// keeps an allowed car.
pub const SLOW_PLAYER: f32 = 20.0;
pub const SLOW_REACH: f32 = 50.0;
/// `0x78429C`: the road from every player past which a car is recycled.
pub const NEAR_ROUTE: f32 = 250.0;
/// `0x7A5638`: the pedal brake past which the brake lamp lights.
pub const BRAKE_LAMP: f32 = 0.05;
/// `0x7A563C`: a racer's lamp held this long past its last brake.
pub const BRAKE_HOLD: f32 = 0.5;
/// `0x784268`: a tick, seconds.
pub const TICK: f32 = 0.000_25;
/// `0x7D7D3C`: the brake read with no driver.
const NO_BRAKE: f32 = 0.0;
/// A traffic car's descriptor kind (`car+0x14 -> +4`); racers' 2 and 4
/// hold their lamp, a human's 1 skips the headlamp's pulse.
pub const TRAFFIC_KIND: u32 = 3;
/// `0x5EC160`'s default pulse, `0x5F61AF`: first, gap and last.
const PULSE: [f32; 3] = [0.5, 0.25, 0.5];
/// The broad phase's pair mask row (`0x5B2505`).
const MASK_ROW: i32 = 214;

/// `0x408ED0`: a traffic car touched asks for the mellow mover when it has
/// a physics model (`car+0x5CC`); none asks nothing.
pub fn wake(physics_model: bool) -> Option<u8> {
    physics_model.then_some(MELLOW)
}

/// What `0x408DE0` asked, in its order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StopCall {
    /// The driver's target speed read (`vfunc+0x74`, `D+0x230`).
    Target(f32),
    /// `0x4023E0`: the driver's target point one metre ahead.
    Ahead,
    /// `0x4054A0(0, 0, 0, 1)`: target 0, the brake lock 0, `+0x238` 0,
    /// enabled.
    Controls,
}

/// `0x408DE0`: the car's contact records' `severities` (none, no check),
/// its speed (`+0x430`) and its driver's target speed. A record past
/// [`STOP_SEVERITY`] stops it and ends the walk; then, under
/// [`STOP_SPEED`] with a target over it, it stops. Both comparisons
/// strict; a stop writes the target 0 the second reads.
pub fn contact_stop(
    severities: &[f32],
    speed: f32,
    target: &mut f32,
    stopped: &mut bool,
    calls: &mut dyn FnMut(StopCall),
) {
    if severities.is_empty() {
        return;
    }
    fn stop(target: &mut f32, stopped: &mut bool, calls: &mut dyn FnMut(StopCall)) {
        calls(StopCall::Ahead);
        calls(StopCall::Controls);
        *target = 0.0;
        *stopped = true;
    }
    for &severity in severities {
        if STOP_SEVERITY < severity {
            stop(target, stopped, calls);
            break;
        }
    }
    if speed < STOP_SPEED {
        let wanted = *target;
        calls(StopCall::Target(wanted));
        if STOP_SPEED < wanted {
            stop(target, stopped, calls);
        }
    }
}

/// The distance services `0x417BB0` asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    /// `0x4094A0`: no slow player near ([`no_slow_near`]).
    NoSlowNear,
    /// `0x409800`: a player within 250 m of road ([`near_route`]).
    NearRoute,
    /// `0x410DE0`: an inactive car's player within 250 m straight.
    NearInactive,
}

/// `0x417BB0`: whether the recycler takes a car. An active controller's
/// (`vfunc+0x68`): parked, or allowed with no slow player near, or no
/// player within 250 m of road; an inactive one's: parked, or no player
/// within 250 m. `services` answers each service asked, in its order.
pub fn recycle_candidate(
    active: bool,
    parked: bool,
    may: bool,
    services: &mut dyn FnMut(Service) -> bool,
) -> bool {
    if !active {
        let near = services(Service::NearInactive);
        return parked || !near;
    }
    if may && services(Service::NoSlowNear) {
        return true;
    }
    if parked {
        return true;
    }
    !services(Service::NearRoute)
}

/// `0x4094A0` over each player's signed forward speed (`+0x42C`) and road
/// distance to the car (`0x5D5CD0`): false when one under [`SLOW_PLAYER`]
/// is within [`SLOW_REACH`] of road either way.
pub fn no_slow_near(players: &[(f32, f32)]) -> bool {
    !players
        .iter()
        .any(|&(speed, distance)| speed < SLOW_PLAYER && distance.abs() < SLOW_REACH)
}

/// `0x409800`: the nearest player's road distance (`0x5F12A0`) under
/// [`NEAR_ROUTE`].
pub fn near_route(distance: f32) -> bool {
    distance < NEAR_ROUTE
}

/// A controller's hiding (`+0x77D`), its body's disabling count (`+0x17`)
/// and its car's mover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hidden {
    pub hidden: u8,
    pub body_disabled: i32,
    pub mover: u8,
}

/// `0x4020D0`: once, the body disabled (`0x5930F0`), the mover 0
/// (`0x5F46A0`), `0x5ED5C0(0)` and `+0x77D`. Whether it acted.
pub fn hide(state: &mut Hidden) -> bool {
    if state.hidden != 0 {
        return false;
    }
    state.body_disabled += 1;
    state.mover = 0;
    state.hidden = 1;
    true
}

/// What `0x42A050` did, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivateCall {
    /// `0x411BE0`.
    Reset,
    /// `0x402110`'s `0x593100(0)`: the body enabled again.
    Unhidden,
    Ahead,
    Controls,
    /// `0x422150`: the new action run.
    Execute,
    /// `0x41BF80`.
    Finish,
}

/// A controller after `0x42A050`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Activation {
    pub stopped: bool,
    pub parked: bool,
    pub may: bool,
    pub hidden: Hidden,
}

/// `0x42A050`, a placed car's activation: the stop, parked and allowed
/// flags cleared, the hiding undone (`0x402110`: the body enabled again,
/// its default mover, `+0x77D` 0), a new "Drive Traffic Lane"; its plan
/// (`0x428720`) failing stops it at once.
pub fn activate(
    mut hidden: Hidden,
    planned: bool,
    calls: &mut dyn FnMut(ActivateCall),
) -> Activation {
    calls(ActivateCall::Reset);
    if hidden.hidden != 0 {
        calls(ActivateCall::Unhidden);
        hidden.body_disabled -= 1;
        hidden.mover = KINEMATIC;
        hidden.hidden = 0;
    }
    let stopped = if planned {
        calls(ActivateCall::Execute);
        false
    } else {
        calls(ActivateCall::Ahead);
        calls(ActivateCall::Controls);
        true
    };
    calls(ActivateCall::Finish);
    Activation {
        stopped,
        parked: false,
        may: false,
        hidden,
    }
}

/// Seconds since `stamp` at `tick`: the ticks subtracted in 32 bits, read
/// signed, times [`TICK`] wide (`0x5F6320`).
fn age(tick: u32, stamp: u32) -> f64 {
    f64::from(tick.wrapping_sub(stamp) as i32) * f64::from(TICK)
}

/// `0x5F62B0`: a car's brake lamp (`+0x944`). The driver's pedal brake
/// (`D+0x214`, 0 with no driver) past [`BRAKE_LAMP`] stamps the tick
/// (`+0x948`); a racer's (kinds 2 and 4) is lit while a stamp is set and at
/// most [`BRAKE_HOLD`] old, every other's while the pedal is past it.
pub fn brake_lamp(kind: u32, pedal: Option<f32>, stamp: &mut u32, tick: u32) -> bool {
    let brake = pedal.unwrap_or(NO_BRAKE);
    if BRAKE_LAMP < brake {
        *stamp = tick;
    }
    if kind == 2 || kind == 4 {
        *stamp != 0 && *stamp != 0x7FFF_FFFF && age(tick, *stamp) <= f64::from(BRAKE_HOLD)
    } else {
        BRAKE_LAMP < brake
    }
}

/// A car's headlamp pulse (`+0x925` to `+0x93D`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeadLamp {
    /// `+0x925`: a pulse asked this frame.
    pub request: bool,
    /// `+0x926`, `+0x927`, `+0x928`: the pulse's lamp, horn and middle.
    pub flash: bool,
    pub horn: bool,
    pub middle: bool,
    /// `+0x92C`: the pulse's tick.
    pub stamp: u32,
    /// `+0x930`, `+0x938`, `+0x934`: its first, gap and last, seconds.
    pub first: f32,
    pub gap: f32,
    pub last: f32,
    /// `+0x93C`: the lamp outside the pulse's middle.
    pub base: bool,
    /// `+0x93D`: lit.
    pub lit: bool,
}

impl Default for HeadLamp {
    fn default() -> Self {
        Self {
            request: false,
            flash: false,
            horn: false,
            middle: false,
            stamp: 0,
            first: 0.0,
            gap: 0.0,
            last: 0.0,
            base: false,
            lit: true,
        }
    }
}

/// What `0x5F6190` asked, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadCall {
    /// `0x5EC160(0.5, 0.25, 0.5, 1, 0, 1)`.
    Pulse,
    /// The driver's horn on (`vfunc+0x48`) and off (`vfunc+0x4C`).
    HornOn,
    HornOff,
}

/// `0x5F6190`, every non-human car's frame: with no pulse asked, lit; with
/// one, the default pulse taken unless one runs (`0x5EC160`), the request
/// cleared, and the lamp lit through the pulse's middle when its middle and
/// lamp ask, else the base; the horn on through the middle when the pulse
/// asks it (`horn_active` is `vfunc+0x50`), off otherwise.
pub fn head_lamp(
    kind: u32,
    lamp: &mut HeadLamp,
    tick: u32,
    horn_active: bool,
    calls: &mut dyn FnMut(HeadCall),
) {
    if kind == 1 {
        return;
    }
    if !lamp.request {
        lamp.request = false;
        lamp.lit = true;
        return;
    }
    // `0x5EC160`: a new pulse only once the last one has run out.
    calls(HeadCall::Pulse);
    let running = f64::from(lamp.last) + f64::from(lamp.first) + f64::from(lamp.gap);
    if running < age(tick, lamp.stamp) {
        lamp.stamp = tick;
        [lamp.first, lamp.gap, lamp.last] = PULSE;
        lamp.flash = true;
        lamp.horn = false;
        lamp.middle = true;
    }
    lamp.request = false;
    let since = age(tick, lamp.stamp);
    let first = f64::from(lamp.first);
    let mut middle = false;
    let mut lit = lamp.base;
    if since >= first {
        let rest = since - first;
        if rest < first && lamp.middle {
            middle = true;
            if lamp.flash {
                lit = true;
            }
        }
    }
    lamp.lit = lit;
    if middle && lamp.horn {
        if !horn_active {
            calls(HeadCall::HornOn);
        }
    } else if horn_active {
        calls(HeadCall::HornOff);
    }
}

/// A body's proxy in the broad phase: its id (`+0x14`), its bounds in the
/// ground plane (`+0x20`: least x and y, most x and y) and its kind
/// (`+0x11`, 2 a prop's proxy to be made a body).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Proxy {
    pub id: i16,
    pub bounds: [f32; 4],
    pub kind: u8,
}

/// What `0x5B24A4 .. 0x5B258D` asked, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdmitCall {
    /// The other's `vfunc+0x54(own)`: whether it takes the pair.
    Eligible,
    /// `0x5B31F0`: a kind 2 proxy made a body (`0x5B1390`), the old one
    /// destroyed whatever comes of it.
    Convert,
    /// `0x440E50`: the pair's allocation.
    Allocate,
    /// `0x5A0340`: the pair's shared witness built.
    Witness,
}

/// Whether two ground-plane bounds overlap, edges included (`0x5B24AC`).
pub fn bounds_touch(a: &[f32; 4], b: &[f32; 4]) -> bool {
    !(a[0] > b[2] || a[2] < b[0] || a[1] > b[3] || a[3] < b[1])
}

/// `0x5B24A4 .. 0x5B258D`, one candidate of the broad phase: not itself;
/// the bounds overlapping edges included, with no height test; a pair
/// already made skipped by the mask (`id_own * 214 + id_other`, both ids
/// not negative); the other's admission; a kind 2 proxy converted; the
/// bounds again (`0x592960`); the pair allocated and its witness built.
/// `paired` reads the mask's bit, `services` answers each call. Whether
/// the witness was built.
pub fn admit(
    own: &Proxy,
    other: &Proxy,
    same: bool,
    paired: &dyn Fn(i32) -> bool,
    services: &mut dyn FnMut(AdmitCall) -> bool,
) -> bool {
    if same || !bounds_touch(&own.bounds, &other.bounds) {
        return false;
    }
    if own.id >= 0 && other.id >= 0 && paired(i32::from(own.id) * MASK_ROW + i32::from(other.id)) {
        return false;
    }
    if !services(AdmitCall::Eligible) {
        return false;
    }
    if other.kind == 2 && !services(AdmitCall::Convert) {
        return false;
    }
    if !bounds_touch(&own.bounds, &other.bounds) {
        return false;
    }
    if !services(AdmitCall::Allocate) {
        return false;
    }
    services(AdmitCall::Witness);
    true
}

/// A struck car's mellow body's state as a pair of cars and the world's
/// contact take it (the racers' `opponent_pair_state`): the centre of mass,
/// the rotation's lanes, the velocity and spin.
pub fn body_state(body: &Mellow) -> CarState {
    let rigid = &body.rigid;
    let mut rotation = rigid.matrix;
    rotation[12] = 0.0;
    rotation[13] = 0.0;
    rotation[14] = 0.0;
    rotation[15] = 1.0;
    crate::car_contact::state_of(rigid.position, rotation, rigid.velocity, rigid.spin)
}

/// A pair's or the world's result written back to a mellow body: its
/// place, turn, velocity and spin and the momenta they make (the racers'
/// `set_opponent_pair_state`).
pub fn set_body_state(body: &mut Mellow, record: &RigidBody, state: &CarState) {
    let rigid = &mut body.rigid;
    let (momentum, angular) = crate::car_contact::momenta(record, state, rigid.grounded);
    rigid.position = state.position;
    let translation = [
        rigid.matrix[12],
        rigid.matrix[13],
        rigid.matrix[14],
        rigid.matrix[15],
    ];
    rigid.matrix = state.rotation;
    rigid.matrix[12..16].copy_from_slice(&translation);
    rigid.velocity = state.velocity;
    rigid.spin = state.omega;
    rigid.momentum = momentum;
    rigid.angular_momentum = angular;
}

/// A traffic car woken onto the mellow mover (`0x5F4960`, `0x5B6D00`): the
/// body built at rest at `state`'s centre and heading, then given the
/// state's rotation, velocity and spin, as `0x5A2A60` reads what the
/// traffic mover left on the car.
pub fn wake_body(
    spec: &MellowSpec,
    rating: f32,
    state: &CarState,
    tick: u32,
    ground: &dyn Ground,
) -> Mellow {
    let car = crate::ai_mellow::Car {
        tick,
        ..crate::ai_mellow::Car::default()
    };
    let mut body = Mellow::new(
        spec.clone(),
        rating,
        state.position,
        state.heading,
        &car,
        ground,
    );
    let record = spec.body;
    set_body_state(&mut body, &record, state);
    body
}

/// A struck car's drawn origin and axes off its body: the centre of mass
/// less the turned centre (`0x5A2B60`).
pub fn pose(body: &Mellow) -> ([f32; 3], [[f32; 3]; 3]) {
    let m: &Mat = &body.rigid.matrix;
    let lift = crate::car_hull::transform(m, body.spec.body.cog);
    (
        std::array::from_fn(|h| body.rigid.position[h] - lift[h]),
        [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]],
    )
}
