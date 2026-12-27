//! Fixed-step vehicle dynamics shared by the native Vita driving prototype.
//!
//! This is a direct Rust counterpart to the force model in
//! `static/pcdrive-handling.js`: velocity is independent from body heading,
//! each tyre has a friction circle, the rear handbrake removes rear grip, and
//! suspension forces act on pitch/roll instead of snapping the body to the
//! average road plane.

use crate::car_driveline::{self, DriveTrain, DrivelineSpec, Engine, WheelRotation};
use crate::car_suspension::{self, AxleSuspension};
use crate::drag_rules;

use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, Default)]
pub struct WheelConfig {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub width: f32,
    pub front: bool,
    pub rear: bool,
}

#[derive(Clone, Debug)]
pub struct VehicleConfig {
    pub mass: f32,
    pub body: [f32; 3],
    pub wheels: [WheelConfig; 4],
    pub rear_drive: f32,
    pub steer_ratio: f32,
    pub idle_rpm: f32,
    pub red_line_rpm: f32,
    pub limiter_rpm: f32,
    pub final_drive: f32,
    pub reverse_ratio: f32,
    pub gears: Vec<f32>,
    pub torque_curve: [(f32, f32); 9],
    pub spring: [f32; 2],
    pub damper: [f32; 2],
    /// The suspension the car record actually ships, decoded from
    /// `CarTypeInfo + 0x280`/`+0x2A0`. When this is present it replaces
    /// `spring`/`damper` outright, which matters because those two came from
    /// `gizmo-nfs` reading the TYRE block: the front/rear "spring ratio" this
    /// model has balanced on since v12 was a grip ratio.
    pub axle_suspension: Option<[AxleSuspension; 2]>,
    /// The car's own aerodynamic lanes out of `GLOBALB.BUN`, and the retail
    /// drag and downforce computed from them (`car_aero`). `None` keeps the
    /// invented drag this runtime had before and no downforce.
    pub aero: Option<crate::car_aero::AeroSpec>,
    /// The pause menu's scale on the retail downforce; 1.0 is the original.
    pub downforce_scale: f32,
    /// The engine, gearbox and wheel rotation the car record ships, decoded in
    /// v38. When present it replaces the kinematic RPM readout and the
    /// unlimited drive force outright: wheels get an angular velocity of their
    /// own, the tyre decides how much of the engine's torque reaches the road,
    /// and whatever it cannot take spins the wheel instead.
    pub driveline: Option<DrivelineSpec>,
    /// Live test multipliers exposed by the Vita pause menu. The decoded
    /// front/rear balance remains intact underneath these values.
    pub spring_scale: [f32; 2],
    pub damper_scale: [f32; 2],
    pub engine_force_scale: f32,
    /// Per-axle friction coefficient: front, rear. These remain surface-
    /// neutral until decoded road-material friction is introduced later.
    /// The car record's circle grip times [`grip_base`].
    pub grip: [f32; 2],
    /// Per-axle sliding friction, the same way: the record's `+0x10` lane
    /// times [`grip_base`]. A spinning or locked tyre falls from `grip`
    /// to this, where it used to fall to a fixed 62% of it.
    pub sliding_grip: [f32; 2],
    /// The car record's lanes the original's tyre and chassis read
    /// (`car_tyre::Chassis`), when they resolve: with `driveline`, the car
    /// drives on the original's tyre (item 63); without either it has no
    /// tyre on the road (every car's record resolves).
    pub chassis: Option<crate::car_tyre::Chassis>,
    /// The car's rigid body out of its record (`car_suspension::RigidSpec`):
    /// the centre of gravity, inertia and wheel mounts the original's
    /// suspension works about. With `axle_suspension` the car rides on the
    /// original's suspension and body (item 118, research note O1a and
    /// O1b); without either, on this runtime's own vertical model, which
    /// no car's record leaves it on.
    pub rigid: Option<crate::car_suspension::RigidSpec>,
    /// The tyres' force at the road torques the body about its centre of
    /// gravity (`0x5B0520` hands `0x59BB00` the contact less the centre of
    /// gravity and each wheel's world force, which `0x59D600` leaves its
    /// force along the car, across it and its load): along the car it
    /// pitches the body, a launch squatting it onto its rear and braking
    /// diving it; across, a corner rolls it onto its outside wheels, which
    /// then carry a corner's braking (item 152). Off, the body pitched and
    /// rolled by the suspension's loads and the aero alone, as the port had
    /// it until 2026-12-03. Developer > Handling model > Weight transfer.
    pub weight_transfer: bool,
    /// A drift race's own physics (`0x5AC260`, `car_tyre::DriftPhysics`),
    /// with the rear stability off and the aero's drift alignment; `None`
    /// anywhere else.
    pub drift: Option<crate::car_tyre::DriftPhysics>,
}

