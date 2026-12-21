//! The aerodynamics NFSU2 ships per car, and the force the retail game
//! computes from them every step.
//!
//! The runtime had none: an invented drag of `0.42 * v^2` and no downforce at
//! all, so on a climb at 90 to 110 km/h the car left the road at every crest
//! and came back down on one wheel at the bump stop, which relaunched it.
//! Run 0038's report called it the uneven road juggling the car, and it was
//! the one complaint left in an otherwise good run.
//!
//! `Aerodynamics::Update` is `0x59E620` in `SPEED2.EXE`. The car
//! constructor gives the object a pointer to `CarTypeInfo + 0x370` (the
//! performance block `P = CarTypeInfo + 0x110`, plus `0x260`) and the car's
//! `CRigid`. Each step it reads:
//!
//! | Lane | Offset | What the code does with it |
//! |---|---|---|
//! | 0 | `+0x00` | drag: `-(2 - throttle) * lane0 * surface * |v| * v` |
//! | 1 | `+0x04` | front downforce: `lane1 * f * g * |v|` at 1 m ahead |
//! | 2 | `+0x08` | rear downforce: `lane2 * f * g * |v|` at 1 m behind |
//!
//! in the engine's units, which are tonnes and kilonewtons (the rigid body's
//! mass comes straight from the car record, 1.22 for the 240SX, and gravity
//! is `mass * 9.8` at `CRigid + 0x160`; the suspension rates are kN/m for the
//! same reason). So the 240SX, `0.0004 / 0.1450 / 0.1540`, is pushed down with
//! 9.3 kN at 112 km/h, three quarters of its own weight, and more than its
//! weight again at 200.
//!
//! - `f` is how well the car points where it is going: the cosine between its
//!   velocity and its nose, clamped at zero, squared, and never below 0.4
//!   (`0x7A1E4C`). Sliding sideways keeps two fifths of it.
//! - `g` is 1 with two or more wheels on the ground (`0x784D28` = 0.25 a
//!   wheel, compared against 0.5), and otherwise how upright the car is, the
//!   vertical of its up axis at `CRigid + 0x58`, clamped at zero.
//! - With no wheel down the two lanes are summed and split 0.4 front and
//!   0.41 rear (`0x7A1E4C`, `0x7A1F18`), so a car in the air is still pushed
//!   back down.
//! - Both forces act along the car's own down axis, at `(+1, 0, 0)` and
//!   `(-1, 0, 0)` in its frame (`0x7FC860`, `0x7FC870`).
//! - Drag's `surface` is the average of `0x800F10 + surface * 0x98` over the
//!   wheels in contact, 1.0 on every road surface in the table (only surface
//!   15 differs, at 5.0), and 1.0 with none.
//! - Drag's factor is `1 + (0x7FBED0 - 1) * (1 - throttle)` with `0x7FBED0`
//!   2.0: once the drag lane on the gas, twice off it. The throttle is the
//!   one `0x5ABBF0` writes into the aero object every frame out of the car's
//!   input at `+0x20C`: zero at or below 0.15 (`0x7844F0`), and raised to 0.5
//!   when it is below that in a forward gear under 3,000 rpm (`0x7A1D28` is
//!   `60 / 2pi`, `0x78759C` 3000). See [`drag_throttle`].
//!
//! The `.data` constants exist only in the executable: compiled constants,
//! decoded offline and committed.
//! The three lanes are the car's own data, out of `GLOBALB.BUN`.

/// One car's aerodynamic lanes, in the engine's kilonewton units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AeroSpec {
    /// Lane 0: drag, kN per (m/s)^2 before the factor of two.
    pub drag: f32,
    /// Lane 1: front downforce, kN per m/s.
    pub front: f32,
    /// Lane 2: rear downforce, kN per m/s.
    pub rear: f32,
    /// Lane 3 (`+0x37C`): the share of the front and rear lanes' force that
    /// the suspension's preload carries (`0x5AB990`, research note O1a): 0.01
    /// on the Sentra, none on the 240SX; the body kits' aero raises it
    /// (`car_upgrades`).
    pub preload: f32,
}

/// Where the lanes sit in a `CarTypeInfo` record.
const AERO_AT: usize = 0x370;

