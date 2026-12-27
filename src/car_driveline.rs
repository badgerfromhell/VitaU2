//! The engine, gearbox and wheel rotation NFSU2 actually ships, read out of
//! the retail code rather than guessed.
//!
//! Until now this runtime computed engine RPM from road speed and never gave a
//! wheel a rotational state of its own, which makes a burnout arithmetically
//! impossible: if RPM is a function of how fast the car is moving, a stationary
//! car is always at idle no matter what the throttle does. The retail game does
//! not work that way, and the proof is one function.
//!
//! # Where this comes from
//!
//! All addresses are VAs in `SPEED2.EXE`
//! (`file offset == VA - 0x400000`). The four physics classes are allocated
//! from named slot pools set up at `0x598F10`, and each carries a nine-entry
//! vtable whose slot 7 is `Update`:
//!
//! | Class | bytes | per car | vtable | `Update` |
//! |---|---:|---:|---|---|
//! | `RigidBody` | 0x210 | 1 | | |
//! | `Wheel` | 0x1A0 | 4 | `0x7A20E8` | `0x59D030` |
//! | `Suspension` | 0x0C0 | 4 | `0x7A210C` | `0x5A8790` |
//! | `Engine` | 0x0B0 | 1 | `0x7A235C` | `0x5AA760` |
//! | `DriveTrain` | 0x0F4 | 1 | `0x7A2508` | `0x5A1400` |
//!
//! `Suspension::Update` at `0x5A8790` was already decoded for
//! [`crate::car_suspension`]; finding it at slot 7 of the suspension vtable is
//! what fixes the slot meaning for the other three.
//!
//! # Wheel angular velocity is integrated state
//!
//! `0x59D350` is the wheel's state-derivative function, and it settles the
//! question outright:
//!
//! ```text
//! out[0] = [wheel+0x28]                                  ; d(angle)/dt = omega
//! t = ([wheel+0x108] - radius * [wheel+0x124])           ; drive torque - r * Fx
//! t = (t + [wheel+0x120]) * 0.5                          ; averaged with last step
//! out[1] = (t - 0.002 * surface * omega
//!             - [wheel+0x174] * 0.1 * omega) / [wheel+0x2c]   ; / INERTIA
//! ```
//!
//! `out[1]` is a torque divided by an inertia, which is an angular
//! acceleration, and `[wheel+0x28]` is its integral. The wheel is free to spin
//! against the ground.
//!
//! `0x59D400` is the companion: below a static-friction threshold built from
//! the tyre block it sets `[wheel+0x10c] = 1` and `[wheel+0x28] = 0`, which is
//! stiction, and `0x59D350` zeroes the derivative while that flag is set.
//!
//! # RPM follows the wheels through a clutch, it does not define them
//!
//! `DriveTrain::GetDrivenWheelSpeed` at `0x5945F0`:
//!
//! ```text
//! s = 0
//! if rear_bias > 0.001:  s  = (w2.omega + w3.omega) * 0.5 * final_drive_rear
//! if rear_bias < 0.999:  s += (w0.omega + w1.omega) * 0.5 * final_drive_front
//!                        if rear_bias > 0.001: s *= 0.5      ; all-wheel average
//! return s * gear_ratio[gear]
//! ```
//!
//! So the engine's reference speed is built from the wheels' own angular
//! velocities. The difference between that and the engine's actual speed is
//! what the clutch carries, and because the wheels have inertia the two are
//! free to disagree. That disagreement is a burnout.
//!
//! # The clutch exists, it is just not named
//!
//! There is no `Clutch` string in the binary. `Engine+0x80` is the clutch:
//! `Engine::Init` sets it to 1.0 and `DriveTrain::Update` is the only thing
//! that writes it, dropping it to 0.7 mid-shift (`0x5A154A`) and to 0.0
//! (`0x5A15B9`) while the gearbox is between ratios.
//!
//! # Units
//!
//! `0x7A1D28` is **9.5493**, which is `60 / (2 * PI)`, and it is what both
//! `Engine::Update` and `DriveTrain::Update` multiply by before comparing
//! against the RPM limits in the car record. Engine and wheel speeds are
//! therefore radians per second throughout, and only the display and the
//! limits are in RPM.

use std::f32::consts::TAU;

/// `0x7A1D28`: radians per second to revolutions per minute.
pub const RAD_S_TO_RPM: f32 = 9.549_297;

/// `0x7A1B20`: the coefficient on the surface drag term in `0x59D350`.
const SURFACE_DRAG: f32 = 0.002;

/// `0x7A1B24`: the coefficient on the rolling resistance term in `0x59D350`.
const ROLLING_RESISTANCE: f32 = 0.1;

/// `0x78435C` and `0x79B158`: the rear-bias thresholds `0x5945F0` uses to
/// decide which axles are driven at all.
const REAR_BIAS_FRONT_DRIVEN: f32 = 0.999;
const REAR_BIAS_REAR_DRIVEN: f32 = 0.001;

/// `0x7844D8`: what `DriveTrain::Update` drops the clutch to mid-shift.
const CLUTCH_SHIFTING: f32 = 0.7;

/// `0x7A18E0`: the rev limiter releases below `limit * (1 - 0.0125)`.
const LIMITER_RELEASE: f32 = 0.012_5;

/// `0x7A18DC`: the limiter latches at `limit - 25` rpm (`Engine::Update`
/// `0x5AA760`).
const LIMITER_SET_RPM: f32 = 25.0;

/// `0x7A18D8`: with the limiter latched `0x594300` brakes the engine at
/// twice its table, whatever the throttle, and skips the 0.85 or 0.65
/// (`tools/research-run46-51/SHOPS2.md` 1.3).
const LIMITER_BRAKING: f32 = 2.0;

/// `0x7FC298`, the clutch travel's rate by state times the shift speed: out
/// at 3.0 a second in state 0, in at 1.5 in state 2 (`0x5949B0`).
const TRAVEL_OUT_RATE: f32 = 3.0;
const TRAVEL_IN_RATE: f32 = 1.5;
/// `0x7A18D4`: a drag's late change into second or higher travels at this
/// share (`0x5949E5..0x5949F7`).
pub const QUALITY_SLOW: f32 = 0.35;
/// `0x7A19F4 + 4 x difficulty`: a drag racer's travel outside the career's
/// session (`0x5B618E..0x5B61DE`), [`racer_travel`].
pub const RACER_TRAVEL: [f32; 3] = [0.4, 0.8, 1.0];

/// `T+0xE8` for a drag racer (descriptor type 2): [`RACER_TRAVEL`] at the
/// race's difficulty (`0x89E7F4`) when `outside_career`, else the
/// constructor's 1 (`0x5AFAFE`).
pub fn racer_travel(outside_career: bool, difficulty: usize) -> f32 {
    if outside_career {
        RACER_TRAVEL[difficulty.min(2)]
    } else {
        1.0
    }
}

/// `0x7FBF34`: the slipping clutch's gap is held to 300 rad/s (`0x594CB0`).
const CLUTCH_GAP_LIMIT: f32 = 300.0;

/// `0x78A514` and `0x7A1924`: the clutch's stiffness is halved on a pass
/// whose rpm gap has changed sign since the last, both over 2,000 rpm.
const CLUTCH_FLIP_RPM: f32 = 2_000.0;
const CLUTCH_FLIP_SCALE: f32 = 0.5;

/// `0x594E90`: stalled, which drops state 2 back to the open states, is the
/// throttle under 0.3 with the driveline at or under idle.
const STALL_THROTTLE: f32 = 0.3;

/// `0x7843EC`: what `0x594E90` adds to the idle before comparing the
/// driveline with it, radians per second (N76 C02).
const STALL_EPSILON: f32 = 1.0e-4;

/// One of `0x594710`'s draws from the unit `u` in `[0, 1)` over the
/// constructor's range: `-100 + 100 u` rpm, stored as an `f32`
/// (`n76_transmission_spec.json`'s supplied draws).
pub fn offset_draw(unit: f32) -> f32 {
    offset_draw_in(unit, [OFFSET_LOW_RPM, OFFSET_HIGH_RPM])
}

/// One of `0x594710`'s draws over a range of the transmission's
/// (`T+0xCC`..`+0xE0`): `low + u (high - low)` rpm, stored as an `f32`.
pub fn offset_draw_in(unit: f32, range: [f32; 2]) -> f32 {
    (f64::from(range[0]) + f64::from(unit) * f64::from(range[1] - range[0])) as f32
}

/// `0x7844F0`, `0x78759C` and `0x784260`: the throttle floor `0x5ABBF0`
/// puts on the engine's throttle each frame, in every mode ([`engine_throttle`]).
const THROTTLE_FLOOR: f32 = 0.15;
const THROTTLE_LIFT_RPM: f32 = 3_000.0;
const THROTTLE_LIFT: f32 = 0.5;

/// The throttle the engine takes (`Engine+0x78`), as `0x5ABBF0` hands it
/// over (`SHOPS2.md` 1.6, read at `0x5ABCAC`): at or under 0.15
/// nothing; over it, in a forward gear with the engine under 3,000 rpm, at
/// least a half, so a light trigger pulls away at half throttle.
pub fn engine_throttle(throttle: f32, forward_gear: bool, rpm: f32) -> f32 {
    if throttle <= THROTTLE_FLOOR {
        0.0
    } else if forward_gear && rpm < THROTTLE_LIFT_RPM && throttle < THROTTLE_LIFT {
        THROTTLE_LIFT
    } else {
        throttle
    }
}

/// The gearbox block's `+0x14` and `+0x1C` in a car record: the clutch's
/// stiffness, kN m per rad/s, and the shift speed. The tier copies of the
/// block leave both alone; `0x5A6BD0` moves the shift speed toward `+0x4FC`
/// by the transmission package's first lane (`car_upgrades`).
const CLUTCH_STIFFNESS_AT: usize = 0x2D4;
const SHIFT_SPEED_AT: usize = 0x2DC;

/// What a record that does not resolve takes: 0.04 kN m per rad/s on every
/// car read, and a shift speed of 2.0 on most (4.0 on the Skyline and RX-7).
pub const DEFAULT_CLUTCH_STIFFNESS: f32 = 40.0;
pub const DEFAULT_SHIFT_SPEED: f32 = 2.0;

/// How far apart the engine and the driveline may sit and still count as
/// matched, in radians per second.
///
/// `0x594ED0` is the retail lock-up test and this is the constant it uses:
///
/// ```text
/// fld  [Engine+0x14]      ; engine speed
/// fsub [DriveTrain+0x4C]  ; driveline speed
/// fabs
/// fcomp ds:0x7FC028       ; 50.0
/// ```
///
/// The retail code asking that question at all is what settles the coupling's
/// stiffness. If the two speeds were routinely hundreds of rad/s apart there
/// would be nothing to test; a 50 rad/s band means they normally sit inside
/// it, and a coupling stiff enough to keep them there is the canon answer
/// rather than a tuning guess.
///
/// v39 used a fixed 0.9 Nm per rad/s, which put the equilibrium slip at
/// `peak_torque / 0.9`, several hundred rad/s, permanently and independently
/// of road speed. The engine reached the upshift point whatever the car was
/// doing, so it walked to top gear at walking pace.
pub const LOCKUP_BAND: f32 = 50.0;

/// `0x7A191C` and `0x7A1918`: what `0x594300` multiplies the engine's net
/// torque by when it comes out negative, which is engine braking, in gear and
/// in neutral. See [`DrivelineSpec::engine_braking`].
const BRAKING_IN_GEAR: f32 = 0.85;
const BRAKING_IN_NEUTRAL: f32 = 0.65;

/// `0x7FBF38`: the nitrous's torque, kN m, nine points spread from idle to
/// the redline (not the limiter) and held past it, the same for every car
/// (`Engine::Init` `0x5AA5A0` builds it at `Engine+0x60`;
/// `tools/research-run46-51/SHOPS2.md` 1.6).
const NITROUS_TORQUE: [f32; 9] = [0.3, 0.4, 0.45, 0.5, 0.55, 0.6, 0.7, 1.0, 0.7];

/// Where the engine-braking table sits in a car record, `Engine::Init`'s
/// engine block at `+0x300` plus `+0x58`.
const ENGINE_BRAKING_AT: usize = 0x358;

/// Where the stock turbo's torque curve sits in a car record: nine points
/// over the same rpm as the torque curve at `+0x310`, kN m in the file.
const TURBO_CURVE_AT: usize = 0x334;

/// The engine speed a car held on the brake at full throttle settles at, in
/// RPM. The converter's capacity is sized from this and the car's own peak
/// torque, so a stronger engine gets a stronger converter rather than a higher
/// stall speed. It is the one number here that is chosen, and it is chosen as
/// a quantity that can be looked at rather than an opaque coefficient.
const STALL_SPEED_RPM: f32 = 2_500.0;

/// How hard the lock-up clutch pulls the engine onto the driveline, per
/// second. Fast enough to stay inside [`LOCKUP_BAND`] under full power.
const LOCKUP_RATE: f32 = 24.0;

/// The road speed, in m/s, at which the launch clutch is fully engaged even
/// with the throttle shut. Below it a coasting car lets the clutch go, which
/// is how a manual car behaves and how `Drvtrn::Update`'s open states read.
const LAUNCH_SPEED: f32 = 2.0;

/// The throttle at which the launch clutch is fully engaged regardless of
/// road speed, so a standing start bites immediately rather than after a
/// wind-up.
const LAUNCH_THROTTLE: f32 = 0.25;

/// The shift table `0x5AC7D0` builds in the `DriveTrain` constructor, in RPM.
///
/// ```text
/// up[g]   = redline - 100.0                           ; 0x5AC90D
/// up[top] = limiter + 500.0                            ; never reached
/// ```
///
/// `DriveTrain::ChangeGear` at `0x5AA960` then takes `min(up[g] + off,
/// redline)`, where `off` is one of the three offsets `0x594710` draws in
/// the transmission's ranges, `[-100, 0]` but for a drag racer's, which
/// come from its skill ([`DriveTrain::offsets`], [`DriveTrain::ranges`]), so the retail car changes up
/// anywhere from 6,300 to 6,400 on the 240SX. That is the band
/// read off the dial, where the redline itself, which this runtime used from
/// v43, sat 100 rpm above it.
const UPSHIFT_BELOW_REDLINE_RPM: f32 = 100.0;

/// `0x795AE8`: the top gear's change-up point over the limiter.
const TOP_GEAR_ABOVE_LIMIT_RPM: f32 = 500.0;

/// `0x594710`'s three ranges as the constructor sets them, `T+0xCC`/`+0xD0`,
/// `+0xD4`/`+0xD8` and `+0xDC`/`+0xE0` (`0x5AFABF..0x5AFAF1`): `[-100, 0]`
/// rpm each (item 180, N76 G05). A drag racer's are its skill's row
/// (PhysMov's constructor, `0x5B618E..0x5B625A`; [`DriveTrain::ranges`]).
const OFFSET_LOW_RPM: f32 = -100.0;
const OFFSET_HIGH_RPM: f32 = 0.0;

/// `T+0xCC`, the low end of the first range: what `0x594670` adds in place
/// of a drawn offset when it is asked the change-down threshold (`down`
/// set), so the previous gear's point there is 100 under its table on the
/// constructor's ranges ([`NativeGearbox::down`]).
pub const DOWN_OFFSET_RPM: f32 = OFFSET_LOW_RPM;

/// `0x784554`: under this engine throttle (`Engine+0x78`) first gear's
/// change-down point is idle and 100 rpm (`0x5AA960`); at it or over it,
/// none. With its second point 0, a positive rev never takes first down to
/// neutral (N76 G04).
const FIRST_DOWN_THROTTLE: f32 = 0.2;

/// `0x7845A0`: a lower gear whose ratio is no larger than this maps no
/// change-down point for the gear above it (`0x5AC7D0`).
const MAPPED_RATIO_EPSILON: f32 = 1.0e-5;

/// `0x7FC2B8 + 0x144 x layout` (the drive's parameter row `T+0x1C`, its
/// `+0x10`): what the `DriveTrain` constructor multiplies neutral's change-up
/// point, the launch, by (`0x5AFA94..0x5AFAAD`; the refresh `0x5AFB60` and
/// the mellow mover's `0x5B0030` likewise): front-, all- and rear-wheel
/// drive (item 180, N58). The 240SX's launch is 5,896 rpm, not 5,360.
const LAUNCH_BY_DRIVE: [f32; 3] = [1.0, 1.2, 1.1];

/// `0x784554` and `0x7850EC`: the drive layout's bounds on the rear's share
/// (`0x5B6024..0x5B6084`): under 0.2 front-wheel drive, over 0.8 rear.
const FWD_BELOW: f32 = 0.2;
const RWD_ABOVE: f32 = 0.8;

/// The drive layout by the rear's share: 0 front, 1 all, 2 rear
/// (`car_tyre::drive_layout`'s rule, kept here so the probes that take this
/// module alone have it).
pub fn layout_of(rear_share: f32) -> usize {
    if rear_share > RWD_ABOVE {
        2
    } else {
        usize::from(rear_share >= FWD_BELOW)
    }
}

/// `0x5ABBF6..0x5ABCAC`, the full mover's pedals before the engine takes
/// its throttle (item 180, N58): outside neutral, and with none of the
/// alternate controls (`0x89E7E2`, `0x890100`, `0x890110`) set, a gas over
/// the brake with the handbrake under it clears a brake and a handbrake
/// each under a half; otherwise a gas under a half is cleared. Full gas and
/// full brake both stay, the standing burnout after the go. Returns the
/// gas, brake and handbrake.
pub fn arbitrate_pedals(
    gas: f32,
    brake: f32,
    handbrake: f32,
    neutral: bool,
    alternate: bool,
) -> (f32, f32, f32) {
    let (mut gas, mut brake, mut handbrake) = (gas, brake, handbrake);
    if !neutral && !alternate {
        if gas > brake && handbrake < gas {
            if brake < PEDAL_CLEAR {
                brake = 0.0;
            }
            if handbrake < PEDAL_CLEAR {
                handbrake = 0.0;
            }
        } else if gas < PEDAL_CLEAR {
            gas = 0.0;
        }
    }
    (gas, brake, handbrake)
}

/// `0x784260`: the half under which `0x5ABBF6` clears a pedal.
const PEDAL_CLEAR: f32 = 0.5;

/// `0x7FC000` (the curve `0x7FC8C0`, five points): first gear's reaction
/// softening by the net torque on the engine, kN m (`0x5AA8E7`).
const FIRST_GEAR_CURVE: [(f32, f32); 5] = [
    (-10.0, 1.0),
    (-7.5, 0.96),
    (-3.5, 0.925),
    (-0.3, 0.875),
    (-0.05, 0.0),
];

/// `0x7A18AC + 4 x class` (`T+0xF0`): the share of the curve the class
/// takes off a negative reaction in first.
const FIRST_GEAR_CLASS: [f32; 4] = [0.0, -0.2, -0.4, -0.7];

/// `0x5AA8E7..0x5AA94E`, the spool's tail (item 180, N58): in first gear
/// (index 2) with the engine's reaction `reaction` (`Engine+0x7C`) under its
/// torque `torque` and their sum negative, the reaction gives back
/// `curve(net) x class factor x net`, kN m. Every car has a class
/// (`T+0xF0`, `0x5B6139`): stock, the 240SX and TT 3, the Skyline 2 (N58).
/// Class 0 gives back nothing; 1 to 3 give back up to two, four and seven
/// tenths of a negative net. Its arguments are kN m: the port calls it
/// through [`first_gear_reaction_nm`].
pub fn first_gear_reaction(torque: f32, reaction: f32, gear: usize, class: usize) -> f32 {
    let net = reaction + torque;
    if gear != 2 || reaction >= torque || net >= 0.0 {
        return reaction;
    }
    let factor = FIRST_GEAR_CLASS[class.min(3)];
    let share = first_gear_curve(net);
    (f64::from(share) * f64::from(factor) * f64::from(net) + f64::from(reaction)) as f32
}

/// [`first_gear_reaction`] in the port's N m: the original's torques, and
/// the curve's breakpoints with them (`0x7FC000`), are kN m
/// (`tools/research-drag-shift/DRAG_SHIFTS.md` A). It runs once a substep
/// after the traction passes, every car, mode and race (`0x5AC254`).
pub fn first_gear_reaction_nm(own: f32, reaction: f32, gear: usize, class: u8) -> f32 {
    first_gear_reaction(own / 1000.0, reaction / 1000.0, gear, usize::from(class)) * 1000.0
}

/// `0x40C840` over [`FIRST_GEAR_CURVE`]: the ends held, linear between.
fn first_gear_curve(x: f32) -> f32 {
    let points = &FIRST_GEAR_CURVE;
    if x <= points[0].0 {
        return points[0].1;
    }
    if x >= points[points.len() - 1].0 {
        return points[points.len() - 1].1;
    }
    for pair in points.windows(2) {
        let ((a, b), (d, e)) = (pair[0], pair[1]);
        if a <= x && x < d {
            let t = ((f64::from(x) - f64::from(a)) / (f64::from(d) - f64::from(a))) as f32;
            return ((1.0 - f64::from(t)) * f64::from(b) + f64::from(t) * f64::from(e)) as f32;
        }
    }
    points[points.len() - 1].1
}

/// `0x78AAAC`: the downshift point's margin, from the same function: the
/// rev the lower gear would be turning at if it were held to `redline -
/// 200`, less another 200.
///
/// ```text
/// L = ratio[g] / ratio[g-1] * min(up[g-1] - 100, redline) - 200
/// ```
///
/// Zero in first, which never changes down. For the 240SX, second to first
/// is 3,408 rpm and lands near 5,950, against the 3,200 and 6,000 reported.
/// `0x5AA960` asks it together with a second point, the mapped one
/// ([`NativeGearbox::mapped`]), and changes down only at or under both.
const DOWNSHIFT_MARGIN_RPM: f32 = 200.0;

