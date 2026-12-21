//! The human driver's pedals (`0x407A30`, the embedded driver's update):
//! the pad's accelerator, brake and handbrake turned into the gas, the
//! brake, the handbrake and the gear request the full mover reads
//! (`D+0x20C`, `+0x214`, `+0x210`, `+0x1E4`; `0x5ABBF0` into `ChangeGear`,
//! `0x5AA960`). The player's reverse is the gearbox's reverse gear on its
//! own ratio, as a racer's is (`vita_vehicle::DriveInput::gear_request`).
//! In the routine's order:
//!
//! - **The speed** it decides by is the car's forward speed (`car+0x42C`),
//!   in the alternate mode (`0x89E7E2`, `0x890100`, `0x890110`) divided by
//!   `4 |yaw rate| + 1` (`0x783B34`, `car+0x118`). Neither the drift race
//!   (`0x89E7D9`) nor the drift test run (`0x890104`) sets that flag: only
//!   Quick Race's kind 11 (`0x526720`, track 4097), which no menu row
//!   offers, and the debug race setup (`0x53FEB0`); `0x890100` and
//!   `0x890110` are never written. The port has none of them, so its
//!   driver runs with `alternate` off, as every retail race does.
//! - **The hold** (`+0x2BC`): while its seconds run and the car is over
//!   20 mph (`0x784568`), no accelerator and the handbrake full; otherwise
//!   the pads, and the hold is cleared. Only the constructor (`0x42604E`,
//!   0) and the serializer (`0x406E58`) write it besides this routine, so
//!   in the original it never runs; built as read, armed by nothing.
//! - **The latch** (`+0x2F0`): set while the brake pad is over 0.6
//!   (`0x784564`) and the accelerator pad under 0.5 (`0x784260`);
//!   otherwise cleared once the speed is over -2 m/s (`0x783B30`).
//! - **The pedals**: over 0.5 m/s forward (`0x783B28`), or without the
//!   latch, the accelerator is the gas and the brake the brake. Latched at
//!   or under it, the brake is the reverse pedal: backing faster than
//!   2 m/s, the accelerator brakes and gives no gas; slower, it is the gas
//!   and there is no brake.
//! - **The drag's release** (`0x89E7D8`, `0x890108`; `+0x2CC`,
//!   `0x577310`): for a quarter second from GO the gas doubled, held to
//!   0.7 .. 1 (`0x783B00`, `0x7844D8`).
//! - **Reverse**: the reverse pedal doubled, held to 1; past the gas by more
//!   than 0.2 (`0x784554`) it is the gas and the request is reverse (0,
//!   `0x407CBE`), and the rest is skipped.
//! - **The alternate mode's gas curve** (`0x7EA014`).
//! - **Neutral's rate** in a drag (the gearbox at index 1, `car+0x434`), or
//!   in the alternate mode: the gas moves from the last frame's (`+0x20C`,
//!   reverse's included) by at most 1 a second up and 1.5 down
//!   (`0x783B38`, `0x783B3C`); and the accelerator pad over 0.6 with the
//!   engine under idle + 1,000 rpm (`0x784550`) floors it at 0.6.
//! - **The gas** held to 0..1, and a request left at reverse goes back
//!   (`0x407310`): first (2) in Manual, which in a drag starts the
//!   release's quarter second again; else the automatic (-1).
//!
//! Not built: the handbrake's every-eighth-frame interest for the instant
//! replay's camera (`0x578E90`, "EBrake": the port has no replay director),
//! and an online race's tail (`0x5F00F0`, race flow 6: gas 0, brake 0.5;
//! the port has no online play).

use crate::car_tyre::table;
use crate::drag_rules::{
    NEUTRAL_DOWN, NEUTRAL_FLOOR, NEUTRAL_FLOOR_REVS, NEUTRAL_UP, RELEASE_FLOOR, RELEASE_GAIN,
    RELEASE_TICKS,
};