/// `0x7FBED0`: the drag multiplier off the throttle.
const DRAG_FACTOR: f32 = 2.0;
/// `0x7844F0`: a throttle at or below this counts as none.
const THROTTLE_DEAD: f32 = 0.15;
/// `0x78759C`: under this engine speed a light throttle counts as half.
const THROTTLE_FLOOR_RPM: f32 = 3000.0;
/// `0x784260`: that half.
const THROTTLE_FLOOR: f32 = 0.5;
/// `0x7A1E4C`: the floor on the alignment factor, and the front share of the
/// summed lanes in the air.
const ALIGNMENT_FLOOR: f32 = 0.4;
const AIRBORNE_FRONT: f32 = 0.4;
/// `0x7A1F18`: the rear share of the summed lanes in the air.
const AIRBORNE_REAR: f32 = 0.41;
/// `0x784D28`: each wheel in contact counts this much...
const WHEEL_SHARE: f32 = 0.25;
/// `0x784260`: ...and this much makes the car "on the ground".
const ON_THE_GROUND: f32 = 0.5;
/// `0x7FC860`/`0x7FC870`: the two downforces act this far ahead of and behind
/// the centre of mass, metres.
pub const DOWNFORCE_ARM: f32 = 1.0;

fn le_f32(bytes: &[u8], at: usize) -> Option<f32> {
    bytes
        .get(at..at + 4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// A car's lanes out of `GLOBALB.BUN`, or `None` if the record is missing or
/// the numbers are not a car's.
pub fn find_car(globalb: &[u8], car_name: &str) -> Option<AeroSpec> {
    let record = crate::car_suspension::find_record(globalb, car_name)?;
    let spec = AeroSpec {
        drag: le_f32(globalb, record + AERO_AT)?,
        front: le_f32(globalb, record + AERO_AT + 4)?,
        rear: le_f32(globalb, record + AERO_AT + 8)?,
        preload: le_f32(globalb, record + AERO_AT + 12)?,
    };
    [spec.drag, spec.front, spec.rear, spec.preload]
        .iter()
        .all(|value| value.is_finite() && (0.0..1.0).contains(value))
        .then_some(spec)
}

/// The throttle the drag sees, as `0x5ABBF0` shapes it.
pub fn drag_throttle(throttle: f32, forward_gear: bool, engine_rpm: f32) -> f32 {
    let throttle = throttle.clamp(0.0, 1.0);
    if throttle <= THROTTLE_DEAD {
        0.0
    } else if throttle < THROTTLE_FLOOR && forward_gear && engine_rpm < THROTTLE_FLOOR_RPM {
        THROTTLE_FLOOR
    } else {
        throttle
    }
}

/// The forces of one step, in kN.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AeroForce {
    /// Against the velocity, per m/s of it: the drag force is this times `v`.
    pub drag_per_speed: f32,
    /// Down the car's own vertical, 1 m ahead of the centre of mass.
    pub front: f32,
    /// Down the car's own vertical, 1 m behind it.
    pub rear: f32,
}

/// `Aerodynamics::Update`. `speed` is the length of the velocity in m/s,
/// `alignment` the cosine between the velocity and the car's nose, `up` the
/// vertical component of the car's up axis, `wheels_down` how many wheels
/// are in contact and `throttle` the one [`drag_throttle`] gives. In a drift
/// race (`drift`) the alignment counts to its fourth power with no floor,
/// so a car sliding sideways loses its downforce (`0x59E620`, on the drift
/// test and not the drag's).
pub fn forces(
    spec: AeroSpec,
    speed: f32,
    alignment: f32,
    up: f32,
    wheels_down: usize,
    throttle: f32,
    drift: bool,
) -> AeroForce {
    let contact = wheels_down as f32 * WHEEL_SHARE;
    let grounded = if contact >= ON_THE_GROUND {
        1.0
    } else {
        up.max(0.0)
    };
    let aligned = alignment.max(0.0);
    let aligned = if drift {
        aligned.powi(4)
    } else {
        (aligned * aligned).max(ALIGNMENT_FLOOR)
    };
    let (front, rear) = if contact == 0.0 {
        let total = (spec.front + spec.rear) * aligned * grounded * speed;
        (AIRBORNE_FRONT * total, AIRBORNE_REAR * total)
    } else {
        (
            aligned * spec.front * grounded * speed,
            aligned * spec.rear * grounded * speed,
        )
    };
    AeroForce {
        drag_per_speed: (1.0 + (DRAG_FACTOR - 1.0) * (1.0 - throttle.clamp(0.0, 1.0)))
            * spec.drag
            * speed,
        front,
        rear,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 240SX as `GLOBALB.BUN` stores it.
    const S14: AeroSpec = AeroSpec {
        drag: 0.0004,
        front: 0.1450,
        rear: 0.1540,
        preload: 0.0,
    };

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1.0e-4
    }

    /// Three quarters of its own weight at 112 km/h, on four wheels.
    #[test]
    fn the_240sx_is_pushed_down_hard_at_speed() {
        let v = 112.0 / 3.6;
        let force = forces(S14, v, 1.0, 1.0, 4, 1.0, false);
        assert!(close(force.front, 0.1450 * v), "{force:?}");
        assert!(close(force.rear, 0.1540 * v), "{force:?}");
        let weight = 1.22 * 9.8;
        let share = (force.front + force.rear) / weight;
        assert!(
            (0.7..0.85).contains(&share),
            "downforce {share} of the weight"
        );
    }

    /// Standing still, nothing.
    #[test]
    fn a_car_at_rest_feels_no_air() {
        assert_eq!(
            forces(S14, 0.0, 1.0, 1.0, 4, 0.0, false),
            AeroForce::default()
        );
    }

    /// Sideways keeps the floor, two fifths.
    #[test]
    fn a_sliding_car_keeps_two_fifths() {
        let straight = forces(S14, 30.0, 1.0, 1.0, 4, 1.0, false);
        let sideways = forces(S14, 30.0, 0.0, 1.0, 4, 1.0, false);
        assert!(close(sideways.front, straight.front * ALIGNMENT_FLOOR));
        let backwards = forces(S14, 30.0, -1.0, 1.0, 4, 1.0, false);
        assert_eq!(backwards, sideways);
    }

    /// In a drift the alignment counts to its fourth power with no floor: at
    /// 30 degrees of slide 0.5625 of the downforce where free roam keeps
    /// 0.75, sideways none.
    #[test]
    fn a_drift_loses_its_downforce_sideways() {
        let straight = forces(S14, 30.0, 1.0, 1.0, 4, 1.0, true);
        assert_eq!(straight, forces(S14, 30.0, 1.0, 1.0, 4, 1.0, false));
        let cos = 30f32.to_radians().cos();
        let slide = forces(S14, 30.0, cos, 1.0, 4, 1.0, true);
        assert!(close(slide.rear, straight.rear * 0.5625));
        let free_roam = forces(S14, 30.0, cos, 1.0, 4, 1.0, false);
        assert!(close(free_roam.rear, straight.rear * 0.75));
        assert_eq!(forces(S14, 30.0, 0.0, 1.0, 4, 1.0, true).rear, 0.0);
    }

    /// On one wheel the car's own tilt scales it; on two it does not.
    #[test]
    fn one_wheel_down_follows_the_tilt() {
        let tilted_one = forces(S14, 30.0, 1.0, 0.5, 1, 1.0, false);
        let tilted_two = forces(S14, 30.0, 1.0, 0.5, 2, 1.0, false);
        assert!(close(tilted_one.front * 2.0, tilted_two.front));
        let upside_down = forces(S14, 30.0, 1.0, -1.0, 1, 1.0, false);
        assert_eq!(upside_down.front, 0.0);
    }

    /// In the air the lanes are summed and split 0.4 / 0.41.
    #[test]
    fn in_the_air_it_still_pushes_the_car_down() {
        let flying = forces(S14, 30.0, 1.0, 1.0, 0, 1.0, false);
        let total = (0.1450 + 0.1540) * 30.0;
        assert!(close(flying.front, 0.4 * total));
        assert!(close(flying.rear, 0.41 * total));
    }

    /// Drag is lane 0 times the speed per unit of velocity on the gas, and
    /// twice that off it.
    #[test]
    fn drag_doubles_off_the_throttle() {
        let on = forces(S14, 31.0, 1.0, 1.0, 4, 1.0, false).drag_per_speed * 31.0 * 1000.0;
        let off = forces(S14, 31.0, 1.0, 1.0, 4, 0.0, false).drag_per_speed * 31.0 * 1000.0;
        assert!((on - 384.4).abs() < 1.0, "{on}");
        assert!((off - 768.8).abs() < 1.0, "{off}");
    }

    #[test]
    fn a_light_throttle_is_shaped_as_the_original_shapes_it() {
        assert_eq!(drag_throttle(0.10, true, 5000.0), 0.0);
        assert_eq!(drag_throttle(0.30, true, 2500.0), 0.5);
        assert_eq!(drag_throttle(0.30, true, 5000.0), 0.30);
        assert_eq!(drag_throttle(0.30, false, 2500.0), 0.30);
        assert_eq!(drag_throttle(1.00, true, 2500.0), 1.0);
    }
}