/// `0x7844F8`: an upshift is refused while any wheel spins faster than the
/// road by this much, in metres per second.
///
/// `ChangeGear` walks all four wheels and requires each to be on the ground
/// (`Wheel+0x11C`) with `Wheel+0x118 < 4.0`, where `0x5A8280` writes `+0x118`
/// as `radius * omega - v_contact_x`. The test is signed, so a wheel locked
/// under the brake does not hold the gear; a wheel lit up under power does,
/// and the engine runs on into the limiter until the tyres hook up.
pub const UPSHIFT_SLIP_LIMIT: f32 = 4.0;

/// `0x7FBFFC`: the edge of the band inside which the driven pair shares
/// torque by speed, when both wheels are on the ground. Half, with one off it.
const DIFFERENTIAL_BAND: f32 = 0.35;

/// What the faster wheel is cut to once the pair leaves the band, from the
/// same function: 17.5% to it and 82.5% to the slower one.
const DIFFERENTIAL_CLAMP: f32 = 0.175;

/// Below this road speed, in m/s, a wheel with nothing asked of it latches.
///
/// `Wheel::Stiction` at `0x59D400` builds its breakaway threshold out of the
/// tyre block, whose lanes are decoded but whose slip curve is not, so the
/// threshold itself is not readable yet. A twentieth of a metre a second is
/// well inside the noise of a car that is meant to be stopped and well below
/// anything that reads as creep.
const STICTION_ROAD_SPEED: f32 = 0.05;

/// How much torque breaks the latch, in N m at the wheel. Idle through a
/// 3.321 first gear and a 4.083 final drive is several hundred, so a throttle
/// blip always breaks out; rolling resistance and numerical noise do not.
const STICTION_BREAKAWAY_TORQUE: f32 = 40.0;

/// Sweep resolution when building the shift map. It runs once per car.
const SHIFT_MAP_STEPS: usize = 256;

/// Torque multiplication across the converter at stall.
///
/// A fluid converter is not a coupling: while the two halves are turning at
/// different speeds the stator redirects the return flow and the output
/// torque is larger than the input. Road converters run 1.8 to 2.2, falling
/// to 1.0 as the speeds meet, and it costs nothing at the crank because it is
/// paid for by the slip.
///
/// Leaving it out is why a car held on the brake would not light its tyres:
/// the engine delivered its bare output through the gears and the rear brake
/// simply out-torqued it.
const STALL_TORQUE_MULTIPLICATION: f32 = 2.0;

/// The four gearbox blocks every car record carries: the stock one inside the
/// physics sub-object, then three upgrades.
///
/// Each is 0x40 bytes of identical shape, verified across all 46 records:
///
/// | offset | field |
/// |---|---|
/// | `+0x00` | the launch's share of idle to redline (`0x5AC7D0`) |
/// | `+0x08` / `+0x0C` | front and rear final drive |
/// | `+0x10` | rear torque bias |
/// | `+0x20` | reverse ratio |
/// | `+0x24` | the neutral slot, always 0 |
/// | `+0x28`.. | forward ratios, **ended by a zero** |
///
/// The ratio count is per car and per tier and must come from that terminator.
/// Four for the SUVs, five for most, six for the sports cars, and the top
/// upgrade adds one to anything not already at six. Final drives are per tier
/// and do not always shorten: `COROLLA` and `HUMMER` lengthen theirs, `SUPRA`
/// and `SKYLINE` do not move at all.
pub const GEARBOX_BLOCKS: [usize; 4] = [0x2C0, 0x460, 0x4A0, 0x4E0];

/// The most forward ratios any block can hold before it runs out of block.
const MAX_FORWARD_RATIOS: usize = 6;

#[derive(Clone, Debug, PartialEq)]
pub struct Gearbox {
    /// `+0x00`: neutral's change-up point is `idle + (redline - idle) x`
    /// this (`0x5AC7D0`, the transmission's `+0x88`), the launch the drag's
    /// shift quality and shift light read.
    pub launch: f32,
    pub final_drive_front: f32,
    pub final_drive_rear: f32,
    pub rear_bias: f32,
    pub reverse: f32,
    pub forward: Vec<f32>,
}

impl Gearbox {
    /// Laid out the way [`DrivelineSpec::gear_ratios`] wants it: reverse,
    /// neutral, then the forward ratios.
    pub fn ratio_table(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.forward.len() + 2);
        out.push(-self.reverse.abs());
        out.push(0.0);
        out.extend(self.forward.iter().map(|ratio| ratio.abs()));
        out
    }
}

/// Reads one car's four gearboxes out of the uncompressed bundle.
///
/// Index 0 is stock, which is the one `DriveTrain::Init` is handed and so the
/// right default. `None` when the chunk, the car or the bytes are not there,
/// so a caller keeps whatever it already had.
pub fn find_gearboxes(globalb: &[u8], car_name: &str) -> Option<Vec<Gearbox>> {
    let record = crate::car_suspension::find_record(globalb, car_name)?;
    let read = |at: usize| -> Option<f32> {
        let bytes = globalb.get(at..at + 4)?;
        Some(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    };
    let mut out = Vec::with_capacity(GEARBOX_BLOCKS.len());
    for block in GEARBOX_BLOCKS {
        let at = record.checked_add(block)?;
        let mut forward = Vec::new();
        for slot in 0..MAX_FORWARD_RATIOS {
            let ratio = read(at + 0x28 + slot * 4)?;
            if ratio == 0.0 {
                break;
            }
            forward.push(ratio);
        }
        if forward.is_empty() {
            return None;
        }
        out.push(Gearbox {
            launch: read(at)?,
            final_drive_front: read(at + 0x08)?,
            final_drive_rear: read(at + 0x0C)?,
            rear_bias: read(at + 0x10)?,
            reverse: read(at + 0x20)?,
            forward,
        });
    }
    Some(out)
}

/// The engine-braking table of one car, in N m: the three floats at
/// `+0x358` of its record, which hold kN m. `None` when the record or the
/// bytes are not there, so a caller keeps whatever it already had.
pub fn find_engine_braking(globalb: &[u8], car_name: &str) -> Option<[f32; 3]> {
    let record = crate::car_suspension::find_record(globalb, car_name)?;
    let mut out = [0.0f32; 3];
    for (index, slot) in out.iter_mut().enumerate() {
        let at = record.checked_add(ENGINE_BRAKING_AT + index * 4)?;
        let bytes = globalb.get(at..at + 4)?;
        *slot = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) * 1000.0;
    }
    Some(out)
}

/// One car's clutch, out of its record: the stiffness in N m per rad/s
/// (`+0x2D4`, kN m in the file) and the shift speed (`+0x2DC`). Read from the
/// upgraded record, the shift speed is the transmission package's.
pub fn find_clutch(globalb: &[u8], car_name: &str) -> Option<(f32, f32)> {
    let record = crate::car_suspension::find_record(globalb, car_name)?;
    let read = |at: usize| -> Option<f32> {
        let at = record.checked_add(at)?;
        let bytes = globalb.get(at..at + 4)?;
        let value = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        (value.is_finite() && value > 0.0).then_some(value)
    };
    Some((read(CLUTCH_STIFFNESS_AT)? * 1000.0, read(SHIFT_SPEED_AT)?))
}

/// The stock turbo's torque curve of one car, in N m: the nine floats at
/// `+0x334` of its record, which hold kN m, and zero on a car with no turbo.
///
/// `0x5A6E30` runs whenever a car's physics block is set up (`0x5AC4F0`),
/// with no guard: it moves this curve toward `+0x620` by the turbo upgrade's
/// amount and then adds it into the torque curve at `+0x310`. So a turbo
/// car's engine is the two together even stock, and the runtime, reading
/// `+0x310` alone, drove the Golf, Eclipse, 3000GT, Skyline, Lancer Evo 8,
/// RX-7 and Impreza WRX without their turbo (`tools/research-run43/SHOPS.md`
/// summary 6). How the engine spools it in is not traced; the curve is added
/// whole, as the setup adds it.
pub fn find_turbo_curve(globalb: &[u8], car_name: &str) -> Option<[f32; 9]> {
    let record = crate::car_suspension::find_record(globalb, car_name)?;
    let mut out = [0.0f32; 9];
    for (index, slot) in out.iter_mut().enumerate() {
        let at = record.checked_add(TURBO_CURVE_AT + index * 4)?;
        let bytes = globalb.get(at..at + 4)?;
        let value = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) * 1000.0;
        *slot = if value.is_finite() { value } else { 0.0 };
    }
    Some(out)
}

/// One car's driveline out of its own record (`CarTypeInfo`, a
/// `car_suspension::RECORD_STRIDE` slice: the stock one, or one upgraded and
/// raced in a mode, `car_upgrades::upgraded_bundle`), as the live loader
/// builds it from the same fields (`main.rs`'s `car_vehicle_config`): the
/// engine's idle, redline and limiter (`+0x300`..`+0x308`), its torque
/// curve with the stock turbo's added (`+0x310`, `+0x334`, kN m, as
/// `0x5A6E30` adds them), the braking table (`+0x358`), the fitted
/// gearbox block `tier` ([`GEARBOX_BLOCKS`]), the clutch (`+0x2D4`,
/// `+0x2DC`) and the wheels' radii (`+0x130 + 0x30 i`). Host fixtures use
/// it to drive a record's car where the live game would (item 180, N76
/// P01; N58's three cars).
pub fn spec_from_record(record: &[u8], tier: usize) -> Option<DrivelineSpec> {
    let f = |at: usize| -> Option<f32> {
        let bytes = record.get(at..at + 4)?;
        Some(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    };
    let block = *GEARBOX_BLOCKS.get(tier)?;
    let mut forward = Vec::new();
    for slot in 0..MAX_FORWARD_RATIOS {
        let ratio = f(block + 0x28 + slot * 4)?;
        if ratio == 0.0 {
            break;
        }
        forward.push(ratio);
    }
    if forward.is_empty() {
        return None;
    }
    let gearbox = Gearbox {
        launch: f(block)?,
        final_drive_front: f(block + 0x08)?,
        final_drive_rear: f(block + 0x0C)?,
        rear_bias: f(block + 0x10)?,
        reverse: f(block + 0x20)?,
        forward,
    };
    let mut torque_curve = [0.0f32; 9];
    for (k, sample) in torque_curve.iter_mut().enumerate() {
        *sample = (f(0x310 + 4 * k)? + f(0x334 + 4 * k)?) * 1000.0;
    }
    let mut engine_braking = [0.0f32; 3];
    for (k, sample) in engine_braking.iter_mut().enumerate() {
        *sample = f(ENGINE_BRAKING_AT + 4 * k)? * 1000.0;
    }
    let positive = |value: f32| (value.is_finite() && value > 0.0).then_some(value);
    let clutch_stiffness = f(CLUTCH_STIFFNESS_AT)
        .and_then(positive)
        .map_or(DEFAULT_CLUTCH_STIFFNESS, |v| v * 1000.0);
    let shift_speed = f(SHIFT_SPEED_AT)
        .and_then(positive)
        .unwrap_or(DEFAULT_SHIFT_SPEED);
    let idle = f(0x300)?;
    if idle <= 0.0 {
        return None;
    }
    Some(
        DrivelineSpec {
            idle: idle / RAD_S_TO_RPM,
            limit: f(0x308)? / RAD_S_TO_RPM,
            torque_curve,
            engine_braking,
            redline: f(0x304)? / RAD_S_TO_RPM,
            final_drive_front: if gearbox.rear_bias <= REAR_BIAS_FRONT_DRIVEN {
                gearbox.final_drive_front.abs()
            } else {
                0.0
            },
            final_drive_rear: if gearbox.rear_bias > REAR_BIAS_REAR_DRIVEN {
                gearbox.final_drive_rear.abs()
            } else {
                0.0
            },
            rear_bias: gearbox.rear_bias,
            gear_ratios: gearbox.ratio_table(),
            wheel_inertia: [1.2; 4],
            wheel_radius: [
                f(0x130)?.max(0.05),
                f(0x160)?.max(0.05),
                f(0x190)?.max(0.05),
                f(0x1C0)?.max(0.05),
            ],
            clutch_stiffness,
            shift_speed,
            launch: gearbox.launch,
            shift_up: Vec::new(),
            shift_down: Vec::new(),
        }
        .with_shift_map(),
    )
}

/// One car's driveline constants, as they sit in `CarTypeInfo`.
#[derive(Clone, Debug, PartialEq)]
pub struct DrivelineSpec {
    /// Radians per second, converted on the way in. The record holds RPM:
    /// `+0x300` is idle, `+0x304` is the redline and `+0x308` is the
    /// limiter, three values rather than two. 0x7A1D38 is 0.10472 = 2*PI/60
    /// and is what `Engine::Update` multiplies the record's RPM by before
    /// comparing it against the engine's own speed, which settles both the
    /// unit of the field and the unit of the state.
    pub idle: f32,
    /// Radians per second. The rev limiter cuts here; `+0x308` in RPM.
    pub limit: f32,
    /// `+0x310`, nine torque samples spread evenly across `idle..limit`.
    pub torque_curve: [f32; 9],
    /// `+0x358`, the engine-braking table: three points spread evenly across
    /// `idle..limit`, in N m like the torque curve (the record holds kN m).
    /// `Engine::Init` (`0x5AA5A0`) builds it at `Engine+0x38` beside the torque
    /// curve at `Engine+0x24`, and `0x594300` takes it off the driving torque
    /// scaled by `1 - throttle * clutch`. The 240SX reads 120, 160 and 120,
    /// about half its peak torque. See [`find_engine_braking`].
    pub engine_braking: [f32; 3],
    /// Radians per second. `+0x304` in RPM, the redline, which sits below the
    /// limiter at `+0x308`: the 240SX reads 800 / 6500 / 7000. The gearbox
    /// shifts up here rather than at some fraction of the limiter.
    pub redline: f32,
    /// `+0x2C8` and `+0x2CC`.
    pub final_drive_front: f32,
    pub final_drive_rear: f32,
    /// `+0x2D0`, in [0, 1]. Below 0.001 the rear axle is not driven and above
    /// 0.999 the front is not; 0.2 and 0.8 are what the shipped records use.
    pub rear_bias: f32,
    /// `+0x2E0 + gear * 4`. Index 0 is reverse and index 1 is neutral, which
    /// is why `DriveTrain::Init` starts the gear field at 3.
    pub gear_ratios: Vec<f32>,
    /// Rotational inertia per wheel, `Wheel+0x2C`.
    pub wheel_inertia: [f32; 4],
    /// Rolling radius, `+0x130 + i * 0x30`.
    pub wheel_radius: [f32; 4],
    /// `+0x2D4` in N m per rad/s: what the slipping clutch carries per
    /// rad/s between the engine and the driveline at full travel
    /// (`0x594CB0`). 40 on every car read. See [`find_clutch`].
    pub clutch_stiffness: f32,
    /// `+0x2DC` after the transmission upgrade, the shift speed `S`: the
    /// clutch comes out at `3 S` a second and in at `1.5 S`. 2.0 on the
    /// 240SX, 7.94 with its Extreme transmission.
    pub shift_speed: f32,
    /// `+0x2C0`, the gearbox block's first float ([`Gearbox::launch`]): 0.8
    /// on every car. Neutral's change-up point is this share of the way
    /// from idle to the redline (`0x5AC7D0`), the launch a drag rates.
    pub launch: f32,

    /// Engine speed at which to leave each gear upward, and the speed below
    /// which to leave it downward. Built once by [`DrivelineSpec::shift_map`]
    /// because they depend only on the ratios and the curve.
    pub shift_up: Vec<f32>,
    pub shift_down: Vec<f32>,
}

impl DrivelineSpec {
    /// Torque at a given engine speed, interpolated across the nine samples.
    ///
    /// `Engine::Init` at `0x5AA5A0` stores `8.0 / (limit - idle)` as the
    /// curve's scale, which is eight intervals across nine points, so the
    /// samples are evenly spaced over the whole rev range.
    pub fn torque_at(&self, rad_s: f32) -> f32 {
        let span = (self.limit - self.idle).max(1.0);
        let position = ((rad_s - self.idle) / span * 8.0).clamp(0.0, 8.0);
        let lower = position.floor() as usize;
        if lower >= 8 {
            return self.torque_curve[8];
        }
        let fraction = position - lower as f32;
        self.torque_curve[lower] * (1.0 - fraction) + self.torque_curve[lower + 1] * fraction
    }

    /// The nitrous's torque at a given engine speed, N m, before the
    /// bottle's factor and stage ([`NITROUS_TORQUE`]).
    pub fn nitrous_at(&self, rad_s: f32) -> f32 {
        let span = (self.redline - self.idle).max(1.0);
        let position = ((rad_s - self.idle) / span * 8.0).clamp(0.0, 8.0);
        let lower = position.floor() as usize;
        if lower >= 8 {
            return NITROUS_TORQUE[8] * 1000.0;
        }
        let fraction = position - lower as f32;
        (NITROUS_TORQUE[lower] * (1.0 - fraction) + NITROUS_TORQUE[lower + 1] * fraction) * 1000.0
    }

    /// The engine-braking table at a given engine speed. Three points, so
    /// `Engine::Init`'s scale is `2.0 / (limit - idle)` (`0x7844C0`).
    pub fn braking_at(&self, rad_s: f32) -> f32 {
        let span = (self.limit - self.idle).max(1.0);
        let position = ((rad_s - self.idle) / span * 2.0).clamp(0.0, 2.0);
        let lower = (position.floor() as usize).min(1);
        let fraction = position - lower as f32;
        self.engine_braking[lower] * (1.0 - fraction) + self.engine_braking[lower + 1] * fraction
    }

    /// The converter's capacity, sized from this car's own peak torque so it
    /// stalls at [`STALL_SPEED_RPM`] rather than at whatever a fixed
    /// coefficient happened to produce.
    pub fn converter_capacity(&self) -> f32 {
        let peak = self
            .torque_curve
            .iter()
            .fold(0.0f32, |best, sample| best.max(sample.abs()));
        let stall = STALL_SPEED_RPM / RAD_S_TO_RPM;
        (peak / (stall * stall)).max(1e-9)
    }

    /// Builds the shift map, which has to be built as a pair or it hunts.
    ///
    /// v41 tested up and down independently: up on the power crossover, down
    /// on whether the lower gear would pull harder. The second is almost
    /// always true, because a lower gear multiplies torque more, so the only
    /// thing holding a downshift back was a rev ceiling. The two tests
    /// overlapped and the gearbox traded gears across the overlap: 21.4
    /// changes a minute in run 0025 against 10.6 before it, with second,
    /// third and fourth all sitting at the same road speed and fifth reached
    /// ten times in sixteen minutes.
    ///
    /// The fix is to derive one from the other. The upshift out of a gear is
    /// the redline. The downshift out of the gear above is where that upshift
    /// *lands*, less a margin. Those two can never overlap, so the gearbox
    /// cannot chatter: once it has gone up, going back down needs the engine
    /// to fall below where it arrived.
    ///
    /// v42 used the power crossover for the upshift, which is the textbook
    /// answer and is not what the game does. A tester drove the retail 240SX and
    /// read the dial: up out of first at about 6,300-6,400, and the shift into
    /// fourth landing at 4,800-5,000. The shipped ratios are 3.321, 1.902,
    /// 1.308, 1.000, 0.900, so a shift into fourth lands at 0.7645 of wherever
    /// it left third. Landing at 4,800-5,000 puts the departure at 6,280-6,540
    /// — the redline, 6,500, and not the 5,886 crossover this computed, nor
    /// the 7,000 limiter it fell back to in the low gears.
    ///
    /// The redline is `+0x304`, a field the record carries separately from the
    /// limiter at `+0x308` and which nothing else in this runtime consumes.
    /// One value, already decoded, and it reproduces both of the tester's readings.
    /// Builder form, so a call site cannot forget to build the map.
    pub fn with_shift_map(mut self) -> Self {
        self.shift_map();
        self
    }

    /// The retail table from `0x5AC7D0`. See [`UPSHIFT_BELOW_REDLINE_RPM`] and
    /// [`DOWNSHIFT_MARGIN_RPM`].
    ///
    /// `0x5AC7D0` also carries a torque-crossover search, behind a flag at
    /// `0x86B33C` that is read exactly once and sits in zero-initialised data,
    /// so the retail game never runs it: the crossover v42 computed was a real
    /// piece of the code, just not one the game uses.
    pub fn shift_map(&mut self) {
        let gears = self.gear_ratios.len();
        self.shift_up = vec![self.limit; gears];
        self.shift_down = vec![0.0; gears];
        // Neutral's, the launch: `(redline - idle) x +0x2C0 + idle`, the
        // transmission's `+0x88`.
        if gears > 1 {
            // Neutral's, the launch: `(redline - idle) x +0x2C0 + idle`,
            // stored, then the drive layout's scale (`0x5AFA94`, N58), in
            // the record's rpm.
            let idle = self.idle * RAD_S_TO_RPM;
            let redline = self.redline * RAD_S_TO_RPM;
            let launch = (redline - idle) * self.launch + idle;
            let scaled = launch * LAUNCH_BY_DRIVE[layout_of(self.rear_bias)];
            self.shift_up[1] = scaled / RAD_S_TO_RPM;
        }
        // Held below the limiter so the two cannot cross on a record that
        // sets them oddly, and never so low that the shift would land under
        // idle.
        let redline = self.redline.clamp(self.idle, self.limit);
        let below = UPSHIFT_BELOW_REDLINE_RPM / RAD_S_TO_RPM;
        for gear in 2..gears {
            if gear + 1 >= gears {
                // Top gear has nowhere to go: the limiter and 500 rpm
                // (`0x795AE8`), past any rpm, so its shift light never
                // shows; `wants_upshift` refuses it anyway.
                self.shift_up[gear] = self.limit + TOP_GEAR_ABOVE_LIMIT_RPM / RAD_S_TO_RPM;
                continue;
            }
            self.shift_up[gear] = (redline - below).max(self.idle);
        }
        let margin = DOWNSHIFT_MARGIN_RPM / RAD_S_TO_RPM;
        for gear in 3..gears {
            let held = (self.shift_up[gear - 1] - below).min(redline);
            let lower = self.speed_after_shift(held, gear - 1, gear) - margin;
            self.shift_down[gear] = lower.max(self.idle);
        }
    }

    /// The engine speed a gear implies at a given driveline speed, clamped to
    /// the engine's own range.
    ///
    /// A clutch re-engaging drags the engine onto the driveline essentially
    /// at once: a flywheel is a rounding error against a 1,220 kg car. This
    /// runtime instead advanced the engine toward it through `ENGINE_INERTIA`
    /// over several steps, and the gearbox read the engine during those steps.
    ///
    /// That is the whole of the hunting in run 0029. `vita_vehicle` calls
    /// `DriveTrain::update` and then, in the same step, asks whether to shift.
    /// On the step a shift completes `is_shifting` has just gone false and the
    /// new gear is engaged, but the engine still holds its **pre-shift**
    /// speed, because `Engine::drive` has not run yet. An upshift that lands
    /// on the redline therefore re-fires immediately, which is where the log's
    /// `1 -> 3` and `2 -> 4` come from, and the mirror case walks the gearbox
    /// down. Run 0029 has a `2 -> 1` at 81 km/h and a `3 -> 2` at 98 km/h,
    /// both with the engine pinned to the limiter.
    ///
    /// Snapping the engine here, on the step the gear engages, removes the
    /// window rather than papering over it with a post-shift lockout.
    ///
    /// **Superseded 2026-09-24.** The snap was two thousand rpm in one step on
    /// every upshift, which is what the engine sound jumped on. The shift now
    /// walks the retail states ([`DriveTrain::update`]): the gearbox cannot
    /// decide another shift until the clutch has pulled the engine within
    /// [`LOCKUP_BAND`] of the new ratio, which closes the same window without
    /// a jump. This stays as the speed a shift lands at, for the tests.
    pub fn synchronous_speed(&self, driveline_speed: f32) -> f32 {
        driveline_speed.clamp(self.idle, self.limit)
    }

    /// The gearbox in the original's units ([`NativeGearbox`]): the idle,
    /// redline and limiter back in rpm.
    pub fn native(&self) -> NativeGearbox<'_> {
        NativeGearbox {
            idle: self.idle * RAD_S_TO_RPM,
            redline: self.redline * RAD_S_TO_RPM,
            limiter: self.limit * RAD_S_TO_RPM,
            launch: self.shift_up.get(1).copied().unwrap_or(0.0) * RAD_S_TO_RPM,
            ratios: &self.gear_ratios,
            down: DOWN_OFFSET_RPM,
        }
    }

    /// `0x594670`'s cap, rpm: the redline, a drag's the limiter
    /// (`0x89E7D8`/`0x890108`).
    pub fn shift_cap(&self, drag: bool) -> f32 {
        if drag {
            self.limit * RAD_S_TO_RPM
        } else {
            self.redline * RAD_S_TO_RPM
        }
    }

    /// `ChangeGear` in Auto ([`NativeGearbox::automatic`]) at the engine's
    /// `rad_s`, with the clutch in (`engaged`), `throttle` the engine's,
    /// `offsets` the gearbox's draws ([`DriveTrain::offsets`]), `down` the
    /// change-down's offset (`T+0xCC`, [`DriveTrain::ranges`]`[0][0]`) and
    /// `grip` whether the wheels allow a change up ([`upshift_allowed`]).
    #[allow(clippy::too_many_arguments)]
    pub fn automatic(
        &self,
        gear: usize,
        rad_s: f32,
        engaged: bool,
        throttle: f32,
        offsets: [f32; 3],
        down: f32,
        drag: bool,
        grip: bool,
    ) -> Automatic {
        NativeGearbox {
            down,
            ..self.native()
        }
        .automatic(
            gear,
            rad_s * RAD_S_TO_RPM,
            engaged,
            throttle,
            offsets,
            self.shift_cap(drag),
            grip,
        )
    }

    /// Whether the gearbox should change up out of `gear` at this speed
    /// (`0x5AA960`'s first test, inclusive): `offsets` the per-shift draws
    /// ([`DriveTrain::offsets`]), the point capped at the redline as
    /// `ChangeGear` caps it. Whether the wheels will let it is a separate
    /// question, [`upshift_allowed`].
    pub fn wants_upshift(&self, rad_s: f32, gear: usize, offsets: [f32; 3]) -> bool {
        gear >= 2
            && self.automatic(
                gear,
                rad_s,
                true,
                1.0,
                offsets,
                DOWN_OFFSET_RPM,
                false,
                true,
            ) == Automatic::Up
    }

    /// Whether it should change down out of `gear`, at `throttle`: at or
    /// under both of `0x5AA960`'s change-down points.
    pub fn wants_downshift(
        &self,
        rad_s: f32,
        gear: usize,
        offsets: [f32; 3],
        throttle: f32,
    ) -> bool {
        gear >= 2
            && self.automatic(
                gear,
                rad_s,
                true,
                throttle,
                offsets,
                DOWN_OFFSET_RPM,
                false,
                false,
            ) == Automatic::Down
    }

    /// Torque at the wheel in a given gear, at a given engine speed.
    ///
    /// This is the quantity a gearbox should be choosing on. Power is torque
    /// times angular velocity and the wheel's angular velocity does not change
    /// across a shift, so comparing `torque * ratio` between two gears is
    /// comparing the power each would deliver, without needing the rev at all.
    pub fn wheel_torque(&self, rad_s: f32, gear: usize) -> f32 {
        self.torque_at(rad_s.clamp(self.idle, self.limit)) * self.gear_ratio(gear).abs()
    }

    /// The engine speed this gear would settle at if the wheels kept turning
    /// at whatever speed they are turning at in `from`.
    pub fn speed_after_shift(&self, rad_s: f32, from: usize, to: usize) -> f32 {
        let here = self.gear_ratio(from).abs().max(0.001);
        rad_s * (self.gear_ratio(to).abs() / here)
    }

    pub fn gear_ratio(&self, gear: usize) -> f32 {
        self.gear_ratios.get(gear).copied().unwrap_or(0.0)
    }

    /// The engine speed `gear` turns at `road_speed` m/s with the driven
    /// wheels rolling, in radians per second: what the gearbox chooses on
    /// while the handbrake holds them.
    pub fn road_engine_speed(&self, road_speed: f32, gear: usize) -> f32 {
        let (radius, final_drive) = if self.rear_is_driven() {
            (self.wheel_radius[2], self.final_drive_rear)
        } else {
            (self.wheel_radius[0], self.final_drive_front)
        };
        road_speed / radius.max(0.05) * final_drive * self.gear_ratio(gear)
    }

    /// How long the clutch takes to come out, from in: `1 / (3 S)`, 0.167 s
    /// at the 240SX's 2.0 (`SHOPS2.md` 1.2).
    pub fn clutch_out_seconds(&self) -> f32 {
        1.0 / (TRAVEL_OUT_RATE * self.shift_speed.max(0.01))
    }

    /// The least time the clutch takes to come back in: `1 / (1.5 S)`.
    pub fn clutch_in_seconds(&self) -> f32 {
        1.0 / (TRAVEL_IN_RATE * self.shift_speed.max(0.01))
    }

    pub fn front_is_driven(&self) -> bool {
        self.rear_bias <= REAR_BIAS_FRONT_DRIVEN
    }

    pub fn rear_is_driven(&self) -> bool {
        self.rear_bias > REAR_BIAS_REAR_DRIVEN
    }
}