/// `0x783B28`: the forward speed, m/s, under which the latch makes the
/// brake the reverse pedal.
const LATCH_SPEED: f32 = 0.5;
/// `0x783B30`: backing faster than this the accelerator brakes; the latch
/// is cleared over it.
const BACKING_SPEED: f32 = -2.0;
/// `0x784564`: the brake that sets the latch.
const LATCH_BRAKE: f32 = 0.6;
/// `0x784260`: the accelerator under which it does.
const LATCH_ACCEL: f32 = 0.5;
/// `0x784554`: the reverse pedal's margin over the gas.
const REVERSE_MARGIN: f32 = 0.2;
/// `0x783B34`: the alternate mode's speed is divided by this times the yaw
/// rate, plus 1.
const YAW_SCALE: f32 = 4.0;
/// `0x784568`: 20 mph in m/s, over which the hold takes the accelerator.
const HOLD_SPEED: f32 = 8.940_545;
/// `0x7EA014`: the alternate mode's gas, 11 samples over 0..1.
const ALTERNATE_GAS: [f32; 11] = [
    0.0, 0.353, 0.593, 0.71, 0.789, 0.847, 0.896, 0.931, 0.96, 0.984, 1.0,
];
/// The original's clock (`0x784264`): 4,000 ticks a second.
const TICKS_PER_SECOND: f32 = 4000.0;

/// The pad's pedals this frame (`+0x2D4`, `+0x2DC`, `+0x2EC`), 0..1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pad {
    pub accel: f32,
    pub brake: f32,
    pub handbrake: f32,
}

/// What the routine reads of the car.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Car {
    /// `car+0x42C`: the forward speed, m/s.
    pub speed: f32,
    /// `car+0x118`: the spin about the world's up, rad/s.
    pub yaw_rate: f32,
    /// `car+0x434 == 1`: the gearbox in neutral.
    pub neutral: bool,
    /// `car+0x440`: the engine, rpm.
    pub rpm: f32,
    /// The engine's idle (`+0x20` then `+0x1F0`), rpm.
    pub idle_rpm: f32,
}

/// The race's modes as the routine reads them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mode {
    /// Options > Player > Transmission's Manual (`+0x2C0` 1 or 3).
    pub manual: bool,
    /// `0x89E7D8` or `0x890108`: a drag race or the drag test run.
    pub drag: bool,
    /// `0x89E7E2`, `0x890100` or `0x890110`: no retail race sets them.
    pub alternate: bool,
}

/// What the full mover reads: the gas, the brake, the handbrake and the
/// gear request (-1 the automatic, 0 reverse, 2 first).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Out {
    pub gas: f32,
    pub brake: f32,
    pub handbrake: f32,
    pub request: i32,
}

/// The driver's state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pedals {
    /// `+0x2F0`.
    pub latch: bool,
    /// `+0x1E4`, -1 the automatic.
    pub request: i32,
    /// `+0x20C`: the gas given last frame.
    pub gas: f32,
    /// `+0x2CC`: the drag's release, ticks.
    pub release: i32,
    /// `+0x2BC`: the hold, seconds; nothing arms it.
    pub hold: f32,
}

impl Default for Pedals {
    fn default() -> Self {
        Pedals {
            latch: false,
            request: -1,
            gas: 0.0,
            release: 0,
            hold: 0.0,
        }
    }
}

impl Pedals {
    /// `0x407310`, the request let go of reverse and GO: first in Manual,
    /// and in a drag the release's quarter second
    /// (`ftol(0.25 x 4000 + 0.5)`); the automatic otherwise.
    pub fn go(&mut self, mode: Mode) {
        if mode.manual {
            self.request = 2;
            if mode.drag {
                self.release = RELEASE_TICKS;
            }
        } else {
            self.request = -1;
        }
    }

    /// `0x577310` on `+0x2CC`: the release down by this frame's ticks, and
    /// whether any is left.
    fn releasing(&mut self, dt: f32) -> bool {
        if self.release <= 0 {
            return false;
        }
        self.release = (self.release - (dt * TICKS_PER_SECOND) as i32).max(0);
        self.release > 0
    }

