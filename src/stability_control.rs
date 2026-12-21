//! Stability Control, the Player page's `OPT_PLAYER_HANDLING` (`0xDF06ED22`,
//! "Stability Control"): what its two values change in the chassis
//! (`tools/research-run44/MENUS.md` 2.5, `tools/research-run43/PHYSICS.md`
//! section 12, `tools/research-next/N70_OPTIONS.md`; the addresses read
//! again in `SPEED2.EXE` for this module).
//!
//! **The option** is the profile's player byte `+0x16` (`0x83AA7A`): 0 "On",
//! 1 "Off", and a new profile's is 1, Off (`0x5025B0`). The player's
//! participant takes it (`+0x21`, `0x5F1670`) and its car (`+0x464`,
//! `0x5F3E10`); the pause menu's row writes both at once (`0x578EF0` case 2,
//! `0x4A7B30`). At a race's setup every racer takes the first local
//! player's (`0x403C20` from `0x60A680`, the racers' list `0x890080`). The
//! chassis reads it as the car state's `+0x424`, 0 for On; here
//! [`Stability::on`].
//!
//! **What Off changes**, against On:
//!
//! - **The grip base** (`0x5A4D80`): On takes 0.85 of the grip (`0x7FC060`)
//!   outside a drift, a drag included; Off takes none ([`grip_base`]).
//! - **The rear grip by speed** (`0x59D490`, called only for Off from the
//!   friction circle `0x59D600` and the slide `0x5A8280`): an unlocked rear
//!   wheel turning forwards keeps 0.85 of its grip (`0x7FC71C`) to 30 mph
//!   (`0x7A1EB0`, 13.41 m/s), rising by 0.11185 a m/s (`0x7850FC`) to the
//!   whole at about 50 mph ([`rear_grip`]).
//! - **The handbrake's lane** (the wheel's `+0x17C`): the lever times the
//!   wheel's share, and 0.5 more (`0x784260`) past 0.2 (`0x784554`); Off adds
//!   the 0.5 only while the body slides past 0.3 rad (`0x7A1A10`) under
//!   80 mph (`0x7A1A14`), its slip 0 under 1 m/s (`0x7A1824`)
//!   ([`handbrake_lane`]). The lane is the handbrake's torque and what the
//!   rear stability's handbrake test reads (`0x5990C0`, over 0.5).
//! - **The rear stability's gain** (`0x5990C0`): On the record's `+0x390`
//!   and `+0x394`; Off `+0x390` and `+0x394` times the hit curve
//!   (`0x5EC790`): the seconds since another car struck this one
//!   (`0x5B5050`'s stamp, the body's `+0x140`) through the points (0, 0),
//!   (0.4, 1), (1, 1) and (2, 0) (`.data 0x802570`, built at `0x77ED60`,
//!   read by `0x576790`), and 0 from 4 s on (`0x7A5650`) or never struck
//!   ([`stability_gain`], [`hit_curve`]). `+0x390` is 0 and `+0x394` 2.5 in
//!   the cars read, so Off has no rear stability but for two seconds after a
//!   hit.
//! - **The yaw torque's clamp** (`0x5A49A0` into the body's `+0x200`,
//!   applied by `0x59C1E0`, which skips a clamp of 0): On the record's
//!   `+0x398`; Off its `+0x39C`, 0 in the cars read and so no clamp, but
//!   20 kN m (`0x7A1A18`) while the yaw turns against a slip past 0.1 rad
//!   (`0x784358`, the slip times the body's yaw under 0) ([`yaw_clamp`]).
//!
//! **The stamp** (`0x5B5050`): a car's body (kind 0, `0x5AEC20`, traffic's
//! too, `0x601110`) in a pair's contact band is stamped (`+0x140`) when the
//! other body is a car, a struck prop's body or a standing prop's proxy
//! (kinds 0 to 2), or a track polygon (kind 3, `0x5AA0B0`) whose flags
//! carry `0x0200` (`+0x60`'s byte `+0x0A` bit 1, `0x592ED0`): every race
//! barrier and group 0's fences, solid walls and lamp posts. When both
//! bodies carry `+0x12` (cars and struck props) and either is special (a
//! reset's ghost or a race over, `0x5AEEA0`), only `+0x13C` is stamped. The
//! port stamps the player against racers, traffic, props and those
//! polygons, and the racers against each other, the player, traffic and
//! those polygons (the port's racers meet no props).