/// One wheel's rotation, which the retail game integrates and this runtime
/// never has.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelRotation {
    /// Radians per second. `Wheel+0x28`.
    pub angular_velocity: f32,
    /// Rolled angle, kept for the visual spin. `Wheel+0x24`'s integral.
    pub angle: f32,
    /// `Wheel+0x10C`: the wheel is held by static friction and its derivative
    /// is forced to zero until something exceeds the breakaway torque.
    pub locked: bool,
    /// `Wheel+0x120`: the previous step's net torque, which `0x59D350`
    /// averages with the current one.
    pub previous_torque: f32,
}

impl WheelRotation {
    /// The angular acceleration for this step, following `0x59D350`.
    ///
    /// `drive_torque` is what the driveline delivers, `road_force` is the
    /// longitudinal tyre force at the contact patch, and `surface` is the
    /// per-material drag the retail code looks up in the `0x800F0C` table.
    pub fn angular_acceleration(
        &mut self,
        drive_torque: f32,
        road_force: f32,
        radius: f32,
        inertia: f32,
        surface: f32,
    ) -> f32 {
        let net = drive_torque - radius * road_force;
        // The retail code averages this step's torque with the last one and
        // keeps the average, not the raw value, which damps the step-to-step
        // chatter a stiff tyre force would otherwise feed into the rotation.
        let averaged = (net + self.previous_torque) * 0.5;
        self.previous_torque = averaged;
        if self.locked {
            return 0.0;
        }
        let drag = SURFACE_DRAG * surface * self.angular_velocity;
        let rolling = ROLLING_RESISTANCE * self.angular_velocity;
        (averaged - drag - rolling) / inertia.max(0.001)
    }

    /// Advances the rotation. Separate from the derivative so the caller can
    /// integrate several wheels against one time step, as the retail
    /// integrator does.
    pub fn integrate(&mut self, angular_acceleration: f32, dt: f32) {
        if !self.locked {
            self.angular_velocity += angular_acceleration * dt;
        }
        self.angle = (self.angle + self.angular_velocity * dt) % TAU;
    }

    /// The stiction latch, from `Wheel::Stiction` at `0x59D400`.
    ///
    /// The retail wheel does not merely damp toward zero near a standstill,
    /// it **latches**: below a breakaway threshold `0x59D400` sets
    /// `[wheel + 0x10C] = 1` and zeroes `[wheel + 0x28]`, and the derivative
    /// at `0x59D350` then returns zero while that flag is set. The wheel is
    /// held still until something big enough arrives to break it loose.
    ///
    /// Nothing in this runtime ever set `locked`, so a stopped car kept
    /// taking a torque impulse every step and oscillating about zero. A
    /// tester drove v44 and reported exactly that: the car creeps when it
    /// should be stopped and the wheels jitter while stationary.
    ///
    /// v45 wired the latch and only half fixed it. Run 0029 at a standstill
    /// reads front slip 0.000 and rear slip 1.4 to 2.9: the **driven** wheels
    /// never latched, because the clutch was shut and idle torque through
    /// first gear and the final drive is several hundred newton metres, far
    /// over the breakaway. The wheel was not the thing at fault. The fix is
    /// [`DriveTrain::engagement`], which opens the clutch at a standstill the
    /// way the retail gearbox does, so nothing is asked of the wheel and this
    /// latch can do its job on all four.
    ///
    /// `applied_torque` is what the driveline and brakes are asking of the
    /// wheel this step, which is what decides whether the latch breaks.
    pub fn apply_stiction(&mut self, road_speed: f32, applied_torque: f32, radius: f32) {
        let creeping = road_speed.abs() < STICTION_ROAD_SPEED
            && self.angular_velocity.abs() * radius.max(0.01) < STICTION_ROAD_SPEED;
        if self.locked {
            // Break out when the driveline or a shove asks for more than
            // static friction will hold, or once the car is genuinely moving.
            if applied_torque.abs() > STICTION_BREAKAWAY_TORQUE || !creeping {
                self.locked = false;
            } else {
                self.angular_velocity = 0.0;
            }
            return;
        }
        if creeping && applied_torque.abs() <= STICTION_BREAKAWAY_TORQUE {
            self.locked = true;
            self.angular_velocity = 0.0;
        }
    }

    /// The speed this wheel would have if it were rolling without slipping.
    pub fn free_rolling(road_speed: f32, radius: f32) -> f32 {
        road_speed / radius.max(0.01)
    }

    /// Slip ratio against the road, the quantity that decides how much
    /// longitudinal force the tyre can make and whether smoke comes off it.
    ///
    /// Positive is the wheel outrunning the road, which is wheelspin;
    /// negative is the road outrunning the wheel, which is a locked brake.
    pub fn slip_ratio(&self, road_speed: f32, radius: f32) -> f32 {
        let wheel_speed = self.angular_velocity * radius;
        let reference = road_speed.abs().max(1.0);
        ((wheel_speed - road_speed) / reference).clamp(-4.0, 4.0)
    }
}

/// Whether the wheels let the gearbox change up, from `ChangeGear` at
/// `0x5AA960`: every wheel on the ground, and none spinning faster than the
/// road by [`UPSHIFT_SLIP_LIMIT`] or more.
///
/// `slip` is each wheel's `radius * omega` less its contact patch's speed
/// along the wheel, in metres per second, signed as `0x5A8280` signs it.
///
/// This is the answer to the report on run 0035: wheelspin used to
/// carry the engine to the shift point, the gearbox changed up, the revs fell,
/// the tyres hooked up, and it changed down again, over and over. The retail
/// gearbox simply waits. The engine runs into the limiter, which is what a
/// spinning car in first sounds like, and the upshift comes once the tyres
/// grip again. A wheel in the air holds the gear the same way, so a crest
/// cannot trigger a shift either.
pub fn upshift_allowed(grounded: [bool; 4], slip: [f32; 4]) -> bool {
    grounded
        .iter()
        .zip(slip.iter())
        .all(|(&on_ground, &slip)| on_ground && slip < UPSHIFT_SLIP_LIMIT)
}

/// What `0x5AA960` asks the gearbox for in Auto (selector -1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Automatic {
    /// Stay in the gear.
    Hold,
    /// One gear up: the rev reached the change-up point and the four wheels
    /// let it ([`upshift_allowed`]).
    Up,
    /// One gear down: the rev at or under both change-down points.
    Down,
    /// Neutral or reverse: first (`gear <= 1` asks gear 2 in any state).
    First,
}

/// The original's automatic gearbox in its own units, rpm (item 180, N76
/// G04, `tools/research-next/n76_transmission_spec.json`): the table
/// `0x5AC7D0` builds with its crossover flag clear (`T+0x84` and `T+0xA8`),
/// the threshold `0x594670` reads off it and `ChangeGear`'s choice
/// (`0x5AA960`). The arithmetic follows the instructions: binary32 sums
/// and table entries, the previous gear's mapped point carried wide.
#[derive(Clone, Copy, Debug)]
pub struct NativeGearbox<'a> {
    /// The record's idle, redline and limiter (`+0x300`, `+0x304`,
    /// `+0x308`), rpm.
    pub idle: f32,
    pub redline: f32,
    pub limiter: f32,
    /// `T+0x88`, neutral's change-up point: the launch, the drive layout's
    /// scale applied (N58), rpm.
    pub launch: f32,
    /// Reverse, neutral, then the forward gears (`+0x2E0`).
    pub ratios: &'a [f32],
    /// `T+0xCC`, what a change-down threshold adds (`0x59468E`): the
    /// constructor's -100, a drag racer's its skill's low end.
    pub down: f32,
}

impl NativeGearbox<'_> {
    /// The top gear's index (`gearbox+0x18 + 1`).
    fn top(&self) -> usize {
        self.ratios.len().saturating_sub(1)
    }

    /// `T+0x84 + 4 g`: neutral's the launch (`T+0x88`); a forward gear's
    /// the redline less 100 (`0x5AC90D`), the top gear's the limiter and 500
    /// (`0x795AE8`); reverse none.
    pub fn up(&self, gear: usize) -> f32 {
        if gear == 1 {
            self.launch
        } else if gear < 2 || gear > self.top() {
            0.0
        } else if gear == self.top() {
            self.limiter + TOP_GEAR_ABOVE_LIMIT_RPM
        } else {
            self.redline - UPSHIFT_BELOW_REDLINE_RPM
        }
    }

    /// `T+0xA8 + 4 g`: for second gear on, the gear below's change-up point
    /// carried through the ratio step, `f32((ratio[g] / ratio[g-1]) x
    /// up[g-1])`, the rev the shift into this gear lands at; 0 for first and
    /// below, or when the gear below's ratio is no larger than `0x7845A0`.
    pub fn mapped(&self, gear: usize) -> f32 {
        if gear < 3 || gear > self.top() {
            return 0.0;
        }
        let below = self.ratios[gear - 1];
        if below.abs() <= MAPPED_RATIO_EPSILON {
            return 0.0;
        }
        ((f64::from(self.ratios[gear]) / f64::from(below)) * f64::from(self.up(gear - 1))) as f32
    }

    /// `0x594670`: a gear's change-up point with its offset, stored as an
    /// `f32` and at most `cap` (the redline; a drag's the limiter). The
    /// offset is `T+0x80` in second gear (index 3) and `T+0x78` otherwise;
    /// asked the change-down threshold (`down`), `T+0xCC` itself
    /// ([`NativeGearbox::down`], `0x59468E`).
    pub fn threshold(&self, gear: usize, down: bool, offsets: [f32; 3], cap: f32) -> f32 {
        let offset = if down {
            self.down
        } else if gear == 3 {
            offsets[2]
        } else {
            offsets[0]
        };
        (self.up(gear) + offset).min(cap)
    }

    /// `0x5AA960`'s two change-down points for `gear` (both inclusive, the
    /// second carried wide): first gear's the idle and 100 under 0.2 of
    /// engine throttle (else 0) and 0; above it `T+0x7C` and the mapped
    /// point, and the gear below's change-down threshold through the ratio
    /// step, less 200.
    pub fn down_points(
        &self,
        gear: usize,
        throttle: f32,
        offsets: [f32; 3],
        cap: f32,
    ) -> (f32, f64) {
        if gear == 2 {
            let a = if throttle < FIRST_DOWN_THROTTLE {
                self.idle + UPSHIFT_BELOW_REDLINE_RPM
            } else {
                0.0
            };
            return (a, 0.0);
        }
        if gear < 2 || gear > self.top() {
            return (0.0, 0.0);
        }
        let a = offsets[1] + self.mapped(gear);
        let step = f64::from(self.ratios[gear]) / f64::from(self.ratios[gear - 1]);
        let b = f64::from(self.threshold(gear - 1, true, offsets, cap)) * step
            - f64::from(DOWNSHIFT_MARGIN_RPM);
        (a, b)
    }

    /// `ChangeGear` (`0x5AA960`) in Auto: neutral or reverse asks first;
    /// otherwise only with the clutch in (`engaged`, state 3) the rev `rpm`
    /// at or over the change-up point below the top gear asks one up, which
    /// a wheel spinning or in the air refuses (`grip`) without falling
    /// through to a change down; else at or under both change-down points
    /// one down.
    #[allow(clippy::too_many_arguments)]
    pub fn automatic(
        &self,
        gear: usize,
        rpm: f32,
        engaged: bool,
        throttle: f32,
        offsets: [f32; 3],
        cap: f32,
        grip: bool,
    ) -> Automatic {
        if gear <= 1 {
            return Automatic::First;
        }
        if !engaged {
            return Automatic::Hold;
        }
        let up = self.threshold(gear, false, offsets, cap);
        if rpm >= up && gear < self.top() {
            return if grip { Automatic::Up } else { Automatic::Hold };
        }
        let (a, b) = self.down_points(gear, throttle, offsets, cap);
        if rpm <= a && f64::from(rpm) <= b {
            Automatic::Down
        } else {
            Automatic::Hold
        }
    }
}

/// How one axle's torque divides between its two wheels, from `0x594A30`.
///
/// ```text
/// p = (both wheels on the ground) ? 0.35 : 0.5
/// s = w1.omega / (w0.omega + w1.omega)            ; 0.5 if the sum is ~0
/// if s > 1 - p: s = 0.175                         ; w1 running away
/// if s < p:     s = 0.825                         ; w0 running away
/// w0 gets (1 - s), w1 gets s
/// ```
///
/// Inside the band each wheel takes torque in proportion to its own speed,
/// which is what a road car's differential does through a corner. Past it the
/// faster wheel is cut to 17.5%, a limited slip: the unloaded inside wheel in
/// a corner can no longer take the axle's torque and spin up on its own, and
/// with one wheel in the air any difference at all cuts it.
///
/// Returns the shares for `w0` and `w1`. They always sum to one.
pub fn differential_split(w0: f32, w1: f32, both_grounded: bool) -> [f32; 2] {
    let band = if both_grounded {
        DIFFERENTIAL_BAND
    } else {
        0.5
    };
    let sum = w0 + w1;
    let mut s = if sum.abs() <= 1.0e-5 { 0.5 } else { w1 / sum };
    if s > 1.0 - band {
        s = DIFFERENTIAL_CLAMP;
    } else if s < band {
        s = 1.0 - DIFFERENTIAL_CLAMP;
    }
    [1.0 - s, s]
}