impl VehicleConfig {
    /// Where the body turns, its distance ahead of the model's origin: the
    /// record's centre of gravity (`+0x110`) under the original's body, the
    /// origin under the runtime's own (item 138). The original's rigid body
    /// is the centre of gravity, every wheel mounted about it (`0x59E0C0`),
    /// and its weight is split about it (`0x5AB990`); every player car
    /// carries it 0.19 to 0.30 m ahead of the origin. Taking the tyres'
    /// arms and the yaw about the origin under that split gave the front's
    /// moment the offset times the weight over the rear's, and every car
    /// turned itself round.
    pub fn yaw_centre(&self) -> f32 {
        match (self.axle_suspension, self.rigid) {
            (Some(_), Some(rigid)) => rigid.cog[0],
            _ => 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DriveInput {
    pub throttle: f32,
    pub brake_reverse: f32,
    pub steer: f32,
    pub handbrake: f32,
    /// The nitrous's share of the engine's torque, 0 when not firing
    /// (`car_nitrous`).
    pub nitrous: f32,
    /// Options > Player > Transmission, Manual (`+0x15`): the gearbox changes
    /// only when asked.
    pub manual: bool,
    /// Shift Up (+1) or Shift Down (-1) this step (`0x9B`, `0x9C`); the
    /// caller hands it to one step only.
    pub shift: i32,
    /// The handbrake holds the clutch out (ours, item 88;
    /// `car_driveline::DriveTrain::hold_clutch`): On in the runtime,
    /// `main.rs`'s `HANDBRAKE_CLUTCH`.
    pub handbrake_clutch: bool,
    /// The original's clutch flag (`T+0x74`, N76 C01) when the car's driver
    /// writes it: the alternative driver's handbrake past 0.8 (`0x416905`),
    /// `Some(false)` for any other racer's driver
    /// (`car_driveline::DriveTrain::flag_clutch`). `None` for the player,
    /// whose hold is the Developer option above.
    pub clutch_flag: Option<bool>,
    /// A race's countdown (`race_hud`, `0x41E37E`): the brake held full and
    /// the gearbox asked for neutral every step (`0x5EB8F0`, `+0x1E4` = 1),
    /// the throttle free; on its release the gearbox is asked for first
    /// (`0x407310`).
    pub held: bool,
    /// A drag's rules (`drag_rules`, item 89): a change up rated, the kick
    /// after a good one, and the engine's heat.
    pub drag: bool,
    /// The car's performance class (`T+0xF0`, N58), whose row of windows a
    /// drag's change is rated in; `None` takes row 3.
    pub drag_class: Option<u8>,
    /// The front wheels' angle a driver sets, radians, positive to the left,
    /// in place of the stick's (`drag_lanes`: a drag's shared driver writes
    /// the steering word itself, `0x421C27`).
    pub steer_angle: Option<f32>,
    /// A racer's driver's gear request (`D+0x1E4`): -1 the automatic, 0
    /// reverse, 1 neutral. `0x5ABBF0` reads it through the driver
    /// (`0x405B20`) into `ChangeGear` (`0x5AA960`), which makes an explicit
    /// gear the gearbox's target (`+0x38`, `0x5AACA1..0x5AACB2`) and, from
    /// reverse or neutral, the automatic's first (`0x5AA9A0..0x5AA9AF`); the
    /// clutch's states take it there (`0x5A1400`), reverse on its own ratio
    /// (the gearbox's index 0). The gas and the brake are the driver's as
    /// written, the full mover's arbitration alone between them; none of
    /// the player's brake-to-reverse automatic (ours). `None` for the
    /// player.
    pub gear_request: Option<i32>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct WheelState {
    /// Whether the wheel carries load: what the forces read.
    pub grounded: bool,
    /// The original's contact flag, `Suspension::Update` at `0x5A8790`: the
    /// ground is found and the spring's compression is at least the axle's
    /// `travel_min`, -0.16 m on the 240SX, so a wheel hanging slack in droop
    /// is still down. The retail gearbox and the launch and landing read
    /// this, not the load (item 33).
    pub in_contact: bool,
    pub normal_load: f32,
    /// The original's suspension's travel, kept from step to step
    /// (`car_suspension::travel`): its rate is the clamped travel's change.
    pub travel: crate::car_suspension::Travel,
    pub suspension_offset: f32,
    pub contact_height: f32,
    pub contact_gap: f32,
    pub miss_time: f32,
    pub lateral_force: f32,
    pub steer_angle: f32,
    pub slip_angle: f32,
    /// Signed wheel angular velocity. Unlike the visual rotation, this can
    /// diverge from road speed when a driven tyre saturates.
    pub angular_speed: f32,
    /// Signed tread speed minus contact-patch road speed, in metres/second.
    pub longitudinal_slip: f32,
    /// The contact patch's speed along the wheel's own heading, in metres per
    /// second: the body's speed plus what yaw adds at this corner, turned
    /// through the steer angle. What the slip above is measured against, and
    /// what `0x5A8280` calls `v_contact_x`.
    pub contact_speed: f32,
    pub rotation: f32,
    pub saturated: bool,
    /// The original's sliding regime (`Wheel+0x160`): past 0.5 m/s of slip,
    /// or locked. What lays a skid mark.
    pub sliding: bool,
    /// How much of the friction circle the tyre uses, 0 to 1 (`+0x170`).
    pub friction_use: f32,
}

#[derive(Clone, Debug)]
pub struct VehicleState {
    pub heading: f32,
    pub longitudinal_speed: f32,
    pub lateral_speed: f32,
    pub yaw_rate: f32,
    pub z: f32,
    pub vertical_speed: f32,
    pub pitch: f32,
    pub roll: f32,
    pub pitch_rate: f32,
    pub roll_rate: f32,
    pub steering_input: f32,
    pub reverse_mode: bool,
    pub reverse_hold: f32,
    pub gear: i32,
    pub engine_rpm: f32,
    pub shift_time: f32,
    pub force_x: f32,
    pub force_y: f32,
    pub engine_force: f32,
    pub slip_angle: f32,
    /// Any wheel carries load.
    pub grounded: bool,
    /// Any wheel is in the original's contact; see `WheelState::in_contact`.
    /// Launches, landings and the air time count from this, so a one-wheel
    /// touchdown rocking in droop is one landing, not launch after launch.
    pub in_contact: bool,
    pub air_time: f32,
    pub launched: bool,
    pub landed: bool,
    pub wheels: [WheelState; 4],
    /// Per-wheel rotation, integrated rather than derived. Empty of meaning
    /// while `VehicleConfig::driveline` is `None`.
    pub wheel_rotation: [WheelRotation; 4],
    pub engine: Option<Engine>,
    pub drive_train: DriveTrain,
    /// Largest slip ratio under a driven wheel this step, so the run log and
    /// eventually the smoke can see a burnout happening.
    pub drive_slip_ratio: f32,
    /// The rear stability's ramp (`PhysMov+0x70`), 0.5 to 1.
    pub stability_ramp: f32,
    /// The rest damping's state (`CRigid+0x90`).
    pub rest_damping: f32,
    /// The steering's counter-steer latch.
    pub counter_latch: bool,
    /// The spool (`0x5AA830`, item 42) fired in the last step.
    pub spooled: bool,
    /// Held by a race's countdown in the last step (`DriveInput::held`).
    pub race_held: bool,
    /// The surface under each wheel (`car_surface`, `Wheel+0x114`), which
    /// the caller sets from the ground each step: its grip, its wheel drag
    /// and, averaged over the wheels down, the aero drag's factor.
    pub wheel_surfaces: [u8; 4],
    /// Item 110's question: how long the automatic has wanted to change up
    /// while the wheels refused it (`car_driveline::upshift_allowed`).
    pub upshift_held: UpshiftHeld,
    /// The draft (`+0x4DC`, `car_draft`), which the caller sets before each
    /// step: the aero drag times `1 - draft` (`0x599170` into the aero
    /// object's `+0xC`, `0x59E620`).
    pub draft: f32,
    /// The hydraulics (`car_hydraulics`), which the caller sets before each
    /// step: each corner's extension, the bounce's amplitudes and whether
    /// the lifted pair is up so the bounce may push.
    pub hydraulics: Hydraulics,
    /// Stability Control (`stability_control`): the caller sets it On or
    /// Off before each step and stamps a strike by another car; the step
    /// runs its clock.
    pub stability: crate::stability_control::Stability,
    /// The wheels' full-bump impulses since it was last taken, tonne
    /// metres a second (`0x5ABB2C..0x5ABB64` into the vehicle's
    /// `+0x370..+0x37C`): the bottom-out's measure (`collision_fx`).
    pub bottom_shock: f32,
    /// `0x5B6300`'s grip on each wheel (`car_launch_grip`): a drag's rated
    /// change and the low-speed wheelspin's squirm. The caller sets its
    /// gates before each step.
    pub launch_grip: crate::car_launch_grip::LaunchGrip,
    /// Each wheel's force along the car at the road after the friction
    /// circle, newtons, the last step's (zero off the ground): what the
    /// next step's body takes its pitch from
    /// (`VehicleConfig::weight_transfer`).
    pub tyre_force_x: [f32; 4],
    /// Each wheel's force across the car at the road, as `tyre_force_x`:
    /// the next step's roll.
    pub tyre_force_y: [f32; 4],
    /// Every wheel's grip times this, the circle's and the slide's: the
    /// firing nitrous's stage (`car_nitrous::Bottle::grip_scale`), 1 but
    /// with an overfilled bottle, times the `grip` cheat's (ours,
    /// `cheat_codes::GRIP_FACTOR`). The caller sets it before each step.
    pub grip_scale: f32,
}

/// What the hydraulics hand the suspension (`0x59E0C0`, `0x5A5384`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hydraulics {
    pub extension: [f32; 4],
    pub bounce: [f32; 4],
    pub ready: bool,
    /// The corners the bounce pushed since the caller set these
    /// (`+0x408..0x40B`, cleared as a frame's steps begin, `0x5B72D0`).
    pub pushed: [bool; 4],
}

/// The automatic wanting to change up and the wheels refusing (item 110:
/// the Miata at Extreme held fourth on its limiter for ten seconds): for
/// how long, in how many steps each wheel was out of the original's
/// contact, and the most slip a wheel had. Cleared when it changes up or
/// no longer wants to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UpshiftHeld {
    pub seconds: f32,
    pub steps: u32,
    pub out: [u32; 4],
    pub slip: f32,
}

impl VehicleState {
    pub fn at(height: f32, heading: f32, idle_rpm: f32) -> Self {
        Self {
            heading,
            longitudinal_speed: 0.0,
            lateral_speed: 0.0,
            yaw_rate: 0.0,
            z: height,
            vertical_speed: 0.0,
            pitch: 0.0,
            roll: 0.0,
            pitch_rate: 0.0,
            roll_rate: 0.0,
            steering_input: 0.0,
            reverse_mode: false,
            reverse_hold: 0.0,
            gear: 1,
            engine_rpm: idle_rpm,
            shift_time: 0.0,
            force_x: 0.0,
            force_y: 0.0,
            engine_force: 0.0,
            slip_angle: 0.0,
            grounded: false,
            in_contact: false,
            air_time: 0.0,
            launched: false,
            landed: false,
            wheels: [WheelState::default(); 4],
            wheel_rotation: [WheelRotation::default(); 4],
            engine: None,
            drive_train: DriveTrain::new(2),
            drive_slip_ratio: 0.0,
            stability_ramp: 1.0,
            rest_damping: 0.0,
            counter_latch: false,
            spooled: false,
            race_held: false,
            wheel_surfaces: [crate::car_surface::ROAD; 4],
            upshift_held: UpshiftHeld::default(),
            draft: 0.0,
            hydraulics: Hydraulics::default(),
            stability: crate::stability_control::Stability::default(),
            bottom_shock: 0.0,
            launch_grip: crate::car_launch_grip::LaunchGrip::default(),
            tyre_force_x: [0.0; 4],
            tyre_force_y: [0.0; 4],
            grip_scale: 1.0,
        }
    }

    pub fn speed(&self) -> f32 {
        self.longitudinal_speed.hypot(self.lateral_speed)
    }

    /// A wheel's slip pair as the car keeps it for its sounds (`car+0x3B4 +
    /// 8i`, the wheel's `+0x100` and `+0x104`): along it the tread's speed
    /// less the road's, m/s, and only while the tyre slides (`0x5A85F0`; 0
    /// at `0x5A8691`), under 0 on a wheel the brake holds; and the
    /// contact's speed across it.
    pub fn slip_pair(&self, config: &VehicleConfig, index: usize) -> [f32; 2] {
        let (wheel, place) = (&self.wheels[index], config.wheels[index]);
        let x = self.longitudinal_speed - self.yaw_rate * place.y;
        let y = self.lateral_speed + self.yaw_rate * (place.x - config.yaw_centre());
        let (sin, cos) = wheel.steer_angle.sin_cos();
        let along = if wheel.sliding {
            wheel.longitudinal_slip
        } else {
            0.0
        };
        [along, cos * y - sin * x]
    }

    /// The body's velocity in the world: its centre's, the point it turns
    /// about (`VehicleConfig::yaw_centre`).
    pub fn world_velocity(&self) -> [f32; 2] {
        let (sin, cos) = self.heading.sin_cos();
        [
            cos * self.longitudinal_speed - sin * self.lateral_speed,
            sin * self.longitudinal_speed + cos * self.lateral_speed,
        ]
    }

    /// The model origin's velocity in the world, which moves the car: the
    /// body's, less the turn about a centre `centre` metres ahead of it.
    pub fn origin_velocity(&self, centre: f32) -> [f32; 2] {
        let (sin, cos) = self.heading.sin_cos();
        let lateral = self.lateral_speed - self.yaw_rate * centre;
        [
            cos * self.longitudinal_speed - sin * lateral,
            sin * self.longitudinal_speed + cos * lateral,
        ]
    }

    pub fn wheel_contacts(&self) -> usize {
        self.wheels.iter().filter(|wheel| wheel.grounded).count()
    }

    /// Wheels in the original's contact. See `WheelState::in_contact`.
    pub fn wheels_in_contact(&self) -> usize {
        self.wheels.iter().filter(|wheel| wheel.in_contact).count()
    }

    pub fn reset(&mut self, height: f32, heading: f32, idle_rpm: f32) {
        *self = Self::at(height, heading, idle_rpm);
    }
}

fn approach(value: f32, target: f32, amount: f32) -> f32 {
    if value < target {
        (value + amount).min(target)
    } else {
        (value - amount).max(target)
    }
}

/// Slip ratio at which longitudinal grip peaks. Past it the tyre is sliding,
/// which is what "lighting them up" means and what the tests assert against
/// rather than a wheel speed picked out of the air.
pub const PEAK_SLIP_RATIO: f32 = 0.12;

/// `0x7FC060`: the original's grip base in free roam, which `0x5A4D80` puts
/// into every wheel's friction every frame (mode 0, not an online drag
/// event). The runtime drove the record's grip at 1.00, 17.6% over the
/// original's; run 0043's "sticky tyres, should slide more" (item 63).
pub const FREE_ROAM_GRIP: f32 = 0.85;

/// The grip base a car drives on (`0x5A4D80`): [`FREE_ROAM_GRIP`] in free
/// roam and every race but a drift, which takes the record's grip whole. The
/// original skips the 0.85 while its drift test is true (`0x89E7D9`, set by
/// the drift's start `0x53F830`, mode 3 of `0x83AAB4`, or the pointers
/// `0x890104` and `0x890114` it is always read with) and its drag test is
/// not (`0x89E7D8`, `0x890108`).
pub fn grip_base(drift_race: bool) -> f32 {
    if drift_race {
        1.0
    } else {
        FREE_ROAM_GRIP
    }
}

/// `0x7FC720`: in the original's friction circle (`0x59D600`) a driven
/// wheel's longitudinal force counts 1.5 times while the axle's torque is
/// forward and the wheel is not locked. At the limit that trades cornering
/// force for traction: throttle costs a driven axle its lateral grip, which
/// is power oversteer on a rear-driven car. Run 0043: "impossible to spin
/// the wheels when turning around and still throttling".
pub const DRIVE_PRIORITY: f32 = 1.5;

/// The friction circle `0x59D600`: `(fx, fy)` held to `limit`, with a driven
/// wheel's `fx` weighted by [`DRIVE_PRIORITY`] as the original weights it.
/// Returns the forces and whether the circle cut them.
///
/// When the circle cuts, both are scaled and `fx` keeps its weighting, so a
/// driven wheel at the limit delivers more traction and less side force than
/// its demand alone would give; when it does not, `fx` is what it was.
pub fn friction_circle(fx: f32, fy: f32, limit: f32, driven: bool) -> (f32, f32, bool) {
    let weighted = if driven { fx * DRIVE_PRIORITY } else { fx };
    let magnitude = weighted.hypot(fy);
    if magnitude > limit && magnitude > 0.001 && limit > 0.0 {
        let scale = limit / magnitude;
        (weighted * scale, fy * scale, true)
    } else {
        (fx, fy, false)
    }
}

/// The rear axle's share of the service brake. Road cars run roughly two
/// thirds at the front because weight transfers forward under braking, and the
/// same split is what lets a driven rear axle spin up against a held car.
const BRAKE_REAR_SHARE: f32 = 0.35;

/// Below this, a car with nothing pressed is brought to rest rather than left
/// creeping. 5 km/h, as asked for.
const CREEP_STOP_SPEED: f32 = 5.0 / 3.6;

/// Metres per second per second the creep is removed at.
const CREEP_STOP_RATE: f32 = 3.0;

/// How much better the lower gear has to be before the gearbox takes it.
/// Without a margin the up and down tests sit either side of one crossing and
/// trade the gearbox back and forth across it.
const DOWNSHIFT_MARGIN: f32 = 1.06;

/// A downshift that would put the engine past this much of the limiter is
/// refused however much torque it promises.
const DOWNSHIFT_HEADROOM: f32 = 0.96;

/// Crankshaft plus flywheel, in kg m^2. The retail `Engine` object carries its
/// own and this runtime does not read it yet; a four-cylinder road car sits
/// near this, and it is the one number in the driveline that is chosen rather
/// than decoded.
const ENGINE_INERTIA: f32 = 0.35;

/// Longitudinal tyre force against slip ratio.
///
/// Rises linearly to the friction limit at a slip ratio of 0.12 and then falls
/// away toward `sliding_fraction` of it. The falloff is the part that matters:
/// without it a spinning wheel delivers exactly as much drive as a gripping
/// one, so wheelspin would be free acceleration and a burnout would launch the
/// car. With it, lighting up the rears costs forward drive, which is why a
/// real burnout holds station and a real power slide scrubs speed.
///
/// `sliding_fraction` is the record's sliding grip over its circle grip, the
/// ratio the original's sliding tyre has (0.82 front, 0.84 rear on the
/// 240SX); it was a fixed 0.62 until 2026-09-26. The curve's shape is still
/// this runtime's: the original has no slip-ratio curve, a gripping wheel is
/// held to the road and one past 0.5 m/s of slip slides (item 63).
fn longitudinal_tyre_force(slip_ratio: f32, capacity: f32, sliding_fraction: f32) -> f32 {
    let sliding_fraction = sliding_fraction.clamp(0.0, 1.0);
    let magnitude = slip_ratio.abs();
    let shape = if magnitude <= PEAK_SLIP_RATIO {
        magnitude / PEAK_SLIP_RATIO
    } else {
        let past = ((magnitude - PEAK_SLIP_RATIO) / (PEAK_SLIP_RATIO * 6.0)).clamp(0.0, 1.0);
        1.0 - (1.0 - sliding_fraction) * past
    };
    slip_ratio.signum() * shape * capacity
}

/// An axle's sliding grip over its circle grip, for [`longitudinal_tyre_force`].
fn sliding_fraction(config: &VehicleConfig, axle: usize) -> f32 {
    config.sliding_grip[axle] / config.grip[axle].max(0.05)
}

fn wrap_angle(value: f32) -> f32 {
    value.sin().atan2(value.cos())
}

fn torque_at(curve: &[(f32, f32); 9], rpm: f32) -> f32 {
    if rpm <= curve[0].0 {
        return curve[0].1;
    }
    for pair in curve.windows(2) {
        if rpm <= pair[1].0 {
            let amount = (rpm - pair[0].0) / (pair[1].0 - pair[0].0).max(1.0);
            return pair[0].1 + (pair[1].1 - pair[0].1) * amount;
        }
    }
    curve[8].1
}

fn wheel_is_driven(wheel: WheelConfig, rear_drive: f32) -> bool {
    if wheel.rear {
        rear_drive > 0.0
    } else {
        rear_drive < 1.0
    }
}

fn driven_wheel_rpm(state: &VehicleState, config: &VehicleConfig) -> Option<f32> {
    let mut angular_sum = 0.0;
    let mut count = 0usize;
    for (wheel, wheel_state) in config.wheels.iter().zip(state.wheels.iter()) {
        if wheel_is_driven(*wheel, config.rear_drive) {
            angular_sum += wheel_state.angular_speed.abs();
            count += 1;
        }
    }
    (count > 0).then(|| angular_sum / count as f32 * 60.0 / TAU)
}

/// The front wheels' angles for the steering's own (`0x59DEF0`, the
/// original's two-wheel Ackermann): the wheel inside the turn takes it
/// whole and the other what a turn wider by the track asks,
/// `L a / (L + a T)`, over the first and last wheels' wheelbase and the
/// front track. A stand-in before it held every turn to 2.86 degrees at
/// least, so a small correction at speed came as a jerk.
fn ackermann_angles(steer: f32, wheels: &[WheelConfig; 4]) -> [f32; 4] {
    let front = |left: bool| {
        wheels
            .iter()
            .find(|wheel| wheel.front && (wheel.y > 0.0) == left)
    };
    let rear = wheels.iter().rfind(|wheel| wheel.rear);
    let (Some(left), Some(right), Some(rear)) = (front(true), front(false), rear) else {
        return [0.0; 4];
    };
    let (wheelbase, track) = (left.x - rear.x, left.y - right.y);
    let inside = steer.abs();
    let outside = wheelbase * inside / (inside * track + wheelbase);
    std::array::from_fn(|index| {
        let wheel = wheels[index];
        if !wheel.front {
            0.0
        } else if steer * wheel.y > 0.0 {
            inside.copysign(steer)
        } else {
            outside.copysign(steer)
        }
    })
}

/// Advance all vehicle forces by one fixed physics step. `contact_heights`
/// contains the road height below each wheel reference, or `None` when that
/// wheel cannot reach a surface from above.
///
/// The ground stays as it is through the step; [`step_over`] asks for it as
/// the car moves on.
pub fn step(
    state: &mut VehicleState,
    config: &VehicleConfig,
    input: DriveInput,
    contact_heights: [Option<f32>; 4],
    dt: f32,
) {
    step_over(
        state,
        config,
        input,
        contact_heights,
        &mut |_, _| contact_heights,
        dt,
    );
}

/// [`step`] with the ground asked for again in each of the suspension's
/// substeps after the first (`0x5B72D0`): `ground` takes the car as it stands
/// then and how far it has moved along the world's x and y since the step
/// began, and answers as `contact_heights` does.
pub fn step_over(
    state: &mut VehicleState,
    config: &VehicleConfig,
    input: DriveInput,
    contact_heights: [Option<f32>; 4],
    ground: &mut dyn FnMut(&VehicleState, [f32; 2]) -> [Option<f32>; 4],
    dt: f32,
) {
    const GRAVITY: f32 = 9.81;
    const TARGET_COMPRESSION: f32 = 0.105;
    const SUSPENSION_TRAVEL: f32 = 0.29;

    let was_in_contact = state.in_contact;
    state.launched = false;
    state.landed = false;
    state.stability.advance(dt);

    // Match the browser automatic: the brake pedal becomes reverse only at
    // walking pace, and releasing reverse brakes a backwards roll to rest.
    let forward = input.throttle.clamp(0.0, 1.0);
    let back = input.brake_reverse.clamp(0.0, 1.0);
    let mut handbrake = input.handbrake.clamp(0.0, 1.0);
    let mut throttle = 0.0;
    let mut service_brake: f32 = 0.0;
    // Both pedals at once is a line lock, not a contradiction, and it is what
    // the requested behaviour: hold the brake, open the throttle, and
    // the driven wheels light up while the car stays put. The ordering below
    // made it unreachable, because `forward` was tested first and `back` never
    // got a look in, so no combination of inputs could produce a standing
    // burnout however good the physics underneath were.
    //
    // Only at low speed. Above walking pace both pedals is someone
    // left-foot-braking into a corner, and there the brake should win.
    if input.held {
        // A race's countdown: the brake full whatever is pressed, and no
        // reverse; the throttle revs the engine in neutral.
        state.reverse_hold = 0.0;
        state.reverse_mode = false;
        throttle = forward;
        service_brake = 1.0;
    } else if let Some(request) = input.gear_request {
        // A racer's driver (`0x5ABBF0`): its gas and brake as written; its
        // reverse a gear of the gearbox below, not this automatic's mode. A
        // car without the decoded driveline keeps the mode for it.
        state.reverse_hold = 0.0;
        state.reverse_mode = request == 0 && config.driveline.is_none();
        throttle = forward;
        service_brake = back;
    } else if forward > 0.02 && back > 0.02 && state.longitudinal_speed.abs() < 4.0 {
        state.reverse_hold = 0.0;
        state.reverse_mode = false;
        throttle = forward;
        service_brake = back;
    } else if forward > 0.02 {
        state.reverse_hold = 0.0;
        if state.longitudinal_speed < -0.45
            || state.reverse_mode && state.longitudinal_speed < -0.12
        {
            service_brake = forward;
        } else {
            state.reverse_mode = false;
            throttle = forward;
        }
    } else if back > 0.02 {
        if state.longitudinal_speed > 0.45 && !state.reverse_mode {
            state.reverse_hold = 0.0;
            service_brake = back;
        } else {
            state.reverse_hold += dt;
            if state.longitudinal_speed < -0.12
                || state.reverse_mode
                || state.longitudinal_speed.abs() < 0.45 && state.reverse_hold >= 0.12
            {
                state.reverse_mode = true;
                throttle = back;
            } else {
                service_brake = back;
            }
        }
    } else {
        state.reverse_hold = 0.0;
        if state.reverse_mode && state.longitudinal_speed < -0.12 {
            service_brake = 1.0;
        } else if state.longitudinal_speed.abs() <= 0.12 {
            state.reverse_mode = false;
        }
    }
    // The full mover's pedals (`0x5ABBF6`, item 180, N58): out of neutral a
    // gas over the brake clears a brake and a handbrake under a half, else a
    // gas under a half goes; both full stay, the burnout. The countdown's
    // neutral takes none of it.
    if config.driveline.is_some() && !input.held {
        (throttle, service_brake, handbrake) = car_driveline::arbitrate_pedals(
            throttle,
            service_brake,
            handbrake,
            state.drive_train.gear == 1,
            false,
        );
    }

    // Independent four-corner spring loads. The wheel reference is the body
    // pose at zero compression; damping uses change in gap, never world Vz.
    let mass = config.mass.max(1.0);
    let spring_mean = ((config.spring[0] + config.spring[1]) * 0.5).max(0.01);
    let damper_mean = ((config.damper[0] + config.damper[1]) * 0.5).max(0.01);
    let base_k = mass * GRAVITY / (4.0 * TARGET_COMPRESSION);
    let inertia_pitch = mass * (config.body[0].powi(2) + config.body[2].powi(2)) / 12.0;
    let inertia_roll = mass * (config.body[1].powi(2) + config.body[2].powi(2)) / 12.0;
    let front_x = config
        .wheels
        .iter()
        .filter(|wheel| wheel.front)
        .map(|wheel| wheel.x)
        .fold(f32::NEG_INFINITY, f32::max);
    let rear_x = config
        .wheels
        .iter()
        .filter(|wheel| wheel.rear)
        .map(|wheel| wheel.x)
        .fold(f32::INFINITY, f32::min);
    let axle_span = (front_x - rear_x).max(0.1);
    let mut compression = [0.0f32; 4];
    let mut compression_rates = [0.0f32; 4];
    let mut nominal_loads = [0.0f32; 4];
    let mut loads = [0.0f32; 4];
    let mut turn_keep = [1.0f32; 4];
    let suspension_reaches_ground = state.pitch.cos() * state.roll.cos() > 0.08;
    let canon_body = match (config.axle_suspension, config.rigid) {
        (Some(axles), Some(rigid)) => Some((axles, rigid)),
        _ => None,
    };

    // The retail aerodynamics (`car_aero`), from the wheels that were down at
    // the end of the last step. The downforce acts along the car's own down
    // axis, 1 m ahead of and behind its centre; the springs carry it into
    // the tyres, which is how the original keeps a car on the road over a
    // crest at speed. Each corner's share raises its load clamp, or the
    // clamp would cut a load the car is really carrying.
    let mut aero_down = 0.0f32;
    let mut aero_pitch = 0.0f32;
    let mut aero_drag_per_speed = 0.0f32;
    let mut aero_share = [0.0f32; 4];
    if let Some(spec) = config.aero {
        let speed = (state.longitudinal_speed.powi(2)
            + state.lateral_speed.powi(2)
            + state.vertical_speed.powi(2))
        .sqrt();
        let alignment = if speed > 1.0e-4 {
            state.longitudinal_speed / speed
        } else {
            0.0
        };
        let up = state.pitch.cos() * state.roll.cos();
        // The original counts the wheels its suspension had in contact
        // (`0x5ABDD5`); this runtime's own body, the ones carrying load.
        let wheels_down = state
            .wheels
            .iter()
            .filter(|wheel| {
                if canon_body.is_some() {
                    wheel.in_contact
                } else {
                    wheel.grounded
                }
            })
            .count();
        let drag_throttle = crate::car_aero::drag_throttle(
            throttle,
            !state.reverse_mode && state.gear >= 1,
            state.engine_rpm,
        );
        let force = crate::car_aero::forces(
            spec,
            speed,
            alignment,
            up,
            wheels_down,
            drag_throttle,
            config.drift.is_some(),
        );
        let scale = config.downforce_scale.max(0.0) * 1000.0;
        let (front, rear) = (force.front * scale, force.rear * scale);
        aero_down = (front + rear) * up;
        aero_pitch = (rear - front) * crate::car_aero::DOWNFORCE_ARM;
        // Grass drags (`0x5A49A0`: the surfaces' factor over the wheels down).
        let down = std::array::from_fn(|index| state.wheels[index].grounded);
        // And the draft takes its share off (`0x59E620`'s `+0xC`).
        aero_drag_per_speed = force.drag_per_speed
            * 1000.0
            * crate::car_surface::aero_factor(state.wheel_surfaces, down)
            * (1.0 - state.draft.clamp(0.0, crate::car_draft::CAP));
        for (share, wheel) in aero_share.iter_mut().zip(config.wheels.iter()) {
            *share = (if wheel.front { front } else { rear }) * 0.5 * up.max(0.0);
        }
    }

    if let Some((axles, rigid)) = canon_body {
        (loads, turn_keep) = canon_suspension(
            state,
            config,
            axles,
            rigid,
            contact_heights,
            ground,
            (aero_down, aero_pitch),
            throttle,
            dt,
        );
    } else {
        // Resolve the hard suspension limit before evaluating spring forces.  v23
        // evaluated a fully compressed spring and then moved the chassis upward;
        // on an overlapping/rising ramp that applied both corrections every
        // substep and could manufacture a large upward launch.  Projection is a
        // position constraint, not an impulse: after it moves the body all gaps
        // and loads below are calculated from the corrected pose.
        let mut bump_stop_projection = 0.0f32;
        if suspension_reaches_ground {
            for (index, contact_height) in contact_heights.iter().enumerate() {
                let Some(contact_height) = *contact_height else {
                    continue;
                };
                let wheel = config.wheels[index];
                let axle = usize::from(wheel.rear);
                let reference_z =
                    state.z + state.pitch.sin() * wheel.x + state.roll.sin() * wheel.y;
                let gap = contact_height - reference_z;
                // The decoded suspension's travel is the record's, about the
                // modelled pose (`0x5A8790`); past its bump end the spring gives
                // no more, and this stop stands in for the body meeting the road.
                let (lowest, maximum_gap) = match config.axle_suspension {
                    Some(axles) => (axles[axle].travel_min, axles[axle].travel_max),
                    None => {
                        let stock_spring = config.spring[axle] / spring_mean;
                        let k = base_k * stock_spring * config.spring_scale[axle].max(0.05);
                        let nominal_load =
                            mass * GRAVITY * if wheel.front { -rear_x } else { front_x }
                                / (axle_span * 2.0);
                        let preload = nominal_load / k.max(1.0);
                        (-preload, SUSPENSION_TRAVEL - preload)
                    }
                };
                if gap <= SUSPENSION_TRAVEL + 0.85 && gap >= lowest {
                    bump_stop_projection = bump_stop_projection.max((gap - maximum_gap).max(0.0));
                }
            }
        }
        if bump_stop_projection > 0.0 {
            state.z += bump_stop_projection.min(0.45);
            // Cancel only motion into the constrained surface.  No positive
            // launch velocity is created by the correction.
            state.vertical_speed = state.vertical_speed.max(0.0);
        }

        for index in 0..4 {
            let wheel = config.wheels[index];
            let previous = state.wheels[index];
            let axle = usize::from(wheel.rear);
            let reference_z = state.z + state.pitch.sin() * wheel.x + state.roll.sin() * wheel.y;
            let Some(contact_height) = contact_heights[index].filter(|_| suspension_reaches_ground)
            else {
                state.wheels[index].grounded = false;
                state.wheels[index].in_contact = false;
                state.wheels[index].normal_load = 0.0;
                state.wheels[index].miss_time += dt;
                state.wheels[index].suspension_offset =
                    approach(previous.suspension_offset, 0.0, 2.4 * dt);
                continue;
            };
            let gap = contact_height - reference_z;
            let nominal_load =
                mass * GRAVITY * if wheel.front { -rear_x } else { front_x } / (axle_span * 2.0);
            if let Some(axles) = config.axle_suspension {
                // The retail corner (`0x5A8790`): `x` is the wheel's offset from
                // the pose the car is modelled in, which `gap` is, clamped to the
                // record's travel; the wheel is in contact down to `travel_min`,
                // and its force comes below, beside its partner's `x`. Until
                // 2026-09-28 the decoded force took `x` from the normalised
                // model's own preload, whose ratios were the tyres' grip lanes,
                // so the car rode on the progressive part of its springs 4 cm
                // up (1.4 to 1.7 times their rate), and the load ceiling cut an
                // Extreme spring 4 cm into bump: runs 0052 to 0057's wobble.
                let travel = axles[axle];
                if gap > SUSPENSION_TRAVEL + 0.85 || gap < travel.travel_min {
                    state.wheels[index].grounded = false;
                    state.wheels[index].in_contact = false;
                    state.wheels[index].normal_load = 0.0;
                    state.wheels[index].miss_time += dt;
                    state.wheels[index].suspension_offset =
                        approach(previous.suspension_offset, 0.0, 2.4 * dt);
                    continue;
                }
                let x = gap.min(travel.travel_max);
                let continuous = previous.in_contact
                    && previous.miss_time == 0.0
                    && (gap - previous.contact_gap).abs() < 0.18;
                let compression_rate = if continuous {
                    let before = previous.contact_gap.min(travel.travel_max);
                    ((x - before) / dt.max(0.000_01)).clamp(-7.0, 7.0)
                } else {
                    // First contact: the corner's closing speed, as below.
                    let corner_descent = state.vertical_speed
                        + state.pitch.cos() * state.pitch_rate * wheel.x
                        + state.roll.cos() * state.roll_rate * wheel.y;
                    (-corner_descent).clamp(-7.0, 7.0)
                };
                compression[index] = x;
                compression_rates[index] = compression_rate;
                nominal_loads[index] = nominal_load;
                state.wheels[index].in_contact = true;
                state.wheels[index].contact_height = contact_height;
                state.wheels[index].contact_gap = gap;
                state.wheels[index].miss_time = 0.0;
                let target_offset = gap.clamp(travel.travel_min, travel.travel_max);
                state.wheels[index].suspension_offset = previous.suspension_offset
                    + (target_offset - previous.suspension_offset).clamp(-8.0 * dt, 8.0 * dt);
                continue;
            }
            let stock_spring = config.spring[axle] / spring_mean;
            let k = base_k * stock_spring * config.spring_scale[axle].max(0.05);
            let preload = nominal_load / k.max(1.0);
            if gap > SUSPENSION_TRAVEL + 0.85 || gap < -preload {
                // Past zero force the spring carries nothing.
                state.wheels[index].in_contact = false;
                state.wheels[index].grounded = false;
                state.wheels[index].normal_load = 0.0;
                state.wheels[index].miss_time += dt;
                state.wheels[index].suspension_offset =
                    approach(previous.suspension_offset, 0.0, 2.4 * dt);
                continue;
            }
            let amount = (preload + gap).clamp(0.0, SUSPENSION_TRAVEL);
            let critical = 2.0 * (k * mass / 4.0).sqrt();
            let damping = 0.68
                * critical
                * (config.damper[axle] / damper_mean)
                * config.damper_scale[axle].max(0.05);
            let continuous = previous.grounded && (gap - previous.contact_gap).abs() < 0.18;
            let compression_rate = if continuous {
                ((gap - previous.contact_gap) / dt.max(0.000_01)).clamp(-7.0, 7.0)
            } else {
                // First frame back in contact, so there is no previous gap to
                // difference. Seeding zero here is what made landings bounce in
                // run 0034: the damper's whole contribution is this rate, so a
                // zero meant the impact took a pure undamped spring impulse,
                // which threw the car back up, which made the next frame airborne
                // again, which seeded zero again.
                //
                // The closing speed is not unknown, though. `gap` is the ground
                // height less `reference_z`, and `reference_z` is written two
                // dozen lines above as `z + pitch.sin() * x + roll.sin() * y`, so
                // differentiating that expression gives the rate exactly. The
                // pitch and roll terms are not a refinement: run 0034's landings
                // arrive at 10 to 13 degrees nose-down, where a 2.5 m wheelbase
                // puts the rear corners half a metre higher than the front and
                // their closing speeds nowhere near the body's.
                let corner_descent = state.vertical_speed
                    + state.pitch.cos() * state.pitch_rate * wheel.x
                    + state.roll.cos() * state.roll_rate * wheel.y;
                (-corner_descent).clamp(-7.0, 7.0)
            };
            let bump_start = SUSPENSION_TRAVEL * 0.78;
            let bump = if amount > bump_start {
                base_k * 5.0 * ((amount - bump_start) / (SUSPENSION_TRAVEL - bump_start)).powi(2)
            } else {
                0.0
            };
            // Clamp against this corner's nominal static load, not the complete
            // vehicle weight.  The old per-wheel `mass * g * 2.5` ceiling allowed
            // four compressed wheels to apply ten times the car's weight and was
            // the direct source of ramp catapults.
            let load = (k * amount + damping * compression_rate + bump)
                .clamp(0.0, nominal_load.max(1.0) * 2.0 + aero_share[index]);
            compression[index] = amount;
            compression_rates[index] = compression_rate;
            nominal_loads[index] = nominal_load;
            loads[index] = load;
            state.wheels[index].grounded = load > 1.0;
            state.wheels[index].in_contact = true;
            state.wheels[index].normal_load = load;
            state.wheels[index].contact_height = contact_height;
            state.wheels[index].contact_gap = gap;
            state.wheels[index].miss_time = 0.0;
            let target_offset = gap.clamp(-preload, SUSPENSION_TRAVEL - preload);
            state.wheels[index].suspension_offset = previous.suspension_offset
                + (target_offset - previous.suspension_offset).clamp(-8.0 * dt, 8.0 * dt);
        }

        if let Some(axles) = config.axle_suspension {
            // The retail force (`0x5A8790`). Every corner is evaluated against its
            // partner because the anti-roll bar acts on the difference across an
            // axle; a partner out of contact stands at `travel_min`, where the
            // retail code leaves its clamped `x`.
            //
            // The decoded rate is in kN/m and the corner load wanted here is in N,
            // hence the thousand. The preload is the corner's static share and
            // its downforce (`0x5AB990`), so the car rides at its modelled pose at
            // any speed. The ceiling is the most the spring gives at the end of
            // its travel (ours: the retail force has none; it bounds a damper
            // spike, which the 2.5 times the static load it replaces did long
            // before an Extreme spring was 4 cm into its travel).
            for [left, right] in [[0usize, 1usize], [3usize, 2usize]] {
                for (index, partner) in [(left, right), (right, left)] {
                    if !state.wheels[index].in_contact || state.wheels[index].miss_time > 0.0 {
                        continue;
                    }
                    let rear = usize::from(config.wheels[index].rear);
                    let axle = axles[rear];
                    let scale = config.spring_scale[rear].max(0.05);
                    let scaled = AxleSuspension {
                        rate: axle.rate * scale,
                        damper_positive: axle.damper_positive * config.damper_scale[rear].max(0.05),
                        damper_negative: axle.damper_negative * config.damper_scale[rear].max(0.05),
                        ..axle
                    };
                    let partner_x = if state.wheels[partner].in_contact {
                        compression[partner]
                    } else {
                        axle.travel_min
                    };
                    let preload = (nominal_loads[index] + aero_share[index]) / 1000.0;
                    let load = car_suspension::corner_force_preloaded(
                        scaled,
                        compression[index],
                        compression_rates[index],
                        partner_x,
                        preload,
                    ) * 1000.0;
                    let ceiling = car_suspension::full_bump_force(scaled, preload) * 1000.0;
                    loads[index] = load.clamp(0.0, ceiling.max(1.0));
                    state.wheels[index].grounded = loads[index] > 1.0;
                    state.wheels[index].normal_load = loads[index];
                }
            }
        } else {
            // Conservative equal-and-opposite sway coupling, matching the browser.
            for [left, right] in [[0usize, 1usize], [3usize, 2usize]] {
                if !state.wheels[left].grounded || !state.wheels[right].grounded {
                    continue;
                }
                let axle = usize::from(config.wheels[left].rear);
                let bar = (compression[left] - compression[right])
                    * base_k
                    * 0.16
                    * (config.spring[axle] / spring_mean)
                    * config.spring_scale[axle].max(0.05);
                loads[left] = (loads[left] + bar).max(0.0);
                loads[right] = (loads[right] - bar).max(0.0);
                state.wheels[left].normal_load = loads[left];
                state.wheels[right].normal_load = loads[right];
            }
        }

        let total_load: f32 = loads.iter().sum();
        let pitch_moment: f32 = loads
            .iter()
            .zip(config.wheels.iter())
            .map(|(force, wheel)| force * wheel.x)
            .sum();
        let roll_moment: f32 = loads
            .iter()
            .zip(config.wheels.iter())
            .map(|(force, wheel)| force * wheel.y)
            .sum();
        let grounded_count = loads.iter().filter(|load| **load > 1.0).count();
        state.vertical_speed += ((total_load - aero_down) / mass - GRAVITY) * dt;
        let contact_damping = if grounded_count > 0 { 1.0 } else { 0.04 };
        state.pitch_rate = ((state.pitch_rate + (pitch_moment + aero_pitch) / inertia_pitch * dt)
            * (-2.2 * contact_damping * dt).exp())
        .clamp(-3.0, 3.0);
        state.roll_rate = ((state.roll_rate + roll_moment / inertia_roll * dt)
            * (-2.5 * contact_damping * dt).exp())
        .clamp(-3.0, 3.0);
        state.z += state.vertical_speed * dt;
        state.pitch = wrap_angle(state.pitch + state.pitch_rate * dt);
        state.roll = wrap_angle(state.roll + state.roll_rate * dt);
    }
    let grounded_count = loads.iter().filter(|load| **load > 1.0).count();
    state.grounded = grounded_count > 0;
    state.in_contact = state.wheels.iter().any(|wheel| wheel.in_contact);
    state.launched = was_in_contact && !state.in_contact;
    state.landed = !was_in_contact && state.in_contact;
    state.air_time = if state.in_contact {
        0.0
    } else {
        state.air_time + dt
    };

    let requested_steer = input.steer.clamp(-1.0, 1.0);
    // The original's tyre and chassis drive when its lanes and the driveline
    // are both there.
    let canon = match (&config.chassis, &config.driveline) {
        (Some(chassis), Some(spec)) => Some((chassis, spec)),
        _ => None,
    };
    let center_steer = if let Some(angle) = input.steer_angle {
        // A driver's own angle (`drag_lanes`): the steering word as it is,
        // within the 45 degrees every steering is held to.
        let limit = 45f32.to_radians();
        let angle = angle.clamp(-limit, limit);
        state.steering_input = angle / limit;
        angle
    } else if let Some((chassis, _)) = canon {
        // `0x4061C0`, a driving wheel's (Pad steering Off): the stick
        // straight through its curve, no rate limit, the lock falling with
        // speed.
        let speed = state.speed();
        let beta = body_slip(state);
        state.counter_latch = crate::car_tyre::counter_latch(state.counter_latch, beta, speed);
        state.steering_input = requested_steer;
        crate::car_tyre::steering_angle(
            requested_steer,
            speed,
            throttle,
            service_brake,
            handbrake,
            chassis.steering,
            beta,
            state.counter_latch,
        )
    } else {
        // No tyre to steer (no record's lanes): the wheels stay straight.
        state.steering_input = requested_steer;
        0.0
    };
    let steer_angles = ackermann_angles(center_steer, &config.wheels);

    let mut driven_radius_sum = 0.0;
    let mut driven_count = 0usize;
    for wheel in config.wheels {
        if wheel_is_driven(wheel, config.rear_drive) {
            driven_radius_sum += wheel.radius;
            driven_count += 1;
        }
    }
    let driven_radius = driven_radius_sum / driven_count.max(1) as f32;
    let gears = if config.gears.is_empty() {
        &[1.0][..]
    } else {
        config.gears.as_slice()
    };
    state.gear = state.gear.clamp(1, gears.len() as i32);
    state.shift_time = (state.shift_time - dt).max(0.0);
    let reverse = state.reverse_mode;
    let mut ratio = if reverse {
        config.reverse_ratio.abs()
    } else {
        gears[(state.gear - 1) as usize].abs()
    };
    let road_wheel_rpm = state.longitudinal_speed.abs() / driven_radius.max(0.1) * 60.0 / TAU;
    let measured_wheel_rpm = driven_wheel_rpm(state, config).unwrap_or(road_wheel_rpm);
    // Imported/reset states can have road speed before the persistent wheel
    // state has seen a step. Use kinematic RPM for that one cold-start case.
    let wheel_rpm = if measured_wheel_rpm < 1.0 && road_wheel_rpm > 1.0 {
        road_wheel_rpm
    } else {
        measured_wheel_rpm
    };
    // Shaft torque per wheel, and the engine speed, either from the decoded
    // driveline or from the kinematic readout this runtime used until v39.
    let mut wheel_torques = [0.0f32; 4];
    // The engine's inertia while state 3 locks it to the driven wheels
    // (`canon_grounded`); `None` while it runs on its own.
    let mut engine_lock = None::<f32>;
    // The engine's own torque handed to the driven wheels while state 3
    // locks them, at the crank (`0x594CB0`'s state 3); 0 otherwise.
    let mut locked_torque = 0.0f32;
    let total_drive;
    if let Some(spec) = &config.driveline {
        let engine = state.engine.get_or_insert_with(|| Engine::at_idle(spec));
        engine.boost = input.nitrous.max(0.0);
        // The engine's throttle, with the original's floor (`0x5ABBF0`, item
        // 75); the tyres and the body keep the pedal's.
        let throttle = car_driveline::engine_throttle(
            throttle,
            !reverse && state.drive_train.gear >= 2,
            engine.rpm(),
        );
        // The shift walks the retail states: clutch out, the new ratio, then
        // the clutch at 0.7 until the engine is within the lock-up band of the
        // driveline. Nothing reads the engine for another shift until then,
        // which is what stops run 0029's `1 -> 3`, `2 -> 4` and `2 -> 1` at
        // 81 km/h; v53 did it by snapping the engine onto the new ratio.
        // Which way the gear drives the car: reverse turns it round.
        let direction = if reverse { -1.0 } else { 1.0 };
        // Along the gear: a car rolling against it reads negative.
        let driveline = state
            .drive_train
            .driven_wheel_speed(spec, &state.wheel_rotation)
            * direction;
        // The original's clutch flag where the driver writes it (N76 C01);
        // else the handbrake's clutch (ours, item 88): out while it is held,
        // the engine free; back in on release, slipping.
        match input.clutch_flag {
            Some(flag) => state.drive_train.flag_clutch(flag),
            None => state
                .drive_train
                .hold_clutch(input.handbrake_clutch && handbrake > 0.5 && !reverse),
        }
        let _ = state
            .drive_train
            .update(spec, dt, engine.angular_velocity, driveline, throttle);
        // The shift decision reads the engine's own speed, and the engine is
        // tied to the driven wheels through the clutch, so a spinning wheel
        // carries it to the shift point just as the retail engine is carried.
        // What stops that becoming an upshift is `upshift_allowed`: the
        // retail gearbox refuses to change up while any wheel is off the
        // ground or spinning, and so does this one now.
        // What a drag rates a change up against (`0x5AA960`): the gear and
        // the shift before this step's decision.
        let gear_before = state.drive_train.gear;
        let target_before = state.drive_train.shift_target;
        let shifting_before = state.drive_train.is_shifting();
        let released = state.race_held && !input.held;
        state.race_held = input.held;
        if input.held {
            // A race's countdown: neutral asked for every step, in either
            // transmission.
            state.drive_train.requested = Some(1);
            state.drive_train.follow_request();
        } else if input.manual {
            if released {
                // GO: first asked for (`0x407310`: `+0x1E4` = 2).
                state.drive_train.requested = Some(2);
            }
            // The human driver's reverse (`human_pedals`, `0x407CBE`): the
            // request reverse, which the shifts leave be; let go, first
            // (`0x407310`).
            match input.gear_request {
                Some(0) => state.drive_train.requested = Some(0),
                Some(_) if state.drive_train.requested == Some(0) => {
                    state.drive_train.requested = Some(2);
                }
                _ => {}
            }
            // Manual (`SHOPS2.md` 1.1): Shift Up and Shift Down move a
            // request, from the top gear down to neutral, and the gearbox
            // follows it with no check of speed. A change down past the
            // limiter is taken: the engine is held there
            // (`Engine::apply_limits`) while the car slows, until the two
            // speeds meet, as asked after v57. Reverse stays the
            // runtime's, off the brake at a crawl, and leaving it selects
            // first (`0x407310`).
            if reverse {
                state.drive_train.requested = Some(2);
            } else {
                if state.drive_train.requested.is_none() {
                    state.drive_train.requested = Some(state.drive_train.gear.max(1));
                }
                if input.shift != 0 {
                    state
                        .drive_train
                        .request(input.shift, spec.gear_ratios.len() - 1);
                }
                state.drive_train.follow_request();
            }
        } else if let Some(gear) = input.gear_request.filter(|&gear| gear >= 0) {
            // A racer's explicit gear (`0x5AACA1`): the gearbox's target, no
            // check of speed; the clutch's states take it there.
            state.drive_train.requested = Some(gear as usize);
            state.drive_train.follow_request();
        } else {
            state.drive_train.requested = None;
        }
        // The player's hold (ours); the original's flag is state 1 too, in
        // which `0x5AA960` chooses nothing but first.
        let flagged = state.drive_train.flag;
        let held = state.drive_train.clutch_held() && !flagged;
        if !input.manual
            && !input.held
            && !reverse
            && state.drive_train.requested.is_none()
            && (!state.drive_train.is_shifting() || held || flagged)
        {
            let gear = state.drive_train.gear;
            // The speed `ChangeGear` (`0x5AA960`) reads is the engine's
            // (N76 G03), and in its state 3 the engine is locked to the
            // driveline. Here too while the lock holds (`canon_grounded`);
            // short of it the launch clutch slips, which the original has
            // no state for (ours): engaged, the driveline's speed decides,
            // and open, the engine's, as before. An engine read 100 to 160
            // rpm off the driveline was what ate the room between an
            // upshift's landing and the downshift (runs 0077 and 0078).
            let engaged = state
                .drive_train
                .engagement(state.longitudinal_speed * direction, throttle)
                >= 1.0;
            // Held, the handbrake has the driven wheels: the gear follows the
            // road, so the clutch comes back in on one that suits it (ours,
            // item 88).
            let now = if held {
                spec.road_engine_speed(state.longitudinal_speed.max(0.0), gear)
            } else if state.drive_train.locked || !engaged {
                engine.angular_velocity
            } else {
                driveline
            };
            // The engine's own range (`0x5AA760` clamps it there), so a
            // driveline at rest never reads as the zero that takes first to
            // neutral.
            let now = now.clamp(spec.idle, spec.limit);
            let wheels_grip = car_driveline::upshift_allowed(
                std::array::from_fn(|index| state.wheels[index].in_contact),
                std::array::from_fn(|index| state.wheels[index].longitudinal_slip),
            );
            // The original's choice (`0x5AA960`, N76 G04): the change-up
            // point with its offset, refused without falling through while a
            // wheel spins or is off the ground; else at or under both
            // change-down points. Only in state 3, the player's hold
            // excepted (ours); under the flag, first from neutral alone.
            let ask = |grip: bool| {
                spec.automatic(
                    gear,
                    now,
                    !flagged,
                    throttle,
                    state.drive_train.offsets,
                    // `T+0xCC`, the change-down threshold's offset
                    // (`0x59468E`): a drag racer's skill's low end.
                    state.drive_train.ranges[0][0],
                    input.drag,
                    grip,
                )
            };
            let choice = ask(wheels_grip);
            let wants_up = ask(true) == car_driveline::Automatic::Up;
            match choice {
                // Auto from Manual's neutral: first.
                car_driveline::Automatic::First => state.drive_train.begin_shift(2),
                car_driveline::Automatic::Up => state.drive_train.begin_shift(gear + 1),
                car_driveline::Automatic::Down => state.drive_train.begin_shift(gear - 1),
                car_driveline::Automatic::Hold => {}
            }
            if wants_up && !wheels_grip {
                let held = &mut state.upshift_held;
                held.seconds += dt;
                held.steps += 1;
                for (index, wheel) in state.wheels.iter().enumerate() {
                    if !wheel.in_contact {
                        held.out[index] += 1;
                    }
                    held.slip = held.slip.max(wheel.longitudinal_slip);
                }
            } else {
                state.upshift_held = UpshiftHeld::default();
            }
        }
        state.gear = state.drive_train.gear as i32 - 1;
        if input.drag {
            drag_step(
                &mut state.drive_train,
                engine,
                spec,
                (gear_before, target_before, shifting_before),
                input.drag_class,
                dt,
            );
        } else {
            engine.kick = 1.0;
            engine.heat_share = 1.0;
        }
        // What the wheels were turning at when this step began. The engine is
        // advanced against that, not set from it, and what comes back is the
        // torque the coupling actually carried.
        let demanded = state
            .drive_train
            .driven_wheel_speed(spec, &state.wheel_rotation);
        // Not `drive_train.clutch`: that is only the shift's own disengagement
        // and is 1.0 the rest of the time, which shut the clutch on a stopped
        // car and fed idle torque to the driven wheels for ever. `engagement`
        // adds the launch clutch the retail gearbox has.
        // The road's speed along the gear (item 87): a car rolling against
        // it with nothing asked rolls free, as the original's open clutch
        // leaves it; closed, the engine's braking drove it back.
        let neutral = state.drive_train.gear == 1;
        let engine_inertia = canon.map_or(ENGINE_INERTIA, |(chassis, _)| {
            (chassis.engine_inertia * 1000.0).max(0.05)
        });
        let grounded: [bool; 4] = std::array::from_fn(|index| state.wheels[index].grounded);
        let transmitted = if state.drive_train.is_shifting() {
            // The slipping clutch (`0x594CB0`, `SHOPS2.md` 1.3 and 1.5, item
            // 75): the wheels take it through the ratios, the engine its
            // reaction, a quarter a wheel on the ground and never less than a
            // quarter (`0x594A30`), and its own torque at the shift's factor.
            let reaction = (0.25 * grounded.iter().filter(|&&down| down).count() as f32).max(0.25);
            let torque = state.drive_train.clutch_torque(
                spec,
                engine.angular_velocity,
                demanded * direction,
                reaction,
                engine_inertia,
                driveline_inertia(config, spec, state.drive_train.gear, canon.is_some()),
                dt,
            );
            // Held by the handbrake the engine is as free as in neutral.
            let free = neutral || state.drive_train.clutch_held();
            engine.slip(
                spec,
                state.drive_train.clutch,
                if free { 0.0 } else { reaction * torque },
                throttle,
                free,
                engine_inertia,
                first_class(state.drive_train.gear, &input),
                dt,
            );
            wheel_torques = state.drive_train.shaft_torques(
                spec,
                torque * direction,
                &state.wheel_rotation,
                grounded,
            );
            state.drive_train.locked = false;
            torque
        } else if neutral {
            // Neutral: nothing reaches the wheels and the engine runs free on
            // its own torque and braking (`0x5A1400` locks the clutch factor
            // at once in it). The launch clutch's coupling held it against
            // the driveline's zero, so a throttle floored in neutral stalled
            // near 2,300 rpm.
            engine.slip(
                spec,
                state.drive_train.clutch,
                0.0,
                throttle,
                true,
                engine_inertia,
                None,
                dt,
            );
            wheel_torques = [0.0; 4];
            state.drive_train.locked = false;
            0.0
        } else {
            // Along the gear: reverse's own ratio (`+0x3C` 0) is negative,
            // so a car rolling back runs along it.
            let along_road = if state.drive_train.gear == 0 {
                -1.0
            } else {
                1.0
            };
            let clutch = state
                .drive_train
                .engagement(state.longitudinal_speed * direction * along_road, throttle);
            // State 3 (`0x594DA0`): with the clutch fully in, the original
            // solves the engine and the driven wheels into one acceleration,
            // the clutch's torque what makes the two equal, so the engine
            // turns with the wheels and its inertia rides on them. Here the
            // two are locked (`canon_grounded`): the engine's own torque goes
            // to the wheels, its inertia is carried by the driven wheels and
            // its speed is theirs each substep. The pull it had instead
            // (`Engine::drive`'s lock-up at 24 a second) let an Extreme
            // engine's torque run it 600 to 900 rpm over the wheels, onto the
            // limiter while the car still gained speed and the Auto, reading
            // the driveline, waited (item 110). Entering the lock, the two
            // meet by their inertias, as the spool's lock meets them.
            let along = demanded * direction;
            // The original's state 3 runs each substep whether or not a
            // wheel is down; until the runs after v64 the lock asked for the
            // ground here, and in the air each driven wheel took the engine's
            // whole torque on its own inertia while the engine followed at 24
            // a second, a wheel spinning to 143 m/s of slip (item 148).
            let lock = !reverse
                && canon.is_some()
                && car_driveline::DriveTrain::lockup(spec, along, clutch) >= 1.0;
            if lock {
                if !state.drive_train.locked {
                    let gear = state.drive_train.gear;
                    let wheels = driveline_inertia(config, spec, gear, true);
                    let met = (engine_inertia * engine.angular_velocity + wheels * along)
                        / (engine_inertia + wheels).max(1e-6);
                    let gap = met - along;
                    for (pair, final_drive, is_driven) in [
                        (
                            [0usize, 1usize],
                            spec.final_drive_front,
                            spec.front_is_driven(),
                        ),
                        (
                            [2usize, 3usize],
                            spec.final_drive_rear,
                            spec.rear_is_driven(),
                        ),
                    ] {
                        let ratio = spec.gear_ratio(gear) * final_drive;
                        if !is_driven || ratio.abs() < 1e-3 {
                            continue;
                        }
                        for index in pair {
                            state.wheel_rotation[index].angular_velocity += gap / ratio;
                        }
                    }
                    engine.angular_velocity = met;
                    engine.apply_limits(spec);
                    state.drive_train.locked = true;
                }
                engine_lock = Some(engine_inertia);
                let transmitted =
                    engine.own_torque(spec, state.drive_train.clutch, throttle, false)
                        * config.engine_force_scale.max(0.0);
                wheel_torques = state.drive_train.wheel_torques(
                    spec,
                    transmitted * direction,
                    &state.wheel_rotation,
                    grounded,
                );
                locked_torque = transmitted * direction;
                transmitted
            } else {
                state.drive_train.locked = false;
                let transmitted = engine.drive_in(
                    spec,
                    demanded,
                    clutch,
                    throttle,
                    neutral,
                    engine_inertia,
                    first_class(state.drive_train.gear, &input),
                    dt,
                ) * config.engine_force_scale.max(0.0);
                wheel_torques = state.drive_train.wheel_torques(
                    spec,
                    transmitted * direction,
                    &state.wheel_rotation,
                    grounded,
                );
                transmitted
            }
        };
        state.engine_rpm = engine.rpm();
        state
            .drive_train
            .latch_clutch(throttle, demanded * direction, spec.idle);
        let along_road = if state.drive_train.gear == 0 {
            -1.0
        } else {
            1.0
        };
        total_drive = transmitted * direction * along_road / driven_radius.max(0.1);
    } else {
        state.engine_rpm = (wheel_rpm * ratio * config.final_drive.abs()).max(config.idle_rpm);
        if !reverse && state.shift_time <= 0.0 {
            if state.engine_rpm > config.red_line_rpm * 0.96 && state.gear < gears.len() as i32 {
                state.gear += 1;
                state.shift_time = 0.16;
            } else if state.engine_rpm < (config.idle_rpm * 1.75).max(config.red_line_rpm * 0.38)
                && state.gear > 1
            {
                state.gear -= 1;
                state.shift_time = 0.12;
            }
            ratio = gears[(state.gear - 1) as usize].abs();
            state.engine_rpm = (wheel_rpm * ratio * config.final_drive.abs()).max(config.idle_rpm);
        }
        state.engine_rpm = state.engine_rpm.min(config.limiter_rpm);
        let engine_torque = if state.engine_rpm >= config.limiter_rpm {
            0.0
        } else {
            torque_at(&config.torque_curve, state.engine_rpm) * (1.0 + input.nitrous.max(0.0))
        };
        total_drive = (if reverse { -1.0 } else { 1.0 })
            * throttle
            * engine_torque
            * ratio
            * config.final_drive.abs()
            * 0.86
            * config.engine_force_scale.max(0.0)
            / driven_radius.max(0.1)
            * if state.shift_time > 0.0 { 0.18 } else { 1.0 };
    }
    state.engine_force = if state.grounded { total_drive } else { 0.0 };

    let brake_force = service_brake * mass * 11.5;
    let handbrake_force = handbrake * mass * 8.5;
    let mut force_x = 0.0;
    let mut force_y = 0.0;
    state.drive_slip_ratio = 0.0;
    let road_forces = [0.0f32; 4];

    if let (true, Some((chassis, spec))) = (state.grounded, canon) {
        let (fx, fy) = canon_grounded(
            state,
            config,
            chassis,
            spec,
            &CanonStep {
                steer_angles,
                loads,
                turn_keep,
                wheel_torques,
                throttle,
                brake: service_brake,
                handbrake,
                mass,
                drag_per_speed: config.aero.map(|_| aero_drag_per_speed),
                engine_lock,
                engine_torque: locked_torque,
                class: input.drag_class.unwrap_or(3),
            },
            dt,
        );
        force_x = fx;
        force_y = fy;
    } else {
        // Preserve inertial flight direction while allowing the body to keep
        // its existing yaw. Steering and brakes have no mid-air authority;
        // nor on the ground for a car with no tyre (no record's lanes).
        for index in 0..4 {
            let wheel_config = config.wheels[index];
            let wheel = &mut state.wheels[index];
            wheel.lateral_force *= (-dt / 0.05).exp();
            wheel.steer_angle = steer_angles[index];
            wheel.saturated = false;
            let drive_share = if wheel_config.rear {
                config.rear_drive / 2.0
            } else {
                (1.0 - config.rear_drive) / 2.0
            };
            let radius = wheel_config.radius.max(0.1);
            if service_brake > 0.02 || wheel_config.rear && handbrake > 0.05 {
                wheel.angular_speed = approach(wheel.angular_speed, 0.0, 180.0 * dt);
            } else if drive_share > 0.0 && throttle > 0.02 {
                let wheel_inertia = (0.5 * 18.0 * radius * radius).max(0.55);
                wheel.angular_speed += total_drive * drive_share * radius / wheel_inertia * dt;
            } else {
                wheel.angular_speed *= (-0.18 * dt).exp();
            }
            let maximum_wheel_speed =
                config.limiter_rpm / (ratio * config.final_drive.abs()).max(0.1) * TAU / 60.0;
            wheel.angular_speed = wheel
                .angular_speed
                .clamp(-maximum_wheel_speed, maximum_wheel_speed);
            wheel.longitudinal_slip = wheel.angular_speed * radius;
            wheel.rotation = (wheel.rotation + wheel.angular_speed * dt) % TAU;
        }
        state.yaw_rate *= (-0.06 * dt).exp();
    }

    let canon_turned_the_wheels = canon.is_some() && state.grounded;
    if let Some(spec) = config
        .driveline
        .as_ref()
        .filter(|_| !canon_turned_the_wheels)
    {
        // Every wheel turns, on the ground or off it. An airborne wheel has no
        // road force to react against, so the engine's torque goes entirely
        // into spinning it up and only drag brings it back; locked, the
        // engine's inertia turns with the driven wheels (item 148).
        let carried = engine_lock.map_or([0.0; 4], |inertia| {
            state.drive_train.reflected_inertia(spec, inertia)
        });
        for index in 0..4 {
            let radius = spec.wheel_radius[index].max(0.05);
            let inertia = spec.wheel_inertia[index].max(0.01) + carried[index];
            let rear = config.wheels[index].rear;
            let rotation = &mut state.wheel_rotation[index];
            // The brake acts on the wheel, not on the body. That is what lets
            // it lock: once the wheel stops the slip ratio saturates and the
            // tyre force stops growing instead of rising without limit.
            // `brake_force` was calibrated as a force applied straight to the
            // body, where dividing it across the supported wheels was right.
            // Through the wheel it has to be a torque large enough to actually
            // stop the wheel turning, or full brake never locks anything and
            // the tyre is left deciding on its own.
            //
            // Split front to rear the way every road car does. It is not just
            // realism: with the brake shared equally the rear axle could hold
            // more torque than the engine delivers at stall, so brake and
            // throttle together simply held the car still and no amount of
            // engine would light the tyres. A front-biased brake locks the
            // front axle hard and lets the driven rear break away, which is
            // the line lock the game has.
            let share = if rear {
                BRAKE_REAR_SHARE
            } else {
                1.0 - BRAKE_REAR_SHARE
            };
            // A brake is dissipative: it can take angular velocity away and
            // it can hold a wheel at zero, but it can never drive one.
            //
            // `signum()` returns 1.0 for +0.0 and -1.0 for -0.0, so a
            // stationary wheel under the brake used to be handed a full
            // brake torque with an arbitrary sign, and the front axle - which
            // carries the larger share - was pushed one way, latched by
            // stiction, broken out again and pushed back. Run 0033 reads
            // `front_wheel_slip 1.535` at 0.8 km/h on an axle the 240SX does
            // not drive at all (`bias 1.00`, so `front_is_driven` is false
            // and `wheel_torques` gives the front pair exactly zero). That is
            // the wheels looking "under power" while braking rather than
            // rolling.
            //
            // Capping the magnitude at what would bring the wheel to a stop
            // this step keeps a full-force brake locking the wheel, which is
            // what the line lock below depends on, without ever pushing it
            // past zero and out the other side.
            let brake_capacity =
                (brake_force * share + handbrake_force * f32::from(rear) * 0.5) * radius;
            let stopping_torque = (rotation.angular_velocity.abs() * inertia / dt.max(1e-4)).abs();
            let brake_torque =
                -rotation.angular_velocity.signum() * brake_capacity.min(stopping_torque);
            let applied = wheel_torques[index] + brake_torque;
            let acceleration = rotation.angular_acceleration(
                applied,
                road_forces[index],
                radius,
                inertia,
                crate::car_surface::get(state.wheel_surfaces[index]).drag,
            );
            rotation.integrate(acceleration, dt);
            // Latch the wheel at a standstill rather than letting it hunt
            // around zero. See `WheelRotation::apply_stiction`.
            rotation.apply_stiction(state.longitudinal_speed, applied, radius);
        }
        // Locked in the air (`0x594DA0`, the spool's pair `0x5A12D0`): a
        // driven pair with both wheels off the ground turns as one, and the
        // engine at their speed, held to its limits, holds them there. Apart,
        // nothing held the difference between the two, and the limiter's
        // cut every other step drove it.
        if engine_lock.is_some() {
            for pair in [[0usize, 1usize], [2usize, 3usize]] {
                let driven = wheel_is_driven(config.wheels[pair[0]], config.rear_drive);
                let off = !state.wheels[pair[0]].grounded && !state.wheels[pair[1]].grounded;
                if driven && off {
                    let mean = 0.5
                        * (state.wheel_rotation[pair[0]].angular_velocity
                            + state.wheel_rotation[pair[1]].angular_velocity);
                    state.wheel_rotation[pair[0]].angular_velocity = mean;
                    state.wheel_rotation[pair[1]].angular_velocity = mean;
                }
            }
            let driveline = state
                .drive_train
                .driven_wheel_speed(spec, &state.wheel_rotation);
            if let Some(engine) = state.engine.as_mut() {
                engine.angular_velocity = driveline;
                engine.apply_limits(spec);
                let held = engine.angular_velocity;
                if driveline.abs() > 1.0e-3 && (held - driveline).abs() > 1.0e-3 {
                    let keep = held / driveline;
                    for index in 0..4 {
                        if wheel_is_driven(config.wheels[index], config.rear_drive) {
                            state.wheel_rotation[index].angular_velocity *= keep;
                        }
                    }
                }
            }
        }
    }

    if let Some(spec) = config.driveline.as_ref() {
        // Publish the integrated rotation into the per-wheel state the rest
        // of the runtime and the run log read.
        for index in 0..4 {
            let radius = spec.wheel_radius[index].max(0.05);
            // Against the wheel's own contact patch, not the body: through a
            // corner the outside wheel's road is faster than the car's centre
            // and the inside wheel's slower, and measured against the body
            // the inside one read as spinning while it was only rolling.
            let road = if state.wheels[index].grounded {
                state.wheels[index].contact_speed
            } else {
                state.longitudinal_speed
            };
            state.wheels[index].angular_speed = state.wheel_rotation[index].angular_velocity;
            state.wheels[index].longitudinal_slip =
                state.wheel_rotation[index].angular_velocity * radius - road;
            state.wheels[index].rotation = state.wheel_rotation[index].angle;
        }
    }

    state.force_x = force_x;
    state.force_y = force_y;
    let old_world = state.world_velocity();
    state.heading = wrap_angle(state.heading + state.yaw_rate * dt);
    if !state.grounded {
        // Re-express unchanged world velocity in the newly yawed body frame.
        let (sin, cos) = state.heading.sin_cos();
        let damping = (-0.025 * dt).exp();
        state.longitudinal_speed = (cos * old_world[0] + sin * old_world[1]) * damping;
        state.lateral_speed = (-sin * old_world[0] + cos * old_world[1]) * damping;
    }
    state.slip_angle = state
        .lateral_speed
        .atan2(state.longitudinal_speed.abs().max(1.0));
    // The last word on RPM, and until v39 it was the only one that counted:
    // whatever the block above decided, this recomputed it from road speed and
    // overwrote it. With a decoded driveline the engine owns its own speed and
    // this line must not run at all.
    if config.driveline.is_none() {
        state.engine_rpm = driven_wheel_rpm(state, config)
            .unwrap_or(0.0)
            .mul_add(ratio * config.final_drive.abs(), 0.0)
            .max(config.idle_rpm)
            .min(config.limiter_rpm);
    }
    // The gear the rest of the runtime reads: -1 in reverse, 0 in Manual's
    // neutral (the gearbox's index 1), and the forward gears from 1. Until
    // the runs after v64 neutral read as first here, so the start line's
    // backfire, which asks for neutral, never fired (item 115).
    let reverse_gear = config.driveline.is_some() && state.drive_train.gear == 0;
    state.gear = if reverse || reverse_gear {
        -1
    } else if config.driveline.is_some() {
        state.gear.max(0)
    } else {
        state.gear.max(1)
    };
}

/// The body's slip angle as the original measures it (`0x591D90`): the
/// heading less the direction of travel, radians, and 0 below 1 m/s.
/// The original's suspension and body, vertically (item 118, research note O1a
/// and O1b, `tools/research-open/OPEN.md`): returns each corner's load, N.
///
/// What the original does and this follows: the preload once a frame, the
/// car's weight at 9.8 and the aero's `+0x37C` share split about the centre
/// of gravity (`0x5AB990`), not the downforce, which the springs carry by
/// compressing; then each corner in turn (`0x5B04D0`, so the second of a
/// pair reads the first's new travel), its travel clamped, its rate the clamped travel's change, its
/// force with no ceiling (`0x5A8790`); a corner at the end of bump closing
/// on the road takes `0.225 m v` (`0x5ABB00`, `0x59E1A0`) where this runtime
/// lifted the car; gravity 9.8; the body turning about its centre of
/// gravity on the record's inertia; the angular table, the rest damping and
/// the slow-spin band (`0x59C1E0`, `0x5A5B60`) for the exponential damping
/// and the 3 rad/s caps this runtime had.
///
/// The step is cut as the original cuts a frame, into parts of at most
/// 4.4 ms (`0x7FC070`, `0x5B72D0`), each on the ground its wheels find then.
/// Until v92.1 it was one step of 1/120 s on one set of heights, and no
/// wheel's moment had its cap: a kerb met at an angle turned the car over
/// with up to three times the original's push.
///
/// Returns the loads over the step, and the share of each wheel's moment
/// the body took.
///
/// Ours: the road's normal taken as up (the query gives heights alone), the travel's raw `x`
/// as the gap over the car's up (`0x59D250` divides by `dot(up, n)`), a
/// surface more than 1.14 m over the wheel taken as none, and the loads
/// summed as vertical, the yaw left to the tyre's own step.
#[allow(clippy::too_many_arguments)]
fn canon_suspension(
    state: &mut VehicleState,
    config: &VehicleConfig,
    axles: [AxleSuspension; 2],
    rigid: car_suspension::RigidSpec,
    contact_heights: [Option<f32>; 4],
    ground: &mut dyn FnMut(&VehicleState, [f32; 2]) -> [Option<f32>; 4],
    (aero_down, aero_pitch): (f32, f32),
    throttle: f32,
    dt: f32,
) -> ([f32; 4], [f32; 4]) {
    const PARTNER: [usize; 4] = [1, 0, 3, 2];
    let mass = config.mass.max(1.0);
    let mass_t = mass / 1000.0;
    let roll_inertia = rigid.inertia[0].max(0.01) * 1000.0;
    let pitch_inertia = rigid.inertia[1].max(0.01) * 1000.0;
    let (aero_sum, aero_preload) = config.aero.map_or((0.0, 0.0), |spec| {
        (
            (spec.front + spec.rear) * config.downforce_scale.max(0.0),
            spec.preload,
        )
    });
    let preloads =
        car_suspension::corner_preloads(&rigid, aero_sum, aero_preload, state.longitudinal_speed);
    let scaled: [AxleSuspension; 2] = std::array::from_fn(|axle| {
        let damper = config.damper_scale[axle].max(0.05);
        AxleSuspension {
            rate: axles[axle].rate * config.spring_scale[axle].max(0.05),
            damper_positive: axles[axle].damper_positive * damper,
            damper_negative: axles[axle].damper_negative * damper,
            ..axles[axle]
        }
    });
    let cog_x = rigid.cog[0];
    // Each corner's mount about the centre of gravity (`0x59E0C0`: the
    // wheel's record position less the CoG), where its force acts.
    let arms: [[f32; 2]; 4] =
        std::array::from_fn(|index| [rigid.wheels[index][0] - cog_x, rigid.wheels[index][1]]);
    // The centre of gravity's height over the origin's, and its rate: the
    // body turns about it.
    let lift = |pitch: f32, roll: f32| roll.cos() * pitch.sin() * cog_x;
    let lift_rate = |state: &VehicleState| {
        (state.roll.cos() * state.pitch.cos() * state.pitch_rate
            - state.roll.sin() * state.pitch.sin() * state.roll_rate)
            * cog_x
    };
    // The original runs `trunc(dt / 0.0044) + 1` steps a frame
    // (`0x7FC070`, `0x5B72D0`), each with the wheels' query: a second step
    // on the first one's heights would hand the travel's rate the whole
    // step's change in the first and none in the second, which doubled the
    // time a car spent in the air over run 0085's crests.
    let substeps = (dt / crate::car_tyre::SUBSTEP).ceil().max(1.0) as usize;
    let h = dt / substeps as f32;
    let velocity = state.origin_velocity(config.yaw_centre());
    let mut contact_heights = contact_heights;
    let mut mean_loads = [0.0f32; 4];
    let mut mean_keep = [0.0f32; 4];
    for substep in 0..substeps {
        if substep > 0 {
            let on = h * substep as f32;
            contact_heights = ground(state, [velocity[0] * on, velocity[1] * on]);
        }
        let mut loads = [0.0f32; 4];
        let up = state.pitch.cos() * state.roll.cos();
        let mut z_cog = state.z + lift(state.pitch, state.roll);
        let mut v_cog = state.vertical_speed + lift_rate(state);
        for index in 0..4 {
            let wheel = config.wheels[index];
            let axle = scaled[usize::from(wheel.rear)];
            let previous = state.wheels[index].travel;
            // A hydraulic corner's extension lowers its wheel's local height
            // (`0x59E0C0`): the body stands that much taller there.
            let reference = state.z
                + state.roll.cos() * state.pitch.sin() * wheel.x
                + state.roll.sin() * wheel.y
                - state.hydraulics.extension[index];
            let gap = contact_heights[index].map(|height| height - reference);
            // `0x59D250`: no ground at all past -10,000, a car on its side
            // at -100; this runtime's gate on a surface far over the wheel.
            let raw = match gap {
                Some(gap) if up >= car_suspension::UPRIGHT_MIN && gap <= 1.14 => gap / up,
                Some(_) => -100.0,
                None => -10_000.0,
            };
            let travel = car_suspension::travel(axle, raw, previous, h);
            let partner_x = state.wheels[PARTNER[index]].travel.x;
            loads[index] = car_suspension::force(axle, travel, preloads[index], partner_x) * 1000.0;
            let state_wheel = &mut state.wheels[index];
            state_wheel.travel = travel;
            state_wheel.in_contact = travel.contact;
            match (gap, travel.contact) {
                (Some(gap), true) => {
                    state_wheel.contact_height = contact_heights[index].unwrap_or(gap);
                    state_wheel.contact_gap = gap;
                    state_wheel.miss_time = 0.0;
                }
                _ => state_wheel.miss_time += h,
            }
            let shown = if travel.contact { travel.x } else { 0.0 };
            state_wheel.suspension_offset +=
                (shown - state_wheel.suspension_offset).clamp(-8.0 * h, 8.0 * h);
        }
        // Full bump: a corner at the end of its travel closing on the road
        // takes its impulse at its arm about the centre of gravity, the
        // angular part held to `0x7A1AE4`.
        for (index, wheel) in config.wheels.iter().enumerate() {
            let travel = state.wheels[index].travel;
            if !travel.contact || travel.x < scaled[usize::from(wheel.rear)].travel_max {
                continue;
            }
            let [arm_x, arm_y] = arms[index];
            let corner_rate = v_cog
                + state.roll.cos() * state.pitch.cos() * state.pitch_rate * arm_x
                - state.roll.sin() * state.pitch.sin() * state.roll_rate * arm_x
                + state.roll.cos() * state.roll_rate * arm_y;
            let impulse = car_suspension::bump_impulse(mass_t, -corner_rate) * 1000.0;
            if impulse <= 0.0 {
                continue;
            }
            state.bottom_shock += impulse / 1000.0;
            let cap = car_suspension::ANGULAR_IMPULSE_CAP * 1000.0;
            let turn = [impulse * arm_y, impulse * arm_x];
            let size = turn[0].hypot(turn[1]);
            let keep = if size > cap { cap / size } else { 1.0 };
            v_cog += impulse / mass;
            state.roll_rate += turn[0] * keep / roll_inertia;
            state.pitch_rate += turn[1] * keep / pitch_inertia;
        }
        // The bounce's push (`0x5A5384`): once the lifted pair is up, each
        // bouncing wheel on the ground pushed up by `(0.9 - 0.3 v_up) x
        // amplitude x mass`, through the body's forces at its corner.
        if state.hydraulics.ready {
            let down: [f32; 4] = std::array::from_fn(|index| {
                if state.wheels[index].travel.contact {
                    0.0
                } else {
                    -1.0
                }
            });
            let v_up: [f32; 4] = std::array::from_fn(|index| {
                let [arm_x, arm_y] = arms[index];
                v_cog + state.roll.cos() * state.pitch.cos() * state.pitch_rate * arm_x
                    - state.roll.sin() * state.pitch.sin() * state.roll_rate * arm_x
                    + state.roll.cos() * state.roll_rate * arm_y
            });
            let pushes = crate::car_hydraulics::pushes(state.hydraulics.bounce, down, v_up, mass_t);
            for (index, push) in pushes.into_iter().enumerate() {
                if let Some(push) = push {
                    loads[index] += push * 1000.0;
                    state.hydraulics.pushed[index] = true;
                }
            }
        }
        // The body.
        let total: f32 = loads.iter().sum();
        // Each wheel's whole force, the tyre's along and across the car at
        // the road (the last step's, `tyre_force_x`) and its load, turns the
        // body about its centre of gravity, the moment held to 100 kN m
        // (`0x5B0520` hands `0x59BB00` the contact `+0x140` less the body's
        // `+0x20` and the force; it adds `r x F`, `0x7A1ADC`). The tyre's
        // half squats the car onto its rear under power, dives it under the
        // brakes and rolls it onto its outside wheels in a corner; the cap
        // is what keeps a kerb from throwing it over.
        let (mut pitch_moment, mut roll_moment) = (0.0f32, 0.0f32);
        for index in 0..4 {
            let [arm_x, arm_y] = arms[index];
            let mut turn = [arm_x * loads[index], arm_y * loads[index], 0.0];
            if config.weight_transfer && state.wheels[index].travel.contact {
                let below = rigid.cog[2] - rigid.wheels[index][2] + config.wheels[index].radius
                    - state.wheels[index].travel.x;
                let (along, across) = (state.tyre_force_x[index], state.tyre_force_y[index]);
                turn[0] += along * below;
                turn[1] += across * below;
                turn[2] = arm_x * across - arm_y * along;
            }
            let keep = car_suspension::moment_share(turn);
            pitch_moment += turn[0] * keep;
            roll_moment += turn[1] * keep;
            mean_keep[index] += keep / substeps as f32;
        }
        v_cog += ((total - aero_down) / mass - car_suspension::GRAVITY) * h;
        state.pitch_rate += (pitch_moment + aero_pitch) / pitch_inertia * h;
        state.roll_rate += roll_moment / roll_inertia * h;
        // The angular table on the whole spin; the rest damping off under
        // throttle, as the tyre's own step has it; the slow-spin band with
        // fewer than two wheels down.
        let spin =
            (state.pitch_rate.powi(2) + state.roll_rate.powi(2) + state.yaw_rate.powi(2)).sqrt();
        let mut decay = crate::car_tyre::angular_damping(spin);
        if throttle <= 0.3 {
            decay += 2.0 * state.rest_damping;
            v_cog *= (1.0 - 8.0 * state.rest_damping * h).max(0.0);
        }
        let contacts = state
            .wheels
            .iter()
            .filter(|wheel| wheel.travel.contact)
            .count();
        let slow = if contacts < 2 {
            car_suspension::slow_spin(spin) * mass_t
        } else {
            0.0
        };
        state.pitch_rate *= (1.0 - (decay + slow / rigid.inertia[1].max(0.01)) * h).max(0.0);
        state.roll_rate *= (1.0 - (decay + slow / rigid.inertia[0].max(0.01)) * h).max(0.0);
        if spin > car_suspension::SPIN_CAP {
            let keep = car_suspension::SPIN_CAP / spin;
            state.pitch_rate *= keep;
            state.roll_rate *= keep;
        }
        z_cog += v_cog * h;
        state.pitch = wrap_angle(state.pitch + state.pitch_rate * h);
        state.roll = wrap_angle(state.roll + state.roll_rate * h);
        state.z = z_cog - lift(state.pitch, state.roll);
        state.vertical_speed = v_cog - lift_rate(state);
        for (mean, load) in mean_loads.iter_mut().zip(loads) {
            *mean += load / substeps as f32;
        }
    }
    for (wheel, load) in state.wheels.iter_mut().zip(mean_loads) {
        wheel.normal_load = load;
        wheel.grounded = load > 1.0;
    }
    (mean_loads, mean_keep)
}

pub fn body_slip(state: &VehicleState) -> f32 {
    if state.speed() < 1.0 {
        0.0
    } else {
        -state.lateral_speed.atan2(state.longitudinal_speed.abs())
    }
}

/// What `step` hands the original's tyre pass.
struct CanonStep {
    steer_angles: [f32; 4],
    loads: [f32; 4],
    /// The share of each wheel's moment about the centre of gravity the body
    /// takes (`car_suspension::WHEEL_TORQUE_CAP`).
    turn_keep: [f32; 4],
    wheel_torques: [f32; 4],
    throttle: f32,
    brake: f32,
    handbrake: f32,
    mass: f32,
    /// The retail drag's lane times speed, when the car's aero resolved.
    drag_per_speed: Option<f32>,
    /// The engine's inertia while state 3 locks it to the driven wheels
    /// (`0x594DA0`): held to their mean's acceleration, it turns at their
    /// speed.
    engine_lock: Option<f32>,
    /// The engine's own torque the driven wheels took this step, at the
    /// crank, while locked.
    engine_torque: f32,
    /// The car's class (`T+0xF0`), for first gear's reaction (`0x5AA8E7`):
    /// 3 when none is given (ours, as `drag_rules::window`'s row).
    class: u8,
}

/// The car's class while it is in first gear (index 2), for the engine's
/// per-frame paths' first-gear reaction (`0x5AA8E7`); 3 when none is given
/// (ours).
fn first_class(gear: usize, input: &DriveInput) -> Option<u8> {
    (gear == 2).then_some(input.drag_class.unwrap_or(3))
}

/// `0x5ABDF0` and the chassis around it, for one step of the grounded car, in
/// substeps of at most 4.4 ms (`0x7FC070`): each wheel gripping or sliding
/// (`0x5A8280`), the five passes that settle a gripping wheel's traction
/// against the body's acceleration, the friction circle and the induced term
/// (`0x59D600`), each wheel's rotation (`0x59D350`) and the spool (`0x5AA830`,
/// item 42); then the body, with its yaw inertia on the ground, its yaw
/// torque clamp and its two dampings. Returns the last substep's body force.
/// `tools/research-run43/PHYSICS.md` sections 3 to 10.
fn canon_grounded(
    state: &mut VehicleState,
    config: &VehicleConfig,
    chassis: &crate::car_tyre::Chassis,
    spec: &DrivelineSpec,
    step: &CanonStep,
    dt: f32,
) -> (f32, f32) {
    use crate::car_tyre as tyre;
    const GRAVITY: f32 = 9.81;
    let substeps = (dt / tyre::SUBSTEP).ceil().max(1.0) as usize;
    let h = dt / substeps as f32;
    let mass = step.mass;
    let yaw_inertia = chassis.yaw_inertia_kg(state.wheels.iter().any(|wheel| wheel.grounded));
    // Stability Control (`stability_control`), read once a step as
    // `0x5A4D80` and `0x5A49A0` read it a frame: the grip base against the
    // On base `config.grip` carries, the rear wheels' handbrake lane, the
    // rear stability's gain and the yaw torque's clamp.
    let option = state.stability;
    let control = {
        use crate::stability_control as sc;
        let drift = config.drift.is_some();
        let slip = body_slip(state);
        let speed = state.speed();
        (
            sc::grip_base(option.on, drift) / grip_base(drift),
            sc::handbrake_lane(option.on, step.handbrake, slip, speed),
            sc::stability_gain(
                option,
                chassis.stability_base,
                chassis.stability_gain - chassis.stability_base,
            ),
            sc::yaw_clamp(
                option.on,
                chassis.yaw_clamp,
                chassis.yaw_clamp_off,
                slip,
                state.yaw_rate,
                speed,
            )
            .map(|clamp| clamp * 1000.0),
        )
    };
    let (base_scale, handbrake_lane, stability_gain, yaw_clamp) = control;
    let steep = state.wheels_in_contact() == 4 && state.pitch.sin().abs() > 0.15;
    state.stability_ramp = tyre::stability_ramp(state.stability_ramp, step.handbrake, dt);
    // `0x5B6300` after `0x5A4D80`, once a step (`car_launch_grip`): a
    // drag's rated change and the low-speed wheelspin's squirm, on the
    // circle's and the slide's grip alike.
    let launch_grip = state.launch_grip.frame(
        state.drive_train.quality,
        state.longitudinal_speed,
        crate::car_launch_grip::Reading {
            gate: true,
            racing: true,
            speed: state.speed(),
            body_slip: body_slip(state),
            slip: std::array::from_fn(|index| state.wheels[index].longitudinal_slip),
            load: std::array::from_fn(|index| step.loads[index] / 1000.0),
            layout: tyre::drive_layout(config.rear_drive),
            class: step.class,
            dt,
        },
    );
    state.spooled = false;
    // State 3 (`0x594DA0`, item 152): the engine is held to the driven
    // wheels' mean by a torque at the crank, solved after each traction pass
    // from what the wheels' own torques and road forces would turn them at,
    // and split as the drive is (`0x594A30`); each wheel turns on its own
    // inertia. Until v66 each driven wheel carried a share of the engine's
    // inertia instead, the same for the pair's mean but not across it: a
    // wheel spinning alone was as heavy as the pair.
    let coupling = step.engine_lock.map(|inertia| {
        (
            inertia,
            state.drive_train.speed_coefficients(spec),
            state
                .drive_train
                .lock_weight(spec, inertia, tyre::WHEEL_INERTIA),
        )
    });
    let carried = [0.0f32; 4];
    let grounded_wheels: [bool; 4] = std::array::from_fn(|index| state.wheels[index].grounded);
    // The engine's reaction to what it hands on, a quarter a wheel on the
    // ground and never less than a quarter (`0x594A30`, `car+0x3E4`).
    let reaction = (0.25 * grounded_wheels.iter().filter(|&&down| down).count() as f32).max(0.25);
    let mut body = (0.0f32, 0.0f32);
    let mut contact = [(0.0f32, 0.0f32); 4];
    // Each wheel's arm about where the body turns (item 138): the original's
    // rigid body is the centre of gravity, every force acting at its mount
    // about it (`0x59E0C0`, `0x5B05C5`).
    let centre = config.yaw_centre();
    let arm: [f32; 4] = std::array::from_fn(|index| config.wheels[index].x - centre);
    for _ in 0..substeps {
        let speed = state.speed();
        let beta = body_slip(state);
        // A drift race's own rear grip (`0x5AC260`, the wheel's `+0x188`),
        // on the friction circle only: a drift turns the rear stability off.
        let drift_rear = config
            .drift
            .map_or(1.0, |drift| drift.rear_grip(beta, state.yaw_rate));
        let mut fx = [0.0f32; 4];
        let mut fy = [0.0f32; 4];
        let mut torque = [0.0f32; 4];
        let mut sliding = [false; 4];
        let mut limit = [0.0f32; 4];
        let mut angle_of = [0.0f32; 4];
        for index in 0..4 {
            let wheel = config.wheels[index];
            let (sin, cos) = step.steer_angles[index].sin_cos();
            let local_x = state.longitudinal_speed - state.yaw_rate * wheel.y;
            let local_y = state.lateral_speed + state.yaw_rate * arm[index];
            let vx = cos * local_x + sin * local_y;
            let vy = -sin * local_x + cos * local_y;
            contact[index] = (vx, vy);
            let radius = spec.wheel_radius[index].max(0.05);
            let grounded = state.wheels[index].grounded;
            // The brakes (`0x5A4D80`): the line lock lets the rears go
            // under a standing burnout, full throttle and brake under 10 mph.
            let brake = if wheel.rear && step.throttle > 0.8 && step.brake > 0.5 && speed < 4.47 {
                speed * 2.237 * 0.05 / (2.0 * chassis.brake_rear_share.max(0.01))
            } else {
                step.brake
            };
            let (brake_torque, lever_torque) =
                tyre::brake_torques_lane(chassis, brake, handbrake_lane, wheel.rear);
            let rotation = &mut state.wheel_rotation[index];
            let mut net = step.wheel_torques[index];
            if !rotation.locked {
                let brakes = brake_torque + lever_torque;
                if rotation.angular_velocity > 0.0 {
                    net -= brakes;
                } else if rotation.angular_velocity < 0.0 {
                    net += brakes;
                }
            }
            // The slip angle from the direction of travel, forwards or back.
            let mut angle = vy.atan2(vx);
            if vx < 0.0 {
                angle = wrap_angle(angle + std::f32::consts::PI);
            }
            angle_of[index] = angle;
            // The player's anti-lock (`0x5A8280`, driver `+0x18` 0).
            let slip = radius * rotation.angular_velocity - vx;
            if slip < -tyre::SLIDE_SLIP && net < 0.0 && lever_torque == 0.0 {
                net *= tyre::SLIDE_SLIP / -slip;
            }
            torque[index] = net;
            if !grounded {
                continue;
            }
            let axle = usize::from(wheel.rear);
            // The rear stability, but in a drift (`0x5A4D80`).
            let stability = if wheel.rear && config.drift.is_none() {
                1.0 + state.stability_ramp
                    * (tyre::rear_stability(
                        stability_gain,
                        speed,
                        beta,
                        state.pitch.sin(),
                        handbrake_lane,
                    ) - 1.0)
            } else {
                1.0
            };
            // The surface's grips (`0x59D600`, `0x5A8280`), dirt and grass
            // under the road's.
            let surface = crate::car_surface::get(state.wheel_surfaces[index]);
            let drift_circle = if wheel.rear { drift_rear } else { 1.0 };
            // Off's rear grip by speed (`0x59D490`) on both, with the base.
            let control = base_scale
                * crate::stability_control::rear_grip(
                    option.on,
                    wheel.rear,
                    rotation.locked,
                    rotation.angular_velocity,
                    speed,
                );
            let circle = config.grip[axle]
                * stability
                * control
                * surface.circle
                * drift_circle
                * launch_grip[index]
                * state.grip_scale;
            let slide = config.sliding_grip[axle]
                * stability
                * control
                * surface.slide
                * launch_grip[index]
                * state.grip_scale;
            let load = step.loads[index];
            limit[index] = circle * load;
            let across = slip.hypot(vy);
            let along = vx.hypot(vy);
            if across > 0.0 && along > 0.0 {
                match tyre::brake_stop(
                    brake_torque,
                    lever_torque,
                    radius,
                    load,
                    slide,
                    vx,
                    along,
                    rotation.angular_velocity,
                ) {
                    Some(locked) => {
                        rotation.angular_velocity = 0.0;
                        rotation.locked = locked;
                    }
                    None => rotation.locked = false,
                }
            }
            let slip = radius * rotation.angular_velocity - vx;
            sliding[index] = slip.abs() > tyre::SLIDE_SLIP || rotation.locked;
            if sliding[index] {
                let (x, y) = tyre::sliding_force(slip, vy, load, slide, speed);
                fx[index] = x;
                fy[index] = y;
            } else {
                // The table's force against the slip, held to what stops the
                // contact's sideways speed within the substep (ours: at a
                // crawl the table's force flips it every substep).
                let side = tyre::lateral_force(angle, load, &chassis.tyres[axle]);
                let stop = 0.25 * mass * vy.abs() / h;
                fy[index] = -angle.signum() * vx.signum() * side.min(stop);
                fx[index] = net / radius;
            }
        }
        // Five passes: every gripping wheel's traction settled against the
        // body's acceleration, the rolling constraint (`0x5AC068`).
        let other_x = -mass * GRAVITY * state.pitch.sin()
            - step
                .drag_per_speed
                .map_or(0.42 * state.longitudinal_speed.abs(), |drag| drag)
                * state.longitudinal_speed;
        // What the engine keeps of its own torque once it has handed it on.
        let mut engine_net = step.engine_torque * (1.0 - reaction);
        for _ in 0..5 {
            let (mut sum_x, mut sum_y, mut sum_z) = (other_x, 0.0f32, 0.0f32);
            for index in 0..4 {
                let wheel = config.wheels[index];
                let (sin, cos) = step.steer_angles[index].sin_cos();
                let x = cos * fx[index] - sin * fy[index];
                let y = sin * fx[index] + cos * fy[index];
                sum_x += x;
                sum_y += y;
                sum_z += arm[index] * y - wheel.y * x;
            }
            let (ax, ay, az) = (sum_x / mass, sum_y / mass, sum_z / yaw_inertia);
            for index in 0..4 {
                if !state.wheels[index].grounded || sliding[index] {
                    continue;
                }
                let wheel = config.wheels[index];
                let radius = spec.wheel_radius[index].max(0.05);
                let (sin, cos) = step.steer_angles[index].sin_cos();
                // The original takes the wheel's matrix across (`+0xB0` and
                // `+0xC0`, its first column, not its first row): on a wheel
                // turned into a bend the body's sideways acceleration counts
                // backwards, and the tyre pushes where it would hold back.
                let along = (ax - az * wheel.y) * cos - (ay + az * arm[index]) * sin;
                fx[index] += (torque[index] - radius * fx[index])
                    - along * (tyre::WHEEL_INERTIA + carried[index]) / radius;
            }
            // The lock's correction: the engine's acceleration on what it has
            // kept against the driveline's on the wheels' torques less their
            // road forces (`0x594840`), the difference over the weight, at
            // the crank, split to the driven wheels and taken from the engine.
            if let Some((inertia, coefficients, weight)) = coupling {
                let alpha_drive: f32 = (0..4)
                    .map(|index| {
                        let radius = spec.wheel_radius[index].max(0.05);
                        coefficients[index] * (torque[index] - radius * fx[index])
                            / tyre::WHEEL_INERTIA
                    })
                    .sum();
                let correction = (engine_net / inertia - alpha_drive) / weight;
                let shares = state.drive_train.shaft_torques(
                    spec,
                    correction,
                    &state.wheel_rotation,
                    grounded_wheels,
                );
                for index in 0..4 {
                    torque[index] += shares[index];
                }
                engine_net -= reaction * correction;
            }
        }
        // The friction circle, and the induced term.
        let (mut sum_x, mut sum_y, mut yaw_torque) = (0.0f32, 0.0f32, 0.0f32);
        for index in 0..4 {
            let wheel = config.wheels[index];
            let state_wheel = &mut state.wheels[index];
            if !state_wheel.grounded {
                state_wheel.friction_use = 0.0;
                state_wheel.sliding = false;
                state.tyre_force_x[index] = 0.0;
                state.tyre_force_y[index] = 0.0;
                continue;
            }
            let locked = state.wheel_rotation[index].locked;
            let driven = torque[index] > 0.0 && !locked;
            let weighted = if driven {
                fx[index] * DRIVE_PRIORITY
            } else {
                fx[index]
            };
            let magnitude = weighted.hypot(fy[index]);
            let (x, y, cut) = friction_circle(fx[index], fy[index], limit[index], driven);
            fx[index] = x;
            fy[index] = y;
            if contact[index].0.abs() > 1.0 {
                fx[index] -= tyre::INDUCED * angle_of[index].sin() * fy[index];
            }
            state_wheel.saturated = cut;
            state_wheel.sliding = sliding[index];
            state_wheel.friction_use = if sliding[index] || limit[index] <= 0.001 {
                1.0
            } else {
                (magnitude / limit[index]).min(1.0)
            };
            let (sin, cos) = step.steer_angles[index].sin_cos();
            let x = cos * fx[index] - sin * fy[index];
            let y = sin * fx[index] + cos * fy[index];
            sum_x += x;
            sum_y += y;
            yaw_torque += (arm[index] * y - wheel.y * x) * step.turn_keep[index];
            state.tyre_force_x[index] = x;
            state.tyre_force_y[index] = y;
        }
        body = (sum_x, sum_y);
        // A drift's damper on the yaw while it turns into the slide
        // (`0x5AC260`), added to the body's torque before its clamp.
        if let Some(drift) = config.drift {
            let down = grounded_wheels.iter().filter(|&&down| down).count();
            yaw_torque += drift.yaw_torque(beta, state.yaw_rate, down);
        }
        // The body. The yaw torque is clamped (`CRigid::Derivative`
        // `0x59C1E0`) and turns an inertia that is the record's times its
        // grounded factor.
        let yaw_torque = yaw_clamp.map_or(yaw_torque, |clamp| yaw_torque.clamp(-clamp, clamp));
        let acceleration_x = sum_x / mass + state.yaw_rate * state.lateral_speed;
        let acceleration_y = sum_y / mass - state.yaw_rate * state.longitudinal_speed;
        // The speed limiter (`0x59C1E0`) on the whole force along the car,
        // in every race (`0x5A49A0`); none on the dyno's rollers, whose
        // setup zeroes it (`dyno_hold::roller_config`).
        let governed = tyre::governed(
            chassis.governor,
            state.speed(),
            state.pitch.sin(),
            sum_x + other_x,
        );
        let along = match governed {
            Some(pull) => pull / mass + state.yaw_rate * state.lateral_speed,
            None => acceleration_x + other_x / mass,
        };
        state.longitudinal_speed += along * h;
        state.lateral_speed += acceleration_y * h;
        state.yaw_rate += yaw_torque / yaw_inertia * h;
        // The angular damping table, then the rest damping (`CRigid+0x154`,
        // `+0x150`), off under throttle and on a hill steeper than 0.15
        // with all four wheels down (`0x5A49A0`, the forward axis's
        // vertical part against `0x7A1A1C`).
        state.yaw_rate *= (1.0 - tyre::angular_damping(state.yaw_rate) * h).max(0.0);
        state.rest_damping = tyre::rest_state(
            state.rest_damping,
            tyre::rest_target(state.speed(), state.yaw_rate),
            h,
        );
        if step.throttle <= 0.3 && !steep {
            let hold = (1.0 - 8.0 * state.rest_damping * h).max(0.0);
            state.longitudinal_speed *= hold;
            state.lateral_speed *= hold;
            state.yaw_rate *= (1.0 - 2.0 * state.rest_damping * h).max(0.0);
        }
        // The wheels (`0x59D350`): a gripping one back onto the road, a
        // sliding or airborne one on its own torque, none across zero.
        for index in 0..4 {
            let radius = spec.wheel_radius[index].max(0.05);
            let grounded = state.wheels[index].grounded;
            let rotation = &mut state.wheel_rotation[index];
            let before = rotation.angular_velocity;
            let slip = radius * before - contact[index].0;
            let road = if grounded { fx[index] } else { 0.0 };
            let acceleration = tyre::wheel_acceleration(
                torque[index],
                road,
                radius,
                before,
                slip,
                sliding[index] || !grounded,
                rotation.locked,
                &mut rotation.previous_torque,
                h,
                crate::car_surface::get(state.wheel_surfaces[index]).drag,
                carried[index],
            );
            rotation.integrate(acceleration, h);
            if before > 0.0 && rotation.angular_velocity < 0.0
                || before < 0.0 && rotation.angular_velocity > 0.0
            {
                rotation.angular_velocity = 0.0;
            }
        }
        // The spool (`0x5AA830`, `0x5A12D0`, item 42): in gear, on the
        // throttle and with the driven wheels slipping more than 0.1 m/s,
        // the driveline is brought to the engine's speed, the driven pair
        // first averaged below 40 mph or with both off the ground. It is the
        // original's one way into power wheelspin.
        match coupling {
            // Locked, the original's engine turns on what it kept of its
            // torque, the constraint having given it the driven wheels'
            // acceleration before the friction circle cut their road forces:
            // what the tyres refused runs it ahead of the wheels, and the
            // spool snaps them to it (`0x5AA830`).
            Some((inertia, _, _)) => engine_own_speed(
                state, config, spec, step, engine_net, inertia, speed, &contact, h,
            ),
            None => spool(state, config, spec, step.throttle, speed, &contact),
        }
    }
    if step.engine_lock.is_some() {
        if let Some(engine) = state.engine.as_mut() {
            engine.apply_limits(spec);
        }
    }
    // What the rest of the runtime and the run log read.
    let mut worst = 0.0f32;
    for index in 0..4 {
        let radius = spec.wheel_radius[index].max(0.05);
        let (vx, _) = contact[index];
        let rotation = state.wheel_rotation[index];
        let wheel = &mut state.wheels[index];
        wheel.steer_angle = step.steer_angles[index];
        wheel.contact_speed = vx;
        wheel.angular_speed = rotation.angular_velocity;
        wheel.longitudinal_slip = rotation.angular_velocity * radius - vx;
        wheel.rotation = rotation.angle;
        let ratio = wheel.longitudinal_slip / vx.abs().max(1.0);
        if wheel_is_driven(config.wheels[index], config.rear_drive) && ratio.abs() > worst.abs() {
            worst = ratio;
        }
    }
    state.drive_slip_ratio = worst;
    body
}

/// The driven wheels' inertia seen at the crankshaft in `gear`: each wheel's
/// over its ratio squared, summed; the original's `0x7FC6F0` with its tyres,
/// the spec's with the runtime's own. Nothing in neutral.
fn driveline_inertia(
    config: &VehicleConfig,
    spec: &DrivelineSpec,
    gear: usize,
    original_tyres: bool,
) -> f32 {
    (0..4)
        .filter(|&index| wheel_is_driven(config.wheels[index], config.rear_drive))
        .map(|index| {
            let final_drive = if index < 2 {
                spec.final_drive_front
            } else {
                spec.final_drive_rear
            };
            let ratio = spec.gear_ratio(gear) * final_drive;
            let inertia = if original_tyres {
                crate::car_tyre::WHEEL_INERTIA
            } else {
                spec.wheel_inertia[index].max(0.01)
            };
            if ratio.abs() < 1e-3 {
                0.0
            } else {
                inertia / (ratio * ratio)
            }
        })
        .sum()
}

/// The driven wheels' mean slip, m/s (`0x5947C0`), `None` with none of
/// them on the ground.
fn driven_mean_slip(
    state: &VehicleState,
    config: &VehicleConfig,
    spec: &DrivelineSpec,
    contact: &[(f32, f32); 4],
) -> Option<f32> {
    let driven: Vec<usize> = (0..4)
        .filter(|&index| wheel_is_driven(config.wheels[index], config.rear_drive))
        .collect();
    if driven.is_empty() || !driven.iter().any(|&index| state.wheels[index].grounded) {
        return None;
    }
    Some(
        driven
            .iter()
            .map(|&index| {
                spec.wheel_radius[index].max(0.05) * state.wheel_rotation[index].angular_velocity
                    - contact[index].0
            })
            .sum::<f32>()
            / driven.len() as f32,
    )
}

/// `0x5A12D0`: the driven wheels advanced by the driveline's gap to
/// `engine` (rad/s at the crank), each pair first averaged below 40 mph or
/// with both its wheels off the ground (`0x7864D8`).
fn snap_to_engine(
    state: &mut VehicleState,
    config: &VehicleConfig,
    spec: &DrivelineSpec,
    engine: f32,
    speed: f32,
) {
    let gear = state.drive_train.gear;
    for pair in [[0usize, 1usize], [2usize, 3usize]] {
        if !wheel_is_driven(config.wheels[pair[0]], config.rear_drive) {
            continue;
        }
        let airborne = !state.wheels[pair[0]].grounded && !state.wheels[pair[1]].grounded;
        if speed * 2.237 < 40.0 || airborne {
            let mean = 0.5
                * (state.wheel_rotation[pair[0]].angular_velocity
                    + state.wheel_rotation[pair[1]].angular_velocity);
            state.wheel_rotation[pair[0]].angular_velocity = mean;
            state.wheel_rotation[pair[1]].angular_velocity = mean;
        }
    }
    let gap = engine
        - state
            .drive_train
            .driven_wheel_speed(spec, &state.wheel_rotation);
    for (pair, final_drive, is_driven) in [
        (
            [0usize, 1usize],
            spec.final_drive_front,
            spec.front_is_driven(),
        ),
        (
            [2usize, 3usize],
            spec.final_drive_rear,
            spec.rear_is_driven(),
        ),
    ] {
        let ratio = spec.gear_ratio(gear) * final_drive;
        if !is_driven || ratio.abs() < 1e-3 {
            continue;
        }
        for index in pair {
            state.wheel_rotation[index].angular_velocity += gap / ratio;
            state.wheel_rotation[index].locked = false;
        }
    }
    state.spooled = true;
}

/// The original's state 3 after a substep's tyre pass, with the engine
/// locked: `0x5AA830`, then the substep's step of the engine and
/// `0x5AA760`'s clamp. With a wheel down and more than 0.2 of throttle,
/// driven wheels slipping more than 0.1 m/s are snapped to the engine
/// (the spool, `0x5A12D0`); short of that the engine is pulled toward them
/// by the clutch's stiffness (`+0x2D4`), never by more than its own torque
/// (`0x594300`). Either way it then turns on `kept`, the torque it kept
/// once it had handed the wheels theirs (`0x594A30`'s reaction, `+0x7C`).
/// Ours: the engine's own torque is the frame's, and the spool's test reads
/// the slip after the substep's step where the original reads it before.
#[allow(clippy::too_many_arguments)]
fn engine_own_speed(
    state: &mut VehicleState,
    config: &VehicleConfig,
    spec: &DrivelineSpec,
    step: &CanonStep,
    kept: f32,
    inertia: f32,
    speed: f32,
    contact: &[(f32, f32); 4],
    h: f32,
) {
    let Some(engine) = state.engine else {
        return;
    };
    let in_gear = state.drive_train.gear != 1;
    let slip = driven_mean_slip(state, config, spec, contact);
    let spooling = in_gear && step.throttle > 0.2 && slip.is_some_and(|slip| slip > 0.1);
    let mut torque = kept;
    if in_gear && slip.is_some() && !spooling {
        let driveline = state
            .drive_train
            .driven_wheel_speed(spec, &state.wheel_rotation);
        let own = step.engine_torque.abs();
        torque += (spec.clutch_stiffness * (driveline - engine.angular_velocity)).clamp(-own, own);
    }
    // The tail after either arm (`0x5AA8E7..0x5AA94E`): in first, a negative
    // net softened by the class's share of the curve.
    if state.drive_train.gear == 2 {
        let own = step.engine_torque;
        torque = own + car_driveline::first_gear_reaction_nm(own, torque - own, 2, step.class);
    }
    let Some(engine) = state.engine.as_mut() else {
        return;
    };
    engine.angular_velocity += torque / inertia.max(1e-4) * h;
    engine.apply_limits(spec);
    let engine = engine.angular_velocity;
    if spooling {
        snap_to_engine(state, config, spec, engine, speed);
    }
}

/// `0x5AA830` then `0x5A12D0`, the spool (item 42), after a substep.
fn spool(
    state: &mut VehicleState,
    config: &VehicleConfig,
    spec: &DrivelineSpec,
    throttle: f32,
    speed: f32,
    contact: &[(f32, f32); 4],
) {
    if state.engine.is_none() {
        return;
    }
    let gear = state.drive_train.gear;
    if gear == 1 || state.drive_train.is_shifting() || throttle <= 0.2 {
        return;
    }
    let driven: Vec<usize> = (0..4)
        .filter(|&index| wheel_is_driven(config.wheels[index], config.rear_drive))
        .collect();
    if driven.is_empty() || !driven.iter().any(|&index| state.wheels[index].grounded) {
        return;
    }
    let mean_slip = driven
        .iter()
        .map(|&index| {
            spec.wheel_radius[index].max(0.05) * state.wheel_rotation[index].angular_velocity
                - contact[index].0
        })
        .sum::<f32>()
        / driven.len() as f32;
    if mean_slip <= 0.1 {
        return;
    }
    for pair in [[0usize, 1usize], [2usize, 3usize]] {
        if !driven.contains(&pair[0]) {
            continue;
        }
        let airborne = !state.wheels[pair[0]].grounded && !state.wheels[pair[1]].grounded;
        if speed * 2.237 < 40.0 || airborne {
            let mean = 0.5
                * (state.wheel_rotation[pair[0]].angular_velocity
                    + state.wheel_rotation[pair[1]].angular_velocity);
            state.wheel_rotation[pair[0]].angular_velocity = mean;
            state.wheel_rotation[pair[1]].angular_velocity = mean;
        }
    }
    let driveline = state
        .drive_train
        .driven_wheel_speed(spec, &state.wheel_rotation);
    // The original's driveline is locked while the clutch is in: `0x594DA0`
    // solves the engine and the driven wheels into one acceleration, so what
    // the road takes off a sliding wheel it takes off the engine as well, and
    // the snap only closes what is left between them. This runtime steps its
    // engine once a frame against the driveline, so the lock is taken here,
    // by the two sides' inertias, before the snap. Without it a wheel that
    // landed spinning was snapped back every substep to an engine that never
    // felt the road, and spun on at the limiter (runs 0044 and 0045).
    let engine_inertia = config.chassis.as_ref().map_or(ENGINE_INERTIA, |chassis| {
        (chassis.engine_inertia * 1000.0).max(0.05)
    });
    let wheels_inertia = driveline_inertia(config, spec, gear, true);
    let Some(engine) = state.engine.as_mut() else {
        return;
    };
    engine.angular_velocity = (engine_inertia * engine.angular_velocity
        + wheels_inertia * driveline)
        / (engine_inertia + wheels_inertia).max(1e-6);
    let gap = engine.angular_velocity - driveline;
    for (pair, final_drive, is_driven) in [
        (
            [0usize, 1usize],
            spec.final_drive_front,
            spec.front_is_driven(),
        ),
        (
            [2usize, 3usize],
            spec.final_drive_rear,
            spec.rear_is_driven(),
        ),
    ] {
        let ratio = spec.gear_ratio(gear) * final_drive;
        if !is_driven || ratio.abs() < 1e-3 {
            continue;
        }
        for index in pair {
            state.wheel_rotation[index].angular_velocity += gap / ratio;
            state.wheel_rotation[index].locked = false;
        }
    }
    state.spooled = true;
}

/// A wall's answer to the body running into it: the speed into the wall
/// turned back at `restitution`, and the speed along it slowed by Coulomb
/// friction at `friction` times that push, so a car pressed hard into a wall
/// scrapes to a stop and one that only brushes it slides on (ours: the
/// original's world collision is not traced). Until 2026-09-26 the speed
/// along the wall lost 6% every 1/120 s step in contact, however lightly,
/// which was a dead stop from any speed in half a second (run 0044, marks 3
/// and 4, "walls grab the car").
/// A drag's rules each step (`drag_rules`, item 89): a change up asked for
/// this step is rated against the gear it leaves at the engine's speed
/// (`0x5AA960` -> `0x5A1700`); the kick's clock runs from the request of a
/// positive one, and while the clutch is engaged the engine's clutch factor
/// takes the kick (`0x5A1400`), the quality cleared with the clock at half
/// a second; the heat climbs over the redline and falls under it
/// (`0x5A11E0`), resting in first after a positive change, and takes its
/// share of the torque (`0x594300`).
fn drag_step(
    train: &mut car_driveline::DriveTrain,
    engine: &mut Engine,
    spec: &DrivelineSpec,
    (gear_before, target_before, shifting_before): (usize, usize, bool),
    class: Option<u8>,
    dt: f32,
) {
    let rpm = engine.rpm();
    if let Some(clock) = train.kick_clock.as_mut() {
        *clock += dt;
    }
    let asked_up = train.is_shifting()
        && train.shift_target > gear_before
        && (!shifting_before || train.shift_target != target_before)
        && gear_before >= 1;
    if asked_up {
        let target = spec
            .shift_up
            .get(gear_before)
            .copied()
            .unwrap_or(spec.limit)
            * car_driveline::RAD_S_TO_RPM;
        let window = class.map_or_else(
            || drag_rules::window(gear_before),
            |class| drag_rules::window_of(usize::from(class), gear_before, train.window_scale),
        );
        train.quality = drag_rules::shift_quality(rpm, target, window, true);
    }
    let engaged = train.phase == car_driveline::ShiftPhase::Engaged;
    // The stamp is taken in state 3, the request's own frame included.
    if train.quality > 0.0
        && train.kick_clock.is_none()
        && (engaged || asked_up && !shifting_before)
    {
        train.kick_clock = Some(0.0);
    }
    engine.kick = 1.0;
    if let (true, Some(clock)) = (engaged, train.kick_clock) {
        if let Some(kick) = drag_rules::kick(train.quality, clock) {
            engine.kick = kick;
        }
        if clock >= drag_rules::KICK_SECONDS {
            train.kick_clock = None;
            train.quality = 0.0;
        }
    }
    let resting = train.gear == 2 && train.quality > 0.0;
    engine.heat = drag_rules::heat_step(
        engine.heat,
        rpm,
        spec.redline * car_driveline::RAD_S_TO_RPM,
        resting,
        dt,
    );
    engine.heat_share = drag_rules::heat_torque(engine.heat);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn driveline() -> DrivelineSpec {
        DrivelineSpec {
            idle: 800.0 / car_driveline::RAD_S_TO_RPM,
            limit: 7000.0 / car_driveline::RAD_S_TO_RPM,
            torque_curve: [
                180.0, 210.0, 240.0, 265.0, 280.0, 275.0, 260.0, 235.0, 200.0,
            ],
            engine_braking: [120.0, 160.0, 120.0],
            redline: 6500.0 / car_driveline::RAD_S_TO_RPM,
            final_drive_front: 0.0,
            final_drive_rear: 3.9,
            rear_bias: 1.0,
            gear_ratios: vec![-3.2, 0.0, 3.3, 2.1, 1.5, 1.0, 0.8],
            wheel_inertia: [1.2; 4],
            wheel_radius: [0.31; 4],
            clutch_stiffness: car_driveline::DEFAULT_CLUTCH_STIFFNESS,
            shift_speed: car_driveline::DEFAULT_SHIFT_SPEED,
            launch: 0.8,
            shift_up: Vec::new(),
            shift_down: Vec::new(),
        }
        .with_shift_map()
    }

    /// A 240SX on the original's tyre: its record's lanes as
    /// `car_tyre::Chassis::find` reads them, on the decoded axles and
    /// driveline.
    pub(crate) fn canon_config() -> VehicleConfig {
        let mut config = base_config();
        config.axle_suspension = Some(decoded_axles());
        config.driveline = Some(driveline());
        let tyre = |circle: f32| crate::car_tyre::Tyre {
            peak_degrees: 12.0,
            load_scale: 1.0,
            output_scale: 1.0,
            circle,
            sliding: 1.40,
        };
        config.chassis = Some(crate::car_tyre::Chassis {
            tyres: [tyre(1.70), tyre(1.67)],
            steering: 1.1,
            brake: 0.485,
            handbrake: 0.5,
            brake_rear_share: 0.535,
            stability_gain: 2.5,
            stability_base: 0.0,
            yaw_clamp: 17.0,
            yaw_clamp_off: 0.0,
            yaw_inertia: 2.37,
            yaw_inertia_grounded: 2.1,
            engine_inertia: 0.000_25,
            governor: 132.0,
        });
        config.grip = [1.70 * FREE_ROAM_GRIP, 1.67 * FREE_ROAM_GRIP];
        config.sliding_grip = [1.40 * FREE_ROAM_GRIP; 2];
        config
    }

    /// `steps` of 1/120 s under one input, from `speed` straight ahead with
    /// the wheels rolling; returns the state and the worst of each check.
    fn canon_run(
        config: &VehicleConfig,
        input: DriveInput,
        speed: f32,
        steps: usize,
        watch: impl FnMut(&VehicleState),
    ) -> VehicleState {
        canon_drive(config, |_| input, speed, steps, watch)
    }

    /// As `canon_run`, the input step by step.
    fn canon_drive(
        config: &VehicleConfig,
        input_at: impl Fn(usize) -> DriveInput,
        speed: f32,
        steps: usize,
        mut watch: impl FnMut(&VehicleState),
    ) -> VehicleState {
        let ground = [Some(-0.30f32); 4];
        let mut state = rolling(config, speed);
        for index in 0..steps {
            step(&mut state, config, input_at(index), ground, 1.0 / 120.0);
            assert!(state.longitudinal_speed.is_finite() && state.yaw_rate.is_finite());
            watch(&state);
        }
        state
    }

    /// The speed limiter (`+0x3A0`, `0x59C1E0`): a car faster than its
    /// limit is held to it on the throttle, in a drift race too; one with the
    /// limiter's removal, or on the dyno's rollers (`0x5A49A0` by the
    /// mover's lock, `+0x84`), is not.
    #[test]
    fn the_speed_limiter_holds_a_stock_car() {
        let mut config = canon_config();
        let gas = DriveInput {
            throttle: 1.0,
            ..DriveInput::default()
        };
        // 60 km/h: the test's engine pulls well past it.
        config.chassis.as_mut().unwrap().governor = 60.0 / 1.609_7;
        let held = canon_run(&config, gas, 15.0, 1200, |_| {});
        let kmh = held.longitudinal_speed * 3.6;
        assert!((60.0..64.0).contains(&kmh), "{kmh}");
        config.chassis.as_mut().unwrap().governor = 0.0;
        let free = canon_run(&config, gas, 15.0, 1200, |_| {});
        assert!(free.longitudinal_speed * 3.6 > 100.0);
        config.chassis.as_mut().unwrap().governor = 60.0 / 1.609_7;
        let rollers = crate::dyno_hold::roller_config(&config, 1.0);
        let dyno = canon_run(&rollers, gas, 15.0, 1200, |_| {});
        assert!(dyno.longitudinal_speed * 3.6 > 100.0);
        config.drift = Some(crate::car_tyre::DriftPhysics::new(1.0, 0));
        let drift = canon_run(&config, gas, 15.0, 1200, |_| {});
        let kmh = drift.longitudinal_speed * 3.6;
        assert!((60.0..64.0).contains(&kmh), "{kmh}");
    }

    /// HYDRAULICS.md C: the rear corners extended 0.2 m on a car at rest
    /// lift its rear: the body's z up and its nose down, held there; the
    /// bounce's push on the front wheels lifts the body further.
    #[test]
    fn the_hydraulics_lift_their_corners() {
        let config = canon_tyre_and_body();
        let ground = [Some(-0.30f32); 4];
        let rest = rolling(&config, 0.0);
        let mut lifted = rest.clone();
        lifted.hydraulics.extension = [0.0, 0.0, 0.2, 0.2];
        for _ in 0..240 {
            step(
                &mut lifted,
                &config,
                DriveInput::default(),
                ground,
                1.0 / 120.0,
            );
        }
        assert!(lifted.z > rest.z + 0.03, "{} against {}", lifted.z, rest.z);
        assert!(
            (lifted.pitch - rest.pitch).abs() > 0.02,
            "{} against {}",
            lifted.pitch,
            rest.pitch
        );
        let mut bounced = rest.clone();
        bounced.hydraulics = Hydraulics {
            extension: [0.0, 0.0, 0.2, 0.2],
            bounce: [1.0, 1.0, 0.0, 0.0],
            ready: true,
            ..Hydraulics::default()
        };
        let mut top = f32::MIN;
        for _ in 0..60 {
            step(
                &mut bounced,
                &config,
                DriveInput::default(),
                ground,
                1.0 / 120.0,
            );
            top = top.max(bounced.z);
        }
        assert!(top > lifted.z, "the push lifts: {top} against {}", lifted.z);
        assert_eq!(bounced.hydraulics.pushed, [true, true, false, false]);
        assert_eq!(lifted.hydraulics.pushed, [false; 4]);
    }

    /// A car settled on its springs and rolling straight ahead at `speed`,
    /// in the gear the gearbox would hold there.
    pub(crate) fn rolling(config: &VehicleConfig, speed: f32) -> VehicleState {
        let ground = [Some(-0.30f32); 4];
        let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
        // Settle on the springs first.
        for _ in 0..120 {
            step(
                &mut state,
                config,
                DriveInput::default(),
                ground,
                1.0 / 120.0,
            );
        }
        state.longitudinal_speed = speed;
        for rotation in state.wheel_rotation.iter_mut() {
            rotation.angular_velocity = speed / 0.31;
        }
        // At speed, in the gear the gearbox would hold there with the engine
        // on the driveline: first at 50 m/s is far over the limiter, and the
        // slipping clutch (item 75) drags such a car down, as the original's.
        if let (Some(spec), true) = (&config.driveline, speed > 1.0) {
            let top = spec.gear_ratios.len() - 1;
            let gear = (2..=top)
                .find(|&gear| {
                    let mut train = DriveTrain::new(gear);
                    train.gear = gear;
                    let driveline = train.driven_wheel_speed(spec, &state.wheel_rotation);
                    driveline <= spec.shift_up.get(gear).copied().unwrap_or(spec.redline)
                })
                .unwrap_or(top);
            state.drive_train = DriveTrain::new(gear);
            let driveline = state
                .drive_train
                .driven_wheel_speed(spec, &state.wheel_rotation);
            if let Some(engine) = state.engine.as_mut() {
                engine.angular_velocity = driveline.clamp(spec.idle, spec.limit);
            }
        }
        state
    }

    /// The 240SX on the original's tyre and body together, as the device
    /// drives it: the record's centre of gravity 0.245 m ahead of the
    /// origin, 47% of the weight on the rear.
    pub(crate) fn canon_tyre_and_body() -> VehicleConfig {
        let mut config = canon_config();
        config.rigid = Some(s14_rigid());
        for (wheel, at) in config.wheels.iter_mut().zip(s14_rigid().wheels) {
            wheel.x = at[0];
        }
        config
    }

    /// The worst body slip, degrees, above 5 m/s.
    fn worst_slip(
        config: &VehicleConfig,
        input_at: impl Fn(usize) -> DriveInput,
        speed: f32,
        steps: usize,
    ) -> f32 {
        let mut worst = 0.0f32;
        canon_drive(config, input_at, speed, steps, |state| {
            if state.speed() > 5.0 {
                worst = worst.max(body_slip(state).abs().to_degrees());
            }
        });
        worst
    }

    /// Item 138: on v64 every car turned itself round, item 118's body
    /// splitting the weight about the centre of gravity under a tyre step
    /// that took its arms and yaw about the origin. The 240SX on the
    /// original's tyre and body through run 0101's manoeuvres: a held
    /// corner at 90 km/h, a lift in it, the brakes in it, and a slalom at
    /// 72 km/h each keep the body's slip to a few degrees, where the arms
    /// about the origin spun the car in the corner. Full power out of a
    /// slow corner steps the tail out, as the record's lighter rear has it,
    /// without a spin.
    #[test]
    fn the_original_body_turns_about_its_centre_of_gravity() {
        let config = canon_tyre_and_body();
        let corner = DriveInput {
            throttle: 0.35,
            steer: 0.35,
            ..DriveInput::default()
        };
        let held = worst_slip(&config, |_| corner, 25.0, 480);
        let lift = worst_slip(
            &config,
            |index| DriveInput {
                throttle: if index < 240 { 0.35 } else { 0.0 },
                ..corner
            },
            25.0,
            480,
        );
        let braking = worst_slip(
            &config,
            |index| DriveInput {
                throttle: if index < 240 { 0.35 } else { 0.0 },
                brake_reverse: if index < 240 { 0.0 } else { 0.6 },
                ..corner
            },
            25.0,
            480,
        );
        let slalom = worst_slip(
            &config,
            |index| DriveInput {
                throttle: 0.4,
                steer: if (index / 90) % 2 == 0 { 0.4 } else { -0.4 },
                ..DriveInput::default()
            },
            20.0,
            720,
        );
        let power = worst_slip(
            &config,
            |_| DriveInput {
                throttle: 1.0,
                steer: 0.5,
                ..DriveInput::default()
            },
            12.0,
            360,
        );
        println!(
            "worst slip: corner {held:.1}, lift {lift:.1}, braking {braking:.1}, slalom {slalom:.1}, power {power:.1} degrees"
        );
        assert!(held < 5.0, "the held corner: {held:.1} degrees");
        assert!(lift < 6.0, "the lift: {lift:.1} degrees");
        assert!(braking < 8.0, "the brakes: {braking:.1} degrees");
        assert!(slalom < 6.0, "the slalom: {slalom:.1} degrees");
        assert!(power < 60.0, "full power: {power:.1} degrees");
    }

    /// A powerslide in second: the car at `speed` m/s sliding `slide`
    /// degrees with its tail out to the right, turning left at the rate its
    /// path does, the rears rolling with the road; then a second of full
    /// throttle with the stick countering by half. Returns the rears' worst
    /// slip in m/s, the engine's highest rpm, the time the slide stayed past
    /// 15 degrees and the worst slide, in degrees.
    fn powerslide(config: &VehicleConfig, speed: f32, slide: f32) -> (f32, f32, f32, f32) {
        let ground = [Some(-0.30f32); 4];
        let mut state = rolling(config, speed);
        let spec = config.driveline.clone().expect("a driveline");
        state.drive_train = DriveTrain::new(3);
        let (sin, cos) = slide.to_radians().sin_cos();
        state.longitudinal_speed = speed * cos;
        state.lateral_speed = -speed * sin;
        state.yaw_rate = 0.6;
        for rotation in state.wheel_rotation.iter_mut() {
            rotation.angular_velocity = speed * cos / 0.31;
        }
        let driveline = state
            .drive_train
            .driven_wheel_speed(&spec, &state.wheel_rotation);
        if let Some(engine) = state.engine.as_mut() {
            engine.angular_velocity = driveline.clamp(spec.idle, spec.limit);
        }
        let (mut slip, mut rpm, mut held, mut worst) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for _ in 0..120 {
            let input = DriveInput {
                manual: true,
                throttle: 1.0,
                steer: -0.5,
                ..DriveInput::default()
            };
            step(&mut state, config, input, ground, 1.0 / 120.0);
            let beta = body_slip(&state).abs().to_degrees();
            worst = worst.max(beta);
            if beta > 15.0 {
                held += 1.0 / 120.0;
            }
            slip = slip
                .max(state.wheels[2].longitudinal_slip)
                .max(state.wheels[3].longitudinal_slip);
            rpm = rpm.max(state.engine_rpm);
        }
        (slip, rpm, held, worst)
    }

    /// After runs 0113 to 0125: on the PC "the wheels at other
    /// gears than first" spin up to the limiter in a powerslide, never on
    /// the Vita. A 240SX with an Extreme engine's torque held in a slide in
    /// second, from 12 to 20 m/s: with the engine on its own speed the spool
    /// snaps the rears to it and they run to the limiter. The drift's own
    /// physics (`0x5AC260`) hold the slide.
    #[test]
    fn a_drift_lets_the_rears_spin_up_in_a_powerslide() {
        // An Extreme engine's torque, about 2.5 times the stock 240SX's.
        let strong = |mut config: VehicleConfig| {
            if let Some(spec) = config.driveline.as_mut() {
                for torque in spec.torque_curve.iter_mut() {
                    *torque *= 2.5;
                }
            }
            config
        };
        let whole = |mut config: VehicleConfig| {
            config.grip = [1.70, 1.67];
            config.sliding_grip = [1.40; 2];
            config
        };
        let mut drift = whole(strong(canon_tyre_and_body()));
        drift.drift = Some(crate::car_tyre::DriftPhysics::new(1.0, 0));
        let free_roam = strong(canon_tyre_and_body());
        for (name, config) in [("free roam", &free_roam), ("drift", &drift)] {
            for (speed, slide) in [(12.0, 30.0), (16.0, 30.0), (20.0, 25.0)] {
                let (slip, rpm, held, worst) = powerslide(config, speed, slide);
                println!(
                    "{name} at {speed} m/s, {slide} degrees: rears' slip up to {slip:.1} m/s, {rpm:.0} rpm, {held:.2} s past 15 degrees, worst {worst:.0}"
                );
                assert!(slip > 5.0 && rpm > 6800.0, "{name}: {slip} m/s, {rpm} rpm");
                if config.drift.is_some() {
                    assert!(
                        held > 0.9 && worst < 36.0,
                        "{name}: {held} s, {worst} degrees"
                    );
                }
            }
        }
    }

    /// Stability Control (`stability_control`): held in a steady turn at
    /// 30 m/s, Off (no 0.85 base, the rear's whole grip past 50 mph, no rear
    /// stability, no yaw clamp) corners harder than On; a strike by another
    /// car brings Off's rear stability back for its two seconds. On is the
    /// state's default, the chassis this runtime drove before the option.
    #[test]
    fn stability_control_off_grips_and_turns_more() {
        let config = canon_config();
        assert!(VehicleState::at(0.0, 0.0, config.idle_rpm).stability.on);
        let turn = |on: bool| {
            let mut state = rolling(&config, 30.0);
            state.stability.on = on;
            let input = DriveInput {
                throttle: 0.3,
                steer: 0.6,
                ..DriveInput::default()
            };
            let mut most = 0.0f32;
            for _ in 0..120 {
                step(&mut state, &config, input, [Some(-0.30f32); 4], 1.0 / 120.0);
                most = most.max(state.yaw_rate.abs());
            }
            most
        };
        let (on, off) = (turn(true), turn(false));
        assert!(off > on * 1.02, "Off {off} against On {on}");
    }

    /// The rest damping goes off on a hill steeper than 0.15 with all four
    /// wheels down (`0x5A49A0`): left alone there the car rolls away, on a
    /// gentler one it only creeps, and the handbrake holds it on both.
    #[test]
    fn a_car_left_on_a_steep_hill_rolls_away() {
        let config = canon_config();
        let left = |rise: f32, handbrake: f32| {
            let ground = std::array::from_fn(|k| Some(-0.30 + rise * config.wheels[k].x));
            let mut state = rolling(&config, 0.0);
            state.pitch = rise.atan();
            let input = DriveInput {
                handbrake,
                ..DriveInput::default()
            };
            for _ in 0..480 {
                step(&mut state, &config, input, ground, 1.0 / 120.0);
            }
            assert_eq!(state.wheels_in_contact(), 4);
            state.longitudinal_speed
        };
        let (gentle, steep) = (left(-0.12, 0.0), left(-0.20, 0.0));
        assert!((0.0..0.6).contains(&gentle), "{gentle}");
        assert!(steep > 1.0 && steep > 4.0 * gentle, "{steep} {gentle}");
        let back = left(0.20, 0.0);
        assert!(back < -1.0, "{back}");
        for rise in [-0.12, -0.20, 0.20] {
            assert!(left(rise, 1.0).abs() < 0.05, "{rise}: {}", left(rise, 1.0));
        }
    }

    /// The hill's release of the rest damping rolls no car away from a start
    /// line, the countdown's full brake on and the gas off, nor from a
    /// finish on a hill, which parks it: the brake while it rolls, the
    /// handbrake at rest (`main`'s N30). The gas is left out: with it full
    /// under the countdown's brake the car creeps some 4 cm a second down a
    /// slope of 0.20, the hill's release or not, its throttle's alone.
    #[test]
    fn a_steep_start_line_and_a_steep_finish_hold_the_car() {
        let config = canon_config();
        for rise in [-0.30f32, -0.20, 0.20, 0.30] {
            let ground = std::array::from_fn(|k| Some(-0.30 + rise * config.wheels[k].x));
            let mut state = rolling(&config, 0.0);
            state.pitch = rise.atan();
            let input = DriveInput {
                held: true,
                ..DriveInput::default()
            };
            let mut rolled = 0.0f32;
            for _ in 0..600 {
                step(&mut state, &config, input, ground, 1.0 / 120.0);
                rolled += state.longitudinal_speed / 120.0;
            }
            assert!(rolled.abs() < 0.1, "{rise}: {rolled} m");
            let mut state = rolling(&config, 15.0);
            state.pitch = rise.atan();
            for _ in 0..960 {
                let rolling = state.longitudinal_speed.abs() > 0.45;
                let input = DriveInput {
                    brake_reverse: if rolling { 1.0 } else { 0.0 },
                    handbrake: if rolling { 0.0 } else { 1.0 },
                    gear_request: Some(-1),
                    ..DriveInput::default()
                };
                step(&mut state, &config, input, ground, 1.0 / 120.0);
            }
            let speed = state.longitudinal_speed;
            assert!(speed.abs() < 0.05, "{rise}: {speed} m/s after the finish");
        }
    }

    /// Left alone, the car stays where it stands: no creep and no jitter
    /// from the table's force at a crawl.
    #[test]
    fn the_original_tyre_holds_a_parked_car_still() {
        let config = canon_config();
        let mut worst = 0.0f32;
        let state = canon_run(&config, DriveInput::default(), 0.0, 600, |state| {
            worst = worst
                .max(state.longitudinal_speed.abs())
                .max(state.lateral_speed.abs())
                .max(state.yaw_rate.abs());
        });
        assert!(worst < 0.05, "moved {worst}");
        assert!(state.speed() < 0.01);
    }

    /// Item 110: in gear with the clutch in, the engine turns with the driven
    /// wheels (state 3, `0x594DA0`). With twice the torque, an Extreme
    /// engine's, flat out in Auto from 20 m/s the engine kept 600 to 900 rpm
    /// over the driveline and sat on the limiter while the car gained speed
    /// and the gearbox, reading the driveline, waited. Now every locked step
    /// has the engine on the driveline, each change up comes at its point,
    /// and the limiter never latches short of top gear, the engine on its
    /// own speed (`gap` the most it is off the driven wheels, rpm).
    #[test]
    fn the_engine_turns_with_the_wheels_in_gear() {
        engine_turns_with_the_wheels(canon_config(), 25.0);
    }

    fn engine_turns_with_the_wheels(mut config: VehicleConfig, gap: f32) {
        if let Some(spec) = config.driveline.as_mut() {
            for torque in spec.torque_curve.iter_mut() {
                *torque *= 2.0;
            }
        }
        let spec = config.driveline.clone().expect("a driveline");
        let top = spec.gear_ratios.len() - 1;
        let mut worst_gap = 0.0f32;
        let mut locked_steps = 0;
        let mut changes = Vec::new();
        let mut last_gear = 0;
        let mut limiter_below_top = 0;
        let mut previous_rpm = 0.0f32;
        canon_run(
            &config,
            DriveInput {
                throttle: 1.0,
                ..DriveInput::default()
            },
            20.0,
            1200,
            |state| {
                let train = state.drive_train;
                let engine = state.engine.expect("an engine");
                if train.locked && !train.is_shifting() {
                    locked_steps += 1;
                    let driveline = train.driven_wheel_speed(&spec, &state.wheel_rotation);
                    let gap =
                        (engine.angular_velocity - driveline.clamp(spec.idle, spec.limit)).abs();
                    worst_gap = worst_gap.max(gap);
                }
                if train.gear != last_gear {
                    if last_gear != 0 {
                        changes.push((last_gear, train.gear, previous_rpm));
                    }
                    last_gear = train.gear;
                }
                if engine.limiter_engaged && train.gear < top {
                    limiter_below_top += 1;
                }
                previous_rpm = engine.rpm();
            },
        );
        println!(
            "locked {locked_steps} steps, the engine up to {:.0} rpm off the driveline, changes {changes:?}, {limiter_below_top} on the limiter short of top",
            worst_gap * car_driveline::RAD_S_TO_RPM
        );
        assert!(locked_steps > 300, "locked {locked_steps} steps");
        assert!(
            worst_gap * car_driveline::RAD_S_TO_RPM < gap,
            "the engine {:.0} rpm off the driveline",
            worst_gap * car_driveline::RAD_S_TO_RPM
        );
        let ups: Vec<_> = changes.iter().filter(|(from, to, _)| to > from).collect();
        assert!(ups.len() >= 2, "{changes:?}");
        let redline = spec.redline * car_driveline::RAD_S_TO_RPM;
        for (from, to, rpm) in &ups {
            assert!(*rpm <= redline + 60.0, "{from} -> {to} at {rpm:.0} rpm");
        }
        assert_eq!(limiter_below_top, 0, "on the limiter short of top gear");
    }

    /// Full throttle pulls away; no wheel is left spinning on a 240SX.
    #[test]
    fn the_original_tyre_pulls_away() {
        let config = canon_config();
        let state = canon_run(
            &config,
            DriveInput {
                throttle: 1.0,
                ..DriveInput::default()
            },
            0.0,
            360,
            |_| {},
        );
        assert!(
            state.longitudinal_speed > 8.0,
            "{}",
            state.longitudinal_speed
        );
        assert!(state.lateral_speed.abs() < 0.2 && state.yaw_rate.abs() < 0.05);
    }

    /// A racer's driver asking reverse (`D+0x1E4` = 0) at speed in a
    /// forward gear: `ChangeGear` (`0x5AA960`) makes reverse the gearbox's
    /// target and the clutch's states take it there (`0x5A1400`), the gas
    /// the throttle on reverse's own ratio. The car stops, backs away with
    /// the engine pulling, and the automatic asked again (-1) takes first
    /// (`0x5AA9A0`). Run 4304's racer asked it in second through the
    /// player's brake-to-reverse automatic, which kept second's ratio
    /// turned round, and crawled back at idle.
    #[test]
    fn a_racers_reverse_is_the_gearboxs_reverse_gear() {
        let config = canon_config();
        let input = |gas: f32, request: i32| DriveInput {
            throttle: gas,
            gear_request: Some(request),
            clutch_flag: Some(false),
            steer_angle: Some(0.0),
            ..DriveInput::default()
        };
        // Forward on the automatic to second gear or more.
        let mut state = rolling(&config, 0.0);
        let ground = [Some(-0.30f32); 4];
        for _ in 0..360 {
            step(&mut state, &config, input(1.0, -1), ground, 1.0 / 120.0);
        }
        assert!(
            state.drive_train.gear >= 3,
            "gear {}",
            state.drive_train.gear
        );
        assert!(state.longitudinal_speed > 8.0);
        // Reverse asked at speed.
        let mut reverse_at = None;
        let mut peak_rpm = 0.0f32;
        for index in 0..1200 {
            step(&mut state, &config, input(1.0, 0), ground, 1.0 / 120.0);
            if reverse_at.is_none() && state.drive_train.gear == 0 {
                reverse_at = Some(index);
            }
            if state.longitudinal_speed < -1.0 {
                peak_rpm = peak_rpm.max(state.engine_rpm);
            }
            assert!(!state.reverse_mode, "the player's automatic's mode");
        }
        let reverse_at = reverse_at.expect("reverse selected") as f32 / 120.0;
        assert!(reverse_at < 1.0, "reverse after {reverse_at} s");
        assert_eq!(state.gear, -1, "reads as reverse");
        assert!(
            state.longitudinal_speed < -8.0,
            "backing at {} m/s",
            state.longitudinal_speed
        );
        assert!(peak_rpm > 3000.0, "the engine pulls: {peak_rpm} rpm");
        // The automatic again: first, and forward.
        let mut first = false;
        for _ in 0..1200 {
            step(&mut state, &config, input(1.0, -1), ground, 1.0 / 120.0);
            first |= state.drive_train.gear == 2;
        }
        assert!(first, "first after reverse");
        assert!(
            state.longitudinal_speed > 5.0,
            "{}",
            state.longitudinal_speed
        );
    }

    /// A racer's brake at rest on the automatic stays a brake: the
    /// original's driver writes the pedal as it is, and only a gear request
    /// of 0 is reverse; the player's brake-to-reverse is the player's.
    #[test]
    fn a_racers_brake_at_rest_is_no_reverse() {
        let config = canon_config();
        let state = canon_run(
            &config,
            DriveInput {
                brake_reverse: 1.0,
                gear_request: Some(-1),
                clutch_flag: Some(false),
                steer_angle: Some(0.0),
                ..DriveInput::default()
            },
            0.0,
            480,
            |state| {
                assert!(!state.reverse_mode);
                assert_ne!(state.drive_train.gear, 0);
            },
        );
        assert!(
            state.longitudinal_speed.abs() < 0.05,
            "{}",
            state.longitudinal_speed
        );
    }

    /// Full brake from 90 km/h stops the car at a road car's rate, and
    /// straight.
    #[test]
    fn the_original_brakes_stop_the_car() {
        let config = canon_config();
        let mut stopped_after = None;
        let mut steps = 0usize;
        let state = canon_run(
            &config,
            DriveInput {
                brake_reverse: 1.0,
                ..DriveInput::default()
            },
            25.0,
            480,
            |state| {
                steps += 1;
                if stopped_after.is_none() && state.longitudinal_speed < 0.5 {
                    stopped_after = Some(steps);
                }
            },
        );
        let seconds = stopped_after.expect("stopped") as f32 / 120.0;
        let deceleration = 25.0 / seconds;
        assert!(
            (6.0..=15.0).contains(&deceleration),
            "stopped in {seconds} s, {deceleration} m/s2"
        );
        assert!(state.yaw_rate.abs() < 0.05);
    }

    /// A steady corner at 54 km/h turns the car and holds under the grip:
    /// no spin, and no more side acceleration than the tyres give.
    #[test]
    fn the_original_corner_holds_below_the_grip() {
        let config = canon_config();
        let mut worst_slip = 0.0f32;
        let mut lateral = 0.0f32;
        let state = canon_run(
            &config,
            DriveInput {
                steer: 0.3,
                throttle: 0.35,
                ..DriveInput::default()
            },
            15.0,
            360,
            |state| {
                worst_slip = worst_slip.max(state.slip_angle.abs());
                lateral = lateral.max((state.yaw_rate * state.speed()).abs());
            },
        );
        assert!(state.yaw_rate.abs() > 0.05, "it turns");
        assert!(worst_slip < 0.35, "slip angle {worst_slip}");
        assert!(lateral < 1.7 * 9.81, "{lateral} m/s2");
    }

    /// The handbrake at speed locks the rears, which then slide.
    #[test]
    fn the_original_handbrake_locks_the_rears() {
        let config = canon_config();
        let mut slid = false;
        canon_run(
            &config,
            DriveInput {
                handbrake: 1.0,
                ..DriveInput::default()
            },
            15.0,
            60,
            |state| slid |= state.wheels[2].sliding && state.wheels[3].sliding,
        );
        assert!(slid);
    }

    /// The original tyre's numbers on the 240SX, printed: `cargo test
    /// --bin pcdrive canon_report -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn canon_report() {
        let config = canon_config();
        let drive = |input: DriveInput, speed: f32, steps: usize| {
            let mut peak_lateral = 0.0f32;
            let mut peak_slip = 0.0f32;
            let mut rear_slide = 0usize;
            let state = canon_run(&config, input, speed, steps, |state| {
                peak_lateral = peak_lateral.max((state.yaw_rate * state.speed()).abs());
                peak_slip = peak_slip.max(state.slip_angle.abs());
                rear_slide += usize::from(state.wheels[2].sliding || state.wheels[3].sliding);
            });
            (state, peak_lateral, peak_slip, rear_slide)
        };
        let throttle = DriveInput {
            throttle: 1.0,
            ..DriveInput::default()
        };
        for seconds in [1usize, 3, 6] {
            let (state, _, _, slide) = drive(throttle, 0.0, 120 * seconds);
            println!(
                "full throttle {seconds} s: {:.1} km/h gear {} rpm {:.0} rear sliding {slide} steps",
                state.longitudinal_speed * 3.6, state.gear, state.engine_rpm
            );
        }
        for steer in [0.1f32, 0.3, 0.6, 1.0] {
            let (state, lateral, slip, slide) = drive(
                DriveInput {
                    steer,
                    throttle: 0.35,
                    ..DriveInput::default()
                },
                15.0,
                360,
            );
            println!(
                "steer {steer} at 54 km/h: {:.1} km/h yaw {:.2} rad/s lateral {:.2} m/s2 peak slip {:.1} deg rear sliding {slide}",
                state.speed() * 3.6, state.yaw_rate, lateral, slip.to_degrees()
            );
        }
        let (state, _, _, _) = drive(
            DriveInput {
                brake_reverse: 1.0,
                ..DriveInput::default()
            },
            25.0,
            120,
        );
        println!(
            "full brake 1 s from 90 km/h: {:.1} km/h",
            state.longitudinal_speed * 3.6
        );
        let (state, lateral, slip, slide) = drive(
            DriveInput {
                steer: 1.0,
                handbrake: 1.0,
                throttle: 0.5,
                ..DriveInput::default()
            },
            15.0,
            120,
        );
        println!(
            "handbrake turn: yaw {:.2} lateral {:.2} peak slip {:.1} deg rear sliding {slide} speed {:.1} km/h",
            state.yaw_rate, lateral, slip.to_degrees(), state.speed() * 3.6
        );
    }

    /// A car that lands at speed with its driven wheels spinning over the
    /// road, the throttle held, grips again: the road's friction takes the
    /// wheels and the engine down together, as the original's locked
    /// driveline does (`0x594DA0`). Runs 0044 and 0045 had the spool snap
    /// the wheels back to an engine at the limiter for ever.
    #[test]
    fn driven_wheels_that_land_spinning_grip_again() {
        let config = canon_config();
        let spec = config.driveline.clone().unwrap();
        let ground = [Some(-0.30f32); 4];
        let mut state = canon_run(
            &config,
            DriveInput {
                throttle: 0.3,
                ..DriveInput::default()
            },
            50.0,
            960,
            |_| {},
        );
        let gear = state.drive_train.gear;
        assert!(
            gear + 2 >= spec.gear_ratios.len(),
            "cruising in gear {gear} of {:?}",
            spec.gear_ratios
        );
        assert!(!state.drive_train.is_shifting());
        for index in [2usize, 3] {
            state.wheel_rotation[index].angular_velocity += 8.0 / 0.31;
        }
        let driveline = state
            .drive_train
            .driven_wheel_speed(&spec, &state.wheel_rotation);
        if let Some(engine) = state.engine.as_mut() {
            engine.angular_velocity = driveline;
        }
        let slip = |state: &VehicleState| {
            (state.wheels[2].longitudinal_slip + state.wheels[3].longitudinal_slip) * 0.5
        };
        let full = DriveInput {
            throttle: 1.0,
            ..DriveInput::default()
        };
        step(&mut state, &config, full, ground, 1.0 / 120.0);
        let landed = slip(&state);
        assert!(landed > 2.0, "landed with {landed} m/s of slip");
        for _ in 0..60 {
            step(&mut state, &config, full, ground, 1.0 / 120.0);
        }
        let after = slip(&state);
        assert!(
            after.abs() < SLIDE_SLIP_FOR_TESTS,
            "still {after} m/s of slip half a second after landing at {:.0} km/h, rpm {:.0}",
            state.longitudinal_speed * 3.6,
            state.engine_rpm
        );
    }

    /// Options > Player > Transmission, Manual: first gear held at the
    /// limiter, one gear up when asked, and a change down taken at any
    /// speed: past the limiter the engine is held there and the car slows
    /// until wheels and engine meet.
    #[test]
    fn a_manual_gearbox_changes_only_when_asked() {
        let config = canon_config();
        let spec = config.driveline.clone().unwrap();
        let ground = [Some(-0.30f32); 4];
        let manual = DriveInput {
            throttle: 1.0,
            manual: true,
            ..DriveInput::default()
        };
        let mut state = canon_run(&config, manual, 0.0, 600, |_| {});
        assert_eq!(state.drive_train.gear, 2, "left first on its own");
        step(
            &mut state,
            &config,
            DriveInput { shift: 1, ..manual },
            ground,
            1.0 / 120.0,
        );
        for _ in 0..90 {
            step(&mut state, &config, manual, ground, 1.0 / 120.0);
        }
        assert_eq!(state.drive_train.gear, 3, "changed up once");

        // Second gear at 90% of its limiter: first would be far past it.
        let coast = DriveInput {
            manual: true,
            ..DriveInput::default()
        };
        let place = |speed: f32| {
            let mut state = canon_run(&config, coast, 0.0, 1, |_| {});
            state.drive_train = DriveTrain::new(3);
            state.longitudinal_speed = speed;
            for rotation in state.wheel_rotation.iter_mut() {
                rotation.angular_velocity = speed / 0.31;
            }
            let engine = state
                .drive_train
                .driven_wheel_speed(&spec, &state.wheel_rotation);
            if let Some(running) = state.engine.as_mut() {
                running.angular_velocity = engine;
            }
            (state, engine)
        };
        let (_, per_metre) = place(1.0);
        let (mut fast, engine) = place(0.9 * spec.limit / per_metre);
        assert!((engine / spec.limit - 0.9).abs() < 0.01);
        let before = fast.longitudinal_speed;
        step(
            &mut fast,
            &config,
            DriveInput { shift: -1, ..coast },
            ground,
            1.0 / 120.0,
        );
        assert!(fast.drive_train.is_shifting(), "refused a change down");
        let mut pegged = 0;
        let mut met = None;
        for tick in 0..2400 {
            step(&mut fast, &config, coast, ground, 1.0 / 120.0);
            let engine = fast.engine.expect("an engine").angular_velocity;
            assert!(engine <= spec.limit + 1e-3, "past the limiter");
            if fast.drive_train.gear == 2 && engine >= spec.limit - 1e-3 {
                pegged += 1;
            }
            let wheels = fast
                .drive_train
                .driven_wheel_speed(&spec, &fast.wheel_rotation);
            if met.is_none() && fast.drive_train.gear == 2 && wheels <= spec.limit {
                met = Some(tick);
            }
        }
        assert_eq!(fast.drive_train.gear, 2, "not in first");
        assert!(pegged > 30, "held at the limiter for {pegged} steps");
        assert!(fast.longitudinal_speed < before - 1.0, "did not slow");
        let met = met.expect("the wheels never came down to the limiter");
        println!(
            "first at {:.1} m/s: held {pegged} steps, met after {:.2} s at {:.1} m/s",
            before,
            met as f32 / 120.0,
            fast.longitudinal_speed
        );
        let (mut slow, _) = place(3.0);
        step(
            &mut slow,
            &config,
            DriveInput { shift: -1, ..coast },
            ground,
            1.0 / 120.0,
        );
        assert!(
            slow.drive_train.is_shifting() || slow.drive_train.gear == 2,
            "refused a change down at a crawl"
        );
    }

    /// Item 75 (`SHOPS2.md` 1.4): a car geared as the 240SX in third at 6,000
    /// rpm, Shift Down, where second would turn 8,725. The gear changes
    /// within 0.2 s, the engine never passes the limiter, the clutch does not
    /// lock while second is over 7,477 rpm, the car slows faster than it
    /// coasts in third, and once it has locked and second is under 7,000 the
    /// engine comes off the limiter.
    #[test]
    fn an_over_revving_downshift_slips_until_the_speeds_meet() {
        let mut config = canon_config();
        if let Some(spec) = config.driveline.as_mut() {
            spec.gear_ratios = vec![-3.657, 0.0, 3.321, 1.902, 1.308, 1.000, 0.900];
            spec.final_drive_rear = 4.083;
            *spec = spec.clone().with_shift_map();
        }
        let spec = config.driveline.clone().unwrap();
        let ground = [Some(-0.30f32); 4];
        let dt = 1.0 / 120.0;
        let coast = DriveInput {
            manual: true,
            ..DriveInput::default()
        };
        let in_third = || {
            let mut state = canon_run(&config, coast, 0.0, 1, |_| {});
            state.drive_train = DriveTrain::new(4);
            let per_metre = {
                let mut probe = state.clone();
                for rotation in probe.wheel_rotation.iter_mut() {
                    rotation.angular_velocity = 1.0 / 0.31;
                }
                probe
                    .drive_train
                    .driven_wheel_speed(&spec, &probe.wheel_rotation)
            };
            let speed = 6_000.0 / car_driveline::RAD_S_TO_RPM / per_metre;
            state.longitudinal_speed = speed;
            for rotation in state.wheel_rotation.iter_mut() {
                rotation.angular_velocity = speed / 0.31;
            }
            if let Some(engine) = state.engine.as_mut() {
                engine.angular_velocity = 6_000.0 / car_driveline::RAD_S_TO_RPM;
            }
            state
        };
        let mut coasting = in_third();
        let start = coasting.longitudinal_speed;
        for _ in 0..120 {
            step(&mut coasting, &config, coast, ground, dt);
        }
        assert_eq!(coasting.drive_train.gear, 4, "stayed in third");
        let coasted = start - coasting.longitudinal_speed;

        let mut state = in_third();
        step(
            &mut state,
            &config,
            DriveInput { shift: -1, ..coast },
            ground,
            dt,
        );
        assert!(state.drive_train.is_shifting(), "refused the change down");
        let second = |state: &VehicleState| {
            state
                .drive_train
                .driven_wheel_speed(&spec, &state.wheel_rotation)
        };
        let (mut changed, mut locked, mut after_one) = (None, None, 0.0);
        for tick in 1..2400 {
            let before = second(&state);
            step(&mut state, &config, coast, ground, dt);
            let engine = state.engine.expect("an engine");
            assert!(
                engine.angular_velocity <= spec.limit + 1e-3,
                "past the limiter"
            );
            if changed.is_none() && state.drive_train.gear == 3 {
                changed = Some(tick);
            }
            if locked.is_none() && changed.is_some() && !state.drive_train.is_shifting() {
                assert!(
                    before <= spec.limit + car_driveline::LOCKUP_BAND + 5.0,
                    "locked with second at {:.0} rpm",
                    before * car_driveline::RAD_S_TO_RPM
                );
                locked = Some(tick);
            }
            if tick == 120 {
                after_one = start - state.longitudinal_speed;
            }
        }
        let changed = changed.expect("never in second");
        assert!(
            changed as f32 * dt <= 0.2,
            "second after {} s",
            changed as f32 * dt
        );
        let locked = locked.expect("the clutch never locked");
        assert!(
            after_one > coasted,
            "slowed {after_one:.2} m/s in a second against {coasted:.2} coasting in third"
        );
        let engine = state.engine.expect("an engine");
        assert!(second(&state) < spec.limit * 0.98);
        assert!(!engine.limiter_engaged && engine.angular_velocity < spec.limit);
        println!(
            "second at {} ms, locked at {:.2} s; slowed {after_one:.2} m/s in 1 s against {coasted:.2}",
            (changed as f32 * dt * 1000.0) as i32,
            locked as f32 * dt
        );
    }

    /// Manual's request (`tools/research-run46-51/SHOPS2.md` 1.1): Shift
    /// Down from first selects neutral and Shift Up from there first; two
    /// quick presses down from fourth land in second after one change.
    #[test]
    fn manual_shifts_follow_a_request() {
        let config = canon_config();
        let ground = [Some(-0.30f32); 4];
        let coast = DriveInput {
            manual: true,
            ..DriveInput::default()
        };
        let run = |state: &mut VehicleState, shift: i32, steps: usize, gears: &mut Vec<usize>| {
            for tick in 0..steps {
                let input = DriveInput {
                    shift: if tick == 0 { shift } else { 0 },
                    ..coast
                };
                step(state, &config, input, ground, 1.0 / 120.0);
                if gears.last() != Some(&state.drive_train.gear) {
                    gears.push(state.drive_train.gear);
                }
            }
        };
        let mut state = canon_run(&config, coast, 0.0, 1, |_| {});
        state.drive_train = DriveTrain::new(2);
        let mut gears = Vec::new();
        run(&mut state, -1, 120, &mut gears);
        assert_eq!(state.drive_train.gear, 1, "neutral below first: {gears:?}");
        assert_eq!(state.gear, 0, "neutral reads as gear 0");
        run(&mut state, 1, 120, &mut gears);
        assert_eq!(state.drive_train.gear, 2, "first above neutral: {gears:?}");
        assert_eq!(state.gear, 1, "first reads as gear 1");
        run(&mut state, -1, 120, &mut gears);
        run(&mut state, -1, 120, &mut gears);
        assert_eq!(state.drive_train.gear, 1, "no lower than neutral");

        // Fourth at 20 m/s: down, and down again 50 ms later.
        let mut state = canon_run(&config, coast, 0.0, 1, |_| {});
        state.drive_train = DriveTrain::new(5);
        state.longitudinal_speed = 20.0;
        for rotation in state.wheel_rotation.iter_mut() {
            rotation.angular_velocity = 20.0 / 0.31;
        }
        let mut gears = vec![5];
        run(&mut state, -1, 6, &mut gears);
        run(&mut state, -1, 240, &mut gears);
        assert_eq!(gears, vec![5, 3], "one change, straight to second");
    }

    /// Item 115 after runs 0098 to 0103: Shift Down from first to neutral
    /// at a standstill, then a blip from idle to the limiter, pops the
    /// backfire once with an Extreme turbo, as `main.rs` asks it of the
    /// step's gear. Neutral had read as first, so it never fired.
    #[test]
    fn a_blip_in_manuals_neutral_pops_the_backfire() {
        let config = canon_config();
        let ground = [Some(-0.30f32); 4];
        let coast = DriveInput {
            manual: true,
            ..DriveInput::default()
        };
        let mut state = canon_run(&config, coast, 0.0, 1, |_| {});
        state.drive_train = DriveTrain::new(2);
        for tick in 0..120 {
            let input = DriveInput {
                shift: if tick == 0 { -1 } else { 0 },
                ..coast
            };
            step(&mut state, &config, input, ground, 1.0 / 120.0);
        }
        assert_eq!(state.gear, 0);
        let mut backfire = crate::car_nitrous::Backfire::default();
        let mut pops = 0;
        for tick in 0..240 {
            let input = DriveInput {
                throttle: if tick < 120 { 1.0 } else { 0.0 },
                ..coast
            };
            step(&mut state, &config, input, ground, 1.0 / 120.0);
            if backfire
                .step(
                    state.gear == 0,
                    3.0,
                    state.engine_rpm,
                    config.idle_rpm,
                    config.limiter_rpm,
                )
                .is_some()
            {
                pops += 1;
            }
        }
        assert_eq!(pops, 1, "one pop a blip, at {:.0} rpm", state.engine_rpm);
    }

    /// A gear change's flame (`0x5EBE00`) on the player's car, read once a
    /// frame of two steps as `main.rs` reads it: from a standstill in first
    /// at full gas one pop a change up, as its clutch comes in and not as
    /// its gear changes, and none for the launch; then a turn of the
    /// handbrake at speed, the clutch its own, pops only for a gear changed
    /// under it.
    #[test]
    fn a_change_up_pops_once_as_its_clutch_comes_in() {
        let config = canon_config();
        let ground = [Some(-0.30f32); 4];
        let mut state = canon_run(&config, DriveInput::default(), 0.0, 1, |_| {});
        state.drive_train = DriveTrain::new(2);
        let mut backfire = crate::car_nitrous::Backfire::default();
        let mut frame = |state: &mut VehicleState, input: DriveInput| {
            for _ in 0..2 {
                step(state, &config, input, ground, 1.0 / 120.0);
            }
            backfire
                .change(
                    crate::car_nitrous::ChangeReading {
                        gear: state.drive_train.gear as i32,
                        clutch: Some(state.drive_train.clutched),
                        held: state.race_held,
                    },
                    3.0,
                    1.0 / 60.0,
                )
                .is_some()
        };
        let full = DriveInput {
            throttle: 1.0,
            ..DriveInput::default()
        };
        let (mut gears, mut pops) = (Vec::new(), Vec::new());
        let mut gear = state.drive_train.gear;
        for at in 0..60 * 20 {
            let popped = frame(&mut state, full);
            if state.drive_train.gear != gear {
                gear = state.drive_train.gear;
                gears.push((at, gear));
            }
            if popped {
                pops.push((at, state.drive_train.gear));
            }
        }
        println!("gears {gears:?}, pops {pops:?}");
        assert!(gears.len() >= 3, "{gears:?}");
        assert_eq!(gears.len(), pops.len());
        for (change, pop) in gears.iter().zip(&pops) {
            assert_eq!(change.1, pop.1);
            assert!((1..60).contains(&(pop.0 - change.0)), "{change:?} {pop:?}");
        }
        // The gears and the pops of three seconds from the handbrake's pull,
        // held for a third of one.
        let mut last = state.drive_train.gear;
        let (mut gears, mut pops) = (Vec::new(), Vec::new());
        for at in 0..60 * 3 {
            let hold = at < 20;
            let input = DriveInput {
                handbrake: if hold { 1.0 } else { 0.0 },
                handbrake_clutch: true,
                ..full
            };
            let popped = frame(&mut state, input);
            assert!(!hold || !popped, "under the hold");
            if state.drive_train.gear != last {
                last = state.drive_train.gear;
                gears.push((at, last));
            }
            if popped {
                pops.push((at, last));
            }
        }
        println!("the handbrake's gears {gears:?}, pops {pops:?}");
        // A gear changed again before its clutch is in has the one pop.
        assert!(pops.len() <= gears.len());
        assert_eq!(pops.is_empty(), gears.is_empty());
        assert_eq!(
            pops.last().map(|pop| pop.1),
            gears.last().map(|change| change.1)
        );
    }

    /// Item 148: run 0098's Miata spun a driven wheel to 143.7 m/s of slip in
    /// first with its wheels off the ground. In the air in first at full
    /// throttle the driven pair turns as one and no faster than the
    /// engine's limiter allows.
    #[test]
    fn a_driven_pair_in_the_air_turns_with_the_engine() {
        let config = canon_tyre_and_body();
        let spec = config.driveline.clone().expect("a driveline");
        let ground = [Some(-50.0f32); 4];
        let mut state = canon_run(&config, DriveInput::default(), 14.4, 1, |_| {});
        state.drive_train = DriveTrain::new(2);
        let input = DriveInput {
            throttle: 1.0,
            manual: true,
            ..DriveInput::default()
        };
        let ratio = spec.gear_ratio(2) * spec.final_drive_rear;
        let mut worst_apart = 0.0f32;
        let mut fastest = 0.0f32;
        for _ in 0..120 {
            step(&mut state, &config, input, ground, 1.0 / 120.0);
            let (a, b) = (
                state.wheel_rotation[2].angular_velocity,
                state.wheel_rotation[3].angular_velocity,
            );
            worst_apart = worst_apart.max((a - b).abs());
            fastest = fastest.max(a.max(b));
        }
        println!(
            "apart {worst_apart:.3} rad/s, fastest {fastest:.1} rad/s against the limiter's {:.1}",
            spec.limit / ratio
        );
        assert!(worst_apart < 0.01, "the pair parted by {worst_apart} rad/s");
        assert!(
            fastest <= spec.limit / ratio + 0.5,
            "{fastest} rad/s past the limiter's {}",
            spec.limit / ratio
        );
    }

    const SLIDE_SLIP_FOR_TESTS: f32 = crate::car_tyre::SLIDE_SLIP;

    /// A strong engine at full throttle from rest spools its driven wheels
    /// into a slide (item 42), as the original's only way into power
    /// wheelspin.
    #[test]
    fn a_strong_engine_spools_its_driven_wheels() {
        let mut config = canon_config();
        if let Some(spec) = config.driveline.as_mut() {
            for sample in spec.torque_curve.iter_mut() {
                *sample *= 3.0;
            }
        }
        let mut spooled = false;
        let mut spun = false;
        canon_run(
            &config,
            DriveInput {
                throttle: 1.0,
                ..DriveInput::default()
            },
            0.0,
            240,
            |state| {
                spooled |= state.spooled;
                spun |= state.wheels[2].sliding || state.wheels[3].sliding;
            },
        );
        assert!(spooled && spun, "spooled {spooled} spun {spun}");
    }

    /// The whole point of v39, end to end through the real solver rather than
    /// in the module's own arithmetic: brake and throttle together, rear
    /// wheels alight, and the car going nowhere near as fast as it would with
    /// the brake off.
    ///
    /// The comparison is the assertion rather than an absolute speed. A real
    /// car with a rear axle that grips harder than its front does creep
    /// forward through a standing burnout, and picking a number for how much
    /// would be inventing one.
    #[test]
    fn brake_and_throttle_together_light_up_the_rear_wheels() {
        let config = config();
        let ground = [Some(-0.30f32); 4];
        // The peak across the run, not the end state. A burnout breaks the
        // tyres loose and then the car starts to roll, so by the last step the
        // slip has fallen back; sampling only the end measures the aftermath.
        let run = |brake: f32| {
            let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
            let mut peak_slip = 0.0f32;
            let mut peak_spin = 0.0f32;
            for _ in 0..240 {
                step(
                    &mut state,
                    &config,
                    DriveInput {
                        throttle: 1.0,
                        brake_reverse: brake,
                        ..DriveInput::default()
                    },
                    ground,
                    1.0 / 120.0,
                );
                peak_slip = peak_slip.max(state.drive_slip_ratio.abs());
                peak_spin = peak_spin.max(
                    state.wheel_rotation[2]
                        .angular_velocity
                        .abs()
                        .max(state.wheel_rotation[3].angular_velocity.abs()),
                );
            }
            (state, peak_slip, peak_spin)
        };
        let (free, _, _) = run(0.0);
        let (state, peak_slip, peak_spin) = run(1.0);
        assert!(
            state.longitudinal_speed.abs() < free.longitudinal_speed.abs() * 0.6,
            "braking reached {} m/s against {} m/s free",
            state.longitudinal_speed,
            free.longitudinal_speed
        );
        // What makes it a burnout is the slip, not a particular wheel speed:
        // the tyre is past its grip peak and sliding. Asserting a rad/s
        // threshold would only be asserting whatever number this model
        // happened to settle on.
        assert!(
            peak_spin > 1.0,
            "the driven wheels should turn against the held car, peaked at {peak_spin} rad/s"
        );
        assert!(
            peak_slip > PEAK_SLIP_RATIO * 2.0,
            "the rear tyres should go well past their {PEAK_SLIP_RATIO} grip peak,              peaked at {peak_slip}"
        );
    }

    /// The v39 complaint: the car reached top gear at walking pace. The cause
    /// was not the shift thresholds but the coupling, which left the engine a
    /// fixed few hundred rad/s above the driveline whatever the road speed, so
    /// it met the upshift point immediately and kept meeting it. Gear and
    /// speed have to move together.
    #[test]
    fn the_gearbox_does_not_reach_top_gear_at_walking_pace() {
        let config = config();
        let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
        let ground = [Some(-0.30f32); 4];
        let top = config.driveline.as_ref().unwrap().gear_ratios.len() as i32 - 2;
        let mut worst = (0.0f32, 0i32);
        for _ in 0..600 {
            step(
                &mut state,
                &config,
                DriveInput {
                    throttle: 1.0,
                    ..DriveInput::default()
                },
                ground,
                1.0 / 120.0,
            );
            let kmh = state.longitudinal_speed.abs() * 3.6;
            if kmh < 40.0 && state.gear > worst.1 {
                worst = (kmh, state.gear);
            }
        }
        assert!(
            worst.1 < top,
            "reached gear {} at {:.1} km/h, top is {top}",
            worst.1,
            worst.0
        );
    }

    #[test]
    fn a_pumped_throttle_does_not_trade_gears() {
        let config = canon_config();
        let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
        let ground = [Some(-0.30f32); 4];
        let dt = 1.0 / 120.0;
        let mut last_gear = state.gear;
        let mut changes = 0usize;
        let mut downs_on_a_lift = 0usize;
        for index in 0..(120 * 30) {
            let t = index as f32 * dt;
            let throttle = if (t * 0.8).fract() < 0.6 { 1.0 } else { 0.0 };
            step(
                &mut state,
                &config,
                DriveInput {
                    throttle,
                    ..DriveInput::default()
                },
                ground,
                dt,
            );
            if state.gear != last_gear {
                changes += 1;
                if state.gear < last_gear && throttle == 0.0 {
                    downs_on_a_lift += 1;
                }
                last_gear = state.gear;
            }
        }
        assert!(changes <= 8, "{changes} changes in 30 s");
        assert_eq!(downs_on_a_lift, 0, "changed down on a lift");
    }

    /// A sideways disturbance at speed with nothing asked settles: on the
    /// original's tyre (`car_tyre`) the slip angle's lateral force pulls
    /// the car straight and the yaw it raises dies away (2.5 m/s across at
    /// 22 m/s: 0.19 m/s left after half a second, the yaw's peak 0.30 rad/s
    /// at 0.2 s and gone by 1 s). The car settled on its wheels first and
    /// rolling, as on a road.
    #[test]
    fn road_alignment_recovers_a_straight_line_disturbance() {
        let cfg = config();
        let mut car = VehicleState::at(0.0, 0.0, cfg.idle_rpm);
        let contacts = [Some(0.0); 4];
        for _ in 0..240 {
            step(&mut car, &cfg, DriveInput::default(), contacts, 1.0 / 240.0);
        }
        car.longitudinal_speed = 22.0;
        for (rotation, wheel) in car.wheel_rotation.iter_mut().zip(&cfg.wheels) {
            rotation.angular_velocity = 22.0 / wheel.radius;
        }
        car.lateral_speed = 2.5;
        let initial_lateral = car.lateral_speed.abs();
        for _ in 0..240 {
            step(&mut car, &cfg, DriveInput::default(), contacts, 1.0 / 240.0);
        }
        assert!(
            car.lateral_speed.abs() < initial_lateral * 0.4,
            "straight-line lateral motion did not settle: {}",
            car.lateral_speed,
        );
        assert!(car.yaw_rate.abs() < 0.15, "yaw {}", car.yaw_rate);
        assert!(car.longitudinal_speed > 15.0, "{}", car.longitudinal_speed);
    }

    /// The report after run 0040: the original has a pause between
    /// gears and its revs move smoothly. v53 flared the engine while the
    /// clutch was out and then snapped it onto the new ratio in one step, two
    /// thousand rpm at once. Through the retail states the revs fall with the
    /// clutch out and the slipping clutch pulls them the rest of the way.
    ///
    /// On the original's tyre and engine (state 3, `0x594DA0`): judged on
    /// the first upshift that starts with the engine locked to the driven
    /// wheels and those wheels gripping. In state 3 the engine is one body
    /// with the driven wheels, spinning or not, so the lock alone no longer
    /// passes over the launch: there the rears spin 3.75 m/s over the road,
    /// under the 4 m/s `0x5AA960` refuses an upshift at
    /// ([`car_driveline::UPSHIFT_SLIP_LIMIT`]), the change up is taken at
    /// 6,372 rpm and, the tyres hooking up in second, the engine lands at
    /// 3,557 rpm, under second's change-down point, and changes back down
    /// (the original's rules; its own finding, not what this pins).
    #[test]
    fn an_upshift_glides_the_revs_down_instead_of_dropping_them() {
        let config = canon_config();
        let spec = config.driveline.clone().unwrap();
        let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
        let ground = [Some(-0.30f32); 4];
        let input = DriveInput {
            throttle: 1.0,
            ..DriveInput::default()
        };
        let dt = 1.0 / 120.0;
        let mut previous_rpm = state.engine_rpm;
        let mut was_shifting = false;
        // (gear before, rpm at the start, highest, steepest one-step drop)
        let mut watched: Option<(i32, f32, f32, f32)> = None;
        let mut finished = None::<(i32, f32, f32, f32, i32)>;
        for _ in 0..1600 {
            let gear_before = state.gear;
            let locked_before = (state.engine_rpm / car_driveline::RAD_S_TO_RPM
                - state
                    .drive_train
                    .driven_wheel_speed(&spec, &state.wheel_rotation)
                    .abs())
            .abs()
                < car_driveline::LOCKUP_BAND;
            // The driven wheels on the road's speed: under half a metre a
            // second of spin.
            let gripping_before = state.wheels[2..]
                .iter()
                .all(|wheel| wheel.longitudinal_slip.abs() < 0.5);
            step(&mut state, &config, input, ground, dt);
            let shifting = state.drive_train.is_shifting();
            if shifting && !was_shifting && watched.is_none() && locked_before && gripping_before {
                let up = state.drive_train.shift_target > state.drive_train.gear;
                if up {
                    watched = Some((gear_before, previous_rpm, 0.0, 0.0));
                }
            }
            if let Some((gear, start, high, drop)) = watched.as_mut() {
                if shifting {
                    *high = high.max(state.engine_rpm);
                    *drop = drop.max(previous_rpm - state.engine_rpm);
                } else {
                    finished = Some((*gear, *start, *high, *drop, state.gear));
                    break;
                }
            }
            was_shifting = shifting;
            previous_rpm = state.engine_rpm;
        }
        let (from, start, highest, steepest, to) =
            finished.expect("a clean upshift should have started and locked inside the run");
        assert!(to > from, "the gear went up: {from} -> {to}");
        assert!(
            highest <= start + 1.0,
            "the revs flared to {highest:.0} from {start:.0} with the clutch out"
        );
        assert!(
            steepest < 500.0,
            "the revs fell {steepest:.0} rpm in one step, a snap rather than a glide"
        );
        // And the gear holds afterwards: no hunting straight back down.
        for _ in 0..60 {
            step(&mut state, &config, input, ground, dt);
            assert!(state.gear >= to, "changed back down after the upshift");
        }
    }

    /// Grass (`car_surface`): the aero drag five times the road's and the
    /// wheels' drag a twentieth up; a car rolling free in neutral sheds more
    /// speed on it than on the road.
    #[test]
    fn grass_drags_where_road_does_not() {
        let mut config = canon_config();
        // The 240SX's lanes (`car_aero`).
        config.aero = Some(crate::car_aero::AeroSpec {
            drag: 0.0004,
            front: 0.1450,
            rear: 0.1540,
            preload: 0.0,
        });
        let coast = |surface: u8| {
            let ground = [Some(-0.30f32); 4];
            let input = DriveInput {
                manual: true,
                ..DriveInput::default()
            };
            let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
            state.wheel_surfaces = [surface; 4];
            state.drive_train = DriveTrain::new(1);
            for _ in 0..120 {
                step(&mut state, &config, input, ground, 1.0 / 120.0);
            }
            state.longitudinal_speed = 30.0;
            for rotation in state.wheel_rotation.iter_mut() {
                rotation.angular_velocity = 30.0 / 0.31;
            }
            for _ in 0..240 {
                step(&mut state, &config, input, ground, 1.0 / 120.0);
            }
            state.longitudinal_speed
        };
        let (road, grass) = (coast(crate::car_surface::ROAD), coast(15));
        assert!(grass < road - 1.0, "road {road:.2} m/s, grass {grass:.2}");
        assert!(road > 25.0, "the road rolls on: {road:.2}");
    }

    /// A race's countdown (`0x41E37E`, `0x407310`): with the throttle
    /// floored the car stays on its line in neutral, the engine revving;
    /// released, the gearbox takes first and the car goes, in Auto and in
    /// Manual.
    #[test]
    fn the_countdown_holds_the_car_and_go_takes_first() {
        let config = canon_config();
        let limit = config.driveline.as_ref().unwrap().limit * car_driveline::RAD_S_TO_RPM;
        for manual in [false, true] {
            let held = DriveInput {
                throttle: 1.0,
                brake_reverse: 1.0,
                manual,
                held: true,
                ..DriveInput::default()
            };
            let mut peak = 0.0f32;
            let mut state = canon_run(&config, held, 0.0, 240, |state| {
                peak = peak.max(state.engine_rpm)
            });
            assert!(state.speed() < 0.05, "crept to {:.2} m/s", state.speed());
            assert!(!state.reverse_mode, "the brake is no reverse while held");
            assert_eq!(state.drive_train.gear, 1, "neutral, manual {manual}");
            assert!(peak > limit * 0.9, "revved to {peak:.0} of {limit:.0}");
            let go = DriveInput {
                throttle: 1.0,
                manual,
                ..DriveInput::default()
            };
            let ground = [Some(-0.30f32); 4];
            for _ in 0..240 {
                step(&mut state, &config, go, ground, 1.0 / 120.0);
            }
            assert!(state.drive_train.gear >= 2, "in gear, manual {manual}");
            assert!(
                state.longitudinal_speed > 5.0,
                "{:.1} m/s 2 s after GO, manual {manual}",
                state.longitudinal_speed
            );
        }
    }

    /// A drag (item 89, `drag_rules`), on a 240SX with its Extreme
    /// gearbox's shift speed: a change up asked for just short of the
    /// change-up point rates 0.85 and, once the clutch is in again, kicks
    /// the engine past its clutch factor, the kick and the quality gone half
    /// a second from the request; held on the limiter, the heat blows the
    /// engine in under three seconds and keeps a quarter of its torque; out
    /// of a drag, none of it.
    #[test]
    fn a_drag_rates_the_change_kicks_and_heats() {
        let mut config = canon_config();
        config.driveline.as_mut().unwrap().shift_speed = 7.94;
        let spec = config.driveline.clone().unwrap();
        let point = spec.shift_up[2] * car_driveline::RAD_S_TO_RPM;
        let ground = [Some(-0.30f32); 4];
        let dt = 1.0 / 120.0;
        let go = DriveInput {
            throttle: 1.0,
            manual: true,
            drag: true,
            ..DriveInput::default()
        };
        let mut state = canon_run(&config, DriveInput { held: true, ..go }, 0.0, 120, |_| {});
        let mut asked = None;
        let mut kicked = 0.0f32;
        let mut steps = 0;
        while steps < 1200 {
            steps += 1;
            let ask = asked.is_none()
                && state.drive_train.gear == 2
                && !state.drive_train.is_shifting()
                && state.engine_rpm > point - 300.0
                && state.engine_rpm <= point;
            let input = DriveInput {
                shift: i32::from(ask),
                ..go
            };
            step(&mut state, &config, input, ground, dt);
            if ask {
                asked = Some(steps);
                assert_eq!(state.drive_train.quality, drag_rules::QUALITY_HIGH);
            }
            if let Some(at) = asked {
                kicked = kicked.max(state.engine.as_ref().unwrap().kick);
                if (steps - at) as f32 * dt > 0.6 && !state.drive_train.is_shifting() {
                    break;
                }
            }
        }
        assert!(asked.is_some(), "no change asked for");
        assert!(kicked > 1.5, "the kick reached {kicked}");
        assert_eq!(state.engine.as_ref().unwrap().kick, 1.0);
        assert_eq!(state.drive_train.quality, 0.0);
        assert_eq!(state.drive_train.gear, 3);
        // On the limiter in neutral, heat on.
        let mut state = canon_run(&config, DriveInput { held: true, ..go }, 0.0, 60, |_| {});
        state.engine.as_mut().unwrap().heat = drag_rules::heat_on(drag_rules::HEAT_OFF);
        let mut blown_at = None;
        for index in 0..480 {
            step(
                &mut state,
                &config,
                DriveInput { held: true, ..go },
                ground,
                dt,
            );
            let engine = state.engine.as_ref().unwrap();
            if blown_at.is_none() && drag_rules::blown(engine.heat) {
                blown_at = Some(index as f32 * dt);
            }
        }
        let blown_at = blown_at.expect("blown");
        assert!((2.6..3.0).contains(&blown_at), "blown at {blown_at:.2} s");
        assert!((state.engine.as_ref().unwrap().heat_share - 0.25).abs() < 1e-6);
        // Out of a drag: no heat, no kick.
        let state = canon_run(
            &config,
            DriveInput {
                drag: false,
                held: true,
                ..go
            },
            0.0,
            240,
            |_| {},
        );
        let engine = state.engine.as_ref().unwrap();
        assert_eq!((engine.heat, engine.kick), (drag_rules::HEAT_OFF, 1.0));
    }

    /// Item 88, ours: the handbrake holds the clutch out. Standing
    /// with the handbrake and the throttle, the engine revs to its limiter
    /// and the car stays put; let go with the throttle held, the clutch
    /// bites, the rears light up and the car launches, the clutch locking
    /// within a second and a quarter.
    #[test]
    fn the_handbrake_holds_the_clutch_and_its_release_launches() {
        let config = canon_config();
        let limit = config.driveline.as_ref().unwrap().limit * car_driveline::RAD_S_TO_RPM;
        let held = DriveInput {
            throttle: 1.0,
            handbrake: 1.0,
            handbrake_clutch: true,
            ..DriveInput::default()
        };
        let mut peak = 0.0f32;
        let mut state = canon_run(&config, held, 0.0, 180, |state| {
            peak = peak.max(state.engine_rpm)
        });
        assert!(state.speed() < 0.5, "crept to {:.2} m/s", state.speed());
        assert!(peak > limit * 0.95, "revved to {peak:.0} of {limit:.0}");
        let go = DriveInput {
            throttle: 1.0,
            handbrake_clutch: true,
            ..DriveInput::default()
        };
        let ground = [Some(-0.30f32); 4];
        let mut spin = 0.0f32;
        let mut locked = None;
        for index in 0..240 {
            step(&mut state, &config, go, ground, 1.0 / 120.0);
            spin = spin
                .max(state.wheels[2].longitudinal_slip)
                .max(state.wheels[3].longitudinal_slip);
            if locked.is_none() && !state.drive_train.is_shifting() {
                locked = Some(index);
            }
        }
        assert!(spin > 2.0, "the rears slipped only {spin:.2} m/s");
        assert!(
            locked.is_some_and(|index| index < 150),
            "locked at {locked:?}"
        );
        assert!(
            state.longitudinal_speed > 6.0,
            "{:.1} m/s after 2 s",
            state.longitudinal_speed
        );
        // And without it the handbrake holds the engine with the wheels.
        let mut peak = 0.0f32;
        canon_run(
            &config,
            DriveInput {
                handbrake_clutch: false,
                ..held
            },
            0.0,
            180,
            |state| peak = peak.max(state.engine_rpm),
        );
        assert!(peak < limit * 0.8, "revved to {peak:.0} with the clutch in");
    }

    /// A handbrake turn at speed holds the clutch out without walking the
    /// gearbox to first: the gear follows the road, so the clutch comes back
    /// in on one that suits it.
    #[test]
    fn a_handbrake_turn_keeps_a_gear_for_the_road() {
        let config = canon_config();
        let state = canon_run(
            &config,
            DriveInput {
                throttle: 0.0,
                handbrake: 1.0,
                steer: 0.3,
                handbrake_clutch: true,
                ..DriveInput::default()
            },
            22.0,
            90,
            |_| {},
        );
        assert!(state.drive_train.clutch_held());
        let road = state.longitudinal_speed.max(0.0);
        assert!(road > 8.0, "{road:.1} m/s");
        assert!(
            state.gear >= 2,
            "dropped to gear {} at {road:.1} m/s",
            state.gear
        );
    }

    /// The report on run 0035, end to end: on a slippery surface at
    /// full throttle the rears light up, and the gearbox used to change up the
    /// moment the spinning wheels carried the engine to the shift point, then
    /// back down when the revs fell. `ChangeGear` refuses that. It holds the
    /// gear, lets the engine into the limiter, and changes up only once every
    /// wheel is down and none spins at 4 m/s or more.
    #[test]
    fn wheelspin_holds_the_gear_and_runs_into_the_limiter() {
        let mut config = config();
        // Grip low enough that first gear cannot hook up.
        config.grip = [config.grip[0], 0.25];
        let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
        let ground = [Some(-0.30f32); 4];
        let mut reached_limiter = false;
        let mut upshifts_while_spinning = 0usize;
        let mut gear_changes = 0usize;
        let mut last_gear = state.drive_train.gear;
        for _ in 0..900 {
            let slip_seen = state.wheels.map(|wheel| wheel.longitudinal_slip);
            let grounded_seen = state.wheels.map(|wheel| wheel.grounded);
            let was_shifting = state.drive_train.is_shifting();
            step(
                &mut state,
                &config,
                DriveInput {
                    throttle: 1.0,
                    ..DriveInput::default()
                },
                ground,
                1.0 / 120.0,
            );
            let began_upshift = !was_shifting
                && state.drive_train.is_shifting()
                && state.drive_train.shift_target > state.drive_train.gear;
            if began_upshift && !car_driveline::upshift_allowed(grounded_seen, slip_seen) {
                upshifts_while_spinning += 1;
            }
            if state.drive_train.gear != last_gear {
                gear_changes += 1;
                last_gear = state.drive_train.gear;
            }
            if state.engine_rpm >= config.limiter_rpm * 0.98 {
                reached_limiter = true;
            }
        }
        let rear_slip = state.wheels[2]
            .longitudinal_slip
            .max(state.wheels[3].longitudinal_slip);
        assert_eq!(
            upshifts_while_spinning, 0,
            "changed up with the tyres alight"
        );
        assert!(
            rear_slip >= car_driveline::UPSHIFT_SLIP_LIMIT,
            "the fixture should still be spinning at the end, slip {rear_slip}"
        );
        assert_eq!(
            gear_changes, 0,
            "the gear should have held through the spin, it changed {gear_changes} times"
        );
        assert!(reached_limiter, "the engine never reached the limiter");
    }

    /// And the engine has to come off idle while that happens, which the
    /// kinematic readout could never do: it was a function of road speed, and
    /// the road speed here is zero.
    #[test]
    fn the_engine_revs_while_the_car_stands_still() {
        let config = config();
        let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
        let ground = [Some(-0.30f32); 4];
        for _ in 0..240 {
            step(
                &mut state,
                &config,
                DriveInput {
                    throttle: 1.0,
                    brake_reverse: 1.0,
                    ..DriveInput::default()
                },
                ground,
                1.0 / 120.0,
            );
        }
        assert!(
            state.engine_rpm > config.idle_rpm * 1.5,
            "engine sat at {} against an idle of {}",
            state.engine_rpm,
            config.idle_rpm
        );
    }

    /// Off the ground a wheel has no tyre force, so the engine spins it up
    /// freely while staying coupled. This is the requested behaviour:
    /// wheels able to spin free of the ground but still
    /// attached to the engine.
    #[test]
    fn airborne_wheels_spin_up_freely() {
        let config = config();
        let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
        for _ in 0..240 {
            step(
                &mut state,
                &config,
                DriveInput {
                    throttle: 1.0,
                    ..DriveInput::default()
                },
                [None; 4],
                1.0 / 120.0,
            );
        }
        assert!(
            state.wheel_rotation[2].angular_velocity.abs() > 5.0,
            "a free driven wheel should wind up, got {}",
            state.wheel_rotation[2].angular_velocity
        );
    }

    /// The car still has to drive normally: full throttle on grip must
    /// actually accelerate it, not just melt the tyres.
    #[test]
    fn full_throttle_on_grip_still_accelerates_the_car() {
        let config = config();
        let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
        let ground = [Some(-0.30f32); 4];
        for _ in 0..600 {
            step(
                &mut state,
                &config,
                DriveInput {
                    throttle: 1.0,
                    ..DriveInput::default()
                },
                ground,
                1.0 / 120.0,
            );
        }
        assert!(
            state.longitudinal_speed > 8.0,
            "five seconds of full throttle reached only {} m/s",
            state.longitudinal_speed
        );
    }

    /// A hill has to do something. Gravity acted only on `vertical_speed`
    /// until v42, so a gradient changed nothing at all: the car neither rolled
    /// down a slope with the engine off nor lost speed climbing one.
    #[test]
    fn a_slope_accelerates_a_coasting_car_downhill_and_slows_it_uphill() {
        let config = config();
        let roll = |pitch: f32| {
            let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
            state.pitch = pitch;
            state.longitudinal_speed = 8.0;
            for _ in 0..240 {
                state.pitch = pitch;
                step(
                    &mut state,
                    &config,
                    DriveInput::default(),
                    [Some(-0.30f32); 4],
                    1.0 / 120.0,
                );
            }
            state.longitudinal_speed
        };
        let downhill = roll(-0.20);
        let level = roll(0.0);
        let uphill = roll(0.20);
        assert!(
            downhill > level,
            "a descent should hold or build speed: {downhill} against {level} on the flat"
        );
        assert!(
            uphill < level,
            "a climb should cost speed: {uphill} against {level} on the flat"
        );
    }

    /// The 240SX's real front and rear suspension, from `CarTypeInfo`.
    /// The 240SX's axles with the Extreme suspension package fitted, as
    /// `car_upgrades` builds the record (`axle_diag`, 2026-09-28).
    fn extreme_axles() -> [AxleSuspension; 2] {
        [
            AxleSuspension {
                progressive: 6.7,
                rate: 75.0,
                damper_positive: 7.1,
                damper_negative: 7.0,
                anti_roll: 65.0,
                travel_max: 0.165,
                travel_min: -0.165,
            },
            AxleSuspension {
                progressive: 6.5,
                rate: 70.0,
                damper_positive: 6.7,
                damper_negative: 6.7,
                anti_roll: 55.0,
                travel_max: 0.165,
                travel_min: -0.165,
            },
        ]
    }

    /// A road of 2 m facets over long swells, as a mesh road is, driven
    /// straight at `speed`: the share of steps with three or more wheels
    /// carrying load, the steps with none, and the largest pitch.
    fn rough_road_run(axles: [AxleSuspension; 2], speed: f32) -> (f32, usize, f32) {
        let knot = |k: i32| {
            let s = k as f32 * 2.0;
            // A fixed pseudo-random ripple per facet, a few centimetres.
            let ripple = (((k * 7919) % 13) as f32 - 6.0) * 0.006;
            0.6 * (s / 18.0).sin() + ripple
        };
        let road = |s: f32| {
            let k = (s / 2.0).floor() as i32;
            let t = s / 2.0 - k as f32;
            knot(k) * (1.0 - t) + knot(k + 1) * t
        };
        let mut config = config();
        config.axle_suspension = Some(axles);
        let mut distance = 0.0f32;
        let mut state = VehicleState::at(road(0.0), 0.0, config.idle_rpm);
        for _ in 0..240 {
            let heights = std::array::from_fn(|i| Some(road(config.wheels[i].x)));
            step(
                &mut state,
                &config,
                DriveInput::default(),
                heights,
                1.0 / 120.0,
            );
        }
        let (mut supported, mut floating, mut pitch) = (0usize, 0usize, 0.0f32);
        let steps = 1200;
        for _ in 0..steps {
            state.longitudinal_speed = speed;
            let under = |moved: f32| {
                std::array::from_fn(|i| Some(road(distance + moved + config.wheels[i].x)))
            };
            step_over(
                &mut state,
                &config,
                DriveInput::default(),
                under(0.0),
                &mut |_, moved| under(moved[0]),
                1.0 / 120.0,
            );
            distance += speed / 120.0;
            let down = state.wheels.iter().filter(|wheel| wheel.grounded).count();
            if down >= 3 {
                supported += 1;
            }
            if down == 0 {
                floating += 1;
            }
            pitch = pitch.max(state.pitch.abs().to_degrees());
        }
        (supported as f32 / steps as f32, floating, pitch)
    }

    fn decoded_axles() -> [AxleSuspension; 2] {
        [
            AxleSuspension {
                progressive: 5.3,
                rate: 37.0,
                damper_positive: 5.4,
                damper_negative: 5.6,
                anti_roll: 36.0,
                travel_max: 0.160,
                travel_min: -0.160,
            },
            AxleSuspension {
                progressive: 5.3,
                rate: 30.0,
                damper_positive: 5.4,
                damper_negative: 5.6,
                anti_roll: 35.0,
                travel_max: 0.160,
                travel_min: -0.160,
            },
        ]
    }

    /// The reason for the whole change. With the decoded suspension wired in,
    /// a car dropped onto flat ground must settle on its springs and stay
    /// there, carrying about its own weight across the four corners. The old
    /// path could not be checked this way at all: it normalised the rates
    /// against their own mean, so the absolute values never entered the
    /// arithmetic and any pair of numbers produced the same ride.
    #[test]
    fn the_decoded_suspension_carries_the_car() {
        let mut config = config();
        config.axle_suspension = Some(decoded_axles());
        let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
        let ground = [Some(-0.30f32); 4];
        for _ in 0..600 {
            step(
                &mut state,
                &config,
                DriveInput::default(),
                ground,
                1.0 / 120.0,
            );
        }
        let carried: f32 = state.wheels.iter().map(|wheel| wheel.normal_load).sum();
        let weight = config.mass * 9.81;
        assert!(
            state.wheels.iter().all(|wheel| wheel.grounded),
            "all four corners should be on the ground after settling"
        );
        assert!(
            carried > weight * 0.4 && carried < weight * 2.5,
            "four corners carried {carried} N against a {weight} N car"
        );
    }

    /// The static preload carries the car at the pose it is modelled in
    /// whatever the rate (`0x5AB990` into `+0x88`, added by `0x5A8790`): a
    /// spring four times as stiff sits no higher, and each wheel settles at
    /// no offset. *Corrected 2026-09-28*: this test said a stiffer spring
    /// sits the car higher, which is what a spring with no preload does; the
    /// retail code preloads it, and the car rode 4 to 6 cm up on the
    /// progressive part of its springs.
    #[test]
    fn the_preload_holds_the_modelled_pose_whatever_the_rate() {
        let ground = [Some(-0.30f32); 4];
        let settle = |rate: f32| {
            let mut config = config();
            let mut axles = decoded_axles();
            axles[0].rate = rate;
            axles[1].rate = rate;
            config.axle_suspension = Some(axles);
            let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
            for _ in 0..600 {
                step(
                    &mut state,
                    &config,
                    DriveInput::default(),
                    ground,
                    1.0 / 120.0,
                );
            }
            state
        };
        let soft = settle(18.0);
        let stiff = settle(72.0);
        assert!(
            (stiff.z - soft.z).abs() < 0.005,
            "four times the rate moved the car from {} m to {} m",
            soft.z,
            stiff.z
        );
        for wheel in &stiff.wheels {
            assert!(wheel.grounded, "{wheel:?}");
            assert!(wheel.contact_gap.abs() < 0.01, "{wheel:?}");
        }
    }

    /// Over a road of 2 m facets at 45 m/s, the Extreme suspension keeps the
    /// car on its wheels as the stock one does (runs 0052 to 0057: "wobble on
    /// extreme", "bump bump bump"). Before the preload it kept three wheels
    /// loaded on 43% of steps and none on 298 of 1,200; stock 57% and 181.
    #[test]
    fn an_extreme_suspension_keeps_the_car_on_a_rough_road() {
        let (stock, stock_floating, _) = rough_road_run(decoded_axles(), 45.0);
        let (extreme, extreme_floating, pitch) = rough_road_run(extreme_axles(), 45.0);
        assert!(
            extreme > stock - 0.05 && extreme > 0.6,
            "three wheels loaded on {extreme} of steps, stock {stock}"
        );
        assert!(
            stock_floating == 0 && extreme_floating < 36,
            "{extreme_floating}"
        );
        assert!(pitch < 4.0, "{pitch}");
    }

    /// The 240SX's rigid body as its record ships it (`o1_compare_spec.json`).
    fn s14_rigid() -> car_suspension::RigidSpec {
        car_suspension::RigidSpec {
            cog: [0.245, 0.0, 0.24],
            mass: 1.22,
            inertia: [0.459_553_7, 2.246_274_2, 2.367_461],
            grounded_yaw: 2.2,
            wheels: [
                [1.39, 0.73, 0.08],
                [1.39, -0.73, 0.08],
                [-1.048_78, -0.73, 0.08],
                [-1.048_78, 0.73, 0.08],
            ],
        }
    }

    /// The fixture on the original's suspension and body, the 240SX's
    /// record's springs, mounts and centre of gravity.
    fn canon_body_config() -> VehicleConfig {
        let mut config = config();
        config.rigid = Some(s14_rigid());
        for (wheel, at) in config.wheels.iter_mut().zip(s14_rigid().wheels) {
            wheel.x = at[0];
        }
        config
    }

    fn s14_aero() -> crate::car_aero::AeroSpec {
        crate::car_aero::AeroSpec {
            drag: 0.0004,
            front: 0.1450,
            rear: 0.1540,
            preload: 0.0,
        }
    }

    /// Item 118: at rest the original's preload, the weight at 9.8 split
    /// about the centre of gravity, holds the car level at its modelled
    /// pose: every corner at no travel and the four carrying 11,956 N.
    #[test]
    fn the_original_suspension_holds_the_modelled_pose() {
        let config = canon_body_config();
        let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
        for _ in 0..1200 {
            step(
                &mut state,
                &config,
                DriveInput::default(),
                [Some(-0.30f32); 4],
                1.0 / 120.0,
            );
        }
        let carried: f32 = state.wheels.iter().map(|wheel| wheel.normal_load).sum();
        assert!((carried - 1220.0 * 9.8).abs() < 30.0, "{carried}");
        assert!(
            state.pitch.abs() < 0.002 && state.roll.abs() < 0.002,
            "{} {}",
            state.pitch,
            state.roll
        );
        for wheel in &state.wheels {
            assert!(
                wheel.in_contact && wheel.travel.x.abs() < 0.005,
                "{wheel:?}"
            );
        }
    }

    /// At 130 km/h the original's car squats under its downforce, which the
    /// springs carry by compressing (the preload carries none of it on the
    /// 240SX), and stays on all four wheels.
    #[test]
    fn at_speed_the_original_squats_under_its_downforce() {
        let mut config = canon_body_config();
        config.aero = Some(s14_aero());
        let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
        for frame in 0..1200 {
            state.longitudinal_speed = 36.11;
            step(
                &mut state,
                &config,
                DriveInput::default(),
                [Some(-0.30f32); 4],
                1.0 / 120.0,
            );
            if frame > 240 {
                assert!(state.wheels.iter().all(|wheel| wheel.in_contact));
            }
        }
        let front = state.wheels[0].travel.x;
        let rear = state.wheels[2].travel.x;
        println!("130 km/h squat: front {front:.4} m, rear {rear:.4} m");
        assert!(front > 0.03 && rear > 0.03, "front {front} rear {rear}");
        assert!(front < 0.16 && rear < 0.16);
    }

    /// The most the car rolls and pitches and the longest it has no wheel
    /// down, meeting a kerb `height` m tall at `angle` from straight along
    /// it, at `speed` m/s with the wheel held straight.
    fn over_kerb(config: &VehicleConfig, height: f32, angle: f32, speed: f32) -> [f32; 3] {
        let sin = angle.sin();
        let under = |state: &VehicleState, position: [f32; 2]| {
            std::array::from_fn(|k| {
                let wheel = config.wheels[k];
                let p = crate::chassis_ground::place_car_point(
                    [wheel.x, wheel.y, 0.0],
                    [position[0], position[1], state.z],
                    state.heading,
                    state.pitch,
                    state.roll,
                );
                Some(if p[1] > 0.0 { height } else { 0.0 } - 0.30)
            })
        };
        let mut state = VehicleState::at(-0.2, angle, config.idle_rpm);
        state.longitudinal_speed = speed;
        for (rotation, wheel) in state.wheel_rotation.iter_mut().zip(&config.wheels) {
            rotation.angular_velocity = speed / wheel.radius;
        }
        // Two seconds short of it, to settle.
        let mut position = [0.0f32, -(1.5 + 2.0 * speed * sin)];
        let (mut most, mut air) = ([0.0f32; 3], 0.0f32);
        let h = 1.0 / 60.0;
        for _ in 0..240 {
            if position[1] < -1.5 {
                state.longitudinal_speed = speed;
            }
            let heights = under(&state, position);
            let input = DriveInput {
                throttle: 0.2,
                ..DriveInput::default()
            };
            step_over(
                &mut state,
                config,
                input,
                heights,
                &mut |state, moved| under(state, [position[0] + moved[0], position[1] + moved[1]]),
                h,
            );
            let v = state.origin_velocity(config.yaw_centre());
            position = [position[0] + v[0] * h, position[1] + v[1] * h];
            if position[1] < -1.5 {
                continue;
            }
            air = if state.wheels_in_contact() == 0 {
                air + h
            } else {
                0.0
            };
            most = [
                most[0].max(state.roll.abs().to_degrees()),
                most[1].max(state.pitch.abs().to_degrees()),
                most[2].max(air),
            ];
        }
        most
    }

    /// The wheel inside the turn takes the steering's angle whole, however
    /// small, and the other a little less (`0x59DEF0`).
    #[test]
    fn the_front_wheels_take_the_steering_as_it_is() {
        let wheels = canon_body_config().wheels;
        let (base, track) = (wheels[0].x - wheels[3].x, (wheels[0].y - wheels[1].y).abs());
        for degrees in [0.1f32, 1.0, 5.0, 30.0] {
            let angle = degrees.to_radians();
            let other = base * angle / (base + angle * track);
            for (steer, want) in [
                (angle, [angle, other, 0.0, 0.0]),
                (-angle, [-other, -angle, 0.0, 0.0]),
            ] {
                let got = ackermann_angles(steer, &wheels);
                assert!(
                    got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-5),
                    "{degrees}: {got:?} against {want:?}"
                );
            }
        }
        assert_eq!(ackermann_angles(0.0, &wheels), [0.0; 4]);
    }