/// On's grip base outside a drift (`0x7FC060`).
pub const ON_GRIP: f32 = 0.85;
/// Off's rear grip by speed (`0x59D490`): its floor (`0x7FC71C`), the speed
/// it starts rising from (`0x7A1EB0`, 30 mph) and its slope a m/s
/// (`0x7850FC`).
pub const REAR_FLOOR: f32 = 0.85;
pub const REAR_SPEED: f32 = 13.410_818;
pub const REAR_SLOPE: f32 = 0.111_85;
/// The handbrake's lane: past this the 0.5 is added (`0x784554`, `0x784260`).
pub const LANE_PAST: f32 = 0.2;
pub const LANE_ADD: f32 = 0.5;
/// Off's slide test for the 0.5: the slip past 0.3 rad (`0x7A1A10`) under
/// 80 mph (`0x7A1A14`); the miles an hour from metres a second (`0x78426C`);
/// no slip under 1 m/s (`0x7A1824`).
pub const SLIDE_SLIP: f32 = 0.3;
pub const SLIDE_MPH: f32 = 80.0;
pub const MPH: f32 = 2.237;
pub const SLIP_SPEED: f32 = 1.0;
/// Off's clamp while the yaw turns against the slip, kN m (`0x7A1A18`), and
/// the slip it needs (`0x784358`).
pub const COUNTER_CLAMP: f32 = 20.0;
pub const COUNTER_SLIP: f32 = 0.1;
/// The hit curve's points (`.data 0x802570`) and its end (`0x7A5650`).
pub const HIT_CURVE: [(f32, f32); 4] = [(0.0, 0.0), (0.4, 1.0), (1.0, 1.0), (2.0, 0.0)];
pub const HIT_WINDOW: f32 = 4.0;

/// A car's Stability Control as its chassis reads it, set by the caller
/// before each step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stability {
    /// The option On (`+0x424` 0). True by default: the port's chassis was
    /// On's until the option was built.
    pub on: bool,
    /// Seconds since another car struck this one (the body's `+0x140`);
    /// infinite when never.
    pub since_hit: f32,
}

impl Default for Stability {
    fn default() -> Self {
        Stability {
            on: true,
            since_hit: f32::INFINITY,
        }
    }
}

impl Stability {
    /// Another car struck it (`0x5B5050`).
    pub fn struck(&mut self) {
        self.since_hit = 0.0;
    }

    /// On by `dt` seconds of the game's clock.
    pub fn advance(&mut self, dt: f32) {
        self.since_hit += dt.max(0.0);
    }
}

/// The grip base (`0x5A4D80`): 0.85 for On outside a drift, else the whole.
pub fn grip_base(on: bool, drift: bool) -> f32 {
    if on && !drift {
        ON_GRIP
    } else {
        1.0
    }
}

/// Off's grip on a rear wheel (`0x59D490`): an unlocked one turning
/// forwards, by the car's `speed` (m/s); 1 for any other wheel and for On.
pub fn rear_grip(on: bool, rear: bool, locked: bool, wheel_speed: f32, speed: f32) -> f32 {
    if on || !rear || locked || wheel_speed < 0.0 {
        return 1.0;
    }
    let rise = ((speed - REAR_SPEED) * REAR_SLOPE).clamp(0.0, 1.0);
    (1.0 - REAR_FLOOR) * rise + REAR_FLOOR
}

/// A rear wheel's handbrake lane (`+0x17C`, `0x5A4D80`) from the `lever`
/// (0 to 1): past 0.2 On adds 0.5, Off only while `slip` (the body's,
/// radians) is past 0.3 and `speed` (m/s) under 80 mph.
pub fn handbrake_lane(on: bool, lever: f32, slip: f32, speed: f32) -> f32 {
    if lever <= LANE_PAST {
        return lever;
    }
    let slip = if speed < SLIP_SPEED { 0.0 } else { slip };
    if on || slip.abs() > SLIDE_SLIP && speed * MPH < SLIDE_MPH {
        lever + LANE_ADD
    } else {
        lever
    }
}

/// `0x576790` over [`HIT_CURVE`]: the ends held, linear between.
pub fn hit_curve(seconds: f32) -> f32 {
    let (first, last) = (HIT_CURVE[0], HIT_CURVE[HIT_CURVE.len() - 1]);
    if seconds <= first.0 {
        return first.1;
    }
    if seconds >= last.0 {
        return last.1;
    }
    HIT_CURVE
        .windows(2)
        .find(|pair| seconds >= pair[0].0 && seconds < pair[1].0)
        .map_or(last.1, |pair| {
            let t = (seconds - pair[0].0) / (pair[1].0 - pair[0].0);
            pair[0].1 + (pair[1].1 - pair[0].1) * t
        })
}

/// The rear stability's gain (`0x5990C0`): `base` the record's `+0x390`,
/// `extra` its `+0x394`; Off scales `extra` by the hit curve, 0 from 4 s on
/// (`0x5EC790`).
pub fn stability_gain(stability: Stability, base: f32, extra: f32) -> f32 {
    if stability.on {
        return base + extra;
    }
    let since = stability.since_hit;
    let curve = if since.is_finite() && since < HIT_WINDOW {
        hit_curve(since)
    } else {
        0.0
    };
    base + extra * curve
}