/// Where a shift stands, in the states of `Drvtrn::Update` (`0x5A1400`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShiftPhase {
    /// State 3: the clutch is in, 1.0.
    Engaged,
    /// States 0 and 1: the clutch's travel runs out at `3 S` a second, the
    /// engine's own torque at a clutch factor of 0.0, and the ratio changes
    /// at the end of it (state 1 copies the target gear over).
    Out,
    /// State 2: the new ratio is in, the travel runs back at `1.5 S` a
    /// second, the engine's factor is 0.7, and the clutch locks once the
    /// travel is full and the engine is within [`LOCKUP_BAND`] of the
    /// driveline (`0x594ED0`).
    In,
    /// State 1 held. The player's handbrake clutch (ours, item
    /// 88; the original's gearbox reads no handbrake): the travel out and the
    /// engine free, as in neutral, while the handbrake is held; let go, back
    /// through `In`. And the original's own hold under its clutch flag
    /// (`T+0x74`, [`DriveTrain::flag`], N76 C01), which keeps the travel
    /// where it was.
    Held,
}

/// The gearbox state machine from `DriveTrain::Update` at `0x5A1400`, reduced
/// to what changes the driving.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriveTrain {
    /// Index into [`DrivelineSpec::gear_ratios`].
    pub gear: usize,
    /// `Engine+0x80`, in [0, 1]: the clutch factor the engine's own torque
    /// sees. Only the gearbox writes it.
    pub clutch: f32,
    pub phase: ShiftPhase,
    /// `DriveTrain+0x14`, the clutch's travel: 1 in, 0 out. While a shift
    /// runs the slipping clutch carries this much of its stiffness.
    pub travel: f32,
    /// Seconds the clutch has been coming back in, for the runtime's guard.
    pub shift_waited: f32,
    /// `DriveTrain+0x58`: the last pass's gap, driveline less engine, in
    /// rpm, for the stiffness's halving on a sign flip.
    gap_rpm: f32,
    pub shift_target: usize,
    /// `T+0x78`, `T+0x7C` and `T+0x80`, rpm: `0x594710`'s three
    /// independent draws, each in its range of [`DriveTrain::ranges`] (N76
    /// G05). The change-up point takes
    /// `+0x80` in second gear and `+0x78` in the others (`0x594670`); the
    /// mapped change-down point takes `+0x7C` (`0x5AA960`). Zero until the
    /// first draw, as the constructor's first call finds its ranges still
    /// zero (`0x5AF9D0`, `0x440D40`); drawn again on each update of state 1
    /// that shifts or is not stalled (`0x5A1624`).
    pub offsets: [f32; 3],
    /// State for the draws (ours: the original's is the game's shared
    /// generator, `0x5EA500`). Seeded the same every time, so a replayed
    /// input produces the same shifts.
    offset_seed: u32,
    /// `T+0x74`, the original's clutch flag (N76 C01): the alternative
    /// driver sets it while its handbrake is past 0.8 (`0x416905`). While it
    /// is set `0x5A1400` holds state 1 ([`ShiftPhase::Held`]): the clutch
    /// uncoupled (`0x594CB0`), the engine's factor 1 and the travel kept
    /// where it was (`0x5949B0`'s derivative 0). See [`Self::flag_clutch`].
    pub flag: bool,
    /// The update after the flag lets go: state 1's own, without the flag
    /// (the engine's factor 0, the target committed), before state 2.
    releasing: bool,
    /// Manual's requested gear, controls `+0x1E4` (`tools/research-run46-51/
    /// SHOPS2.md` 1.1): Shift Up and Shift Down move it, not the gear, and
    /// the gearbox follows it. `None` in Auto.
    pub requested: Option<usize>,
    /// `T+0xCC`/`+0xD0`, `+0xD4`/`+0xD8` and `+0xDC`/`+0xE0`, rpm: the
    /// ranges `0x594710` draws `T+0x78`, `T+0x7C` and `T+0x80` in. The
    /// constructor's `[-100, 0]` each (`0x5AFABF..0x5AFAF1`); a drag racer's
    /// its skill's row (`ai_pace::SkillRow::drag_shift_ranges`, PhysMov's
    /// constructor `0x5B618E..0x5B625A`). `[0][0]` is also the change-down
    /// threshold's offset (`0x59468E`).
    pub ranges: [[f32; 2]; 3],
    /// `+0x68`, a drag's last change's quality (`drag_rules::shift_quality`).
    pub quality: f32,
    /// `T+0xE8`, the clutch travel's scale: 1 from the constructor
    /// (`0x5AFAFE`); [`RACER_TRAVEL`] for a drag racer outside the career.
    pub travel_scale: f32,
    /// `T+0xE4`, a drag's change windows' scale: 1 from the constructor;
    /// `drag_rules::HUMAN_SCALE` for the player outside the career
    /// (`drag_rules::window_scale`).
    pub window_scale: f32,
    /// `+0x64` as seconds: how long since a change of positive quality was
    /// asked for, the kick's clock; `None` when none runs.
    pub kick_clock: Option<f32>,
    /// State 3's lock (`0x594DA0`): with the clutch in, the engine and the
    /// driven wheels are one body, its speed following theirs and its
    /// inertia on them (`vita_vehicle`'s `canon_grounded`). Set by the
    /// vehicle's step, cleared by any shift, neutral or a slipping launch.
    pub locked: bool,
    /// `car+0x448` as its edges are the original's
    /// ([`Self::latch_clutch`]), written each step.
    pub clutched: bool,
    /// The gear the handbrake's hold (ours) took the clutch out in, until
    /// the clutch is in again.
    hand_gear: Option<usize>,
}

/// A guard against a clutch that can never lock, which the retail code does
/// not need because its standstill states take over: past this the shift
/// ends wherever the engine is, unless the driveline is over the limiter
/// (the pegged downshift, which ends when the car has slowed). Not the
/// original's.
///
/// The shift's times are the record's since item 75 (`SHOPS2.md` 1.5): the
/// travel at `3 S` out and `1.5 S` in. v53 to v60 used a chosen 0.2 s out and
/// at least 0.15 s in, since what moved the travel was not read then.
const SHIFT_IN_LIMIT_SECONDS: f32 = 1.0;

impl DriveTrain {
    /// `0x5949B0`'s multiplier on the travel's rate: a drag's change of
    /// positive quality `1 + q`, a negative one into second or higher (the
    /// requested gear `T+0x38` 3 or more) [`QUALITY_SLOW`], else 1; times
    /// `T+0xE8`. Outside a drag the quality is 0.
    pub fn travel_factor(&self) -> f32 {
        let quality = if self.quality > 0.0 {
            1.0 + self.quality
        } else if self.quality < 0.0 && self.shift_target >= 3 {
            QUALITY_SLOW
        } else {
            1.0
        };
        quality * self.travel_scale
    }

    /// In `gear` with the clutch in and the three offsets zero (`0x5AF9D0`:
    /// the constructor's draw finds its ranges zero, N76).
    pub fn new(gear: usize) -> Self {
        Self {
            gear,
            clutch: 1.0,
            phase: ShiftPhase::Engaged,
            travel: 1.0,
            shift_waited: 0.0,
            gap_rpm: 0.0,
            shift_target: gear,
            offsets: [0.0; 3],
            ranges: [[OFFSET_LOW_RPM, OFFSET_HIGH_RPM]; 3],
            offset_seed: 0x9E37_79B9,
            flag: false,
            releasing: false,
            requested: None,
            quality: 0.0,
            travel_scale: 1.0,
            window_scale: 1.0,
            kick_clock: None,
            locked: false,
            clutched: false,
            hand_gear: None,
        }
    }

    /// The share of the clutch that is the lock-up rather than the launch's
    /// fluid half, as [`Engine::drive`] takes it: none below an idling
    /// driveline, all of it from half again over idle, times `clutch`
    /// ([`Self::engagement`]). `along` is the driveline's speed along the
    /// gear, radians per second.
    pub fn lockup(spec: &DrivelineSpec, along: f32, clutch: f32) -> f32 {
        ((along - spec.idle) / (spec.idle * 0.5)).clamp(0.0, 1.0) * clutch.clamp(0.0, 1.0)
    }

    /// Each wheel's share of the engine's inertia while state 3 locks the
    /// two (`0x594DA0`), in the wheel's own terms, t m^2 times 1000 as the
    /// engine's: the engine's `inertia` times the wheel's coefficient in
    /// [`Self::driven_wheel_speed`] times their sum, so the driven wheels
    /// spinning together carry exactly the engine's energy. On an axle
    /// alone it is half of `inertia x (ratio x final)^2` a wheel, the
    /// original's `0.5 x share x (ratio x final)^2` with the whole share;
    /// nothing on an undriven wheel or in neutral.
    pub fn reflected_inertia(self, spec: &DrivelineSpec, inertia: f32) -> [f32; 4] {
        let ratio = spec.gear_ratio(self.gear).abs();
        let both = spec.front_is_driven() && spec.rear_is_driven();
        let pair = if both { 0.25 } else { 0.5 };
        let mut coefficient = [0.0f32; 4];
        if spec.front_is_driven() {
            coefficient[0] = pair * spec.final_drive_front.abs() * ratio;
            coefficient[1] = coefficient[0];
        }
        if spec.rear_is_driven() {
            coefficient[2] = pair * spec.final_drive_rear.abs() * ratio;
            coefficient[3] = coefficient[2];
        }
        let sum: f32 = coefficient.iter().sum();
        coefficient.map(|c| inertia.max(0.0) * c * sum)
    }

    /// Shift Up (+1) or Shift Down (-1) in Manual, as `0x407FC0` and
    /// `0x4080B0` move the request: up to the top gear `top`, down to
    /// neutral (1), and neither while the request is reverse (0).
    pub fn request(&mut self, delta: i32, top: usize) {
        let base = self.requested.unwrap_or(if self.is_shifting() {
            self.shift_target
        } else {
            self.gear
        });
        let want = if base == 0 {
            0
        } else if delta > 0 && base < top {
            base + 1
        } else if delta < 0 && base >= 2 {
            base - 1
        } else {
            base
        };
        self.requested = Some(want);
    }

    /// The gearbox after the request, as `ChangeGear` takes it each frame
    /// (`0x5AA960`): a shift to it once the clutch is in, and while the
    /// clutch is still out the target moves to it, since state 1 copies the
    /// target over at the end. No check of engine or road speed.
    pub fn follow_request(&mut self) {
        let Some(want) = self.requested else {
            return;
        };
        match self.phase {
            ShiftPhase::Engaged | ShiftPhase::Held if want != self.gear => self.begin_shift(want),
            ShiftPhase::Out => self.shift_target = want,
            _ => {}
        }
    }

    /// The handbrake's clutch (ours, item 88): held, the
    /// clutch goes out and the engine runs free with the throttle; let go,
    /// it comes back in through state 2, the slipping clutch carrying the
    /// engine's revs into the wheels as a shift's does, so a car held on
    /// the limiter launches from it. A shift already running out finishes
    /// first.
    pub fn hold_clutch(&mut self, held: bool) {
        match (held, self.phase) {
            (true, ShiftPhase::Engaged | ShiftPhase::In) => {
                self.phase = ShiftPhase::Held;
                self.shift_target = self.gear;
                self.travel = 0.0;
                self.clutch = 1.0;
                self.shift_waited = 0.0;
            }
            (false, ShiftPhase::Held) => {
                self.phase = ShiftPhase::In;
                self.shift_target = self.gear;
                self.shift_waited = 0.0;
                self.clutch = CLUTCH_SHIFTING;
            }
            _ => {}
        }
    }

    /// The original's clutch flag (`T+0x74`, N76 C01), as the alternative
    /// driver writes it each frame (`0x416905`: its handbrake past 0.8).
    /// Set, `0x5A1400` goes to state 1 from any state, a clutch running out
    /// included, and holds it ([`ShiftPhase::Held`]): the target committed,
    /// the clutch uncoupled (`0x594CB0`), the engine's factor 1 and the
    /// travel kept where it was (`0x5949B0`: state 1's derivative is 0).
    /// Cleared, the next update is state 1's own (the engine's factor 0)
    /// and then state 2 fills the travel from where it was, so a car that
    /// entered with the clutch in can lock again on the next update where
    /// the player's hold ([`Self::hold_clutch`]) refills it from nothing.
    pub fn flag_clutch(&mut self, flag: bool) {
        if flag {
            if !self.flag || self.phase != ShiftPhase::Held {
                self.flag = true;
                self.releasing = false;
                self.phase = ShiftPhase::Held;
                self.gear = self.shift_target;
                self.clutch = 1.0;
                self.shift_waited = 0.0;
            }
        } else if self.flag {
            self.flag = false;
            if self.phase == ShiftPhase::Held {
                self.releasing = true;
                self.phase = ShiftPhase::In;
                self.clutch = 0.0;
                self.shift_waited = 0.0;
            }
        }
    }

    /// Whether the handbrake holds the clutch out.
    pub fn clutch_held(self) -> bool {
        self.phase == ShiftPhase::Held
    }

    /// Fresh `T+0x78`, `T+0x7C` and `T+0x80` (`0x594710`): three
    /// independent draws, each `low + u (high - low)` over its range
    /// ([`DriveTrain::ranges`]: the constructor's `[-100, 0]` rpm,
    /// `0x5AFABF`, or a drag racer's skill's).
    fn draw_offsets(&mut self) {
        for slot in 0..3 {
            // xorshift32 (ours): the original's draw is the game's own
            // generator (`0x5EA500`); what matters here is a uniform spread
            // that repeats under replay.
            let mut x = self.offset_seed;
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            self.offset_seed = x;
            let unit = (x >> 8) as f32 / (1u32 << 24) as f32;
            self.offsets[slot] = offset_draw_in(unit, self.ranges[slot]);
        }
    }

    pub fn is_shifting(self) -> bool {
        self.phase != ShiftPhase::Engaged
    }

    /// `car+0x448`, which the HUD's gear colour reads (`0x4C6A73`,
    /// `0x4C734D`): the physics' update writes it each step as the
    /// gearbox's state is 3 (`0x5A5925..0x5A592B`, `T+0x44 == 3`), the
    /// car's reset as 1 (`0x59F997`). State 3 is the clutch in: neutral
    /// stays in it (`0x5A1400` skips its stall test in gear 1); a change
    /// leaves it until the travel is back and the engine matched; a car
    /// stalled in gear (`0x594E90`) drops to the open states until it
    /// pulls away and the clutch locks again. Here the open states at a
    /// standstill are the launch clutch, whose lock is [`Self::locked`].
    pub fn clutch_in(self) -> bool {
        self.phase == ShiftPhase::Engaged && (self.gear == 1 || self.locked)
    }

    /// [`Self::clutch_in`] kept for a reader of its edges (a gear change's
    /// flame, `0x5EBE00`), written each step as `0x5A592B` writes
    /// `car+0x448`. The original's state 3 is left only by a change or by a
    /// stall (`0x594E90`: the throttle under 0.3 with the driveline at or
    /// under idle), and entered with the travel back and the engine matched.
    /// What is ours is no edge: the lock's own threshold over idle
    /// ([`Self::lockup`]), crossed without a stall, and the handbrake's hold
    /// ([`Self::hold_clutch`]) let go in the gear it began in.
    pub fn latch_clutch(&mut self, throttle: f32, driveline: f32, idle: f32) {
        if self.clutch_in() {
            self.hand_gear = None;
            self.clutched = true;
            return;
        }
        if self.phase == ShiftPhase::Held && !self.flag {
            self.hand_gear.get_or_insert(self.gear);
            return;
        }
        if self.phase == ShiftPhase::In && self.hand_gear == Some(self.gear) {
            return;
        }
        let stalled = throttle < STALL_THROTTLE && driveline <= idle + STALL_EPSILON;
        if self.phase != ShiftPhase::Engaged || stalled {
            self.hand_gear = None;
            self.clutched = false;
        }
    }

    /// How much of the engine reaches the wheels, once the launch clutch is
    /// taken into account as well as a shift.
    ///
    /// The retail gearbox does not hold the clutch shut at a standstill.
    /// `Drvtrn::Update` at `0x5A1400` is a four-state machine that writes the
    /// clutch to `[engine + 0x80]`, and only its **state 3** writes
    /// `0x3F800000`, a full 1.0. States 0 and 1 write `0x7D7D3C`, which is the
    /// zero constant, and state 2 writes the partial `0x7844D8`. A stopped car
    /// with nothing asked of it sits in the open states.
    ///
    /// This runtime had no such state: `clutch` was 1.0 whenever a shift was
    /// not in progress, so idle torque was multiplied by the first gear and
    /// the final drive and delivered to the driven wheels for ever. Several
    /// hundred newton metres at the contact patch is what made the car creep,
    /// and it is why [`WheelRotation::apply_stiction`] could never latch the
    /// **driven** wheels: their breakaway test saw that torque every step. Run
    /// 0029 shows it exactly, at a standstill: the front slip ratios read
    /// 0.000 and the rears read 1.4 to 2.9.
    ///
    /// Engagement comes back with throttle, and with road speed regardless of
    /// throttle, so the car can be pushed or rolled without the clutch
    /// staying open.
    ///
    /// `road_speed` is along the gear, negative for a car rolling against it
    /// (back in a forward gear, on in reverse), which closes nothing: with
    /// nothing asked the car rolls free, as the original's open states leave
    /// it. Item 87: the speed's size closed it, and a car rolling back in
    /// gear was coupled to its engine and driven back by its braking.
    pub fn engagement(self, road_speed: f32, throttle: f32) -> f32 {
        let moving = (road_speed / LAUNCH_SPEED).clamp(0.0, 1.0);
        let asked = (throttle.clamp(0.0, 1.0) / LAUNCH_THROTTLE).clamp(0.0, 1.0);
        self.clutch * moving.max(asked)
    }

    /// Starts a shift the way state 3 hands one to state 0: the engine's
    /// clutch factor drops to 0 at once and the travel starts running out.
    pub fn begin_shift(&mut self, target: usize) {
        if target == self.gear {
            return;
        }
        // The clutch is out already: the lever goes straight in (state 1
        // commits the target, `0x5A1400`).
        if self.phase == ShiftPhase::Held {
            self.gear = target;
            self.shift_target = target;
            return;
        }
        if self.is_shifting() {
            return;
        }
        self.shift_target = target;
        self.phase = ShiftPhase::Out;
        self.clutch = 0.0;
    }

    /// Advances the shift the way `Drvtrn::Update` (`0x5A1400`) walks its
    /// states: the travel out at `3 S` a second with the engine's clutch
    /// factor at 0.0 (state 0), the ratio changed once it is out (state 1),
    /// then the travel back in at `1.5 S` with the factor at 0.7 (`0x7844D8`,
    /// state 2), locking at 1.0 (state 3) only once the travel is full and
    /// `0x594ED0` finds the engine within [`LOCKUP_BAND`] of the driveline, or
    /// the gear is neutral. Meanwhile the slipping clutch carries
    /// [`Self::clutch_torque`].
    ///
    /// `engine` and `driveline` are the two speeds that test compares, in
    /// radians per second, the driveline's at the current gear and along it:
    /// negative for a car rolling against its gear.
    ///
    /// v53 put the new ratio in at the end of a fixed 0.35 s and snapped the
    /// engine onto it, which was an instant drop of two thousand rpm on every
    /// upshift; the engine's torque did not see the clutch either, so it flared
    /// towards the limiter while the clutch was out. The retail engine is
    /// pulled down by the slipping clutch instead, and the gearbox cannot
    /// decide another shift until it has locked, which is what stops the
    /// hunting of run 0029 without the snap.
    ///
    /// Returns whether the ratio changed on this step.
    pub fn update(
        &mut self,
        spec: &DrivelineSpec,
        dt: f32,
        engine: f32,
        driveline: f32,
        throttle: f32,
    ) -> bool {
        let speed = spec.shift_speed.max(0.01) * self.travel_factor();
        // `0x594E90`: stalled, the throttle under 0.3 with the driveline at
        // or under idle (and `0x7843EC`'s ten-thousandth).
        let stalled = throttle < STALL_THROTTLE && driveline <= spec.idle + STALL_EPSILON;
        if self.releasing {
            // State 1's update without the flag (`0x5A1400`): the engine's
            // factor 0, the target committed, and on to state 2 (drawing
            // afresh) unless stalled where it does not shift; stalled, the
            // launch clutch in `engagement` takes over (ours, as below).
            self.releasing = false;
            self.clutch = 0.0;
            let shifting = self.shift_target != self.gear;
            self.gear = self.shift_target;
            if shifting || !stalled {
                self.draw_offsets();
                return shifting;
            }
            self.phase = ShiftPhase::Engaged;
            self.clutch = 1.0;
            self.travel = 1.0;
            return shifting;
        }
        match self.phase {
            ShiftPhase::Engaged => {
                self.clutch = 1.0;
                self.travel = 1.0;
                false
            }
            ShiftPhase::Held => {
                // The engine's own torque in full, none of it through. The
                // player's hold keeps the travel out; the original's flag
                // keeps it where it was (N76 C01). Each update of state 1
                // that shifts or is not stalled draws the offsets afresh
                // (`0x5A1624`).
                self.clutch = 1.0;
                if !self.flag {
                    self.travel = 0.0;
                }
                if self.shift_target != self.gear || !stalled {
                    self.draw_offsets();
                }
                self.gear = self.shift_target;
                false
            }
            ShiftPhase::Out => {
                self.clutch = 0.0;
                self.travel -= TRAVEL_OUT_RATE * speed * dt;
                if self.travel > 0.0 {
                    return false;
                }
                // Out (`T+0x14` at or under 0): state 1 commits the ratio
                // and, shifting, draws the offsets afresh.
                self.travel = 0.0;
                self.gear = self.shift_target;
                self.phase = ShiftPhase::In;
                self.shift_waited = 0.0;
                self.clutch = CLUTCH_SHIFTING;
                self.draw_offsets();
                true
            }
            ShiftPhase::In => {
                self.clutch = CLUTCH_SHIFTING;
                self.travel = (self.travel + TRAVEL_IN_RATE * speed * dt).min(1.0);
                self.shift_waited += dt;
                // Stalled (`0x594E90`), the original drops back to its open
                // states; here the launch clutch in `engagement` takes over,
                // open with nothing asked (ours, N76 C02: the original's
                // state 0 has no counterpart in this runtime's launch).
                // Matched (`0x594ED0`): within the band, inclusive.
                let matched = (engine - driveline).abs() <= LOCKUP_BAND || self.gear == 1;
                let pegged = driveline > spec.limit + LOCKUP_BAND;
                // Ours, scaled so a slowed change is not cut short.
                let given_up =
                    self.shift_waited >= SHIFT_IN_LIMIT_SECONDS / self.travel_factor() && !pegged;
                if stalled || (self.travel >= 1.0 && matched) || given_up {
                    self.phase = ShiftPhase::Engaged;
                    self.shift_waited = 0.0;
                    self.clutch = 1.0;
                    self.travel = 1.0;
                }
                false
            }
        }
    }