    /// A kerb shakes the car and does not throw it (runs 0450 to 0460), and
    /// shakes it as the original's own step does: its 240SX met the same
    /// kerbs at the same speeds, one step a frame at 60 Hz, and rolled and
    /// pitched this many degrees at most, a wheel down all through. One
    /// step of 1/120 s with no cap on a wheel's moment rolled it 9.2 and
    /// pitched it 7.1.
    #[test]
    fn a_kerb_shakes_the_car_and_does_not_throw_it() {
        const ORIGINAL: [(f32, f32, [[f32; 2]; 4]); 4] = [
            (
                0.12,
                12.0,
                [[4.87, 0.79], [3.75, 0.62], [2.80, 2.03], [0.03, 2.39]],
            ),
            (
                0.12,
                25.0,
                [[5.05, 0.72], [3.74, 0.85], [1.57, 1.62], [0.03, 1.92]],
            ),
            (
                0.16,
                12.0,
                [[6.54, 1.07], [5.40, 1.66], [3.92, 3.51], [0.03, 4.37]],
            ),
            (
                0.16,
                25.0,
                [[7.68, 0.85], [5.38, 1.38], [2.06, 3.27], [0.02, 3.42]],
            ),
        ];
        let mut config = canon_body_config();
        config.aero = Some(s14_aero());
        config.weight_transfer = true;
        for (height, speed, original) in ORIGINAL {
            for (angle, [roll, pitch]) in [10.0f32, 30.0, 60.0, 90.0].into_iter().zip(original) {
                let most = over_kerb(&config, height, angle.to_radians(), speed);
                assert!(
                    (most[0] - roll).abs() < 1.2 && (most[1] - pitch).abs() < 1.4 && most[2] == 0.0,
                    "{height} m at {speed} m/s, {angle} degrees: {most:.2?}, the original {roll} and {pitch}"
                );
            }
        }
    }