    /// One frame (`0x407A30`), `dt` seconds of it.
    pub fn frame(&mut self, pad: Pad, car: Car, mode: Mode, dt: f32) -> Out {
        let mut speed = car.speed;
        if mode.alternate {
            speed /= car.yaw_rate.abs() * YAW_SCALE + 1.0;
        }
        self.hold -= dt;
        let (accel, handbrake) = if self.hold > 0.0 && speed.abs() > HOLD_SPEED {
            (0.0, 1.0)
        } else {
            self.hold = 0.0;
            (pad.accel, pad.handbrake)
        };
        if pad.brake <= LATCH_BRAKE || LATCH_ACCEL <= pad.accel {
            if BACKING_SPEED < speed {
                self.latch = false;
            }
        } else {
            self.latch = true;
        }
        let (mut gas, brake, reverse) = if LATCH_SPEED < speed || !self.latch {
            (accel, pad.brake, 0.0)
        } else if speed < BACKING_SPEED {
            (0.0, accel, pad.brake)
        } else {
            (accel, 0.0, pad.brake)
        };
        let reverse = (reverse + reverse).min(1.0);
        if mode.drag && self.releasing(dt) {
            let doubled = RELEASE_GAIN * gas;
            gas = if doubled > RELEASE_FLOOR {
                doubled.min(1.0)
            } else {
                RELEASE_FLOOR
            };
        }
        if gas + REVERSE_MARGIN < reverse {
            self.gas = reverse;
            self.request = 0;
            return Out {
                gas: reverse,
                brake,
                handbrake,
                request: 0,
            };
        }
        if mode.alternate {
            gas = table(&ALTERNATE_GAS, 0.0, 1.0, gas);
        }
        if mode.drag && car.neutral || mode.alternate {
            let lower = self.gas - NEUTRAL_DOWN * dt;
            let upper = self.gas + NEUTRAL_UP * dt;
            gas = gas.max(lower).min(upper);
            if pad.accel > NEUTRAL_FLOOR
                && car.rpm < car.idle_rpm + NEUTRAL_FLOOR_REVS
                && gas < NEUTRAL_FLOOR
            {
                gas = NEUTRAL_FLOOR;
            }
        }
        self.gas = gas.clamp(0.0, 1.0);
        if self.request == 0 {
            self.go(mode);
        }
        Out {
            gas: self.gas,
            brake,
            handbrake,
            request: self.request,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pedals alone, at `speed`, outside a drag.
    fn plain(pedals: &mut Pedals, accel: f32, brake: f32, speed: f32, manual: bool) -> Out {
        pedals.frame(
            Pad {
                accel,
                brake,
                handbrake: 0.0,
            },
            Car {
                speed,
                ..Car::default()
            },
            Mode {
                manual,
                ..Mode::default()
            },
            1.0 / 60.0,
        )
    }

    /// A drag's pedal (Manual), stopped: `raw` the accelerator.
    fn drag(pedals: &mut Pedals, raw: f32, neutral: bool, rpm: f32, idle: f32, dt: f32) -> f32 {
        pedals
            .frame(
                Pad {
                    accel: raw,
                    ..Pad::default()
                },
                Car {
                    neutral,
                    rpm,
                    idle_rpm: idle,
                    ..Car::default()
                },
                Mode {
                    manual: true,
                    drag: true,
                    alternate: false,
                },
                dt,
            )
            .gas
    }

    /// At speed the brake is the brake: no latch over 0.5 m/s.
    #[test]
    fn at_speed_the_brake_is_a_brake() {
        let mut pedals = Pedals::default();
        let out = plain(&mut pedals, 0.0, 1.0, 20.0, false);
        assert_eq!(
            out,
            Out {
                gas: 0.0,
                brake: 1.0,
                handbrake: 0.0,
                request: -1
            }
        );
        assert!(
            pedals.latch,
            "the latch is set by the pedals, not the speed"
        );
    }

    /// Stopped with the brake held over 0.6 and no gas: reverse, the brake
    /// doubled as the gas, no brake.
    #[test]
    fn stopped_the_held_brake_is_reverse() {
        let mut pedals = Pedals::default();
        let out = plain(&mut pedals, 0.0, 0.7, 0.0, false);
        assert_eq!(out.request, 0);
        assert_eq!(out.gas, 1.0);
        assert_eq!(out.brake, 0.0);
        // Eased to 0.3 while backing faster than 2 m/s the latch holds and
        // the pedal doubled is 0.6 of gas; slower, it lets the latch go.
        let out = plain(&mut pedals, 0.0, 0.3, -3.0, false);
        assert_eq!(out.request, 0);
        assert!((out.gas - 0.6).abs() < 1e-6);
        let out = plain(&mut pedals, 0.0, 0.3, -1.0, false);
        assert!(!pedals.latch);
        assert_eq!(out.request, -1);
        assert_eq!(out.brake, 0.3);
    }

    /// Backing faster than 2 m/s the accelerator brakes; under it the
    /// accelerator is gas, and past the reverse pedal by the margin the
    /// request goes back to the automatic, or first in Manual.
    #[test]
    fn backing_the_accelerator_brakes_then_drives() {
        let mut pedals = Pedals::default();
        plain(&mut pedals, 0.0, 1.0, 0.0, true);
        let out = plain(&mut pedals, 1.0, 1.0, -5.0, true);
        assert_eq!(out.request, 0, "the reverse pedal still over the gas");
        assert_eq!(out.brake, 1.0);
        // Brake let go while backing fast: the latch holds (under -2 m/s),
        // the accelerator brakes, no gas, the request back to first.
        let out = plain(&mut pedals, 1.0, 0.0, -5.0, true);
        assert_eq!(
            out,
            Out {
                gas: 0.0,
                brake: 1.0,
                handbrake: 0.0,
                request: 2
            }
        );
        // Slowed past -2 m/s: the latch clears and the accelerator is gas.
        let out = plain(&mut pedals, 1.0, 0.0, -1.0, true);
        assert!(!pedals.latch);
        assert_eq!(out.gas, 1.0);
        assert_eq!(out.brake, 0.0);
        // On the automatic the request goes back to -1.
        let mut pedals = Pedals::default();
        plain(&mut pedals, 0.0, 1.0, 0.0, false);
        assert_eq!(plain(&mut pedals, 1.0, 0.0, 0.0, false).request, -1);
    }

    /// The player's car on the pedals (`0x407A30` into the full mover): the
    /// brake held from speed stops the car and, at the stop, backs it on
    /// the gearbox's reverse gear (`0x5AA960`, index 0) with the engine
    /// pulling; the accelerator then brakes the backing car and, slowed
    /// past 2 m/s, drives it forward in first.
    #[test]
    fn the_players_held_brake_stops_then_reverses_on_the_reverse_gear() {
        use crate::vita_vehicle::{self, tests::*, DriveInput};
        let config = canon_config();
        let mut state = rolling(&config, 15.0);
        let mut pedals = Pedals::default();
        let ground = [Some(-0.30f32); 4];
        let frame = |state: &mut vita_vehicle::VehicleState,
                     pedals: &mut Pedals,
                     accel: f32,
                     brake: f32| {
            let out = plain(pedals, accel, brake, state.longitudinal_speed, false);
            let input = DriveInput {
                throttle: out.gas,
                brake_reverse: out.brake,
                gear_request: Some(out.request),
                steer_angle: Some(0.0),
                ..DriveInput::default()
            };
            for _ in 0..2 {
                vita_vehicle::step(state, &config, input, ground, 1.0 / 120.0);
            }
            out
        };
        let mut stopped = None;
        let mut reversed = None;
        let mut peak_rpm = 0.0f32;
        for index in 0..360 {
            let out = frame(&mut state, &mut pedals, 0.0, 1.0);
            if stopped.is_none() && state.longitudinal_speed < 0.5 {
                stopped = Some(index);
            }
            if reversed.is_none() && out.request == 0 {
                reversed = Some(index);
                assert!(state.longitudinal_speed <= 0.5, "reverse only at a stop");
            }
            if state.longitudinal_speed < -1.0 {
                peak_rpm = peak_rpm.max(state.engine_rpm);
            }
        }
        let (stopped, reversed) = (stopped.expect("stopped"), reversed.expect("reversed"));
        assert!(
            reversed <= stopped + 1,
            "reverse at the stop, frame {stopped} then {reversed}"
        );
        assert_eq!(state.drive_train.gear, 0, "the reverse gear");
        assert!(!state.reverse_mode);
        assert!(
            state.longitudinal_speed < -5.0,
            "{}",
            state.longitudinal_speed
        );
        assert!(peak_rpm > 3000.0, "{peak_rpm} rpm");
        // The accelerator alone: a brake while backing fast, then first.
        let mut braked = false;
        let mut first = false;
        for _ in 0..360 {
            let out = frame(&mut state, &mut pedals, 1.0, 0.0);
            braked |= out.brake > 0.0 && out.gas == 0.0;
            first |= state.drive_train.gear == 2;
        }
        assert!(braked, "the accelerator brakes a backing car");
        assert!(first, "first");
        assert!(state.drive_train.gear >= 2, "a forward gear");
        assert!(
            state.longitudinal_speed > 3.0,
            "{}",
            state.longitudinal_speed
        );
    }

    /// Both pedals at rest: the gas at 0.5 or more keeps the latch off, so
    /// the brake is the brake (the burnout stays the full mover's).
    #[test]
    fn both_pedals_at_rest_are_no_reverse() {
        let mut pedals = Pedals::default();
        let out = plain(&mut pedals, 1.0, 1.0, 0.0, false);
        assert_eq!(
            out,
            Out {
                gas: 1.0,
                brake: 1.0,
                handbrake: 0.0,
                request: -1
            }
        );
    }

    /// `r5_drag_pedal_vectors`' example, neutral, a floored pedal from rest
    /// at 7,000 rpm with `+0x1F0` at 6,000: the revs are not under it and
    /// 1,000, so only the rate; then the floor, the release and GO's quarter
    /// second.
    #[test]
    fn the_pedal_stages_and_launches() {
        let dt = 1.0 / 60.0;
        let mut pedals = Pedals::default();
        // Over idle + 1,000: only the rate, 1 a second.
        assert!((drag(&mut pedals, 1.0, true, 7000.0, 6000.0, dt) - dt).abs() < 1e-6);
        // Under it: 0.6 at once.
        let mut pedals = Pedals::default();
        assert!((drag(&mut pedals, 1.0, true, 1000.0, 800.0, dt) - NEUTRAL_FLOOR).abs() < 1e-6);
        assert!(
            (drag(&mut pedals, 1.0, true, 3000.0, 800.0, dt) - (NEUTRAL_FLOOR + dt)).abs() < 1e-5
        );
        // Let go: down 1.5 a second.
        let before = pedals.gas;
        assert!(
            (drag(&mut pedals, 0.0, true, 3000.0, 800.0, dt) - (before - 1.5 * dt)).abs() < 1e-5
        );
        // GO: a light pedal is 0.7 for a quarter second, in gear.
        let drag_mode = Mode {
            manual: true,
            drag: true,
            alternate: false,
        };
        let mut pedals = Pedals::default();
        pedals.go(drag_mode);
        let mut frames = 0;
        while drag(&mut pedals, 0.1, false, 3000.0, 800.0, dt) == RELEASE_FLOOR {
            frames += 1;
        }
        assert_eq!(frames, 15, "1000 ticks less 66 a frame");
        let mut pedals = Pedals::default();
        pedals.go(drag_mode);
        assert!((drag(&mut pedals, 0.45, false, 3000.0, 800.0, dt) - 0.9).abs() < 1e-6);
        assert_eq!(drag(&mut pedals, 0.8, false, 3000.0, 800.0, dt), 1.0);
        // Outside a drag neither the rate nor the release.
        let mut pedals = Pedals::default();
        pedals.go(Mode {
            manual: true,
            ..Mode::default()
        });
        assert_eq!(pedals.release, 0);
        let out = pedals.frame(
            Pad {
                accel: 1.0,
                ..Pad::default()
            },
            Car {
                neutral: true,
                rpm: 7000.0,
                idle_rpm: 6000.0,
                ..Car::default()
            },
            Mode {
                manual: true,
                ..Mode::default()
            },
            dt,
        );
        assert_eq!(out.gas, 1.0);
    }

    /// The order the routine keeps: the latch reads the pads; the release
    /// is the gas's after the split; a reverse skips neutral's rate and is
    /// the last gas that rate starts from; and a reverse let go in a
    /// drag's Manual starts the release again (`0x407310`).
    #[test]
    fn a_drags_reverse_and_its_release() {
        let dt = 1.0 / 60.0;
        let drag_mode = Mode {
            manual: true,
            drag: true,
            alternate: false,
        };
        let stopped = Car {
            neutral: true,
            rpm: 3000.0,
            idle_rpm: 800.0,
            ..Car::default()
        };
        let mut pedals = Pedals::default();
        // The brake held at the line in neutral: reverse at once, not
        // eased by neutral's rate, and the gas it leaves is the reverse's.
        let out = pedals.frame(
            Pad {
                brake: 1.0,
                ..Pad::default()
            },
            stopped,
            drag_mode,
            dt,
        );
        assert_eq!((out.gas, out.request), (1.0, 0));
        assert_eq!(pedals.gas, 1.0);
        // Let go: first again, the release armed, and neutral's rate down
        // from the reverse's full gas.
        let out = pedals.frame(Pad::default(), stopped, drag_mode, dt);
        assert_eq!(out.request, 2);
        assert_eq!(pedals.release, RELEASE_TICKS);
        assert!((out.gas - (1.0 - NEUTRAL_DOWN * dt)).abs() < 1e-6);
        // In gear the next frame the release floors the light pedal.
        let in_gear = Car {
            neutral: false,
            ..stopped
        };
        let out = pedals.frame(Pad::default(), in_gear, drag_mode, dt);
        assert_eq!(out.gas, RELEASE_FLOOR);
    }

    /// The hold (`+0x2BC`), were anything to arm it: over 20 mph the
    /// accelerator taken and the handbrake full; under it, or run out, the
    /// pads and the hold cleared.
    #[test]
    fn the_hold_takes_the_accelerator_over_twenty_mph() {
        let dt = 1.0 / 60.0;
        let pad = Pad {
            accel: 1.0,
            brake: 0.0,
            handbrake: 0.0,
        };
        let fast = Car {
            speed: 20.0,
            ..Car::default()
        };
        let mut pedals = Pedals::default();
        assert_eq!(pedals.frame(pad, fast, Mode::default(), dt).gas, 1.0);
        pedals.hold = 0.5;
        let out = pedals.frame(pad, fast, Mode::default(), dt);
        assert_eq!((out.gas, out.handbrake), (0.0, 1.0));
        assert!((pedals.hold - (0.5 - dt)).abs() < 1e-6);
        let slow = Car {
            speed: 8.0,
            ..Car::default()
        };
        let out = pedals.frame(pad, slow, Mode::default(), dt);
        assert_eq!((out.gas, out.handbrake), (1.0, 0.0));
        assert_eq!(pedals.hold, 0.0);
    }

    /// The alternate mode: the speed divided by the yaw, so a spinning car
    /// latches reverse at a speed that would not; the gas on its curve and
    /// eased by neutral's rate in any gear.
    #[test]
    fn the_alternate_mode_divides_the_speed_by_the_yaw() {
        let dt = 1.0 / 60.0;
        let alternate = Mode {
            alternate: true,
            ..Mode::default()
        };
        // 2.4 m/s backing at 0.5 rad/s: -2.4 / 3 = -0.8, over -2, so the
        // latch clears and the accelerator is gas, where the plain mode
        // brakes with it.
        let spinning = Car {
            speed: -2.4,
            yaw_rate: -0.5,
            rpm: 3000.0,
            idle_rpm: 800.0,
            ..Car::default()
        };
        let pad = Pad {
            accel: 1.0,
            ..Pad::default()
        };
        let mut plain_pedals = Pedals {
            latch: true,
            ..Pedals::default()
        };
        let out = plain_pedals.frame(pad, spinning, Mode::default(), dt);
        assert_eq!((out.gas, out.brake), (0.0, 1.0));
        let mut pedals = Pedals {
            latch: true,
            gas: 0.5,
            ..Pedals::default()
        };
        let out = pedals.frame(pad, spinning, alternate, dt);
        assert!(!pedals.latch);
        assert_eq!(out.brake, 0.0);
        // Full gas is the curve's 1, eased up 1 a second from 0.5.
        assert!((out.gas - (0.5 + dt)).abs() < 1e-6);
        // Half the pedal is the curve's middle sample.
        let mut pedals = Pedals {
            gas: 0.84,
            ..Pedals::default()
        };
        let out = pedals.frame(
            Pad {
                accel: 0.5,
                ..Pad::default()
            },
            Car {
                speed: 10.0,
                rpm: 3000.0,
                idle_rpm: 800.0,
                ..Car::default()
            },
            alternate,
            dt,
        );
        assert!((out.gas - ALTERNATE_GAS[5]).abs() < 1e-6);
    }
}