    /// The slipping clutch, `0x594CB0` in states 0 and 2, in N m at the
    /// crankshaft: `stiffness x travel x clamp(engine - driveline, 300)`,
    /// the stiffness halved on a pass whose gap has flipped sign with both
    /// gaps over 2,000 rpm. The wheels take it through the ratios and the
    /// engine `reaction` times it (`0x594A30`); in neutral nothing, and
    /// engaged the engine's own torque goes through instead.
    ///
    /// Held to what would close the gap in one step of `dt` between an
    /// engine of `engine_inertia` taking `reaction` of it and a driveline of
    /// `driveline_inertia` at the crank (ours, `SHOPS2.md` 1.5 item 7): the
    /// original applies it once a 4.2 ms substep and stays stable through its
    /// tyres' re-sync; this runtime steps its engine once a frame.
    #[allow(clippy::too_many_arguments)]
    pub fn clutch_torque(
        &mut self,
        spec: &DrivelineSpec,
        engine: f32,
        driveline: f32,
        reaction: f32,
        engine_inertia: f32,
        driveline_inertia: f32,
        dt: f32,
    ) -> f32 {
        if !self.is_shifting() || self.gear == 1 || self.clutch_held() {
            return 0.0;
        }
        let gap = engine - driveline;
        let gap_rpm = -gap * RAD_S_TO_RPM;
        let mut stiffness = spec.clutch_stiffness;
        if self.gap_rpm != 0.0
            && gap_rpm * self.gap_rpm < 0.0
            && gap_rpm.abs() > CLUTCH_FLIP_RPM
            && self.gap_rpm.abs() > CLUTCH_FLIP_RPM
        {
            stiffness *= CLUTCH_FLIP_SCALE;
        }
        self.gap_rpm = gap_rpm;
        let torque = stiffness * self.travel * gap.clamp(-CLUTCH_GAP_LIMIT, CLUTCH_GAP_LIMIT);
        let closing =
            reaction.max(0.0) / engine_inertia.max(0.001) + 1.0 / driveline_inertia.max(0.001);
        let cap = gap.abs() / (dt.max(1e-4) * closing);
        torque.clamp(-cap, cap)
    }

    /// `DriveTrain::GetDrivenWheelSpeed`, `0x5945F0`. The engine speed the
    /// wheels are asking for, in radians per second.
    pub fn driven_wheel_speed(self, spec: &DrivelineSpec, wheels: &[WheelRotation; 4]) -> f32 {
        let mut speed = 0.0;
        if spec.rear_is_driven() {
            speed = (wheels[2].angular_velocity + wheels[3].angular_velocity)
                * 0.5
                * spec.final_drive_rear;
        }
        if spec.front_is_driven() {
            speed += (wheels[0].angular_velocity + wheels[1].angular_velocity)
                * 0.5
                * spec.final_drive_front;
            if spec.rear_is_driven() {
                speed *= 0.5;
            }
        }
        speed * spec.gear_ratio(self.gear)
    }

    /// Each wheel's coefficient in [`Self::driven_wheel_speed`] (`0x5945F0`):
    /// half its axle's final drive times the gear on a driven axle, halved
    /// again with both axles driven. The driveline's acceleration is the
    /// wheels' own times these (`0x594840`).
    pub fn speed_coefficients(self, spec: &DrivelineSpec) -> [f32; 4] {
        let ratio = spec.gear_ratio(self.gear);
        let both = spec.front_is_driven() && spec.rear_is_driven();
        let pair = if both { 0.25 } else { 0.5 };
        let mut coefficients = [0.0f32; 4];
        if spec.front_is_driven() {
            coefficients[0] = pair * spec.final_drive_front * ratio;
            coefficients[1] = coefficients[0];
        }
        if spec.rear_is_driven() {
            coefficients[2] = pair * spec.final_drive_rear * ratio;
            coefficients[3] = coefficients[2];
        }
        coefficients
    }

    /// State 3's weight (`0x594DA0`): the torque at the crank that holds the
    /// engine's acceleration to the driveline's is their difference over the
    /// engine's inverse inertia plus, for each driven axle, its share of the
    /// drive times half the square of its ratio over a wheel's inertia.
    /// With both axles driven the original's weight is twice what one pass
    /// needs; its five passes close the rest, and so do these.
    pub fn lock_weight(self, spec: &DrivelineSpec, engine_inertia: f32, wheel_inertia: f32) -> f32 {
        let ratio = spec.gear_ratio(self.gear);
        let wheel = wheel_inertia.max(1e-6);
        let mut weight = 1.0 / engine_inertia.max(1e-6);
        if spec.front_is_driven() {
            let gear = ratio * spec.final_drive_front;
            weight += (1.0 - spec.rear_bias) * 0.5 * gear * gear / wheel;
        }
        if spec.rear_is_driven() {
            let gear = ratio * spec.final_drive_rear;
            weight += spec.rear_bias * 0.5 * gear * gear / wheel;
        }
        weight
    }

    /// How engine torque is split across the four wheels, before the clutch.
    ///
    /// The multiplication by the final drive and the gear ratio is the same
    /// chain `0x5945F0` runs backwards, which is what makes the pair
    /// consistent: whatever ratio turns wheel speed into engine speed also
    /// turns engine torque into wheel torque. Across an axle it divides by
    /// [`differential_split`], which is where this used to hand each wheel
    /// exactly half whatever it was doing - an open differential, which lets
    /// the unloaded wheel in a corner take the axle's torque and spin.
    ///
    /// `grounded` is per wheel, in the same order as `wheels`.
    pub fn wheel_torques(
        self,
        spec: &DrivelineSpec,
        engine_torque: f32,
        wheels: &[WheelRotation; 4],
        grounded: [bool; 4],
    ) -> [f32; 4] {
        self.shaft_torques(spec, engine_torque * self.clutch, wheels, grounded)
    }

    /// [`Self::wheel_torques`] for a torque already at the clutch's output,
    /// the slipping clutch's (`0x594A30`'s split).
    pub fn shaft_torques(
        self,
        spec: &DrivelineSpec,
        crank_torque: f32,
        wheels: &[WheelRotation; 4],
        grounded: [bool; 4],
    ) -> [f32; 4] {
        let ratio = spec.gear_ratio(self.gear);
        let shaft = crank_torque * ratio;
        let mut torques = [0.0f32; 4];
        let front_share = if spec.front_is_driven() {
            1.0 - spec.rear_bias
        } else {
            0.0
        };
        let rear_share = if spec.rear_is_driven() {
            spec.rear_bias
        } else {
            0.0
        };
        let total = (front_share + rear_share).max(0.000_1);
        let front = shaft * (front_share / total) * spec.final_drive_front;
        let rear = shaft * (rear_share / total) * spec.final_drive_rear;
        for (axle, pair) in [(front, [0usize, 1usize]), (rear, [2usize, 3usize])] {
            let split = differential_split(
                wheels[pair[0]].angular_velocity,
                wheels[pair[1]].angular_velocity,
                grounded[pair[0]] && grounded[pair[1]],
            );
            torques[pair[0]] = axle * split[0];
            torques[pair[1]] = axle * split[1];
        }
        torques
    }
}

/// The engine, with a speed of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Engine {
    /// Radians per second. `Engine+0x14`.
    pub angular_velocity: f32,
    /// `Engine+0x88`.
    pub limiter_engaged: bool,
    /// The nitrous's factor times its stage's multiplier
    /// (`car_nitrous::Bottle::torque_boost`), 0 when not firing: `0x594300`
    /// adds [`DrivelineSpec::nitrous_at`] times it, at the throttle and
    /// clutch the curve sees.
    pub boost: f32,
    /// A drag's shift kick: `Engine+0x80` past 1 for half a second after a
    /// good change (`0x5A1400`, `drag_rules::kick`), multiplying the throttle
    /// and clutch the torque sees. 1 otherwise.
    pub kick: f32,
    /// `Engine+0x8C`, a drag's heat (`drag_rules`): -1 off.
    pub heat: f32,
    /// What the heat leaves of the curve's torque (`0x594300`,
    /// `drag_rules::heat_torque`): 1 below 0.6.
    pub heat_share: f32,
}

impl Engine {
    pub fn at_idle(spec: &DrivelineSpec) -> Self {
        Self {
            angular_velocity: spec.idle,
            limiter_engaged: false,
            boost: 0.0,
            kick: 1.0,
            heat: -1.0,
            heat_share: 1.0,
        }
    }

    pub fn rpm(self) -> f32 {
        self.angular_velocity * RAD_S_TO_RPM
    }

    /// `Engine::Update`, `0x5AA760`: clamp into the rev range and run the
    /// limiter's hysteresis on the rev (`0x5AA760..0x5AA81B`, N58): cut only
    /// once over 25 rpm short of the limit, released only at or under
    /// `limit x (1 - 0.0125)`. No countdown or race gate: the countdown's
    /// revs meet the same limiter.
    pub fn apply_limits(&mut self, spec: &DrivelineSpec) {
        self.angular_velocity = self.angular_velocity.clamp(spec.idle, spec.limit);
        let rpm = self.angular_velocity * RAD_S_TO_RPM;
        let limiter = spec.limit * RAD_S_TO_RPM;
        if self.limiter_engaged {
            if rpm <= limiter - LIMITER_RELEASE * limiter {
                self.limiter_engaged = false;
            }
        } else if rpm > limiter - LIMITER_SET_RPM {
            self.limiter_engaged = true;
        }
    }

    /// The engine's own torque, `0x594300`: the curve and the nitrous's
    /// table times `throttle x clutch`, less the braking table times
    /// `1 - throttle x clutch`, a negative result times 0.85 in gear or 0.65
    /// in neutral. With the limiter latched the throttle stops counting: no
    /// drive, twice the braking, and no 0.85 (`SHOPS2.md` 1.3). v60 took the
    /// braking at the throttle there too, so at full throttle on the limiter
    /// the engine braked with nothing.
    pub fn own_torque(
        self,
        spec: &DrivelineSpec,
        clutch: f32,
        throttle: f32,
        neutral: bool,
    ) -> f32 {
        if self.limiter_engaged {
            return -LIMITER_BRAKING * spec.braking_at(self.angular_velocity);
        }
        // A drag's kick takes the clutch factor past 1 (`0x5A1400`); the
        // braking's `1 - throttle x clutch` sees it too, as the original's.
        let engaged = throttle.clamp(0.0, 1.0) * clutch.clamp(0.0, 1.0) * self.kick;
        // The nitrous adds its own table times the factor and stage on top
        // of the curve's, at the same throttle and clutch; a drag's heat
        // takes its share of both.
        let net = (spec.torque_at(self.angular_velocity)
            + spec.nitrous_at(self.angular_velocity) * self.boost.max(0.0))
            * engaged
            * self.heat_share
            - spec.braking_at(self.angular_velocity) * (1.0 - engaged);
        if net < 0.0 {
            net * if neutral {
                BRAKING_IN_NEUTRAL
            } else {
                BRAKING_IN_GEAR
            }
        } else {
            net
        }
    }

    /// The engine while a shift runs (states 0 and 2): its own torque at the
    /// shift's clutch factor less `reaction`, the engine's share of the
    /// slipping clutch (`0x594A30`: `Engine+0x7C -= f x T`). Nothing else ties
    /// it to the wheels until the clutch locks.
    #[allow(clippy::too_many_arguments)]
    ///
    /// `first`, the car's class when the gear is first: the load softened by
    /// first gear's reaction (`0x5AA8E7`, [`first_gear_reaction_nm`]).
    pub fn slip(
        &mut self,
        spec: &DrivelineSpec,
        clutch: f32,
        reaction: f32,
        throttle: f32,
        neutral: bool,
        inertia: f32,
        first: Option<u8>,
        dt: f32,
    ) {
        let own = self.own_torque(spec, clutch, throttle, neutral);
        let load = match first {
            Some(class) => -first_gear_reaction_nm(own, -reaction, 2, class),
            None => reaction,
        };
        self.angular_velocity += (own - load) / inertia.max(0.001) * dt;
        self.apply_limits(spec);
    }

    /// Torque delivered this step, after the throttle and the limiter.
    pub fn output_torque(self, spec: &DrivelineSpec, throttle: f32) -> f32 {
        if self.limiter_engaged {
            return 0.0;
        }
        spec.torque_at(self.angular_velocity) * throttle.clamp(0.0, 1.0)
    }

    /// Advances the engine against the driveline and returns the torque that
    /// actually reaches it.
    ///
    /// The engine is not slaved to the wheels. It carries its own speed, and
    /// what couples the two is a torque that grows with the difference
    /// between them:
    ///
    /// ```text
    /// T_c = coupling * clutch * (omega_engine - omega_demanded)
    /// I_e * d(omega_engine)/dt = T_e - T_c
    /// ```
    ///
    /// That is a fluid coupling with a lock-up clutch over the top of it, and
    /// NFSU2 needs both. Its `DriveTrain` has an automatic's shift state
    /// machine and no clutch pedal, so something has to let the engine rev
    /// while the wheels are held; a rigid connection cannot, because with the
    /// wheels at zero a locked engine is at idle by definition. But a coupling
    /// that slips freely cannot be right either, and the retail code says so:
    /// `0x594ED0` tests whether the two speeds are within [`LOCKUP_BAND`] of
    /// each other, which is only a question worth asking if they are normally
    /// locked together.
    ///
    /// So: below idle on the driveline side the converter is fluid and the
    /// engine climbs to [`STALL_SPEED_RPM`] against a held car, which is the
    /// brake-torque case. Above it the lock-up clutch takes over and the
    /// engine tracks the driveline inside the band. v39 had only the fluid
    /// half, which left the engine several hundred rad/s above the driveline
    /// at all times, so it hit the upshift point regardless of road speed and
    /// walked the gearbox to top gear at walking pace.
    ///
    /// Nothing here writes a wheel's speed. The returned torque goes to the
    /// wheels through [`DriveTrain::wheel_torques`], and what they do with it
    /// is the tyre's business.
    ///
    /// **The engine's own torque is `0x594300`'s**, [`Self::own_torque`]. So
    /// with the clutch out the engine makes no power and brakes fully, and the
    /// revs fall rather than flare.
    #[allow(clippy::too_many_arguments)]
    pub fn drive(
        &mut self,
        spec: &DrivelineSpec,
        demanded: f32,
        clutch: f32,
        throttle: f32,
        neutral: bool,
        inertia: f32,
        dt: f32,
    ) -> f32 {
        self.drive_in(spec, demanded, clutch, throttle, neutral, inertia, None, dt)
    }

    /// [`Self::drive`] with `first`, the car's class when the gear is first:
    /// the converter's fluid load, the slipping clutch's reaction in the
    /// original's place (ours), softened by first gear's reaction
    /// (`0x5AA8E7`) in the engine's own acceleration only; what reaches the
    /// wheels is unchanged, as the original's tail changes only `E+0x7C`.
    #[allow(clippy::too_many_arguments)]
    pub fn drive_in(
        &mut self,
        spec: &DrivelineSpec,
        demanded: f32,
        clutch: f32,
        throttle: f32,
        neutral: bool,
        inertia: f32,
        first: Option<u8>,
        dt: f32,
    ) -> f32 {
        let clutch = clutch.clamp(0.0, 1.0);
        let net = self.own_torque(spec, clutch, throttle, neutral);
        let (output, drag) = if net >= 0.0 { (net, 0.0) } else { (0.0, -net) };
        // The speed's size: a car rolling against its gear reaches here only
        // with the clutch asked for (`DriveTrain::engagement`, item 87), and
        // the runtime's own tyre model jitters its driven wheels across zero.
        let demanded = demanded.abs();

        // How much of the connection is the lock-up clutch. Nothing below an
        // idling driveline, everything above half again, which keeps the
        // stall case fluid and everything past a crawl locked.
        let lockup = ((demanded - spec.idle) / (spec.idle * 0.5)).clamp(0.0, 1.0) * clutch;

        // The fluid half. Capacity falls away as the two speeds approach, so a
        // held driveline carries a lot and a matched one carries nothing,
        // which is what gives a stall speed instead of a stall.
        let ratio = if self.angular_velocity > 1.0 {
            (demanded / self.angular_velocity).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let fluid_share = 1.0 - lockup;
        let fluid = spec.converter_capacity()
            * (1.0 - ratio * ratio)
            * self.angular_velocity
            * self.angular_velocity
            * clutch;

        if lockup > 0.0 {
            let pull = (LOCKUP_RATE * lockup * dt).clamp(0.0, 1.0);
            self.angular_velocity += (demanded.max(spec.idle) - self.angular_velocity) * pull;
        }
        let load = match first {
            Some(class) => -first_gear_reaction_nm(net, -(fluid * fluid_share), 2, class),
            None => fluid * fluid_share,
        };
        self.angular_velocity += (output - load - drag) / inertia.max(0.001) * dt;
        self.apply_limits(spec);

        // Locked, the engine's output passes straight through. Slipping, what
        // the fluid carries arrives multiplied, by the most at stall and by
        // nothing once the speeds have met.
        let multiplication = 1.0 + (STALL_TORQUE_MULTIPLICATION - 1.0) * (1.0 - ratio);
        output * lockup + fluid * fluid_share * multiplication - drag * clutch
    }
}

#[cfg(test)]
mod turbo_tests {
    use super::*;

    fn bundle() -> Option<Vec<u8>> {
        std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()
    }