    /// A drop onto flat ground on the original's body: it lands, the full
    /// bump's impulse and the dampers take the energy, and it settles level.
    #[test]
    fn the_original_lands_and_settles() {
        let config = canon_body_config();
        let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
        state.pitch = -0.15;
        let mut landed = false;
        let mut skips = 0;
        for _ in 0..1200 {
            step(
                &mut state,
                &config,
                DriveInput::default(),
                [Some(-1.5f32); 4],
                1.0 / 120.0,
            );
            if state.landed {
                landed = true;
            } else if landed && state.launched {
                skips += 1;
            }
        }
        assert!(landed);
        assert!(skips <= 1, "{skips} skips");
        assert!(state.pitch.abs() < 0.01, "{}", state.pitch);
        assert!(state.wheels.iter().all(|wheel| wheel.in_contact));
    }

    /// Run 0038's crest shape on the original's body: 30 m/s up a 10% grade
    /// easing to level over six metres, with and without the downforce.
    #[test]
    fn the_original_body_over_a_crest() {
        let crest = |s: f32| {
            if s < 0.0 {
                0.1 * s
            } else if s < 6.0 {
                0.1 * s - 0.1 / 12.0 * s * s
            } else {
                0.3
            }
        };
        let air_time = |aero: Option<crate::car_aero::AeroSpec>, canon: bool| {
            let mut config = canon_body_config();
            if !canon {
                // This runtime's own vertical model, a body with no record.
                config.rigid = None;
            }
            config.aero = aero;
            let speed = 30.0f32;
            let mut distance = -60.0f32;
            let mut state = VehicleState::at(crest(distance), 0.0, config.idle_rpm);
            state.pitch = 0.1f32.atan();
            state.vertical_speed = 0.1 * speed;
            let mut airborne = 0.0f32;
            for _ in 0..360 {
                state.longitudinal_speed = speed;
                let under = |moved: f32| {
                    std::array::from_fn(|i| Some(crest(distance + moved + config.wheels[i].x)))
                };
                step_over(
                    &mut state,
                    &config,
                    DriveInput::default(),
                    under(0.0),
                    &mut |_, moved| under(moved[0]),
                    1.0 / 120.0,
                );
                distance += speed / 120.0;
                if distance > -2.0 && !state.in_contact {
                    airborne += 1.0 / 120.0;
                }
            }
            airborne
        };
        let ours = air_time(Some(s14_aero()), false);
        let canon = air_time(Some(s14_aero()), true);
        let canon_bare = air_time(None, true);
        println!(
            "crest at 30 m/s: ours {ours:.3} s, original {canon:.3} s, original without downforce {canon_bare:.3} s"
        );
        assert!(
            canon < 0.05 && canon < canon_bare,
            "the downforce holds it down"
        );
    }