/// The yaw torque's clamp, kN m (`0x5A49A0`); `None` unclamped (`0x59C1E0`
/// skips a clamp of 0). `on_clamp` and `off_clamp` are the record's `+0x398`
/// and `+0x39C`; `slip` the body's (radians, 0 under 1 m/s of `speed`) and
/// `yaw_rate` its turn.
pub fn yaw_clamp(
    on: bool,
    on_clamp: f32,
    off_clamp: f32,
    slip: f32,
    yaw_rate: f32,
    speed: f32,
) -> Option<f32> {
    let clamp = if on {
        on_clamp
    } else if off_clamp == 0.0 {
        let slip = if speed < SLIP_SPEED { 0.0 } else { slip };
        if slip * yaw_rate < 0.0 && slip.abs() > COUNTER_SLIP {
            COUNTER_CLAMP
        } else {
            0.0
        }
    } else {
        off_clamp
    };
    (clamp != 0.0).then_some(clamp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_takes_the_085_outside_a_drift_and_off_none() {
        assert_eq!(grip_base(true, false), 0.85);
        assert_eq!(grip_base(true, true), 1.0);
        assert_eq!(grip_base(false, false), 1.0);
        assert_eq!(grip_base(false, true), 1.0);
    }

    #[test]
    fn offs_rear_grip_rises_from_30_to_50_mph() {
        assert_eq!(rear_grip(true, true, false, 10.0, 5.0), 1.0);
        assert_eq!(rear_grip(false, false, false, 10.0, 5.0), 1.0);
        assert_eq!(rear_grip(false, true, true, 10.0, 5.0), 1.0);
        assert_eq!(rear_grip(false, true, false, -1.0, 5.0), 1.0);
        assert_eq!(rear_grip(false, true, false, 0.0, 5.0), 0.85);
        assert_eq!(rear_grip(false, true, false, 10.0, REAR_SPEED), 0.85);
        let halfway = REAR_SPEED + 0.5 / REAR_SLOPE;
        assert!((rear_grip(false, true, false, 10.0, halfway) - 0.925).abs() < 1.0e-5);
        assert_eq!(rear_grip(false, true, false, 10.0, 22.36), 1.0);
        assert_eq!(rear_grip(false, true, false, 10.0, 60.0), 1.0);
    }

    #[test]
    fn the_handbrakes_half_comes_with_on_or_a_slow_slide() {
        assert_eq!(handbrake_lane(true, 0.1, 0.0, 20.0), 0.1);
        assert_eq!(handbrake_lane(true, 1.0, 0.0, 20.0), 1.5);
        assert_eq!(handbrake_lane(false, 1.0, 0.0, 20.0), 1.0);
        assert_eq!(handbrake_lane(false, 1.0, 0.31, 20.0), 1.5);
        assert_eq!(handbrake_lane(false, 1.0, -0.31, 20.0), 1.5);
        // 80 mph is about 35.8 m/s.
        assert_eq!(handbrake_lane(false, 1.0, 0.5, 36.0), 1.0);
        // No slip under 1 m/s.
        assert_eq!(handbrake_lane(false, 1.0, 0.5, 0.5), 1.0);
    }

    #[test]
    fn the_hit_curve_rises_holds_and_falls() {
        assert_eq!(hit_curve(0.0), 0.0);
        assert!((hit_curve(0.2) - 0.5).abs() < 1.0e-6);
        assert_eq!(hit_curve(0.4), 1.0);
        assert_eq!(hit_curve(0.7), 1.0);
        assert!((hit_curve(1.5) - 0.5).abs() < 1.0e-6);
        assert_eq!(hit_curve(2.0), 0.0);
        assert_eq!(hit_curve(3.0), 0.0);
    }

    #[test]
    fn offs_gain_is_the_hit_curves() {
        let on = Stability::default();
        assert_eq!(stability_gain(on, 0.0, 2.5), 2.5);
        let mut off = Stability {
            on: false,
            ..Stability::default()
        };
        assert_eq!(stability_gain(off, 0.0, 2.5), 0.0);
        off.struck();
        assert_eq!(stability_gain(off, 0.0, 2.5), 0.0);
        off.advance(0.6);
        assert_eq!(stability_gain(off, 0.0, 2.5), 2.5);
        off.advance(1.6);
        assert_eq!(stability_gain(off, 0.0, 2.5), 0.0);
        assert_eq!(stability_gain(off, 0.5, 2.5), 0.5);
    }

    #[test]
    fn off_clamps_the_yaw_only_against_a_slide() {
        assert_eq!(yaw_clamp(true, 17.0, 0.0, 0.5, -1.0, 20.0), Some(17.0));
        assert_eq!(yaw_clamp(false, 17.0, 0.0, 0.5, 1.0, 20.0), None);
        assert_eq!(yaw_clamp(false, 17.0, 0.0, 0.5, -1.0, 20.0), Some(20.0));
        assert_eq!(yaw_clamp(false, 17.0, 0.0, -0.5, 1.0, 20.0), Some(20.0));
        assert_eq!(yaw_clamp(false, 17.0, 0.0, 0.05, -1.0, 20.0), None);
        assert_eq!(yaw_clamp(false, 17.0, 0.0, 0.5, -1.0, 0.5), None);
        assert_eq!(yaw_clamp(false, 17.0, 9.0, 0.5, 1.0, 20.0), Some(9.0));
        assert_eq!(yaw_clamp(true, 0.0, 0.0, 0.5, -1.0, 20.0), None);
    }
}