    /// The turbo cars carry a curve and the others none: the 240SX's is
    /// zero, the RX-7's lifts its peak by about half.
    #[test]
    fn the_turbo_cars_carry_their_curve() {
        let Some(globalb) = bundle() else {
            return;
        };
        let zero = find_turbo_curve(&globalb, "240SX").expect("240SX record");
        assert!(zero.iter().all(|value| *value == 0.0), "{zero:?}");
        for car in [
            "GOLF",
            "ECLIPSE",
            "3000GT",
            "SKYLINE",
            "LANCEREVO8",
            "RX7",
            "IMPREZAWRX",
        ] {
            let turbo = find_turbo_curve(&globalb, car).expect("record");
            assert!(turbo.iter().any(|value| *value > 1.0), "{car} {turbo:?}");
        }
        let rx7 = find_turbo_curve(&globalb, "RX7").unwrap();
        let peak = rx7.iter().copied().fold(0.0f32, f32::max);
        assert!(peak > 50.0, "RX-7 turbo peak {peak} N m");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> DrivelineSpec {
        // A 240SX-shaped rear-drive car: idle 800 rpm, limit 7000 rpm.
        DrivelineSpec {
            idle: 800.0 / RAD_S_TO_RPM,
            limit: 7000.0 / RAD_S_TO_RPM,
            torque_curve: [
                180.0, 210.0, 240.0, 265.0, 280.0, 275.0, 260.0, 235.0, 200.0,
            ],
            engine_braking: [120.0, 160.0, 120.0],
            redline: 6500.0 / RAD_S_TO_RPM,
            final_drive_front: 0.0,
            final_drive_rear: 3.9,
            rear_bias: 0.8,
            gear_ratios: vec![-3.2, 0.0, 3.3, 2.1, 1.5, 1.0, 0.8],
            wheel_inertia: [1.2; 4],
            wheel_radius: [0.32; 4],
            clutch_stiffness: DEFAULT_CLUTCH_STIFFNESS,
            shift_speed: DEFAULT_SHIFT_SPEED,
            launch: 0.8,
            shift_up: Vec::new(),
            shift_down: Vec::new(),
        }
        .with_shift_map()
    }

    /// The nitrous's own table, as `SHOPS2.md` 2.7 works it for the 240SX
    /// at stage 1 (factor 0.5): 150 N m at idle, 500 at 7/8 of the way to
    /// the redline, 350 from the redline up; the car's curve plays no part.
    #[test]
    fn the_nitrous_torque_is_its_own_table() {
        let spec = spec();
        let at = |rpm: f32| spec.nitrous_at(rpm / RAD_S_TO_RPM) * 0.5;
        assert!((at(800.0) - 150.0).abs() < 0.5);
        assert!((at(800.0 + 5700.0 * 7.0 / 8.0) - 500.0).abs() < 0.5);
        assert!((at(6500.0) - 350.0).abs() < 0.5);
        assert!((at(7000.0) - 350.0).abs() < 0.5);
        // Through the engine: full throttle, clutch in, the net torque grows
        // by exactly the table times the boost.
        let rpm = 3650.0 / RAD_S_TO_RPM;
        let run = |boost: f32| {
            let mut engine = Engine {
                angular_velocity: rpm,
                boost,
                ..Engine::at_idle(&spec)
            };
            engine.drive(&spec, rpm, 1.0, 1.0, false, 1.0e6, 1.0 / 120.0)
        };
        let gain = run(0.5) - run(0.0);
        assert!(
            (gain - spec.nitrous_at(rpm) * 0.5).abs() < 1.0,
            "gain {gain} against {}",
            spec.nitrous_at(rpm) * 0.5
        );
        assert!((spec.nitrous_at(rpm) * 0.5 - 275.0).abs() < 1.0);
    }

    /// Run 0029 at a standstill reads front slip 0.000 and rear slip 1.4 to
    /// 2.9: the driven wheels never latched. The clutch was shut, so idle
    /// torque through first gear and the final drive reached them every step
    /// and broke the stiction latch open again. With the launch clutch the
    /// engine is disconnected and nothing is asked of the wheel.
    #[test]
    fn a_stopped_car_with_no_throttle_sends_nothing_to_the_wheels() {
        let drive_train = DriveTrain::new(2);
        assert_eq!(
            drive_train.clutch, 1.0,
            "not shifting, so the shift clutch is in"
        );
        assert_eq!(
            drive_train.engagement(0.0, 0.0),
            0.0,
            "a stopped car at idle must not be driving its wheels"
        );
    }

    /// And the latch it makes possible: with nothing asked of it, a wheel at
    /// a standstill goes to exactly zero and stays there.
    #[test]
    fn the_driven_wheel_latches_once_the_clutch_is_open() {
        let drive_train = DriveTrain::new(2);
        let mut wheel = WheelRotation {
            angular_velocity: 0.05,
            ..Default::default()
        };
        let torque = 320.0 * drive_train.engagement(0.0, 0.0);
        for _ in 0..8 {
            wheel.apply_stiction(0.0, torque, 0.32);
        }
        assert!(wheel.locked, "the driven wheel never latched");
        assert_eq!(wheel.angular_velocity, 0.0, "and it is not exactly zero");
    }

    /// A blip still has to pull away. The launch clutch must not turn into a
    /// car that will not move.
    #[test]
    fn throttle_reconnects_the_clutch_at_a_standstill() {
        let drive_train = DriveTrain::new(2);
        assert_eq!(drive_train.engagement(0.0, 1.0), 1.0);
        assert!(drive_train.engagement(0.0, 0.15) > 0.5);
        // And so does rolling, with the throttle shut, so the car can be
        // pushed or coast without the clutch hanging open.
        assert_eq!(drive_train.engagement(5.0, 0.0), 1.0);
        // Rolling against the gear closes nothing with nothing asked (item
        // 87); the throttle still does.
        assert_eq!(drive_train.engagement(-5.0, 0.0), 0.0);
        assert_eq!(drive_train.engagement(-5.0, 1.0), 1.0);
    }

    /// A shift in progress still overrides the launch clutch, or a mid-shift
    /// car would re-engage the moment it was moving.
    #[test]
    fn a_shift_still_opens_the_clutch_at_speed() {
        let mut drive_train = DriveTrain::new(2);
        drive_train.begin_shift(3);
        let spec = spec();
        let _ = drive_train.update(&spec, spec.clutch_out_seconds() * 0.5, 300.0, 300.0, 1.0);
        assert_eq!(drive_train.clutch, 0.0, "mid-shift the clutch is out");
        assert_eq!(drive_train.engagement(30.0, 1.0), 0.0);
    }

    /// `update` says on which step the ratio changed, once per shift.
    #[test]
    fn update_reports_the_step_the_ratio_changes() {
        let spec = spec();
        let mut drive_train = DriveTrain::new(2);
        drive_train.begin_shift(3);
        let mut engaged = 0usize;
        let dt = 1.0 / 60.0;
        for _ in 0..40 {
            if drive_train.update(&spec, dt, 300.0, 300.0, 1.0) {
                engaged += 1;
            }
        }
        assert_eq!(engaged, 1, "the gear engaged {engaged} times");
        assert_eq!(drive_train.gear, 3);
        assert!(!drive_train.is_shifting());
    }

    /// The gear hunting in run 0029. An upshift that completes must not be
    /// able to re-fire off the engine speed the previous gear left behind.
    ///
    /// Before the resync the sequence was: the gearbox reaches the redline in
    /// gear N, shifts, and on the step the shift completes the gear is N+1
    /// while the engine still reads the redline, so `wants_upshift` is true
    /// again immediately. That is the `1 -> 3` and `2 -> 4` in the log.
    #[test]
    fn an_upshift_does_not_immediately_ask_for_another() {
        let spec = spec();
        let redline = spec.redline;
        let gear = 2usize;

        // The lowest the per-shift draws can put the upshift point.
        let lowest = [OFFSET_LOW_RPM; 3];

        // The stale reading the old order handed the gearbox.
        assert!(
            spec.wants_upshift(redline, gear + 1, [0.0; 3]),
            "the pre-fix case has to actually be a double upshift, or this proves nothing"
        );

        // What the engine is really turning once the new gear is engaged.
        let landed = spec.speed_after_shift(redline, gear, gear + 1);
        let synced = spec.synchronous_speed(landed);
        assert!(
            !spec.wants_upshift(synced, gear + 1, lowest),
            "gear {} still wants to change up at {:.0} rpm",
            gear + 1,
            synced * RAD_S_TO_RPM
        );
        for throttle in [0.0, 1.0] {
            assert!(
                !spec.wants_downshift(synced, gear + 1, lowest, throttle),
                "and it must not want to change straight back down either"
            );
        }
    }

    /// The same for a downshift, which is the half that walked the gearbox
    /// from third to first at 81 km/h.
    #[test]
    fn a_downshift_does_not_immediately_ask_for_another() {
        let spec = spec();
        let native = spec.native();
        for offsets in [[OFFSET_LOW_RPM; 3], [OFFSET_HIGH_RPM; 3]] {
            for gear in 3..spec.gear_ratios.len() - 1 {
                // Where `0x5AA960` lets it go: at the lower of its two points.
                let (a, b) = native.down_points(gear, 1.0, offsets, native.redline);
                let at = (a.min(b as f32) - 0.01) / RAD_S_TO_RPM;
                assert!(spec.wants_downshift(at, gear, offsets, 1.0));
                let landed = spec.speed_after_shift(at, gear, gear - 1);
                let synced = spec.synchronous_speed(landed);
                for throttle in [0.0, 1.0] {
                    assert!(
                        !spec.wants_downshift(synced, gear - 1, offsets, throttle),
                        "dropping out of {gear} at {:.0} rpm lands at {:.0} and asks to drop again",
                        at * RAD_S_TO_RPM,
                        synced * RAD_S_TO_RPM
                    );
                }
            }
        }
    }

    /// The synchronous speed is the driveline's, held inside the engine's own
    /// range: a wheel spinning far past the limiter must not be able to put
    /// the engine there.
    #[test]
    fn the_synchronous_speed_stays_inside_the_engine_range() {
        let spec = spec();
        assert_eq!(spec.synchronous_speed(0.0), spec.idle);
        assert_eq!(spec.synchronous_speed(spec.limit * 4.0), spec.limit);
        let middle = (spec.idle + spec.limit) * 0.5;
        assert_eq!(spec.synchronous_speed(middle), middle);
    }

    /// The failure this module exists to fix. A stationary car with the
    /// throttle down must be able to spin its driven wheels, which means the
    /// wheel's angular acceleration has to be positive while the road speed is
    /// zero. Under the old kinematic readout this was not expressible: RPM was
    /// a function of road speed, so a stopped car was always at idle.
    #[test]
    fn a_stationary_car_can_spin_its_driven_wheels() {
        let spec = spec();
        let mut wheel = WheelRotation::default();
        let mut spun = 0.0f32;
        // Torque the tyre cannot transmit: the road force is capped by grip.
        let drive_torque = 900.0;
        let road_force_limit = 300.0;
        for _ in 0..120 {
            let acceleration = wheel.angular_acceleration(
                drive_torque,
                road_force_limit,
                spec.wheel_radius[2],
                spec.wheel_inertia[2],
                1.0,
            );
            wheel.integrate(acceleration, 1.0 / 120.0);
            spun = wheel.angular_velocity;
        }
        assert!(
            spun > 10.0,
            "the wheel should be spinning after a second of surplus torque, got {spun} rad/s"
        );
        assert!(
            wheel.slip_ratio(0.0, spec.wheel_radius[2]) > 1.0,
            "a wheel turning against a stationary car is pure slip"
        );
    }

    /// And the wheel must come back when the surplus goes away, otherwise a
    /// burnout would never end.
    #[test]
    fn a_spinning_wheel_settles_back_onto_the_road() {
        let spec = spec();
        let mut wheel = WheelRotation {
            angular_velocity: 120.0,
            ..WheelRotation::default()
        };
        for _ in 0..600 {
            // No drive torque, and the tyre is now pulling the wheel back.
            let acceleration = wheel.angular_acceleration(
                0.0,
                200.0,
                spec.wheel_radius[2],
                spec.wheel_inertia[2],
                1.0,
            );
            wheel.integrate(acceleration, 1.0 / 120.0);
            if wheel.angular_velocity <= 0.0 {
                break;
            }
        }
        assert!(
            wheel.angular_velocity <= 0.0,
            "braking torque must be able to stop a spinning wheel, left at {}",
            wheel.angular_velocity
        );
    }

    /// Stiction: a locked wheel does not accelerate however much torque is
    /// applied, which is `[wheel+0x10c]` gating the derivative in `0x59D350`.
    #[test]
    fn a_locked_wheel_ignores_torque() {
        let mut wheel = WheelRotation {
            locked: true,
            ..WheelRotation::default()
        };
        let acceleration = wheel.angular_acceleration(5000.0, 0.0, 0.32, 1.2, 1.0);
        assert_eq!(acceleration, 0.0);
        wheel.integrate(1000.0, 1.0);
        assert_eq!(wheel.angular_velocity, 0.0);
    }

    /// `0x5945F0`, both axles and the all-wheel average. A rear-drive car must
    /// not read its front wheels at all, which is what lets the front wheels
    /// be stopped by a kerb without the engine noticing.
    ///
    /// The thresholds matter more than they look. `0.001` and `0.999` mean a
    /// `rear_bias` of 0.8 has **both** axles live, at 80/20, not a rear-drive
    /// car; only a bias at the very ends switches an axle off entirely. The
    /// 0.2/0.8 test in the car constructor at `0x5B6024` picks a separate
    /// drive-type descriptor and does not make the split binary.
    #[test]
    fn engine_speed_is_read_from_the_driven_axles() {
        let mut spec = spec();
        let train = DriveTrain::new(2);
        let mut wheels = [WheelRotation::default(); 4];
        wheels[2].angular_velocity = 100.0;
        wheels[3].angular_velocity = 100.0;

        // Pure rear drive: the front axle is switched off and its wheels are
        // not read at all, which is what lets a kerbed front wheel be
        // invisible to the engine.
        spec.rear_bias = 1.0;
        let driven = train.driven_wheel_speed(&spec, &wheels);
        assert!((driven - 100.0 * 3.9 * 3.3).abs() < 0.01, "got {driven}");
        wheels[0].angular_velocity = 999.0;
        wheels[1].angular_velocity = 999.0;
        assert!(
            (train.driven_wheel_speed(&spec, &wheels) - driven).abs() < 0.01,
            "a stopped or spinning front wheel must not reach a rear-drive engine"
        );

        // Pure front drive reads the other pair, and only that pair.
        let mut front = spec.clone();
        front.rear_bias = 0.0;
        front.final_drive_front = 4.1;
        wheels[0].angular_velocity = 50.0;
        wheels[1].angular_velocity = 50.0;
        let driven_front = train.driven_wheel_speed(&front, &wheels);
        assert!(
            (driven_front - 50.0 * 4.1 * 3.3).abs() < 0.01,
            "got {driven_front}"
        );

        // Anything in between averages the two axles, which is the `* 0.5`
        // the retail function applies only when both are live. A 0.8 bias is
        // in between.
        let mut split = spec.clone();
        split.rear_bias = 0.8;
        split.final_drive_front = 3.9;
        let expected = ((100.0 * 3.9) + (50.0 * 3.9)) * 0.5 * 3.3;
        assert!(
            (train.driven_wheel_speed(&split, &wheels) - expected).abs() < 0.01,
            "a 0.8 bias still reads both axles"
        );
    }

    /// The torque split has to be the inverse of the speed read, or the car
    /// gains or loses energy in the gearbox.
    #[test]
    fn the_torque_split_matches_the_speed_read() {
        let mut spec = spec();
        spec.rear_bias = 1.0;
        let train = DriveTrain::new(2);
        let rolling = [WheelRotation {
            angular_velocity: 60.0,
            ..WheelRotation::default()
        }; 4];
        let grounded = [true; 4];
        let torques = train.wheel_torques(&spec, 100.0, &rolling, grounded);
        assert_eq!(
            torques[0], 0.0,
            "a pure rear-drive car drives no front wheel"
        );
        assert_eq!(torques[1], 0.0);
        assert!(torques[2] > 0.0 && (torques[2] - torques[3]).abs() < 0.001);
        let total = torques[2] + torques[3];
        assert!(
            (total - 100.0 * 3.3 * 3.9).abs() < 0.01,
            "shaft torque should arrive whole at the only driven axle, got {total}"
        );

        // And a genuine split sends the bias to the rear and the rest forward.
        spec.rear_bias = 0.8;
        spec.final_drive_front = 3.9;
        let torques = train.wheel_torques(&spec, 100.0, &rolling, grounded);
        let front = torques[0] + torques[1];
        let rear = torques[2] + torques[3];
        assert!(
            (rear / (front + rear) - 0.8).abs() < 0.001,
            "0.8 of the torque belongs to the rear, got {rear} against {front}"
        );
    }

    /// State 3's coupling (`0x594DA0`): the coefficients read the
    /// driveline's speed as `0x5945F0` does, and on one driven axle the
    /// constraint torque found with the weight holds the engine's
    /// acceleration to the driveline's in one pass.
    #[test]
    fn the_lock_holds_the_engine_to_the_driveline() {
        let mut spec = spec();
        spec.rear_bias = 1.0;
        let train = DriveTrain::new(3);
        let wheels: [WheelRotation; 4] = std::array::from_fn(|index| WheelRotation {
            angular_velocity: 50.0 + index as f32 * 3.0,
            ..WheelRotation::default()
        });
        let coefficients = train.speed_coefficients(&spec);
        let read: f32 = (0..4)
            .map(|index| coefficients[index] * wheels[index].angular_velocity)
            .sum();
        assert!((read - train.driven_wheel_speed(&spec, &wheels)).abs() < 1e-3);

        let (engine_inertia, wheel_inertia) = (0.25, 10.0);
        let weight = train.lock_weight(&spec, engine_inertia, wheel_inertia);
        // The engine free of the wheels, 400 N m on it; the driven wheels
        // pushed back by 900 and 1,100 N m of road.
        let alpha_engine = 400.0 / engine_inertia;
        let road = [0.0, 0.0, -900.0, -1100.0];
        let alpha_drive: f32 = (0..4)
            .map(|index| coefficients[index] * road[index] / wheel_inertia)
            .sum();
        let torque = (alpha_engine - alpha_drive) / weight;
        let shares = train.shaft_torques(&spec, torque, &wheels, [true; 4]);
        let engine_after = (400.0 - torque) / engine_inertia;
        let drive_after: f32 = (0..4)
            .map(|index| coefficients[index] * (road[index] + shares[index]) / wheel_inertia)
            .sum();
        assert!(
            (engine_after - drive_after).abs() < 1e-2 * engine_after.abs().max(1.0),
            "engine {engine_after} against the driveline's {drive_after}"
        );
    }

    /// The differential from `0x594A30`. Matched wheels share equally, a
    /// corner's small difference is shared by speed, and a wheel running away
    /// is cut to 17.5% - the unloaded inside wheel that an open differential
    /// let spin.
    #[test]
    fn the_differential_limits_a_wheel_that_runs_away() {
        let equal = differential_split(50.0, 50.0, true);
        assert!((equal[0] - 0.5).abs() < 1e-6 && (equal[1] - 0.5).abs() < 1e-6);

        // A corner: the outside wheel turns 10% faster and takes a little more.
        let corner = differential_split(50.0, 55.0, true);
        assert!(corner[1] > 0.5 && corner[1] < 0.65, "{corner:?}");

        // The inside wheel lit up at twice the outside one's speed.
        let spinning = differential_split(50.0, 100.0, true);
        assert!((spinning[1] - 0.175).abs() < 1e-6, "{spinning:?}");
        assert!((spinning[0] - 0.825).abs() < 1e-6, "{spinning:?}");
        let mirrored = differential_split(100.0, 50.0, true);
        assert!((mirrored[0] - 0.175).abs() < 1e-6, "{mirrored:?}");

        // With a wheel in the air the band closes and any difference cuts.
        let lifted = differential_split(50.0, 51.0, false);
        assert!((lifted[1] - 0.175).abs() < 1e-6, "{lifted:?}");

        // Stopped, or reversing, still sums to one and stays in range.
        for (a, b, both) in [(0.0, 0.0, true), (-40.0, -44.0, true), (-3.0, 5.0, false)] {
            let split = differential_split(a, b, both);
            assert!(
                (split[0] + split[1] - 1.0).abs() < 1e-6,
                "{a} {b}: {split:?}"
            );
            assert!(split.iter().all(|share| (0.0..=1.0).contains(share)));
        }
    }

    /// The driven pair, through `wheel_torques`: the spinning wheel gets the
    /// smaller share and the axle's total is unchanged.
    #[test]
    fn a_spinning_wheel_gets_the_small_share_of_the_axle() {
        let mut spec = spec();
        spec.rear_bias = 1.0;
        let train = DriveTrain::new(2);
        let mut wheels = [WheelRotation {
            angular_velocity: 40.0,
            ..WheelRotation::default()
        }; 4];
        wheels[3].angular_velocity = 90.0;
        let torques = train.wheel_torques(&spec, 100.0, &wheels, [true; 4]);
        assert!(torques[3] < torques[2] * 0.25, "{torques:?}");
        let total = torques[2] + torques[3];
        assert!((total - 100.0 * 3.3 * 3.9).abs() < 0.01, "{total}");
    }

    /// `ChangeGear`'s wheel test: all four down and none spinning at 4 m/s or
    /// more. A locked wheel under the brake is negative slip and does not
    /// hold the gear.
    #[test]
    fn an_upshift_waits_for_all_four_wheels_to_grip() {
        let grip = [0.3, -0.2, 1.1, 0.9];
        assert!(upshift_allowed([true; 4], grip));
        let mut spinning = grip;
        spinning[3] = 4.0;
        assert!(!upshift_allowed([true; 4], spinning), "a spinning rear");
        let mut airborne = [true; 4];
        airborne[0] = false;
        assert!(!upshift_allowed(airborne, grip), "a wheel in the air");
        let mut locked = grip;
        locked[1] = -9.0;
        assert!(upshift_allowed([true; 4], locked), "a locked front");
    }

    /// The three draws (`0x594710`, N76 G05) start at zero, are made again
    /// when a shift's clutch is out (state 1), stay inside `[-100, 0]` rpm,
    /// actually move, so the car changes up anywhere from 6,300 to 6,400
    /// rather than at one rev, and are independent of each other.
    #[test]
    fn the_shift_offsets_are_redrawn_inside_their_band() {
        let spec = spec();
        let mut train = DriveTrain::new(2);
        assert_eq!(train.offsets, [0.0; 3]);
        let mut seen = Vec::new();
        for target in [3usize, 2].iter().cycle().take(40) {
            train.begin_shift(*target);
            assert_eq!(train.phase, ShiftPhase::Out);
            let before = train.offsets;
            while train.phase == ShiftPhase::Out {
                train.update(&spec, 0.01, 300.0, 300.0, 1.0);
            }
            assert_ne!(train.offsets, before, "state 1 draws afresh");
            for rpm in train.offsets {
                assert!((OFFSET_LOW_RPM..=OFFSET_HIGH_RPM).contains(&rpm), "{rpm}");
            }
            seen.push(train.offsets);
            train.phase = ShiftPhase::Engaged;
        }
        for slot in 0..3 {
            let low = seen.iter().map(|o| o[slot]).fold(f32::INFINITY, f32::min);
            let high = seen
                .iter()
                .map(|o| o[slot])
                .fold(f32::NEG_INFINITY, f32::max);
            assert!(high - low > 50.0, "draw {slot} barely moved: {low}..{high}");
        }
        assert!(seen.iter().any(|o| o[0] != o[1] && o[1] != o[2]));
    }

    /// Item 75, `0x5ABBF0`'s floor: 0.15 or less is nothing, and over it a
    /// forward gear under 3,000 rpm takes at least a half; neutral, reverse
    /// and higher revs take the pedal as it is.
    #[test]
    fn a_light_throttle_pulls_away_at_half() {
        assert_eq!(engine_throttle(0.15, true, 900.0), 0.0);
        assert_eq!(engine_throttle(0.2, true, 900.0), 0.5);
        assert_eq!(engine_throttle(0.7, true, 900.0), 0.7);
        assert_eq!(engine_throttle(0.2, true, 3_000.0), 0.2);
        assert_eq!(engine_throttle(0.2, false, 900.0), 0.2);
        assert_eq!(engine_throttle(0.1, false, 900.0), 0.0);
    }

    /// Item 75, the shift's times from the record's shift speed (`SHOPS2.md`
    /// 1.2): out in `1 / 3S` and in at the least `1 / 1.5S`, 0.167 and 0.333
    /// s at the 240SX's 2.0, 0.042 and 0.083 s at 8.
    #[test]
    fn the_shift_takes_the_records_times() {
        for (speed, out, least_in) in [(2.0f32, 0.167f32, 0.333f32), (8.0, 0.042, 0.083)] {
            let mut spec = spec();
            spec.shift_speed = speed;
            assert!((spec.clutch_out_seconds() - out).abs() < 0.001);
            assert!((spec.clutch_in_seconds() - least_in).abs() < 0.001);
            let dt = 0.001;
            let mut train = DriveTrain::new(2);
            train.begin_shift(3);
            let (mut now, mut changed, mut locked) = (0.0f32, None, None);
            for _ in 0..2000 {
                now += dt;
                if train.update(&spec, dt, 300.0, 300.0, 1.0) {
                    changed = Some(now);
                }
                if changed.is_some() && locked.is_none() && !train.is_shifting() {
                    locked = Some(now);
                }
            }
            let changed = changed.expect("the ratio changed");
            let locked = locked.expect("the clutch locked");
            assert!(
                (changed - out).abs() < 0.002,
                "out in {changed} s at S {speed}"
            );
            assert!(
                (locked - changed - least_in).abs() < 0.002,
                "in over {} s at S {speed}",
                locked - changed
            );
        }
    }

    /// Item 75, `0x594300` on the limiter: no drive whatever the throttle,
    /// twice the braking table and no 0.85, so -240 N m at 7,000 rpm on the
    /// 240SX, where v60 braked with nothing at full throttle. It latches 25
    /// rpm short of the limit (`0x7A18DC`).
    #[test]
    fn the_limiter_brakes_twice_at_any_throttle() {
        let spec = spec();
        let mut engine = Engine::at_idle(&spec);
        engine.angular_velocity = spec.limit;
        engine.apply_limits(&spec);
        assert!(engine.limiter_engaged);
        for throttle in [0.0, 0.5, 1.0] {
            let torque = engine.own_torque(&spec, 1.0, throttle, false);
            assert!((torque + 240.0).abs() < 1e-3, "{torque} at {throttle}");
        }
        let at = |rpm: f32| {
            let mut engine = Engine::at_idle(&spec);
            engine.angular_velocity = rpm / RAD_S_TO_RPM;
            engine.apply_limits(&spec);
            engine.limiter_engaged
        };
        assert!(at(6_980.0) && !at(6_970.0));
    }

    /// Item 75, the slipping clutch (`0x594CB0`): 40 N m per rad/s times the
    /// travel times the gap held to 300 rad/s, halved on a flip of more than
    /// 2,000 rpm each side, never more than would close the gap in one step,
    /// and nothing engaged or in neutral.
    #[test]
    fn the_slipping_clutch_carries_the_gap() {
        let spec = spec();
        let dt = 1.0 / 120.0;
        let mut train = DriveTrain::new(3);
        train.begin_shift(4);
        train.travel = 0.5;
        // Inertias too large for the cap to matter: 40 x 0.5 x 100.
        let torque = train.clutch_torque(&spec, 500.0, 400.0, 1.0, 1e6, 1e6, dt);
        assert!((torque - 2_000.0).abs() < 1e-2, "{torque}");
        let held = train.clutch_torque(&spec, 800.0, 100.0, 1.0, 1e6, 1e6, dt);
        assert!((held - 6_000.0).abs() < 1e-2, "{held}");
        // From 6,685 rpm one way to 2,865 the other: halved.
        let flipped = train.clutch_torque(&spec, 100.0, 400.0, 1.0, 1e6, 1e6, dt);
        assert!((flipped + 3_000.0).abs() < 1e-2, "{flipped}");
        // An engine of 0.25 kg m2 taking it whole against a driveline of 0.4
        // at the crank: 100 rad/s closed in one step and no more.
        train.travel = 1.0;
        let capped = train.clutch_torque(&spec, 500.0, 400.0, 1.0, 0.25, 0.4, dt);
        let cap = 100.0 / (dt * (1.0 / 0.25 + 1.0 / 0.4));
        assert!((capped - cap).abs() < 1e-2, "{capped} against {cap}");
        let mut engaged = DriveTrain::new(3);
        assert_eq!(
            engaged.clutch_torque(&spec, 500.0, 400.0, 1.0, 1e6, 1e6, dt),
            0.0
        );
        let mut neutral = DriveTrain::new(2);
        neutral.begin_shift(1);
        let _ = neutral.update(&spec, 1.0, 500.0, 0.0, 1.0);
        assert_eq!(neutral.gear, 1);
        assert_eq!(
            neutral.clutch_torque(&spec, 500.0, 0.0, 1.0, 1e6, 1e6, dt),
            0.0
        );
    }

    /// The rev limiter, with the hysteresis from `0x5AA7C2`/`0x5AA807`. It has
    /// to let go again, or the engine dies at the limit.
    #[test]
    fn the_limiter_engages_at_the_limit_and_releases_below_it() {
        let spec = spec();
        let mut engine = Engine::at_idle(&spec);
        engine.angular_velocity = spec.limit + 50.0;
        engine.apply_limits(&spec);
        assert!(engine.limiter_engaged);
        assert_eq!(engine.angular_velocity, spec.limit);
        assert_eq!(engine.output_torque(&spec, 1.0), 0.0);

        // Still engaged just below the limit: that is what hysteresis means.
        engine.angular_velocity = spec.limit * 0.995;
        engine.apply_limits(&spec);
        assert!(engine.limiter_engaged);

        engine.angular_velocity = spec.limit * 0.98;
        engine.apply_limits(&spec);
        assert!(!engine.limiter_engaged);
        assert!(engine.output_torque(&spec, 1.0) > 0.0);
    }

    /// The engine never falls below idle and never exceeds the limit.
    #[test]
    fn the_engine_stays_inside_its_rev_range() {
        let spec = spec();
        let mut engine = Engine::at_idle(&spec);
        engine.angular_velocity = -500.0;
        engine.apply_limits(&spec);
        assert_eq!(engine.angular_velocity, spec.idle);
        assert!((engine.rpm() - 800.0).abs() < 0.5);
    }

    /// The coupling is stiff enough that the engine tracks the driveline,
    /// which is what the retail lock-up test at `0x594ED0` implies by
    /// existing. v39 sat several hundred rad/s outside that band at all times
    /// and walked the gearbox to top gear at walking pace because of it.
    #[test]
    fn a_rolling_driveline_holds_the_engine_inside_the_lock_up_band() {
        let spec = spec();
        let mut engine = Engine::at_idle(&spec);
        let demanded = spec.limit * 0.5;
        for _ in 0..600 {
            engine.drive(&spec, demanded, 1.0, 1.0, false, 0.35, 1.0 / 120.0);
        }
        let slip = (engine.angular_velocity - demanded).abs();
        assert!(
            slip <= LOCKUP_BAND,
            "engine sat {slip} rad/s off the driveline, outside the {LOCKUP_BAND} band"
        );
    }

    /// A synthetic record in the shape the real ones have, so the reader is
    /// exercised without needing the game installed.
    fn synthetic_record() -> Vec<u8> {
        // The chunk walker wants an id and a size, then `align16(chunk + 8)`
        // is the table base.
        let mut out = Vec::new();
        out.extend_from_slice(&0x0003_4600u32.to_le_bytes());
        out.extend_from_slice(&0x0001_89E8u32.to_le_bytes());
        while out.len() < 0x10 {
            out.push(0);
        }
        let record = out.len();
        out.resize(record + 0x890, 0);
        out[record..record + 5].copy_from_slice(b"TEST\0");
        fn put(out: &mut [u8], record: usize, at: usize, value: f32) {
            out[record + at..record + at + 4].copy_from_slice(&value.to_le_bytes());
        }
        // Stock: five forward ratios. Top tier: six. Exactly the shape the
        // 240SX has, including a final drive that shortens with the tier.
        for (block, finals, ratios) in [
            (
                0x2C0usize,
                4.083f32,
                &[3.321f32, 1.902, 1.308, 1.000, 0.900][..],
            ),
            (0x460, 4.021, &[3.321, 1.902, 1.308, 1.000, 0.850][..]),
            (0x4A0, 3.960, &[3.321, 1.902, 1.308, 1.000, 0.770][..]),
            (
                0x4E0,
                3.900,
                &[3.321, 1.902, 1.308, 1.090, 0.920, 0.770][..],
            ),
        ] {
            put(&mut out, record, block + 0x08, finals);
            put(&mut out, record, block + 0x0C, finals);
            put(&mut out, record, block + 0x10, 1.0);
            put(&mut out, record, block + 0x20, -3.657);
            put(&mut out, record, block + 0x24, 0.0);
            for (slot, ratio) in ratios.iter().enumerate() {
                put(&mut out, record, block + 0x28 + slot * 4, *ratio);
            }
        }
        out
    }

    /// The four blocks, and the thing most likely to be got wrong about them:
    /// the ratio count comes from the terminating zero, so the top tier is a
    /// six-speed and nothing may assume five.
    #[test]
    fn the_four_gearboxes_read_back_with_their_own_gear_counts() {
        let bytes = synthetic_record();
        let boxes = find_gearboxes(&bytes, "TEST").expect("gearboxes");
        assert_eq!(boxes.len(), 4);
        assert_eq!(
            boxes.iter().map(|g| g.forward.len()).collect::<Vec<_>>(),
            vec![5, 5, 5, 6],
            "the top upgrade adds a gear and the count must come from the zero"
        );
        assert!((boxes[0].final_drive_rear - 4.083).abs() < 0.001);
        assert!((boxes[3].final_drive_rear - 3.900).abs() < 0.001);
        assert!((boxes[0].forward[4] - 0.900).abs() < 0.001);
        assert!((boxes[2].forward[4] - 0.770).abs() < 0.001);
        assert!((boxes[3].forward[5] - 0.770).abs() < 0.001);

        // Laid out for the spec: reverse, neutral, then the ratios.
        let table = boxes[3].ratio_table();
        assert_eq!(table.len(), 8);
        assert!(table[0] < 0.0, "reverse is negative");
        assert_eq!(table[1], 0.0, "the neutral slot stays empty");
        assert!((table[2] - 3.321).abs() < 0.001);

        assert!(find_gearboxes(&bytes, "NOTACAR").is_none());
    }

    /// Stock is index 0 because that is the block `DriveTrain::Init` is handed,
    /// so a runtime that has not chosen a tier is already on the right one.
    #[test]
    fn stock_is_the_first_block() {
        let bytes = synthetic_record();
        let boxes = find_gearboxes(&bytes, "TEST").expect("gearboxes");
        assert_eq!(boxes[0].forward.len(), 5);
        assert!((boxes[0].final_drive_rear - 4.083).abs() < 0.001);
    }

    /// What a tester reported after driving v44: the car creeps when it should be
    /// stopped and the wheels jitter while standing still.
    ///
    /// The cause is that `angular_velocity` is integrated state and nothing
    /// pinned it. With no throttle and no brake the wheel took a small torque
    /// impulse every step and oscillated about zero, and any residual wheel
    /// speed fed straight back out as creep.
    #[test]
    fn a_wheel_with_nothing_asked_of_it_latches_at_a_standstill() {
        let mut wheel = WheelRotation::default();
        // The jitter: a tiny alternating torque, the sort numerical noise
        // produces, on a car that is meant to be stopped.
        for step in 0..600 {
            let noise = if step % 2 == 0 { 3.0 } else { -3.0 };
            let acceleration = wheel.angular_acceleration(noise, 0.0, 0.32, 1.2, 1.0);
            wheel.integrate(acceleration, 1.0 / 120.0);
            wheel.apply_stiction(0.0, noise, 0.32);
        }
        assert!(wheel.locked, "the wheel never latched");
        assert_eq!(
            wheel.angular_velocity, 0.0,
            "a latched wheel must be exactly still, not nearly still"
        );
    }

    /// And it has to let go, or the car cannot pull away.
    #[test]
    fn a_latched_wheel_breaks_loose_under_drive_torque() {
        let mut wheel = WheelRotation {
            locked: true,
            ..WheelRotation::default()
        };
        wheel.apply_stiction(0.0, STICTION_BREAKAWAY_TORQUE * 0.5, 0.32);
        assert!(wheel.locked, "half the breakaway torque must not free it");

        wheel.apply_stiction(0.0, STICTION_BREAKAWAY_TORQUE * 4.0, 0.32);
        assert!(
            !wheel.locked,
            "four times the breakaway torque has to free it"
        );

        // Idle through first gear and the final drive is several hundred N m
        // at the wheel, so a throttle blip always breaks out.
        let spec = shipped_240sx();
        let idle_wheel_torque = spec.wheel_torque(spec.idle, 2) * spec.final_drive_rear;
        assert!(
            idle_wheel_torque > STICTION_BREAKAWAY_TORQUE,
            "idle delivers {idle_wheel_torque} N m, which must exceed the latch"
        );
    }

    /// A rolling wheel is never latched, whatever torque it is under.
    #[test]
    fn a_rolling_wheel_is_never_latched() {
        let mut wheel = WheelRotation::default();
        wheel.angular_velocity = 40.0;
        wheel.apply_stiction(12.0, 0.0, 0.32);
        assert!(!wheel.locked);
        assert_eq!(wheel.angular_velocity, 40.0);
    }

    /// The stock 240SX gearbox, exactly as `find_gearboxes` reads it out of
    /// the bundle, so the shift points can be checked against the retail game
    /// rather than against a shaped approximation.
    fn shipped_240sx() -> DrivelineSpec {
        DrivelineSpec {
            idle: 800.0 / RAD_S_TO_RPM,
            limit: 7000.0 / RAD_S_TO_RPM,
            torque_curve: [
                180.0, 210.0, 240.0, 265.0, 280.0, 275.0, 260.0, 235.0, 200.0,
            ],
            engine_braking: [120.0, 160.0, 120.0],
            redline: 6500.0 / RAD_S_TO_RPM,
            final_drive_front: 0.0,
            final_drive_rear: 4.083,
            rear_bias: 1.0,
            // reverse, neutral, then 3.321 1.902 1.308 1.000 0.900.
            gear_ratios: vec![-3.657, 0.0, 3.321, 1.902, 1.308, 1.000, 0.900],
            wheel_inertia: [1.2; 4],
            wheel_radius: [0.32; 4],
            clutch_stiffness: DEFAULT_CLUTCH_STIFFNESS,
            shift_speed: DEFAULT_SHIFT_SPEED,
            launch: 0.8,
            shift_up: Vec::new(),
            shift_down: Vec::new(),
        }
        .with_shift_map()
    }

    /// The one part of the driveline that can be read off the retail game by
    /// eye, so the one part that can be checked against it.
    ///
    /// A tester drove the stock 240SX and reported: up out of first at about
    /// 6,300-6,400 rpm, landing near 4,000; back down to first at about 3,200,
    /// landing near 6,000; and the shift into fourth landing at 4,800-5,000.
    ///
    /// Where a shift *lands* is fixed by the ratios and nothing else, so those
    /// numbers pin the departure. Landing at 4,800-5,000 in fourth across a
    /// 1.000/1.308 step means leaving third at 6,280-6,540, which is the
    /// redline at 6,500 and not the 5,886 power crossover v42 computed, nor
    /// the 7,000 limiter it fell back to in the low gears.
    #[test]
    fn the_shift_points_match_the_retail_car() {
        let spec = shipped_240sx();
        let rpm = |rad: f32| rad * RAD_S_TO_RPM;
        let near = |value: f32, want: f32, slack: f32, what: &str| {
            assert!(
                (value - want).abs() <= slack,
                "{what}: {value:.0} rpm against {want:.0} +/- {slack:.0}"
            );
        };

        // Gear 2 in the table is first.
        near(rpm(spec.shift_up[2]), 6350.0, 250.0, "up out of first");
        let into_second = rpm(spec.speed_after_shift(spec.shift_up[2], 2, 3));
        near(into_second, 4000.0, 400.0, "landing in second");

        near(rpm(spec.shift_down[3]), 3200.0, 250.0, "down out of second");
        let back_to_first = rpm(spec.speed_after_shift(spec.shift_down[3], 3, 2));
        near(back_to_first, 6000.0, 400.0, "landing back in first");

        let into_fourth = rpm(spec.speed_after_shift(spec.shift_up[4], 4, 5));
        assert!(
            (4800.0..=5000.0).contains(&into_fourth),
            "landing in fourth: {into_fourth:.0} rpm, reported as 4,800-5,000"
        );
    }

    /// The asymmetry the tester described, stated as a property: the rev a gear is
    /// entered at going up is never the rev it is left at coming down. A
    /// gearbox where those meet is a gearbox that chatters at that speed.
    #[test]
    fn a_gear_is_entered_higher_than_it_is_left() {
        let spec = shipped_240sx();
        for gear in 3..spec.gear_ratios.len() {
            let entered = spec.speed_after_shift(spec.shift_up[gear - 1], gear - 1, gear);
            assert!(
                entered > spec.shift_down[gear] * 1.05,
                "gear {gear} is entered at {:.0} rpm and left at {:.0}, which is not a gap",
                entered * RAD_S_TO_RPM,
                spec.shift_down[gear] * RAD_S_TO_RPM,
            );
        }
    }

    /// The property that stops the hunting, stated directly: for every gear
    /// the point at which the gearbox goes up and the point at which it comes
    /// back down must not overlap.
    ///
    /// v41 had no such guarantee. It asked two independent questions, and the
    /// downshift one ("would the lower gear pull harder?") is almost always
    /// yes, because a lower gear multiplies torque more. The two answers
    /// overlapped and the gearbox traded gears across the overlap: run 0025
    /// logged 21.4 changes a minute against 10.6 the build before, with
    /// second, third and fourth all sitting around 100 km/h and fifth reached
    /// in ten samples out of 549.
    #[test]
    fn the_shift_map_cannot_overlap_itself() {
        let spec = spec();
        for gear in 3..spec.gear_ratios.len() - 1 {
            let up = spec.shift_up[gear];
            let down = spec.shift_down[gear];
            assert!(
                down < up,
                "gear {gear} would go down at {down} and up at {up}, which is a loop"
            );
            // And the shift that put it here has to land above the point at
            // which it would leave again, or it bounces straight back - even
            // when the per-shift draw took it as early as it can.
            let earliest = spec.shift_up[gear - 1] + OFFSET_LOW_RPM / RAD_S_TO_RPM;
            let landed = spec.speed_after_shift(earliest, gear - 1, gear);
            assert!(
                landed > down,
                "an upshift into gear {gear} lands at {landed}, below its own {down} downshift"
            );
        }
    }

    /// Climbing through the revs from rest, the gearbox has to reach top gear.
    /// It could not in v41: the downshift test pulled it back every time.
    #[test]
    fn sweeping_the_revs_walks_all_the_way_to_top_gear() {
        let spec = spec();
        let top = spec.gear_ratios.len() - 1;
        let mut gear = 2usize;
        let mut rad = spec.idle;
        let mut guard = 0;
        while gear < top && guard < 10_000 {
            guard += 1;
            if spec.wants_upshift(rad, gear, [0.0; 3]) {
                rad = spec.speed_after_shift(rad, gear, gear + 1);
                gear += 1;
                assert!(
                    !spec.wants_downshift(rad, gear, [OFFSET_LOW_RPM; 3], 1.0),
                    "gear {gear} wanted to go straight back down after arriving at {rad}"
                );
                continue;
            }
            rad += 1.0;
            if rad > spec.limit {
                rad = spec.limit;
            }
        }
        assert_eq!(gear, top, "never reached top gear");
    }

    /// Where the crossover actually falls on the shipped 240SX, which is the
    /// whole argument for reading it rather than picking a rev.
    ///
    /// Comparing `torque * ratio` between two gears compares the power each
    /// would deliver at the same road speed. For a ratio step `k` the higher
    /// gear wins once `torque(k * rev) / torque(rev)` exceeds `1 / k`, so a
    /// wide step needs a peakier engine to be worth taking early.
    ///
    /// Run against the record's own ratios and torque curve, that produces a
    /// pattern nobody had to choose:
    ///
    /// | shift | step | crossover |
    /// |---|---:|---|
    /// | 1st to 2nd | 0.573 | above the limiter |
    /// | 2nd to 3rd | 0.688 | above the limiter |
    /// | 3rd to 4th | 0.765 | 6,596 rpm |
    /// | 4th to 5th | 0.900 | 5,871 rpm |
    ///
    /// Hold the low gears to the limiter, short-shift the top two. That is
    /// what a driver does with this car, and it falls out of the file.
    #[test]
    fn the_shipped_240sx_shifts_late_low_down_and_early_at_the_top() {
        // The car exactly as the record has it: this is a claim about the
        // shipped data, not about a fixture.
        let mut spec = spec();
        spec.idle = 800.0 / RAD_S_TO_RPM;
        spec.redline = 6500.0 / RAD_S_TO_RPM;
        spec.limit = 7000.0 / RAD_S_TO_RPM;
        spec.gear_ratios = vec![-3.657, 0.0, 3.321, 1.902, 1.308, 1.000, 0.900];
        spec.torque_curve = [
            0.140, 0.150, 0.160, 0.180, 0.200, 0.216, 0.203, 0.170, 0.150,
        ];

        let crossover = |gear: usize| -> Option<f32> {
            let mut rad = spec.idle;
            while rad < spec.limit {
                let after = spec.speed_after_shift(rad, gear, gear + 1);
                if after >= spec.idle
                    && spec.wheel_torque(after, gear + 1) > spec.wheel_torque(rad, gear)
                {
                    return Some(rad * RAD_S_TO_RPM);
                }
                rad += 0.5;
            }
            None
        };

        assert_eq!(crossover(2), None, "1st to 2nd is too wide a step to pay");
        assert_eq!(crossover(3), None, "and so is 2nd to 3rd");
        let third = crossover(4).expect("3rd to 4th should cross over");
        let fourth = crossover(5).expect("4th to 5th should cross over");
        assert!(
            (6_400.0..6_800.0).contains(&third),
            "3rd to 4th came out at {third} rpm"
        );
        assert!(
            (5_700.0..6_100.0).contains(&fourth),
            "4th to 5th came out at {fourth} rpm"
        );
        assert!(
            fourth < third,
            "the top shift should be the earliest one: {fourth} against {third}"
        );
    }

    /// And with a close-ratio gearbox it does fire, below the limiter, which
    /// is what the rule is for.
    #[test]
    fn a_close_ratio_gearbox_crosses_over_before_the_limiter() {
        let mut spec = spec();
        // Steps of 0.9 instead of 0.64, against a curve that falls away at the
        // top: exactly when holding a gear to the limiter stops paying.
        spec.gear_ratios = vec![-3.2, 0.0, 3.30, 2.97, 2.67, 2.40, 2.16];
        spec.torque_curve = [
            200.0, 240.0, 275.0, 290.0, 280.0, 250.0, 205.0, 160.0, 120.0,
        ];
        let mut crossover = None;
        let mut rad = spec.idle;
        while rad < spec.limit {
            let after = spec.speed_after_shift(rad, 2, 3);
            if after >= spec.idle && spec.wheel_torque(after, 3) > spec.wheel_torque(rad, 2) {
                crossover = Some(rad);
                break;
            }
            rad += 0.5;
        }
        let crossover = crossover.expect("a close-ratio box should cross over");
        assert!(
            crossover < spec.limit * 0.99,
            "the crossover is at {crossover} rad/s against a limit of {}",
            spec.limit
        );
        assert!(
            crossover > spec.idle * 2.0,
            "and not down at idle either, got {crossover}"
        );
    }

    /// An engine that keeps pulling to the limiter shifts later than one whose
    /// torque falls away early. Nothing tells the gearbox this; it comes out
    /// of reading the curve, which is why an upgraded engine moves its own
    /// shift points.
    #[test]
    fn a_peaky_engine_and_a_flat_one_shift_at_different_revs() {
        let crossover_for = |curve: [f32; 9]| {
            let mut spec = spec();
            spec.gear_ratios = vec![-3.2, 0.0, 3.30, 2.97, 2.67, 2.40, 2.16];
            spec.torque_curve = curve;
            let mut rad = spec.idle;
            while rad < spec.limit {
                let after = spec.speed_after_shift(rad, 2, 3);
                if after >= spec.idle && spec.wheel_torque(after, 3) > spec.wheel_torque(rad, 2) {
                    return rad;
                }
                rad += 0.5;
            }
            spec.limit
        };
        // Torque gone by half revs, against torque still climbing at the top.
        let early = crossover_for([200.0, 260.0, 280.0, 250.0, 200.0, 150.0, 110.0, 80.0, 60.0]);
        let late = crossover_for([
            160.0, 180.0, 200.0, 220.0, 240.0, 255.0, 265.0, 272.0, 275.0,
        ]);
        assert!(
            late > early,
            "an engine that pulls to the top should shift later: {early} against {late}"
        );
    }

    /// The engine revs against a held driveline and settles at a stall speed,
    /// passing real torque while it does. This is the half of a standing
    /// burnout a rigid connection cannot produce at all: with the wheels at
    /// zero, a locked engine is at idle by definition.
    #[test]
    fn a_held_driveline_lets_the_engine_rev_to_a_stall_speed() {
        let spec = spec();
        let mut engine = Engine::at_idle(&spec);
        let mut transmitted = 0.0;
        for _ in 0..600 {
            transmitted = engine.drive(&spec, 0.0, 1.0, 1.0, false, 0.35, 1.0 / 120.0);
        }
        let rpm = engine.rpm();
        assert!(
            (1_500.0..4_500.0).contains(&rpm),
            "stall speed came out at {rpm} rpm"
        );
        assert!(
            transmitted > 100.0,
            "a coupling at stall passes torque, got {transmitted} Nm"
        );
        assert!(engine.angular_velocity <= spec.limit);
    }

    /// The coupling only ever carries torque from the faster side to the
    /// slower one, so a driveline running ahead of the engine is not pushed
    /// along by it.
    #[test]
    fn a_driveline_running_ahead_of_the_engine_is_not_pushed() {
        let spec = spec();
        let mut engine = Engine::at_idle(&spec);
        let output_at_idle = engine.output_torque(&spec, 1.0);
        let transmitted = engine.drive(&spec, spec.limit, 1.0, 1.0, false, 0.35, 1.0 / 120.0);
        assert!(
            transmitted <= output_at_idle * 1.05,
            "a slower engine must not be driven harder than its own output, \
             got {transmitted} Nm"
        );
        assert!(
            engine.angular_velocity <= spec.limit,
            "and it must not be spun past the limiter by the driveline"
        );
    }

    /// Off the throttle the engine drags the driveline rather than driving it.
    #[test]
    fn lifting_off_makes_the_engine_brake() {
        let spec = spec();
        let mut engine = Engine::at_idle(&spec);
        engine.angular_velocity = spec.limit * 0.7;
        let transmitted = engine.drive(&spec, spec.limit * 0.7, 1.0, 0.0, false, 0.35, 1.0 / 120.0);
        assert!(
            transmitted < 0.0,
            "a closed throttle should retard the driveline, got {transmitted} Nm"
        );
    }

    /// The torque curve spans the whole rev range, evenly, because
    /// `Engine::Init` stores `8.0 / (limit - idle)` as its scale.
    #[test]
    fn the_torque_curve_spans_idle_to_limit() {
        let spec = spec();
        assert_eq!(spec.torque_at(spec.idle), 180.0);
        assert_eq!(spec.torque_at(spec.limit), 200.0);
        assert_eq!(spec.torque_at(spec.idle - 100.0), 180.0);
        assert_eq!(spec.torque_at(spec.limit + 100.0), 200.0);
        let middle = spec.torque_at((spec.idle + spec.limit) * 0.5);
        assert!(
            (middle - 280.0).abs() < 0.01,
            "the midpoint is sample 4, got {middle}"
        );
    }

    /// A shift drops the clutch and picks the new ratio up behind it, so the
    /// wheels coast through the change instead of being yanked.
    #[test]
    fn a_shift_drops_the_clutch_and_completes() {
        let spec = spec();
        let mut train = DriveTrain::new(2);
        train.begin_shift(3);
        assert_eq!(
            train.gear, 2,
            "the ratio does not change while the clutch is going out"
        );
        let mut saw_disengaged = false;
        for _ in 0..((spec.clutch_out_seconds() + spec.clutch_in_seconds()) * 120.0) as usize + 4 {
            let _ = train.update(&spec, 1.0 / 120.0, 300.0, 300.0, 1.0);
            saw_disengaged |= train.clutch == 0.0;
        }
        assert!(saw_disengaged, "the clutch must come fully out mid-shift");
        assert_eq!(train.gear, 3);
        assert_eq!(train.clutch, 1.0);
        assert!(!train.is_shifting());
    }

    /// The retail order: the clutch out, the ratio changed with it out, then
    /// the clutch at 0.7 until the engine has come within the lock-up band,
    /// however long the minimum has been.
    #[test]
    fn the_clutch_holds_at_seven_tenths_until_the_engine_meets_the_ratio() {
        let spec = spec();
        let dt = 1.0 / 120.0;
        let mut train = DriveTrain::new(2);
        train.begin_shift(3);
        assert_eq!(train.clutch, 0.0, "state 0 writes 0.0 at once");
        let mut changed_at = None;
        for step in 0..(spec.clutch_out_seconds() / dt) as usize + 2 {
            if train.update(&spec, dt, 600.0, 400.0, 1.0) {
                changed_at = Some(step);
            }
        }
        assert!(
            changed_at.is_some(),
            "the ratio changes after the clutch is out"
        );
        assert_eq!(train.gear, 3);
        assert_eq!(train.phase, ShiftPhase::In);
        assert_eq!(train.clutch, CLUTCH_SHIFTING);
        // Well past the minimum, still 200 rad/s apart: the clutch slips on.
        for _ in 0..(spec.clutch_in_seconds() * 2.0 / dt) as usize {
            let _ = train.update(&spec, dt, 600.0, 400.0, 1.0);
        }
        assert!(train.is_shifting());
        assert_eq!(train.clutch, CLUTCH_SHIFTING);
        // Inside the band it locks.
        let _ = train.update(&spec, dt, 430.0, 400.0, 1.0);
        assert!(!train.is_shifting());
        assert_eq!(train.clutch, 1.0);
    }

    /// `0x594300`: with the clutch out the engine makes no power and brakes
    /// on its table, so the revs fall through a shift under full throttle.
    /// v53's engine ignored the clutch and flared towards the limiter.
    #[test]
    fn the_revs_fall_while_the_clutch_is_out() {
        let spec = spec();
        let mut engine = Engine::at_idle(&spec);
        let start = 6400.0 / RAD_S_TO_RPM;
        engine.angular_velocity = start;
        let dt = 1.0 / 120.0;
        for _ in 0..(spec.clutch_out_seconds() / dt) as usize {
            let _ = engine.drive(&spec, 300.0, 0.0, 1.0, false, 0.35, dt);
        }
        assert!(
            engine.angular_velocity < start - 20.0,
            "the engine should have lost revs with the clutch out, {:.0} -> {:.0} rpm",
            start * RAD_S_TO_RPM,
            engine.rpm()
        );
        // And with the clutch in at full throttle it pulls.
        let mut pulling = Engine::at_idle(&spec);
        pulling.angular_velocity = 3000.0 / RAD_S_TO_RPM;
        let transmitted = pulling.drive(&spec, 3000.0 / RAD_S_TO_RPM, 1.0, 1.0, false, 0.35, dt);
        assert!(transmitted > 0.0);
    }

    /// Three points over idle to the limiter, `Engine::Init`'s `2.0 / span`.
    #[test]
    fn the_braking_table_spans_idle_to_limit() {
        let spec = spec();
        assert_eq!(spec.braking_at(spec.idle), 120.0);
        assert_eq!(spec.braking_at(spec.limit), 120.0);
        assert!((spec.braking_at((spec.idle + spec.limit) * 0.5) - 160.0).abs() < 0.01);
        assert!(
            (spec.braking_at(spec.idle + (spec.limit - spec.idle) * 0.25) - 140.0).abs() < 0.01
        );
    }

    /// A negative net torque is braking, and neutral takes less of it than a
    /// gear (`0x7A1918` against `0x7A191C`).
    #[test]
    fn neutral_brakes_less_than_a_gear() {
        let spec = spec();
        let dt = 1.0 / 120.0;
        let at = 5000.0 / RAD_S_TO_RPM;
        let mut in_gear = Engine::at_idle(&spec);
        in_gear.angular_velocity = at;
        let mut in_neutral = in_gear;
        let _ = in_gear.drive(&spec, 0.0, 0.0, 0.0, false, 0.35, dt);
        let _ = in_neutral.drive(&spec, 0.0, 0.0, 0.0, true, 0.35, dt);
        let lost_in_gear = at - in_gear.angular_velocity;
        let lost_in_neutral = at - in_neutral.angular_velocity;
        assert!(lost_in_gear > 0.0 && lost_in_neutral > 0.0);
        assert!(((lost_in_neutral / lost_in_gear) - 0.65 / 0.85).abs() < 1e-3);
    }

    /// Slip ratio has to be signed the right way round, because its sign is
    /// what tells wheelspin from a locked brake.
    #[test]
    fn slip_ratio_tells_wheelspin_from_a_locked_brake() {
        let radius = 0.32;
        let spinning = WheelRotation {
            angular_velocity: 60.0,
            ..WheelRotation::default()
        };
        assert!(spinning.slip_ratio(10.0, radius) > 0.0);

        let locked = WheelRotation::default();
        assert!(locked.slip_ratio(20.0, radius) < 0.0);

        let rolling = WheelRotation {
            angular_velocity: WheelRotation::free_rolling(20.0, radius),
            ..WheelRotation::default()
        };
        assert!(rolling.slip_ratio(20.0, radius).abs() < 0.01);
    }

    /// `0x594710` draws each offset in its range (`T+0xCC`..`+0xE0`): a
    /// drag racer's skill 5's, `[-290, 85]`, `[0, 0]`, `[-290, 85]`, keeps
    /// 1,000 draws inside them; the constructor's ranges give
    /// [`offset_draw`]'s values.
    #[test]
    fn the_offsets_are_drawn_in_the_transmissions_ranges() {
        let mut train = DriveTrain::new(2);
        assert_eq!(train.ranges, [[OFFSET_LOW_RPM, OFFSET_HIGH_RPM]; 3]);
        for unit in [0.0f32, 0.25, 0.5, 0.999] {
            assert_eq!(
                offset_draw_in(unit, [OFFSET_LOW_RPM, OFFSET_HIGH_RPM]),
                offset_draw(unit)
            );
        }
        train.ranges = [[-290.0, 85.0], [0.0, 0.0], [-290.0, 85.0]];
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        for _ in 0..1000 {
            train.draw_offsets();
            for slot in [0, 2] {
                assert!(
                    (-290.0..=85.0).contains(&train.offsets[slot]),
                    "{:?}",
                    train.offsets
                );
                low = low.min(train.offsets[slot]);
                high = high.max(train.offsets[slot]);
            }
            assert_eq!(train.offsets[1], 0.0);
        }
        assert!(low < -250.0 && high > 45.0, "{low} {high}");
    }

    /// `0x59468E`: the change-down threshold adds `T+0xCC`. At -290 it is
    /// 190 under the constructor's -100, and the gear above's second
    /// change-down point falls by that through the ratio step.
    #[test]
    fn the_change_down_takes_t_cc() {
        let ratios = [-3.0, 0.0, 3.3, 2.0, 1.4, 1.0, 0.8];
        let plain = NativeGearbox {
            idle: 800.0,
            redline: 7000.0,
            limiter: 7500.0,
            launch: 0.0,
            ratios: &ratios,
            down: DOWN_OFFSET_RPM,
        };
        let late = NativeGearbox {
            down: -290.0,
            ..plain
        };
        for gear in 2..6 {
            let a = plain.threshold(gear, true, [0.0; 3], 7000.0);
            let b = late.threshold(gear, true, [0.0; 3], 7000.0);
            assert_eq!(a - b, 190.0, "gear {gear}");
        }
        let (_, a) = plain.down_points(4, 1.0, [0.0; 3], 7000.0);
        let (_, b) = late.down_points(4, 1.0, [0.0; 3], 7000.0);
        let step = f64::from(ratios[4]) / f64::from(ratios[3]);
        assert!((a - b - 190.0 * step).abs() < 1e-3, "{a} {b}");
    }
}

/// The research's N76 vectors for the automatic and the clutch (item 180,
/// `tools/research-next/n76_transmission_spec.json`,
/// `n76_gearbox_spec.json`): supplied states, replayed against this
/// module's rules.
#[cfg(test)]
mod n76_tests {
    use super::*;