    /// The 240SX on the original's tyre (`canon_config`): every test's car.
    pub(crate) fn config() -> VehicleConfig {
        canon_config()
    }

    /// The slip pair a wheel gives its sounds: along it nothing while the
    /// tyre grips, signed while it slides, and the contact's speed across
    /// it, the body's and what the yaw adds at the corner.
    #[test]
    fn a_wheels_slip_pair_is_its_slides() {
        let config = config();
        let mut state = VehicleState::at(0.0, 0.0, 900.0);
        state.longitudinal_speed = 20.0;
        state.lateral_speed = 1.0;
        state.wheels[2].longitudinal_slip = 0.3;
        assert_eq!(state.slip_pair(&config, 2), [0.0, 1.0]);
        state.wheels[2].sliding = true;
        state.wheels[2].longitudinal_slip = -20.0;
        assert_eq!(state.slip_pair(&config, 2), [-20.0, 1.0]);
        state.yaw_rate = 0.5;
        let across = 1.0 + 0.5 * (config.wheels[2].x - config.yaw_centre());
        assert!((state.slip_pair(&config, 2)[1] - across).abs() < 1e-5);
        assert!(across < 1.0, "the rear swings the other way");
    }

    /// The fixture's body, wheels and gearing, with no record's lanes.
    fn base_config() -> VehicleConfig {
        VehicleConfig {
            // The decoded suspension is exercised by its own tests and by
            // `the_decoded_suspension_carries_the_car`; the rest of this
            // fixture keeps the normalised model so the existing handling
            // assertions still describe what they were written for.
            axle_suspension: None,
            // Aerodynamics are exercised by their own tests; this fixture
            // keeps the drag the handling assertions were written against.
            aero: None,
            downforce_scale: 1.0,
            driveline: None,
            mass: 1220.0,
            body: [4.52, 1.69, 1.29],
            wheels: [
                WheelConfig {
                    x: 1.22,
                    y: 0.8,
                    radius: 0.31,
                    width: 0.205,
                    front: true,
                    rear: false,
                },
                WheelConfig {
                    x: 1.22,
                    y: -0.8,
                    radius: 0.31,
                    width: 0.205,
                    front: true,
                    rear: false,
                },
                WheelConfig {
                    x: -1.22,
                    y: -0.8,
                    radius: 0.31,
                    width: 0.205,
                    front: false,
                    rear: true,
                },
                WheelConfig {
                    x: -1.22,
                    y: 0.8,
                    radius: 0.31,
                    width: 0.205,
                    front: false,
                    rear: true,
                },
            ],
            rear_drive: 1.0,
            steer_ratio: 1.1,
            idle_rpm: 800.0,
            red_line_rpm: 6500.0,
            limiter_rpm: 7000.0,
            final_drive: 4.083,
            reverse_ratio: -3.657,
            gears: vec![3.321, 1.902, 1.308, 1.0, 0.9],
            torque_curve: [(800.0, 150.0); 9],
            spring: [1.7, 1.4],
            damper: [1.0, 1.0],
            spring_scale: [1.0, 1.0],
            damper_scale: [1.0, 1.0],
            engine_force_scale: 1.0,
            grip: [1.12 * 1.55, 1.12 * 1.55 * 1.35],
            sliding_grip: [1.12 * 1.55 * 0.62, 1.12 * 1.55 * 1.35 * 0.62],
            chassis: None,
            rigid: None,
            weight_transfer: true,
            drift: None,
        }
    }

