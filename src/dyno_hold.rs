//! The car held on the dyno's rollers (N8 of `tools/research-next/NEXT.md`,
//! `n8_stationary_spec.json`, N83): the full-physics mover's lock
//! (`0x599200`), its position restraint (`0x5A5C20`) and the lock's gates
//! (`0x5A4D80`, `0x5A49A0`). Pure: `main.rs` calls [`Hold::apply`] after
//! each physics step.
//!
//! **The lock** (`0x599200(1)`) snapshots the car's position as the anchor,
//! and as the spring's place, with the spring's velocity zero, when it is
//! first turned on; turned on again it keeps the first snapshot.
//!
//! **The restraint** is a spring on the body's *position*, not its velocity
//! (`0x5A5C20`, after the ordinary force pass each substep): the force is the
//! body's own only while it points along the body's velocity, plus 150 a
//! metre toward the anchor (`f32[0x7A1A54]`) less 15 times the spring's
//! velocity (`[0x7A1A58]`); the spring's velocity gains the inverse mass
//! times the step times the force, its place the step times that velocity,
//! its height is the body's, and the body's position is the spring's place.
//! The restraint never writes the rigid body's own velocity (`CRigid + 0xA0`): the
//! tyres accelerate the car as on a road while its place stays at the
//! anchor, so the car's own mass is the rollers' load and its speed the
//! rollers' surface speed. That is why the controller's state 3 brakes until
//! the car's speed (`vehicle + 0x430`, the length of its velocity, times
//! 2.237, `0x56E6E0` state 3) reads exactly zero.
//! A wheel the driveline does not drive (`exempt` is false) takes the
//! spring's speed along the car over its radius as its rate, and below
//! 0.03 m/s (`f64[0x7A20B0]`) none; a driven wheel keeps the driveline's.
//!
//! **The gates.** Under the lock, at a throttle of exactly 1.0, a wheel the
//! driveline does not drive has its grip multiplier (`wheel + 0x180`, the
//! circle's `w180`) times 0 (`0x5A5114..0x5A5188`, `f32[0x7D7D3C]`): the
//! undriven pair, held to the spring's speed, does not brake the run.
//! `0x5A49A0` sets the aero's scale (`PhysMov + 0x50`, `+0x30`) to 0, so no
//! drag or downforce, and the yaw torque clamp (`CRigid + 0x200`) to
//! `0x283424DC` (1e-14 kN m), so no turn; [`roller_config`] is the first two,
//! `main.rs` keeps the yaw rate at the zero `0x56D340` left it.
//!
//! **Ours.** This runtime's position is integrated outside the vehicle's
//! step, so the hold carries the body's speeds across the step
//! ([`Hold::carried`]): restored before the step, kept and taken off the car
//! for the position's integration after it. The body force fed to the
//! spring is the step's net horizontal tyre force (`VehicleState::force_x`,
//! `force_y`); the original's `+0x130` also holds gravity, whose part along
//! a level velocity is nothing.

/// `f32[0x7A1A54]`, `f32[0x7A1A58]`.
pub const SPRING: f32 = 150.0;
pub const DAMPING: f32 = 15.0;
/// `f64[0x7A20B0]`.
pub const RATE_FLOOR: f64 = 0.03;
/// `f32[0x784554]`, `f32[0x7850EC]`: the rear bias below and above which one
/// axle is the driven one.
pub const FRONT_SPLIT: f32 = 0.2;
pub const REAR_SPLIT: f32 = 0.8;

fn f(value: f64) -> f32 {
    value as f32
}

/// The lock's fields (`mover + 0x84`, `+0x90`, `+0xE0`, `+0xF0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lock {
    pub locked: bool,
    pub anchor: [f32; 3],
    pub spring: [f32; 3],
    pub velocity: [f32; 3],
}

impl Default for Lock {
    fn default() -> Self {
        Self {
            locked: false,
            anchor: [0.0; 3],
            spring: [0.0; 3],
            velocity: [0.0; 3],
        }
    }
}