    /// `car+0x448` (`0x5A592B`): state 3 only. A change in any of its
    /// phases, the handbrake's hold and a launch not yet locked are the
    /// open states; neutral is state 3 whatever the lock.
    #[test]
    fn the_clutch_is_in_only_in_state_three() {
        let mut train = DriveTrain::new(2);
        assert!(!train.clutch_in(), "a launch not yet locked");
        train.locked = true;
        assert!(train.clutch_in());
        for phase in [ShiftPhase::Out, ShiftPhase::In, ShiftPhase::Held] {
            train.phase = phase;
            assert!(!train.clutch_in(), "{phase:?}");
        }
        let mut neutral = DriveTrain::new(1);
        assert!(neutral.clutch_in());
        neutral.phase = ShiftPhase::Out;
        assert!(!neutral.clutch_in());
    }

    /// The edges a gear change's flame reads (`0x5EBE00`): a change opens
    /// the clutch and its lock closes it; a stall opens it; the lock lost
    /// over idle does not, nor the handbrake's hold let go in the same gear,
    /// where one let go in another gear does.
    #[test]
    fn the_clutchs_edges_are_a_changes_and_a_stalls() {
        const IDLE: f32 = 80.0;
        let mut train = DriveTrain::new(3);
        let step = |t: &mut DriveTrain, throttle: f32, driveline: f32| {
            t.latch_clutch(throttle, driveline, IDLE);
            t.clutched
        };
        train.locked = true;
        assert!(step(&mut train, 1.0, 300.0));
        for phase in [ShiftPhase::Out, ShiftPhase::In] {
            train.phase = phase;
            train.locked = false;
            assert!(!step(&mut train, 1.0, 300.0), "{phase:?}");
        }
        train.phase = ShiftPhase::Engaged;
        assert!(!step(&mut train, 1.0, 300.0), "in, not yet locked");
        train.locked = true;
        assert!(step(&mut train, 1.0, 300.0));
        // The lock lost at 1.4 idles, off the gas: still state 3.
        train.locked = false;
        assert!(step(&mut train, 0.0, 1.4 * IDLE));
        assert!(step(&mut train, 0.3, IDLE), "on the gas, no stall");
        assert!(!step(&mut train, 0.0, IDLE), "a stall");
        assert!(!step(&mut train, 1.0, 1.4 * IDLE), "not until it locks");
        train.locked = true;
        assert!(step(&mut train, 1.0, 300.0));
        // The handbrake's hold, let go in the gear it began in.
        for gear in [3usize, 2] {
            train.locked = false;
            train.hold_clutch(true);
            assert!(step(&mut train, 0.0, 0.0), "held");
            train.gear = gear;
            train.hold_clutch(false);
            assert_eq!(train.phase, ShiftPhase::In);
            assert_eq!(step(&mut train, 0.0, 0.0), gear == 3, "let go in {gear}");
            train.phase = ShiftPhase::Engaged;
            train.locked = true;
            assert!(step(&mut train, 1.0, 300.0));
        }
        // The original's own flag (`T+0x74`) is state 1: out.
        train.flag_clutch(true);
        assert!(!step(&mut train, 1.0, 300.0));
    }
}

/// The research's N58 vectors for the standing start (item 180,
/// `tools/research-next/n58_engine_spec.json`, `n58_coupling_spec.json`,
/// `n58_start_spec.json`): the three cars' own records, the limiter, the
/// launch's target, the pedals, first gear's reaction and the clutch's
/// launch states.
#[cfg(test)]
mod n58_tests {
    use super::*;