    /// The circle `0x59D600` as `tools/research-run43/PHYSICS.md` section
    /// 11 case 2 has it, the 240SX's front tyre at 3,170 N: a driven wheel
    /// under the limit keeps its force, one over it delivers more traction
    /// and less side force than an undriven one.
    #[test]
    fn the_friction_circle_weights_a_driven_wheel() {
        let limit = 1.70 * 0.85 * 3170.0;
        let (fx, fy, cut) = friction_circle(2000.0, -5447.0, limit, true);
        assert!(cut);
        assert!(
            (fx - 2209.8).abs() < 0.5 && (fy + 4012.3).abs() < 0.5,
            "{fx} {fy}"
        );
        let (fx, fy, cut) = friction_circle(2000.0, -5447.0, limit, false);
        assert!(cut);
        assert!(
            (fx - 1578.8).abs() < 0.5 && (fy + 4300.0).abs() < 0.5,
            "{fx} {fy}"
        );
        let (fx, fy, cut) = friction_circle(4000.0, -5447.0, limit, true);
        assert!(cut);
        assert!(
            (fx - 3391.5).abs() < 0.5 && (fy + 3078.9).abs() < 0.5,
            "{fx} {fy}"
        );
        // Under the limit nothing changes, weighted or not.
        assert_eq!(
            friction_circle(1000.0, -1000.0, limit, true),
            (1000.0, -1000.0, false)
        );
    }