impl Lock {
    /// `0x599200(argument)` with the car at `position`: a snapshot only on
    /// the zero-to-nonzero lock; the flag always.
    pub fn set(&mut self, argument: bool, position: [f32; 3], zero: [f32; 3]) {
        if argument && !self.locked {
            self.anchor = position;
            self.spring = position;
            self.velocity = zero;
        }
        self.locked = argument;
    }
}

/// Whether the driveline drives wheel `index` (front 0 and 1, rear 2 and
/// 3), by the rear bias `split` (`0x5A5131`): below 0.2 the front pair is,
/// above 0.8 the rear pair, between them all four. A wheel that is not
/// takes the spring's speed for its rate.
pub fn exempt(split: f32, index: usize) -> bool {
    if split < FRONT_SPLIT {
        index < 2
    } else if split > REAR_SPLIT {
        index >= 2
    } else {
        true
    }
}

/// What a restraint step leaves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Restraint {
    pub force: [f32; 3],
    pub spring: [f32; 3],
    pub velocity: [f32; 3],
    /// The body's position: the spring's place.
    pub position: [f32; 3],
    pub wheel_rates: [f32; 4],
}

/// `0x5A5C20`, one substep. `anchor`, `state` and `velocity` are the lock's
/// and the spring's; `body_position`, `body_velocity` and `force` the rigid
/// body's; `forward` the car's forward axis.
#[allow(clippy::too_many_arguments)]
pub fn restrain(
    anchor: [f32; 3],
    state: [f32; 3],
    velocity: [f32; 3],
    body_position: [f32; 3],
    body_velocity: [f32; 3],
    force: [f32; 3],
    inverse_mass: f32,
    dt: f32,
    forward: [f32; 3],
    split: f32,
    radii: [f32; 4],
    old_rates: [f32; 4],
) -> Restraint {
    let w = |v: f32| f64::from(v);
    // The force gate's dot, z then y then x.
    let along = (w(force[2]) * w(body_velocity[2]) + w(force[1]) * w(body_velocity[1]))
        + w(force[0]) * w(body_velocity[0]);
    let mut applied = if along > 0.0 { force } else { [0.0; 3] };
    let delta: [f32; 3] = std::array::from_fn(|axis| f(w(anchor[axis]) - w(state[axis])));
    // `madd`: `scale * value + base`, one store.
    let madd = |base: [f32; 3], value: [f32; 3], scale: f32| -> [f32; 3] {
        std::array::from_fn(|axis| f(w(scale) * w(value[axis]) + w(base[axis])))
    };
    applied = madd(applied, delta, SPRING);
    applied = madd(applied, velocity, -DAMPING);
    let step = f(w(inverse_mass) * w(dt));
    let velocity = madd(velocity, applied, step);
    let mut spring = madd(state, velocity, dt);
    spring[2] = body_position[2];
    let mut projection = (w(forward[2]) * w(velocity[2]) + w(forward[1]) * w(velocity[1]))
        + w(forward[0]) * w(velocity[0]);
    if projection.abs() < RATE_FLOOR {
        projection = 0.0;
    }
    let wheel_rates = std::array::from_fn(|index| {
        if exempt(split, index) {
            old_rates[index]
        } else {
            f(projection / w(radii[index]))
        }
    });
    Restraint {
        force: applied,
        spring,
        velocity,
        position: spring,
        wheel_rates,
    }
}

/// `0x5A5114..0x5A5188`: whether wheel `index`'s grip is taken away under
/// the lock: a wheel the driveline does not drive, at a throttle of exactly
/// 1.0 (`f32[0x784250]`, compared for equality).
pub fn grip_gated(split: f32, throttle: f32, index: usize) -> bool {
    throttle == 1.0 && !exempt(split, index)
}