    /// `0x5AA8E7`: first gear's reaction given back by the class's share of
    /// the curve; class 0 none.
    #[test]
    fn first_gears_reaction_in_newton_metres() {
        // DRAG_SHIFTS A's derived vectors (`scratch/first_gear.py`).
        for (own, reaction, gear, class, out) in [
            (150.0, -350.0, 2, 3, -276.50003),
            (150.0, -350.0, 2, 2, -308.0),
            (150.0, -350.0, 2, 1, -329.0),
            (150.0, -350.0, 2, 0, -350.0),
            (150.0, -350.0, 3, 3, -350.0),
            (200.0, -230.0, 2, 3, -230.0),
            (100.0, -900.0, 2, 3, -405.62503),
            (250.0, 100.0, 2, 3, 100.0),
            (-60.0, -40.0, 2, 3, -40.0),
            (-60.0, -140.0, 2, 3, -66.5),
            (300.0, -12000.0, 2, 3, -3810.0002),
        ] {
            let got = first_gear_reaction_nm(own, reaction, gear, class);
            assert!(
                (got - out).abs() < 1e-3,
                "{own} {reaction} {gear} {class}: {got}"
            );
        }
        // Fed N m raw, the curve sees every net past -10 kN m.
        assert!((first_gear_reaction(150.0, -350.0, 2, 3) - -276.5).abs() > 1.0);
    }

    /// `0x5949B0`: the travel's rate by a drag change's quality and `T+0xE8`.
    #[test]
    fn a_changes_quality_sets_the_clutchs_speed() {
        assert_eq!(QUALITY_SLOW, 0.35);
        assert_eq!(RACER_TRAVEL, [0.4, 0.8, 1.0]);
        let mut train = DriveTrain::new(2);
        for (quality, target, factor) in [
            (0.85, 3, 1.85),
            (-1.0, 3, 0.35),
            (-1.0, 2, 1.0),
            (0.0, 3, 1.0),
        ] {
            train.quality = quality;
            train.shift_target = target;
            assert!(
                (train.travel_factor() - factor).abs() < 1e-6,
                "{quality} {target}"
            );
        }
        train.quality = 0.0;
        train.travel_scale = 0.4;
        assert!((train.travel_factor() - 0.4).abs() < 1e-6);
    }

    /// `0x5B618E..0x5B61DE`: a drag racer's travel by the race's difficulty
    /// outside the career's session, the constructor's 1 inside it.
    #[test]
    fn a_drag_racers_travel_is_the_difficultys_outside_the_career() {
        assert_eq!(racer_travel(true, 0), 0.4);
        assert_eq!(racer_travel(true, 1), 0.8);
        assert_eq!(racer_travel(true, 2), 1.0);
        assert_eq!(racer_travel(true, 7), 1.0);
        for difficulty in 0..3 {
            assert_eq!(racer_travel(false, difficulty), 1.0);
        }
        assert_eq!(DriveTrain::new(1).window_scale, 1.0);
    }
}