    /// A tyre past its peak falls to its sliding grip, not to a fixed share.
    #[test]
    fn a_spinning_tyre_keeps_its_sliding_grip() {
        let capacity = 1000.0;
        assert!((longitudinal_tyre_force(PEAK_SLIP_RATIO, capacity, 0.82) - 1000.0).abs() < 1e-3);
        assert!((longitudinal_tyre_force(2.0, capacity, 0.82) - 820.0).abs() < 1e-3);
        assert!((longitudinal_tyre_force(-2.0, capacity, 0.62) + 620.0).abs() < 1e-3);
    }

    #[test]
    fn airborne_steering_does_not_turn_flight_velocity() {
        let cfg = config();
        let mut car = VehicleState::at(10.0, 0.0, 800.0);
        car.longitudinal_speed = 20.0;
        car.yaw_rate = 0.5;
        step(
            &mut car,
            &cfg,
            DriveInput {
                steer: 1.0,
                ..DriveInput::default()
            },
            [None; 4],
            1.0 / 240.0,
        );
        let velocity = car.world_velocity();
        assert!(velocity[1].abs() < 0.01);
        assert!(velocity[0] > 19.9);
    }

    #[test]
    fn supported_throttle_accelerates_and_steer_builds_yaw() {
        let cfg = config();
        let mut car = VehicleState::at(0.0, 0.0, 800.0);
        let contacts = [Some(0.0); 4];
        for _ in 0..480 {
            step(
                &mut car,
                &cfg,
                DriveInput {
                    throttle: 1.0,
                    steer: 0.5,
                    ..DriveInput::default()
                },
                contacts,
                1.0 / 240.0,
            );
        }
        assert!(car.longitudinal_speed > 1.0);
        assert!(car.yaw_rate.abs() > 0.01);
        assert!(car.wheel_contacts() >= 2);
    }

    #[test]
    fn saturated_driven_tyres_spin_faster_than_road_speed() {
        let mut cfg = config();
        cfg.grip[1] = 0.35;
        cfg.torque_curve = [(800.0, 420.0); 9];
        let mut car = VehicleState::at(0.0, 0.0, 800.0);
        let mut maximum_rear_slip = 0.0f32;
        let mut maximum_rpm_lead = 0.0f32;
        for _ in 0..90 {
            step(
                &mut car,
                &cfg,
                DriveInput {
                    throttle: 1.0,
                    ..DriveInput::default()
                },
                [Some(0.0); 4],
                1.0 / 240.0,
            );
            maximum_rear_slip = maximum_rear_slip.max(
                car.wheels[2]
                    .longitudinal_slip
                    .abs()
                    .max(car.wheels[3].longitudinal_slip.abs()),
            );
            let road_rpm = car.longitudinal_speed.abs() / cfg.wheels[2].radius * 60.0 / TAU
                * cfg.gears[0]
                * cfg.final_drive;
            maximum_rpm_lead = maximum_rpm_lead.max(car.engine_rpm - road_rpm);
        }
        assert!(maximum_rear_slip > 1.0, "rear tyres never spun");
        assert!(
            maximum_rpm_lead > 250.0,
            "RPM remained locked to road speed"
        );
        assert!(
            car.wheels[0].longitudinal_slip.abs() < maximum_rear_slip,
            "undriven front tyre spun like a driven tyre",
        );
    }

    /// The original keeps a wheel in contact to `travel_min` past zero force:
    /// a wheel hanging slack is still down for the gearbox and the launch
    /// count, though it carries nothing, and past that it is off.
    #[test]
    fn a_slack_wheel_is_in_contact_to_travel_min() {
        let mut config = config();
        config.axle_suspension = Some(decoded_axles());
        let mut settled = VehicleState::at(0.0, 0.0, config.idle_rpm);
        for _ in 0..600 {
            step(
                &mut settled,
                &config,
                DriveInput::default(),
                [Some(0.0); 4],
                1.0 / 120.0,
            );
        }
        assert!(settled.wheels.iter().all(|w| w.grounded && w.in_contact));
        assert!(settled.in_contact && settled.air_time == 0.0);

        // The ground falls away under the car for one step, by more each
        // time: first the spring only goes slack, then the wheel leaves.
        let mut slack_seen = false;
        let mut gone_at = None;
        for drop in (1..=60).map(|step| step as f32 * 0.01) {
            let mut state = settled.clone();
            step(
                &mut state,
                &config,
                DriveInput::default(),
                [Some(-drop); 4],
                1.0 / 120.0,
            );
            let wheel = state.wheels[0];
            if !wheel.grounded && wheel.in_contact {
                slack_seen = true;
                assert!(!state.launched, "a slack wheel is no launch");
            }
            if !wheel.in_contact && gone_at.is_none() {
                gone_at = Some(drop);
            }
            // The car launches when its last wheel leaves, not its first.
            assert_eq!(state.launched, !state.in_contact, "drop {drop}");
        }
        assert!(slack_seen, "never slack and still in contact");
        let gone_at = gone_at.expect("the wheel never left");
        // It stays in contact over the whole of travel_min past slack.
        let slack_from = (1..=60)
            .map(|step| step as f32 * 0.01)
            .find(|&drop| {
                let mut state = settled.clone();
                step(
                    &mut state,
                    &config,
                    DriveInput::default(),
                    [Some(-drop); 4],
                    1.0 / 120.0,
                );
                !state.wheels[0].grounded
            })
            .unwrap();
        assert!(
            gone_at - slack_from >= 0.14,
            "slack at {slack_from} m, out of contact at {gone_at} m"
        );
    }

    #[test]
    fn unsupported_car_falls() {
        let cfg = config();
        let mut car = VehicleState::at(2.0, 0.0, 800.0);
        step(&mut car, &cfg, DriveInput::default(), [None; 4], 0.1);
        assert!(car.vertical_speed < -0.9);
        assert!(!car.grounded);
    }

    #[test]
    fn hard_bump_projection_does_not_create_a_launch() {
        let cfg = config();
        let mut car = VehicleState::at(0.0, 0.0, 800.0);
        let mut maximum_upward_speed = 0.0f32;
        for _ in 0..120 {
            step(
                &mut car,
                &cfg,
                DriveInput::default(),
                [Some(0.50); 4],
                1.0 / 120.0,
            );
            maximum_upward_speed = maximum_upward_speed.max(car.vertical_speed);
        }
        assert!(
            maximum_upward_speed < 2.0,
            "hard bump manufactured an upward launch: {maximum_upward_speed} m/s",
        );
        assert!(car.z < 0.75, "hard bump kept ratcheting the chassis upward");
    }

    /// A car dropped onto flat ground arrives damped and stays down.
    ///
    /// **This does not pin the run 0034 bounce, and saying so is the point.**
    /// It passes with the compression rate seeded from the corner's descent
    /// and it passes with that seed forced to zero, which is what v49 shipped.
    /// So whatever makes 37 of 96 landings re-launch on hardware is not
    /// reproduced by dropping a car onto flat ground, and the per-corner
    /// `land` event exists to say what it is instead.
    ///
    /// What the test does guard is the settling itself, which is worth a
    /// regression net whatever the bounce turns out to be.
    #[test]
    fn a_landing_arrives_damped_rather_than_bouncing() {
        let mut config = config();
        config.axle_suspension = Some(decoded_axles());
        let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
        let ground = [Some(-3.0f32); 4];
        let mut approach_speed = 0.0f32;
        let mut rebound = 0.0f32;
        let mut landed = false;
        for _ in 0..1200 {
            let before = state.vertical_speed;
            step(
                &mut state,
                &config,
                DriveInput::default(),
                ground,
                1.0 / 120.0,
            );
            if !landed && state.wheels.iter().any(|wheel| wheel.grounded) {
                landed = true;
                approach_speed = -before;
            }
            if landed {
                rebound = rebound.max(state.vertical_speed);
            }
        }
        assert!(landed, "the car never reached the ground");
        assert!(
            approach_speed > 4.0,
            "the drop was too small to say anything: {approach_speed} m/s"
        );
        assert!(
            rebound < approach_speed * 0.35,
            "landing at {approach_speed} m/s rebounded at {rebound} m/s"
        );
        assert!(
            state.wheels.iter().all(|wheel| wheel.grounded),
            "the car had not settled 10 s after landing"
        );
    }

    /// On the gas the retail drag is the lane itself, 0.40 N per (m/s)^2 on
    /// the 240SX, against the 0.42 this runtime had invented, so flat out the
    /// car runs as fast as it did; only off the throttle, where the drag
    /// doubles, does it slow harder. Measured rather than pinned beyond that:
    /// the driveline and engine are the decoded ones, and a top speed picked
    /// by hand would be an invented number.
    #[test]
    fn the_retail_aero_still_lets_the_car_run() {
        let flat_out = |aero: Option<crate::car_aero::AeroSpec>| {
            let mut config = config();
            config.aero = aero;
            let mut state = VehicleState::at(-0.30, 0.0, config.idle_rpm);
            let mut top = 0.0f32;
            for _ in 0..(60 * 120) {
                step(
                    &mut state,
                    &config,
                    DriveInput {
                        throttle: 1.0,
                        ..DriveInput::default()
                    },
                    [Some(-0.30f32); 4],
                    1.0 / 120.0,
                );
                top = top.max(state.longitudinal_speed);
            }
            top * 3.6
        };
        let invented = flat_out(None);
        let retail = flat_out(Some(crate::car_aero::AeroSpec {
            drag: 0.0004,
            front: 0.1450,
            rear: 0.1540,
            preload: 0.0,
        }));
        println!(
            "flat out for 60 s: {invented:.0} km/h with the old drag, {retail:.0} km/h retail"
        );
        assert!(
            retail > 120.0,
            "the retail aero stopped the car at {retail} km/h"
        );
        assert!(
            (retail - invented).abs() < 10.0,
            "flat out the retail drag is the invented one's size: {retail} against {invented} km/h"
        );
    }

    /// Run 0038's hill, reduced to its shape: 30 m/s up a 10% grade that eases
    /// to level over six metres. The road falls away from the car faster than
    /// gravity can follow it, so with no downforce the car leaves the crest,
    /// which is what run reports called the road juggling the car. The retail
    /// aerodynamics (`car_aero`) press the 240SX down with three quarters of
    /// its weight at this speed, and it stays on the road.
    #[test]
    fn the_retail_downforce_keeps_the_car_on_a_crest() {
        let crest = |s: f32| {
            if s < 0.0 {
                0.1 * s
            } else if s < 6.0 {
                0.1 * s - 0.1 / 12.0 * s * s
            } else {
                0.3
            }
        };
        let air_time = |aero: Option<crate::car_aero::AeroSpec>| {
            let mut config = config();
            config.axle_suspension = Some(decoded_axles());
            config.aero = aero;
            let speed = 30.0f32;
            let mut distance = -60.0f32;
            let mut state = VehicleState::at(crest(distance), 0.0, config.idle_rpm);
            state.pitch = 0.1f32.atan();
            state.vertical_speed = 0.1 * speed;
            let mut airborne = 0.0f32;
            for _ in 0..360 {
                state.longitudinal_speed = speed;
                let under = |moved: f32| {
                    std::array::from_fn(|i| Some(crest(distance + moved + config.wheels[i].x)))
                };
                step_over(
                    &mut state,
                    &config,
                    DriveInput::default(),
                    under(0.0),
                    &mut |_, moved| under(moved[0]),
                    1.0 / 120.0,
                );
                distance += speed / 120.0;
                if distance > -2.0 && !state.grounded {
                    airborne += 1.0 / 120.0;
                }
            }
            airborne
        };
        let s14 = crate::car_aero::AeroSpec {
            drag: 0.0004,
            front: 0.1450,
            rear: 0.1540,
            preload: 0.0,
        };
        let without = air_time(None);
        let with = air_time(Some(s14));
        println!("crest at 30 m/s: {without:.3} s in the air without downforce, {with:.3} s with");
        assert!(
            without > 0.05,
            "the crest should throw a car with no downforce: {without} s in the air"
        );
        assert!(
            with < without * 0.5,
            "the retail downforce should keep it down: {with} s in the air against {without} s"
        );
    }

    /// And a landing that arrives nose-down settles rather than skipping.
    ///
    /// This is the shape run 0034's landings had: the four hardest arrived at
    /// 10.6, 13.4, 13.6 and 11.1 degrees of nose-down pitch. At 13 degrees a
    /// 2.5 m wheelbase holds the rear corners half a metre above the road,
    /// which is far outside the 76 mm of droop the decoded springs allow, so
    /// the front pair take the whole impact and the pitch moment then throws
    /// the rear down.
    ///
    /// Like the test above it passes with the corner-descent seed and without
    /// it, so it is a settling guard rather than the pin for the bounce.
    #[test]
    fn a_nose_down_landing_settles_instead_of_skipping() {
        let mut config = config();
        config.axle_suspension = Some(decoded_axles());
        let mut state = VehicleState::at(0.0, 0.0, config.idle_rpm);
        state.pitch = -0.20;
        let ground = [Some(-2.0f32); 4];
        let mut landed = false;
        let mut skips = 0usize;
        for _ in 0..1200 {
            step(
                &mut state,
                &config,
                DriveInput::default(),
                ground,
                1.0 / 120.0,
            );
            if state.landed {
                landed = true;
            } else if landed && state.launched {
                skips += 1;
            }
        }
        assert!(landed, "the car never reached the ground");
        assert!(skips <= 1, "the car skipped off the ground {skips} times");
        assert!(
            state.wheels.iter().all(|wheel| wheel.grounded),
            "the car had not settled 10 s after a nose-down landing"
        );
        assert!(
            state.pitch.abs() < 0.05,
            "still pitched at {} rad after 10 s",
            state.pitch
        );
    }