/// The car's setup for a step on the rollers (`0x5A4D80`, `0x5A49A0`): an
/// undriven axle's grips none at full throttle, the aero's lanes none (its
/// scale 0 takes drag and downforce alike; the preload's share of a force
/// that is none is none), and no speed limiter (the body's `+0x204` at 0:
/// the rollers' speed is the car's own).
pub fn roller_config(
    config: &crate::vita_vehicle::VehicleConfig,
    throttle: f32,
) -> crate::vita_vehicle::VehicleConfig {
    let mut out = config.clone();
    for axle in 0..2 {
        // Wheel 0 is the front axle's, wheel 2 the rear's.
        if grip_gated(config.rear_drive, throttle, axle * 2) {
            out.grip[axle] = 0.0;
            out.sliding_grip[axle] = 0.0;
        }
    }
    out.aero = Some(crate::car_aero::AeroSpec {
        drag: 0.0,
        front: 0.0,
        rear: 0.0,
        preload: config.aero.map_or(0.0, |aero| aero.preload),
    });
    if let Some(chassis) = out.chassis.as_mut() {
        chassis.governor = 0.0;
    }
    out
}

/// The hold the dyno run keeps the car in: the lock and the spring.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hold {
    pub lock: Lock,
    /// Ours: the body's speeds along and across the car (m/s) while its
    /// position stays the spring's (see the module).
    pub carried: [f32; 2],
}

/// What [`Hold::apply`] reads of the car.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub position: [f32; 3],
    /// The car's forward axis in the world.
    pub forward: [f32; 3],
    /// `1 / mass` in tonnes: the spring's constants are in kN.
    pub inverse_mass: f32,
    /// The rear bias (`geometry + 0x1C0`).
    pub split: f32,
    pub radii: [f32; 4],
    pub rates: [f32; 4],
    /// The rigid body's velocity in the world, m/s.
    pub velocity: [f32; 3],
    /// The step's net force on the body in the world, kN.
    pub force: [f32; 3],
}

impl Hold {
    /// `0x599200(1)` at the car's position.
    pub fn engage(&mut self, position: [f32; 3]) {
        self.lock.set(true, position, [0.0; 3]);
    }

    /// `0x599200(0)`.
    pub fn release(&mut self) {
        self.lock.set(false, [0.0; 3], [0.0; 3]);
        self.carried = [0.0; 2];
    }

    pub fn engaged(&self) -> bool {
        self.lock.locked
    }

    /// One substep of `dt` seconds after the physics step: the restraint on
    /// the body's velocity and force. The car's new position and its wheels'
    /// new rates; `None` while not engaged.
    pub fn apply(&mut self, body: &Body, dt: f32) -> Option<Restraint> {
        if !self.lock.locked {
            return None;
        }
        let out = restrain(
            self.lock.anchor,
            self.lock.spring,
            self.lock.velocity,
            body.position,
            body.velocity,
            body.force,
            body.inverse_mass,
            dt,
            body.forward,
            body.split,
            body.radii,
            body.rates,
        );
        self.lock.spring = out.spring;
        self.lock.velocity = out.velocity;
        Some(out)
    }
}

/// A wheel's slip as its marks, smoke, spew and the skid sound read it:
/// whether it slides, its friction use (`car + 0x394 + 4i`, from the
/// wheel's `+0x170`) and the slip pair (`car + 0x374 + 8i`, from the
/// wheel's `+0x100` and `+0x104`), along and across.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelSlip {
    pub sliding: bool,
    pub friction_use: f32,
    pub along: f32,
    pub side: f32,
}