    /// Item 87 (runs 0060 and 0062): a car rolling backwards in a forward
    /// gear with nothing pressed rolls free, and slows. The engine took the wheels'
    /// speed without its sign, so its braking torque drove a car rolling
    /// back further back, harder the faster it went: the Mustang GT went from
    /// a roll off a slope to 117 km/h backwards in first and second.
    #[test]
    fn a_car_rolling_back_in_gear_is_not_driven_back() {
        let config = canon_config();
        let mut fastest = 0.0f32;
        let state = canon_run(&config, DriveInput::default(), -5.0, 600, |state| {
            fastest = fastest.max(-state.longitudinal_speed);
        });
        assert!(state.gear >= 1, "a forward gear, not reverse");
        assert!(fastest <= 5.05, "sped up backwards to {fastest} m/s");
        assert!(
            (-5.0..=0.0).contains(&state.longitudinal_speed),
            "rolling back at {} m/s",
            state.longitudinal_speed
        );
    }
    /// Item 80 (N8, N83): a dyno run on the 240SX, on the original's tyre
    /// and body, as the scene drives it. The controller (`dyno_run`) asks
    /// for first, second and third at 3000 rpm each, revs to the limiter,
    /// drops the gear and brakes until the car's speed is none; the lock
    /// (`dyno_hold`) keeps the car's place at its anchor while its speed is
    /// its own (the rollers'), the undriven axle without grip at full
    /// throttle and no aero (`roller_config`). The run has to come to state
    /// 4, the car has to stay put, and the driven wheels have to have turned
    /// the rollers.
    #[test]
    fn a_dyno_run_comes_to_its_end_on_the_rollers() {
        use crate::dyno_hold::{Body, Hold};
        use crate::dyno_run::{Readout, Run};
        let base = canon_tyre_and_body();
        let mut config = base.clone();
        let ground = [Some(-0.30f32); 4];
        let mut state = rolling(&config, 0.0);
        state.drive_train = DriveTrain::new(1);
        let mut run = Run::default();
        run.start();
        let mut hold = Hold::default();
        hold.engage([0.0; 3]);
        let mut input = DriveInput::default();
        let mut ended = None;
        let mut states = [0usize; 5];
        let mut highest_rpm = 0.0f32;
        let mut spring = [0.0f32; 2];
        let mut travelled = 0.0f32;
        let mut peak_speed = 0.0f32;
        for tick in 0..120 * 90 {
            if tick % 2 == 0 {
                let rates: [f32; 4] =
                    std::array::from_fn(|i| state.wheel_rotation[i].angular_velocity);
                let speed = state.longitudinal_speed.hypot(state.lateral_speed);
                peak_speed = peak_speed.max(speed);
                let command = run.step(
                    &Readout {
                        gear: state.drive_train.gear as i32,
                        rpm: state.engine_rpm,
                        limiter: config.limiter_rpm,
                        speed: if speed < 0.05 { 0.0 } else { speed },
                        wheel_rates: rates,
                    },
                    1.0 / 60.0,
                );
                states[usize::from(run.state)] += 1;
                if command.ended {
                    ended = Some(tick);
                    break;
                }
                input = DriveInput {
                    throttle: command.throttle,
                    brake_reverse: command.brake,
                    manual: true,
                    ..DriveInput::default()
                };
                if let Some(gear) = command.gear {
                    state.drive_train.requested = Some(usize::try_from(gear).unwrap_or(1));
                }
                config = crate::dyno_hold::roller_config(&base, input.throttle);
            }
            step(&mut state, &config, input, ground, 1.0 / 120.0);
            let rates: [f32; 4] = std::array::from_fn(|i| state.wheel_rotation[i].angular_velocity);
            let held = hold
                .apply(
                    &Body {
                        position: [spring[0], spring[1], 0.0],
                        forward: [1.0, 0.0, 0.0],
                        inverse_mass: 1000.0 / config.mass,
                        split: config.rear_drive,
                        radii: [0.31; 4],
                        rates,
                        velocity: [state.longitudinal_speed, state.lateral_speed, 0.0],
                        force: [state.force_x / 1000.0, state.force_y / 1000.0, 0.0],
                    },
                    1.0 / 120.0,
                )
                .expect("engaged");
            spring = [held.position[0], held.position[1]];
            state.yaw_rate = 0.0;
            for i in 0..4 {
                if !crate::dyno_hold::exempt(config.rear_drive, i) {
                    state.wheel_rotation[i].angular_velocity = held.wheel_rates[i];
                }
            }
            travelled += (spring[0].hypot(spring[1])).max(travelled) - travelled;
            highest_rpm = highest_rpm.max(state.engine_rpm);
        }
        assert!(
            ended.is_some(),
            "the run did not end: state {} gear {} rpm {:.0} (peak {highest_rpm:.0})              frames per state {states:?}",
            run.state,
            state.drive_train.gear,
            state.engine_rpm
        );
        eprintln!(
            "dyno run on the 240SX: ended at {:.2} s, peak {highest_rpm:.0} rpm, peak {:.1} m/s, frames per state {states:?}, rollers {:?}",
            ended.unwrap() as f32 / 120.0,
            peak_speed,
            run.angles
        );
        // The spring gives a few centimetres to the tyres' pull (its 150 kN
        // a metre against some 4 kN), never the run's metres.
        assert!(travelled < 0.1, "the car moved {travelled} m");
        assert!(peak_speed > 20.0, "the rollers reached {peak_speed} m/s");
        assert!(highest_rpm > 0.9 * config.limiter_rpm, "peak {highest_rpm}");
        assert!(
            run.angles[2] < -100.0 && run.angles[3] < -100.0,
            "{:?}",
            run.angles
        );
    }

    /// An airborne drag launch (group 47): revved in neutral for 3 s at full
    /// throttle, the heat on, then full throttle with the wheels off the
    /// ground, the engine blows in first between 3.5 and 4.0 s; the same on
    /// the ground is not blown after 8 s.
    #[test]
    fn an_airborne_drag_launch_blows_in_first() {
        let config = canon_config();
        let dt = 1.0 / 120.0;
        let go = DriveInput {
            throttle: 1.0,
            drag: true,
            ..DriveInput::default()
        };
        for (wheels, airborne) in [([None; 4], true), ([Some(-0.30f32); 4], false)] {
            let mut state = rolling(&config, 0.0);
            for _ in 0..360 {
                step(
                    &mut state,
                    &config,
                    DriveInput { held: true, ..go },
                    [Some(-0.30f32); 4],
                    dt,
                );
            }
            let engine = state.engine.as_mut().unwrap();
            engine.heat = drag_rules::heat_on(engine.heat);
            let mut blown_at = None;
            let mut highest_gear = state.drive_train.gear;
            for index in 0..960 {
                step(&mut state, &config, go, wheels, dt);
                highest_gear = highest_gear.max(state.drive_train.gear);
                if blown_at.is_none() && drag_rules::blown(state.engine.as_ref().unwrap().heat) {
                    blown_at = Some((index + 1) as f32 * dt);
                }
            }
            println!("airborne {airborne}: blown at {blown_at:?}, highest gear {highest_gear}");
            if airborne {
                let at = blown_at.expect("blown");
                // 3.73 s until first gear's reaction (`0x5AA8E7`), which
                // holds the free engine over the redline: 3.00 s since.
                assert!((2.9..3.2).contains(&at), "blown at {at:.2} s");
                assert!(highest_gear <= 2, "{highest_gear}");
            } else {
                assert_eq!(blown_at, None);
            }
        }
    }
}

/// The standing start on the three cars N58 joins (item 180), each its own
/// record's driveline and tyre lanes on the canon body: held in neutral
/// through a three-second countdown on the throttle, then the go in Auto.
#[cfg(test)]
mod n58_launch_tests {
    use super::*;

    fn globalb() -> Option<Vec<u8>> {
        std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()
    }

    /// The car `name` on the canon body: its record's mass (`+0x220`,
    /// tonnes), driveline and chassis's and tyres' lanes at the free roam's
    /// grip base.
    fn car(globalb: &[u8], name: &str) -> VehicleConfig {
        let at = crate::car_suspension::find_record(globalb, name).expect(name);
        let record = &globalb[at..at + crate::car_suspension::RECORD_STRIDE];
        let spec = car_driveline::spec_from_record(record, 0).expect(name);
        let mut config = tests::canon_config();
        config.mass = f32::from_le_bytes(record[0x220..0x224].try_into().unwrap()) * 1000.0;
        config.rear_drive = spec.rear_bias;
        config.driveline = Some(spec);
        if let Some(chassis) = crate::car_tyre::Chassis::find(globalb, name) {
            config.chassis = Some(chassis);
        }
        if let Some(tyres) = crate::car_suspension::find_tyres(globalb, name) {
            config.grip = [
                tyres[0].grip * FREE_ROAM_GRIP,
                tyres[1].grip * FREE_ROAM_GRIP,
            ];
            config.sliding_grip = [
                tyres[0].sliding_grip * FREE_ROAM_GRIP,
                tyres[1].sliding_grip * FREE_ROAM_GRIP,
            ];
        }
        config
    }

    /// The countdown revs the engine in neutral against the limiter (cut
    /// over 25 short of it, released under 0.9875 of it) without the car
    /// moving; the go asks first, the clutch fills from the out position
    /// and locks, and the car pulls away and changes up.
    #[test]
    fn three_cars_launch_from_the_countdown() {
        let Some(globalb) = globalb() else {
            return;
        };
        let ground = [Some(-0.30f32); 4];
        let dt = 1.0 / 120.0;
        for name in ["240SX", "TT", "SKYLINE"] {
            let config = car(&globalb, name);
            let spec = config.driveline.clone().unwrap();
            let limiter = spec.limit * car_driveline::RAD_S_TO_RPM;
            let mut state = tests::rolling(&config, 0.0);
            let start = state.longitudinal_speed;
            let (mut peak, mut cuts, mut was_cut) = (0.0f32, 0, false);
            for _ in 0..360 {
                let held = DriveInput {
                    throttle: 1.0,
                    held: true,
                    ..DriveInput::default()
                };
                step(&mut state, &config, held, ground, dt);
                peak = peak.max(state.engine_rpm);
                let cut = state.engine.is_some_and(|engine| engine.limiter_engaged);
                if cut && !was_cut {
                    cuts += 1;
                }
                was_cut = cut;
            }
            assert_eq!(
                state.drive_train.gear, 1,
                "{name}: neutral in the countdown"
            );
            assert!(peak <= limiter + 0.01, "{name}: {peak} over {limiter}");
            assert!(cuts >= 1, "{name}: the limiter never cut");
            assert!(
                (state.longitudinal_speed - start).abs() < 0.3,
                "{name}: crept"
            );
            let (mut first, mut locked, mut sixty, mut changes) = (false, false, None, 0);
            let mut gear = state.drive_train.gear;
            for index in 0..(120 * 8) {
                let go = DriveInput {
                    throttle: 1.0,
                    ..DriveInput::default()
                };
                step(&mut state, &config, go, ground, dt);
                first |= state.drive_train.gear == 2;
                locked |= first && state.drive_train.locked;
                if state.drive_train.gear != gear {
                    changes += 1;
                    gear = state.drive_train.gear;
                }
                if sixty.is_none() && state.longitudinal_speed >= 26.8224 {
                    sixty = Some(index as f32 * dt);
                }
            }
            println!(
                "{name}: launch target {:.0} rpm, countdown peak {peak:.0} ({cuts} cuts), 0-60 mph {sixty:?} s, {:.1} m/s in gear {} after 8 s, {changes} changes",
                spec.shift_up[1] * car_driveline::RAD_S_TO_RPM,
                state.longitudinal_speed,
                state.drive_train.gear as i32 - 1
            );
            assert!(first && locked, "{name}: first {first}, locked {locked}");
            assert!(state.drive_train.gear >= 3, "{name}: never changed up");
            assert!(sixty.is_some(), "{name}: 60 mph not reached in 8 s");
        }
    }
}

/// `0x5B6300`'s grip at a standing start (`car_launch_grip`, item 152, run
/// 0287): each car's record on the canon body, held in neutral through a
/// three-second countdown on the throttle, then the go in Auto, with the
/// grip on and off, at its stock class (3) and the fastest (0).
#[cfg(test)]
mod launch_grip_tests {
    use super::*;

    fn globalb() -> Option<Vec<u8>> {
        std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()
    }

    fn car(globalb: &[u8], name: &str) -> VehicleConfig {
        let at = crate::car_suspension::find_record(globalb, name).expect(name);
        let record = &globalb[at..at + crate::car_suspension::RECORD_STRIDE];
        let spec = car_driveline::spec_from_record(record, 0).expect(name);
        let mut config = tests::canon_config();
        config.mass = f32::from_le_bytes(record[0x220..0x224].try_into().unwrap()) * 1000.0;
        config.rear_drive = spec.rear_bias;
        config.driveline = Some(spec);
        if let Some(chassis) = crate::car_tyre::Chassis::find(globalb, name) {
            config.chassis = Some(chassis);
        }
        if let Some(tyres) = crate::car_suspension::find_tyres(globalb, name) {
            config.grip = [
                tyres[0].grip * FREE_ROAM_GRIP,
                tyres[1].grip * FREE_ROAM_GRIP,
            ];
            config.sliding_grip = [
                tyres[0].sliding_grip * FREE_ROAM_GRIP,
                tyres[1].sliding_grip * FREE_ROAM_GRIP,
            ];
        }
        config
    }

    /// One launch: seconds to 100 km/h, seconds a driven wheel slipped past
    /// 2 m/s in the first six, the peak slip and the squirm's first start.
    fn launch(
        config: &VehicleConfig,
        class: u8,
    ) -> (Option<f32>, f32, f32, Option<crate::car_launch_grip::Start>) {
        let ground = [Some(-0.30f32); 4];
        let dt = 1.0 / 120.0;
        let mut state = tests::rolling(config, 0.0);
        for _ in 0..360 {
            state.launch_grip.racing = false;
            let held = DriveInput {
                throttle: 1.0,
                held: true,
                drag_class: Some(class),
                ..DriveInput::default()
            };
            step(&mut state, config, held, ground, dt);
        }
        let (mut to_100, mut spinning, mut peak, mut first) = (None, 0.0f32, 0.0f32, None);
        for index in 0..(120 * 6) {
            state.launch_grip.racing = true;
            let go = DriveInput {
                throttle: 1.0,
                drag_class: Some(class),
                ..DriveInput::default()
            };
            step(&mut state, config, go, ground, dt);
            if first.is_none() {
                first = state.launch_grip.started;
            }
            let slip = state
                .wheels
                .iter()
                .map(|wheel| wheel.longitudinal_slip)
                .fold(0.0f32, f32::max);
            peak = peak.max(slip);
            if slip > 2.0 {
                spinning += dt;
            }
            if to_100.is_none() && state.longitudinal_speed >= 100.0 / 3.6 {
                to_100 = Some((index + 1) as f32 * dt);
            }
        }
        (to_100, spinning, peak, first)
    }

    /// The car on its own record's body, as `main.rs`'s `car_vehicle_config`
    /// builds it: its rigid body (`find_rigid`), its axles (`find_car`) and
    /// its wheels where the record puts them about its centre of gravity.
    fn own_body(globalb: &[u8], name: &str) -> VehicleConfig {
        let mut config = car(globalb, name);
        let rigid = crate::car_suspension::find_rigid(globalb, name).expect(name);
        config.rigid = Some(rigid);
        config.axle_suspension = crate::car_suspension::find_car(globalb, name);
        let radius = config.driveline.as_ref().map(|spec| spec.wheel_radius);
        for (index, wheel) in config.wheels.iter_mut().enumerate() {
            wheel.x = rigid.wheels[index][0];
            if let Some(radius) = radius {
                wheel.radius = radius[index];
            }
        }
        config
    }

    /// The rear pair's share of the wheels' loads.
    fn rear_share(state: &VehicleState) -> f32 {
        let loads: Vec<f32> = state.wheels.iter().map(|wheel| wheel.normal_load).collect();
        let total: f32 = loads.iter().sum();
        (loads[2] + loads[3]) / total.max(1.0)
    }

    /// A launch from the countdown on the car's own body: pitch (degrees)
    /// and the rear's share at 1 s, km/h at 2.3 s, the spin past 2 m/s in
    /// the first six seconds; and its rear share at rest.
    fn own_launch(config: &VehicleConfig, transfer: bool) -> (f32, f32, f32, f32, f32) {
        let ground = [Some(-0.30f32); 4];
        let dt = 1.0 / 120.0;
        let mut config = config.clone();
        config.weight_transfer = transfer;
        let config = &config;
        let mut state = tests::rolling(config, 0.0);
        for _ in 0..360 {
            state.launch_grip.racing = false;
            let held = DriveInput {
                throttle: 1.0,
                held: true,
                drag_class: Some(3),
                ..DriveInput::default()
            };
            step(&mut state, config, held, ground, dt);
        }
        let rest = rear_share(&state);
        let (mut pitch, mut share, mut at_23, mut spinning) = (0.0, 0.0, 0.0, 0.0f32);
        for index in 0..(120 * 6) {
            state.launch_grip.racing = true;
            let go = DriveInput {
                throttle: 1.0,
                drag_class: Some(3),
                ..DriveInput::default()
            };
            step(&mut state, config, go, ground, dt);
            if index == 119 {
                pitch = state.pitch.to_degrees();
                share = rear_share(&state);
            }
            if index == 275 {
                at_23 = state.longitudinal_speed * 3.6;
            }
            let slip = state
                .wheels
                .iter()
                .map(|wheel| wheel.longitudinal_slip)
                .fold(0.0f32, f32::max);
            if slip > 2.0 {
                spinning += dt;
            }
        }
        (pitch, share, at_23, spinning, rest)
    }

    /// Item 152, the tyres' pitch and roll on the body (`0x5B0520`,
    /// `0x59BB00`): on its own body the Miata's launch squats it onto its
    /// rear and spins less; the Golf's unloads its driven front; a stop
    /// dives the nose and loads the front; a corner rolls the body onto its
    /// outside wheels and its braking holds the line. Off, as before: no
    /// squat, no roll.
    #[test]
    fn weight_transfer_squats_a_launch_and_dives_a_stop() {
        let Some(globalb) = globalb() else {
            return;
        };
        for name in ["MIATA", "GOLF", "240SX", "SUPRA"] {
            let config = own_body(&globalb, name);
            let off = own_launch(&config, false);
            let on = own_launch(&config, true);
            println!(
                "{name}: rest rear {:.3}; off pitch {:.2} rear {:.3} {:.1} km/h spin {:.2} s; on pitch {:.2} rear {:.3} {:.1} km/h spin {:.2} s",
                on.4, off.0, off.1, off.2, off.3, on.0, on.1, on.2, on.3
            );
            // Off, the body does not pitch and the loads stay at rest.
            assert!(off.0.abs() < 0.1, "{name} {off:?}");
            assert!((off.1 - off.4).abs() < 0.01, "{name} {off:?}");
            // On, every launch squats and loads the rear.
            assert!(on.0 > 0.3 && on.0 < 1.5, "{name} {on:?}");
            assert!(on.1 > on.4 + 0.07, "{name} {on:?}");
            if crate::car_tyre::drive_layout(config.rear_drive) == 2 {
                // A rear-driven car is quicker off the line, and spins less.
                assert!(on.2 > off.2 + 5.0, "{name} {on:?} {off:?}");
                assert!(on.3 < off.3, "{name} {on:?} {off:?}");
            } else {
                // A front-driven one gives some of it back.
                assert!(on.2 < off.2, "{name} {on:?} {off:?}");
            }
        }
        // A stop from 90 km/h, the Miata.
        for transfer in [true] {
            let mut config = own_body(&globalb, "MIATA");
            config.weight_transfer = transfer;
            let ground = [Some(-0.30f32); 4];
            let mut state = tests::rolling(&config, 25.0);
            let rest = rear_share(&state);
            for _ in 0..60 {
                let brake = DriveInput {
                    brake_reverse: 1.0,
                    ..DriveInput::default()
                };
                step(&mut state, &config, brake, ground, 1.0 / 120.0);
            }
            println!(
                "MIATA stop, transfer {transfer}: pitch {:.2} rear {:.3} (rest {rest:.3}) at {:.1} m/s",
                state.pitch.to_degrees(),
                rear_share(&state),
                state.longitudinal_speed
            );
            if transfer {
                assert!(state.pitch.to_degrees() < -0.5, "the nose dives");
                assert!(rear_share(&state) < rest - 0.1, "the front loads");
            } else {
                assert!(state.pitch.to_degrees().abs() < 0.1);
            }
        }
        // A corner at 90 km/h, the canon 240SX body: on, it rolls onto its
        // outside wheels, and braking at 0.6 in it holds the line (the
        // pitch half alone spun it, 64 to 90 degrees); off, it does not
        // roll.
        let corner = DriveInput {
            throttle: 0.35,
            steer: 0.35,
            ..DriveInput::default()
        };
        for transfer in [true] {
            let mut config = tests::canon_tyre_and_body();
            config.weight_transfer = transfer;
            let ground = [Some(-0.30f32); 4];
            let mut state = tests::rolling(&config, 25.0);
            let (mut worst, mut roll, mut spread) = (0.0f32, 0.0f32, 0.0f32);
            for index in 0..480 {
                let input = if index < 240 {
                    corner
                } else {
                    DriveInput {
                        throttle: 0.0,
                        brake_reverse: 0.6,
                        ..corner
                    }
                };
                step(&mut state, &config, input, ground, 1.0 / 120.0);
                if index == 239 {
                    let loads = state.wheels.iter().map(|wheel| wheel.normal_load);
                    roll = state.roll.to_degrees();
                    spread = loads.clone().fold(0.0, f32::max) - loads.fold(f32::MAX, f32::min);
                }
                if state.speed() > 5.0 {
                    worst = worst.max(body_slip(&state).abs().to_degrees());
                }
            }
            println!(
                "240SX body corner, transfer {transfer}: roll {roll:.2}, loads' spread {:.1} kN, braking's worst slip {worst:.1}",
                spread / 1000.0
            );
            if transfer {
                assert!(roll.abs() > 1.0, "the body leans");
                assert!(spread > 3000.0, "the outside wheels load");
                assert!(worst < 5.0, "braking in the corner holds its line");
            } else {
                assert!(roll.abs() < 0.1, "no roll");
            }
        }
    }

    /// Run 0315's STAGE_1_DRAG_1 (reported as nearly impossible to win):
    /// the drag's cars, stock, launched as [`launch`] does at class 3 with
    /// the grip on: km/h at 2.3 s, 0-100, the spin. On the device the
    /// rear-driven cars ran 9 to 14 km/h under their drive curve at 2.3 s
    /// and the front-driven ones on it. A census: `cargo test --bin pcdrive
    /// drag_launch_census -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn drag_launch_census() {
        let Some(globalb) = globalb() else {
            return;
        };
        for name in [
            "MIATA", "240SX", "SUPRA", "GOLF", "CIVIC", "FOCUS", "CELICA", "PEUGOT",
        ] {
            let config = car(&globalb, name);
            let layout = crate::car_tyre::drive_layout(config.rear_drive);
            let ground = [Some(-0.30f32); 4];
            let dt = 1.0 / 120.0;
            let mut state = tests::rolling(&config, 0.0);
            for _ in 0..360 {
                state.launch_grip.racing = false;
                let held = DriveInput {
                    throttle: 1.0,
                    held: true,
                    drag_class: Some(3),
                    ..DriveInput::default()
                };
                step(&mut state, &config, held, ground, dt);
            }
            let launched_at = state.engine_rpm;
            let mut line = Vec::new();
            let (mut spinning, mut peak, mut to_100) = (0.0f32, 0.0f32, None);
            for index in 0..(120 * 8) {
                state.launch_grip.racing = true;
                let go = DriveInput {
                    throttle: 1.0,
                    drag_class: Some(3),
                    ..DriveInput::default()
                };
                step(&mut state, &config, go, ground, dt);
                let slip = state
                    .wheels
                    .iter()
                    .map(|wheel| wheel.longitudinal_slip)
                    .fold(0.0f32, f32::max);
                peak = peak.max(slip);
                if slip > 2.0 {
                    spinning += dt;
                }
                let t = (index + 1) as f32 * dt;
                if to_100.is_none() && state.longitudinal_speed >= 100.0 / 3.6 {
                    to_100 = Some(t);
                }
                if index % 30 == 29 && t <= 3.0 {
                    line.push(format!(
                        "{:.2}s {:.0}km/h g{} {:.0}rpm slip {:.1}",
                        t,
                        state.longitudinal_speed * 3.6,
                        state.drive_train.gear as i32 - 1,
                        state.engine_rpm,
                        slip
                    ));
                }
            }
            println!(
                "{name:7} layout {layout} mass {:.0} grip {:?} launched at {launched_at:.0} rpm: 0-100 {to_100:?} s, spin {spinning:.2} s, peak {peak:.1} m/s",
                config.mass, config.grip
            );
            for entry in line {
                println!("    {entry}");
            }
        }
    }

    /// The squirm starts at every launch that spins; on a rear-driven car
    /// its factor is under 1 at the stock class and over it at class 0.
    #[test]
    fn the_launch_grip_by_class() {
        let Some(globalb) = globalb() else {
            return;
        };
        // The Miata twice: stock, and with an Extreme engine's torque, about
        // 2.5 times (as `a_drift_lets_the_rears_spin_up_in_a_powerslide`).
        for (name, torque) in [
            ("MIATA", 1.0f32),
            ("MIATA", 2.5),
            ("240SX", 1.0),
            ("SKYLINE", 1.0),
        ] {
            let mut config = car(&globalb, name);
            if let Some(spec) = config.driveline.as_mut() {
                for sample in spec.torque_curve.iter_mut() {
                    *sample *= torque;
                }
            }
            let layout = crate::car_tyre::drive_layout(config.rear_drive);
            for class in [3u8, 0] {
                let on = launch(&config, class);
                println!(
                    "{name} x{torque} layout {layout} class {class}: 0-100 {:?} s spin {:.2} s peak {:.1} m/s, squirm {:?}",
                    on.0, on.1, on.2, on.3
                );
                if on.1 > 0.1 {
                    let start = on.3.expect("a spinning launch starts a squirm");
                    if layout == 2 {
                        assert_eq!(start.factor > 1.0, class == 0, "{name} {class}: {start:?}");
                    }
                }
            }
        }
    }

    /// RESEARCH (item 152, weight transfer's roll half and braking): each
    /// variant's manoeuvres, steady corner and stops, and the 240SX's
    /// braking in a corner traced. `cargo test --bin pcdrive
    /// weight_transfer_probe -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn weight_transfer_probe() {
        const VARIANTS: [(&str, bool); 2] = [("off", false), ("on", true)];
        let ground = [Some(-0.30f32); 4];
        let dt = 1.0 / 120.0;
        let drive = |config: &VehicleConfig,
                     transfer: bool,
                     speed: f32,
                     steps: usize,
                     input_at: &dyn Fn(usize) -> DriveInput,
                     watch: &mut dyn FnMut(usize, &VehicleState)| {
            let mut config = config.clone();
            config.weight_transfer = transfer;
            let config = &config;
            let mut state = tests::rolling(config, speed);
            for index in 0..steps {
                step(&mut state, config, input_at(index), ground, dt);
                watch(index, &state);
            }
            state
        };
        let corner = DriveInput {
            throttle: 0.35,
            steer: 0.35,
            ..DriveInput::default()
        };
        let loads = |state: &VehicleState| {
            state
                .wheels
                .iter()
                .map(|wheel| format!("{:.1}", wheel.normal_load / 1000.0))
                .collect::<Vec<_>>()
                .join("/")
        };
        let report = |name: &str, config: &VehicleConfig| {
            for (variant, transfer) in VARIANTS {
                let flags = transfer;
                let worst = |speed: f32, steps: usize, input_at: &dyn Fn(usize) -> DriveInput| {
                    let mut worst = 0.0f32;
                    drive(config, flags, speed, steps, input_at, &mut |_, state| {
                        if state.speed() > 5.0 {
                            worst = worst.max(body_slip(state).abs().to_degrees());
                        }
                    });
                    worst
                };
                let held = worst(25.0, 480, &|_| corner);
                let lift = worst(25.0, 480, &|i| DriveInput {
                    throttle: if i < 240 { 0.35 } else { 0.0 },
                    ..corner
                });
                let braking = worst(25.0, 480, &|i| DriveInput {
                    throttle: if i < 240 { 0.35 } else { 0.0 },
                    brake_reverse: if i < 240 { 0.0 } else { 0.6 },
                    ..corner
                });
                let hard = worst(25.0, 480, &|i| DriveInput {
                    throttle: if i < 240 { 0.35 } else { 0.0 },
                    brake_reverse: if i < 240 { 0.0 } else { 1.0 },
                    ..corner
                });
                let slalom = worst(20.0, 720, &|i| DriveInput {
                    throttle: 0.4,
                    steer: if (i / 90) % 2 == 0 { 0.4 } else { -0.4 },
                    ..DriveInput::default()
                });
                let power = worst(12.0, 360, &|_| DriveInput {
                    throttle: 1.0,
                    steer: 0.5,
                    ..DriveInput::default()
                });
                // A steady corner: its lateral g, roll and loads.
                let held_state = drive(config, flags, 25.0, 480, &|_| corner, &mut |_, _| {});
                let wide = drive(
                    config,
                    flags,
                    20.0,
                    480,
                    &|_| DriveInput {
                        throttle: 0.5,
                        steer: 1.0,
                        ..DriveInput::default()
                    },
                    &mut |_, _| {},
                );
                // A straight stop from 90 km/h at full brake.
                let (mut distance, mut stopped, mut worst_beta, mut min_rear) =
                    (0.0f32, None, 0.0f32, 1.0f32);
                let mut locks = 0;
                drive(
                    config,
                    flags,
                    25.0,
                    600,
                    &|_| DriveInput {
                        brake_reverse: 1.0,
                        ..DriveInput::default()
                    },
                    &mut |index, state| {
                        if stopped.is_none() {
                            distance += state.longitudinal_speed.max(0.0) * dt;
                            if state.longitudinal_speed < 0.3 {
                                stopped = Some(index as f32 * dt);
                            }
                            if state.speed() > 5.0 {
                                worst_beta = worst_beta.max(body_slip(state).abs().to_degrees());
                            }
                            min_rear = min_rear.min(rear_share(state));
                            locks += state
                                .wheels
                                .iter()
                                .filter(|wheel| wheel.longitudinal_slip < -2.0)
                                .count();
                        }
                    },
                );
                println!(
                    "{name} {variant}: {} | corner {:.2} g roll {:.2} loads {} | full lock at 72 km/h {:.2} g slip {:.1} roll {:.2} loads {} | stop {:.1} m {:.2} s slip {:.1} rear min {:.3} wheel-steps over 2 m/s back {}",
                    format!("held {held:.1} lift {lift:.1} brake.6 {braking:.1} brake1 {hard:.1} slalom {slalom:.1} power {power:.1}"),
                    held_state.yaw_rate * held_state.longitudinal_speed / 9.81,
                    held_state.roll.to_degrees(),
                    loads(&held_state),
                    wide.yaw_rate * wide.longitudinal_speed / 9.81,
                    body_slip(&wide).to_degrees(),
                    wide.roll.to_degrees(),
                    loads(&wide),
                    distance,
                    stopped.unwrap_or(-1.0),
                    worst_beta,
                    min_rear,
                    locks
                );
            }
        };
        let canon = tests::canon_tyre_and_body();
        report("canon 240SX body", &canon);
        // The brakes in the corner, traced.
        for (variant, transfer) in VARIANTS {
            println!("-- canon 240SX body, brake 0.6 in the corner, {variant}");
            drive(
                &canon,
                transfer,
                25.0,
                330,
                &|i| DriveInput {
                    throttle: if i < 240 { 0.35 } else { 0.0 },
                    brake_reverse: if i < 240 { 0.0 } else { 0.6 },
                    ..corner
                },
                &mut |index, state| {
                    if index >= 234 && index % 6 == 0 {
                        let slips: Vec<String> = state
                            .wheels
                            .iter()
                            .map(|wheel| format!("{:.1}", wheel.longitudinal_slip))
                            .collect();
                        let sliding: String = state
                            .wheels
                            .iter()
                            .map(|wheel| if wheel.sliding { 'S' } else { '.' })
                            .collect();
                        let locked: String = state
                            .wheel_rotation
                            .iter()
                            .map(|rotation| if rotation.locked { 'L' } else { '.' })
                            .collect();
                        println!(
                            "  t {:.2} v {:.1} slip {:.1} yaw {:.2} pitch {:.2} roll {:.2} loads {} rear {:.3} wslip {} {} {} fx {}",
                            index as f32 * dt,
                            state.longitudinal_speed,
                            body_slip(state).to_degrees(),
                            state.yaw_rate,
                            state.pitch.to_degrees(),
                            state.roll.to_degrees(),
                            loads(state),
                            rear_share(state),
                            slips.join("/"),
                            sliding,
                            locked,
                            state
                                .tyre_force_x
                                .iter()
                                .map(|x| format!("{:.1}", x / 1000.0))
                                .collect::<Vec<_>>()
                                .join("/")
                        );
                    }
                },
            );
        }
        let Some(globalb) = globalb() else {
            return;
        };
        for name in [
            "MIATA", "240SX", "SUPRA", "350Z", "GOLF", "CIVIC", "CELICA", "PEUGOT", "SKYLINE",
        ] {
            if crate::car_suspension::find_record(&globalb, name).is_none() {
                println!("{name}: no record");
                continue;
            }
            let config = own_body(&globalb, name);
            if let Some(chassis) = config.chassis {
                println!(
                    "{name}: brake {:.3} rear share {:.3} handbrake {:.3}",
                    chassis.brake, chassis.brake_rear_share, chassis.handbrake
                );
            }
            report(name, &config);
        }
    }
}