impl WheelSlip {
    /// The slip a held car shows: none. Under the lock `0x5A5540` writes 0
    /// to the friction use and the zero vector (`0x86B390`) to the slip
    /// pair, which the skid sound (`+0x3B4 + 8i`, `+0x3D4 + 4i`), the
    /// tyre smoke and the wheelspin spew (`0x5F5730`) read, and
    /// `0x5B72D0` lays no mark (`0x59DBB0`) while `mover + 0x84` holds the
    /// lock. The undriven pair, held still while the rollers turn under
    /// the car's own speed, otherwise reads as a slide the length of the
    /// run (runs 0337 and 0338: smoke off the front wheels).
    pub fn under(self, locked: bool) -> Self {
        if locked {
            Self::default()
        } else {
            self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A rear-wheel-drive car's front wheels roll with the spring's speed,
    /// which is none at the anchor; its rear wheels keep their rates.
    #[test]
    fn the_hold_keeps_the_anchor_and_the_driven_wheels() {
        let mut hold = Hold::default();
        assert!(hold
            .apply(
                &Body {
                    position: [1.0; 3],
                    forward: [1.0, 0.0, 0.0],
                    inverse_mass: 0.8,
                    split: 1.0,
                    radii: [0.3; 4],
                    rates: [5.0, 5.0, 90.0, 90.0],
                    velocity: [0.0; 3],
                    force: [0.0; 3],
                },
                1.0 / 120.0
            )
            .is_none());
        hold.engage([10.0, 20.0, 43.0]);
        hold.engage([99.0, 99.0, 99.0]);
        assert_eq!(hold.lock.anchor, [10.0, 20.0, 43.0]);
        let out = hold
            .apply(
                &Body {
                    position: [10.0, 20.0, 43.1],
                    forward: [1.0, 0.0, 0.0],
                    inverse_mass: 0.8,
                    split: 1.0,
                    radii: [0.3; 4],
                    rates: [5.0, 5.0, 90.0, 90.0],
                    velocity: [0.0; 3],
                    force: [0.0; 3],
                },
                1.0 / 120.0,
            )
            .expect("engaged");
        assert_eq!(out.position, [10.0, 20.0, 43.1]);
        assert_eq!(out.wheel_rates, [0.0, 0.0, 90.0, 90.0]);
        // A push off the anchor is pulled back, damped.
        hold.lock.spring = [10.5, 20.0, 43.0];
        let mut x = 10.5f32;
        for _ in 0..240 {
            let out = hold
                .apply(
                    &Body {
                        position: [x, 20.0, 43.0],
                        forward: [1.0, 0.0, 0.0],
                        inverse_mass: 0.8,
                        split: 0.5,
                        radii: [0.3; 4],
                        rates: [0.0; 4],
                        velocity: [0.0; 3],
                        force: [0.0; 3],
                    },
                    1.0 / 120.0,
                )
                .expect("engaged");
            x = out.position[0];
        }
        assert!((x - 10.0).abs() < 0.05, "{x}");
        hold.release();
        assert!(!hold.engaged());
    }

    /// `0x5A5114..0x5A5188`: only an undriven wheel, only at a throttle of
    /// exactly 1.0; all-wheel drive keeps every grip.
    #[test]
    fn the_gate_takes_the_undriven_grip_at_full_throttle() {
        assert!(!grip_gated(1.0, 1.0, 2) && grip_gated(1.0, 1.0, 0));
        assert!(!grip_gated(1.0, 0.999, 0));
        assert!(grip_gated(0.0, 1.0, 3) && !grip_gated(0.0, 1.0, 1));
        assert!((0..4).all(|i| !grip_gated(0.5, 1.0, i)));
    }

    /// The rollers' setup: a rear-drive car's front grips none at full
    /// throttle and back off it; no aero lanes, the preload kept.
    #[test]
    fn the_roller_setup_is_the_gates() {
        let mut config = crate::vita_vehicle::tests::config();
        config.rear_drive = 1.0;
        config.aero = Some(crate::car_aero::AeroSpec {
            drag: 0.0004,
            front: 0.145,
            rear: 0.154,
            preload: 0.01,
        });
        let full = roller_config(&config, 1.0);
        assert_eq!(full.grip[0], 0.0);
        assert_eq!(full.sliding_grip[0], 0.0);
        assert_eq!(full.grip[1], config.grip[1]);
        let aero = full.aero.expect("lanes");
        assert_eq!((aero.drag, aero.front, aero.rear), (0.0, 0.0, 0.0));
        assert_eq!(aero.preload, 0.01);
        let off = roller_config(&config, 0.0);
        assert_eq!(off.grip, config.grip);
    }

    /// The tyres' pull reaches the spring only along the body's velocity,
    /// and then moves the place by centimetres, not the car's run.
    #[test]
    fn a_pull_along_the_velocity_gives_the_spring_centimetres() {
        let mut hold = Hold::default();
        hold.engage([0.0; 3]);
        let mut x = 0.0f32;
        let mut furthest = 0.0f32;
        for _ in 0..1200 {
            let out = hold
                .apply(
                    &Body {
                        position: [x, 0.0, 0.0],
                        forward: [1.0, 0.0, 0.0],
                        inverse_mass: 1.0 / 1.3,
                        split: 1.0,
                        radii: [0.3; 4],
                        rates: [0.0; 4],
                        velocity: [30.0, 0.0, 0.0],
                        force: [4.0, 0.0, 0.0],
                    },
                    1.0 / 120.0,
                )
                .expect("engaged");
            x = out.position[0];
            furthest = furthest.max(x.abs());
        }
        // 4 kN on 150 kN a metre: 2.7 cm at rest, under twice that swinging.
        assert!((x - 4.0 / 150.0).abs() < 0.005, "{x}");
        assert!(furthest < 0.06, "{furthest}");
        // Against the velocity it is not taken.
        let out = hold
            .apply(
                &Body {
                    position: [x, 0.0, 0.0],
                    forward: [1.0, 0.0, 0.0],
                    inverse_mass: 1.0 / 1.3,
                    split: 1.0,
                    radii: [0.3; 4],
                    rates: [0.0; 4],
                    velocity: [-30.0, 0.0, 0.0],
                    force: [4.0, 0.0, 0.0],
                },
                1.0 / 120.0,
            )
            .expect("engaged");
        assert!(out.force[0] < 0.0, "{:?}", out.force);
        hold.release();
        assert_eq!(hold.carried, [0.0; 2]);
    }

    /// Runs 0337 and 0338: the undriven front pair held still at 44.9 m/s
    /// of roller speed. Under the lock it lays no mark, makes no smoke or
    /// spew and no skid sound; let go, the same wheel's slip is its own.
    #[test]
    fn a_held_wheel_shows_no_slip() {
        let slip = WheelSlip {
            sliding: true,
            friction_use: 1.2,
            along: 44.9,
            side: 0.3,
        };
        let held = slip.under(true);
        assert!(!crate::skids::marks(
            held.sliding,
            held.friction_use,
            6_000.0,
            true,
            44.9
        ));
        let mut timer = 0.0;
        assert_eq!(
            crate::skids::skid_smoke_over(
                held.along.hypot(held.side),
                (2.0, 10.0),
                &mut timer,
                0.1
            ),
            0.0
        );
        assert_eq!(
            crate::skids::wheelspin_spew_over(held.along, (2.0, 10.0)),
            0.0
        );
        assert_eq!(slip.under(false), slip);
        assert!(crate::skids::marks(
            slip.sliding,
            slip.friction_use,
            6_000.0,
            true,
            44.9
        ));
    }

    #[test]
    fn the_driven_axle_follows_the_rear_bias() {
        assert!([true, true, false, false]
            .iter()
            .enumerate()
            .all(|(i, &want)| exempt(0.0, i) == want));
        assert!([false, false, true, true]
            .iter()
            .enumerate()
            .all(|(i, &want)| exempt(1.0, i) == want));
        assert!((0..4).all(|i| exempt(0.5, i) && exempt(0.2, i) && exempt(0.8, i)));
    }
}
