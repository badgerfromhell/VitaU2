//! The suspension parameters NFSU2 ships per car, and the force the retail
//! game computes from them.
//!
//! Every previous version of this runtime guessed here. The spring and damper
//! it used came from `gizmo-nfs`, which reads `+0x1EC` and `+0x1F0` under a
//! struct named `Unproven`, and only their front/rear ratio survived into the
//! solver - overall stiffness was a hand-chosen constant. Reading the retail
//! code settles it, and settles it against that reading: `+0x1E0`/`+0x200` is
//! the **tyre** block, handed to `Wheel::Init` as its second argument, and its
//! lanes 3 and 4 are grip multipliers on two columns of the per-surface
//! friction table. The suspension is a different block entirely.
//!
//! In `SPEED2.EXE`, the car-physics constructor at VA `0x5B5D00`
//! allocates four `Suspension` objects and hands each one a pointer to
//! `P + 0x170 + axle * 0x20`, where `P = CarTypeInfo + 0x110` - so the block is
//! `CarTypeInfo + 0x280` for the front axle and `+0x2A0` for the rear. `P`
//! itself is proven at the chunk handler VA `0x636BE0`, which matches chunk id
//! `0x34600`, stores `align16(chunk + 8)` as the table base, and walks it in
//! `0x890` strides.
//!
//! `Suspension::Update` at VA `0x5A8790` then reads the lanes like this:
//!
//! | Lane | Offset | What the code does with it |
//! |---|---|---|
//! | 0 | `+0x00` | `fmul` against `max(x, 0)`, then `fadd 1.0` - a progressive rate |
//! | 1 | `+0x04` | multiplies that factor, then the displacement - the linear rate |
//! | 2 | `+0x08` | damper used when the suspension velocity is positive |
//! | 3 | `+0x0C` | damper used when it is negative - the asymmetry is real |
//! | 4 | `+0x10` | multiplies this corner's compression minus its partner's - anti-roll |
//! | 5 | `+0x14` | upper travel clamp; hitting it sets the in-contact flag |
//! | 6 | `+0x18` | lower travel clamp; hitting it clears the flag |
//!
//! Two details from the same function matter as much as the lanes. The damper
//! is selected by the sign of the **velocity**, not of the displacement, and
//! that velocity is `(x - x_previous) / dt` rather than integrated state. And
//! the corner force is clamped at zero: a suspension pushes, never pulls.

/// One axle's suspension parameters, as the file stores them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxleSuspension {
    /// Lane 0. Progressive term: the rate rises with compression.
    pub progressive: f32,
    /// Lane 1. Linear rate.
    pub rate: f32,
    /// Lane 2. Damping while the suspension is extending.
    pub damper_positive: f32,
    /// Lane 3. Damping while it is compressing.
    pub damper_negative: f32,
    /// Lane 4. Anti-roll bar, against the partner corner's compression.
    pub anti_roll: f32,
    /// Lane 5. Upper travel clamp, in metres.
    pub travel_max: f32,
    /// Lane 6. Lower travel clamp, in metres. Negative.
    pub travel_min: f32,
}

/// The chunk that holds the car table.
const CHUNK_CAR_TYPE_INFO: u32 = 0x0003_4600;
/// Bytes per `CarTypeInfo` record.
pub const RECORD_STRIDE: usize = 0x890;
/// Where the physics sub-object begins inside a record.
const PERFORMANCE_AT: usize = 0x110;
/// The suspension block, relative to the performance sub-object.
const SUSPENSION_AT: usize = 0x170;
/// Bytes per axle block.
const AXLE_STRIDE: usize = 0x20;
/// A record's name field.
const NAME_AT: usize = 0x00;
const NAME_MAX: usize = 0x20;

fn le_f32(bytes: &[u8], at: usize) -> Option<f32> {
    bytes
        .get(at..at + 4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn le_u32(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Finds the `0x34600` payload and returns the base of record 0.
///
/// The retail loader aligns the payload to 16 bytes past the chunk header, so
/// this does the same rather than assuming `header + 8`.
/// Where the `0x00034600` table starts. Public because the gearbox reader in
/// [`crate::car_driveline`] needs the same record, and one locator with one
/// set of tests is better than two that can drift.
pub fn car_table_base(globalb: &[u8]) -> Option<usize> {
    let mut at = 0usize;
    while at + 8 <= globalb.len() {
        let id = le_u32(globalb, at)?;
        let size = le_u32(globalb, at + 4)? as usize;
        let next = at.checked_add(8)?.checked_add(size)?;
        if id == CHUNK_CAR_TYPE_INFO {
            return Some((at + 0x17) & !0xF);
        }
        if next <= at || next > globalb.len() {
            return None;
        }
        at = next;
    }
    None
}

/// The table's start and how many whole records its chunk holds (46 in
/// the shipped data).
pub fn car_table(globalb: &[u8]) -> Option<(usize, usize)> {
    let mut at = 0usize;
    while at + 8 <= globalb.len() {
        let id = le_u32(globalb, at)?;
        let size = le_u32(globalb, at + 4)? as usize;
        let next = at.checked_add(8)?.checked_add(size)?;
        if id == CHUNK_CAR_TYPE_INFO {
            let base = (at + 0x17) & !0xF;
            return Some((base, next.checked_sub(base)? / RECORD_STRIDE));
        }
        if next <= at || next > globalb.len() {
            return None;
        }
        at = next;
    }
    None
}

/// Reads one axle's block out of a record.
fn axle_at(globalb: &[u8], record: usize, axle: usize) -> Option<AxleSuspension> {
    let block = record + PERFORMANCE_AT + SUSPENSION_AT + axle * AXLE_STRIDE;
    Some(AxleSuspension {
        progressive: le_f32(globalb, block)?,
        rate: le_f32(globalb, block + 0x04)?,
        damper_positive: le_f32(globalb, block + 0x08)?,
        damper_negative: le_f32(globalb, block + 0x0C)?,
        anti_roll: le_f32(globalb, block + 0x10)?,
        travel_max: le_f32(globalb, block + 0x14)?,
        travel_min: le_f32(globalb, block + 0x18)?,
    })
}

/// The byte offset of one car's `CarTypeInfo` record, by collection name.
pub fn find_record(globalb: &[u8], car_name: &str) -> Option<usize> {
    let base = car_table_base(globalb)?;
    for index in 0..64 {
        let record = base.checked_add(index * RECORD_STRIDE)?;
        let name = globalb.get(record + NAME_AT..record + NAME_AT + NAME_MAX)?;
        let end = name.iter().position(|byte| *byte == 0).unwrap_or(NAME_MAX);
        if name[..end].eq_ignore_ascii_case(car_name.as_bytes()) {
            return Some(record);
        }
    }
    None
}

/// The drag HUD's needle ends on one screen, degrees: the record's
/// `+0x7FC` and `+0x800`, which `0x4AB210` reads through the car's
/// `+0x0C` (`+0x7F4` and `+0x7F8` are split screen's). -43 and 43 on every
/// car in this install.
pub fn drag_needle_ends(globalb: &[u8], record: usize) -> Option<(f32, f32)> {
    Some((
        le_f32(globalb, record + 0x7FC)?,
        le_f32(globalb, record + 0x800)?,
    ))
}

/// One axle's tyre block, `0x20` bytes at record `+0x1E0` and `+0x200`.
///
/// `Wheel::Init`'s second argument. Read across all 46 records rather than out
/// of the code: five live lanes and three of padding, and the two that matter
/// are the multipliers on the per-surface friction table's columns `+0x04`
/// and `+0x08`.
///
/// Until v45 this runtime used `[1.12 * 1.55, 1.12 * 1.55 * 1.35]` for grip,
/// a hand-tuned browser preset. Its front figure lands within 2% of the file
/// by accident; its rear runs the rear axle at **1.35x the front** where the
/// 240SX record says **0.98x**, so the rear carried about 40% more grip than
/// the car ships with, in exactly the direction that stops it rotating.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxleTyre {
    /// `+0x00`. 12.0 on every one of the 46 records, so a slip-curve shape
    /// constant rather than a car property. Carried because the curve it
    /// parameterises is not decoded and this is the only handle on it.
    pub shape: f32,
    /// `+0x08`, the multiplier on the slip-curve output. 1.0 on 45 records;
    /// `BUS` alone has 2.0.
    pub output_scale: f32,
    /// `+0x0C`, the multiplier on surface-friction column `+0x04`. The
    /// primary grip: 1.425 for `PEUGOT` up to 3.000 for `BUS`.
    pub grip: f32,
    /// `+0x10`, the multiplier on surface-friction column `+0x08`: the
    /// **sliding** grip. `0x5A8280` gives a sliding tyre `mu_s N` along its
    /// slip, `mu_s = surface[+0x08] * this * the free-roam base`, where
    /// `grip` is the friction circle's radius (`0x59D600`); read 2026-09-26,
    /// `tools/research-run43/PHYSICS.md` section 3. Runs 0.68 to 0.94 of
    /// `grip` across all 92 axles, mean 0.846. Named `lateral_grip` until
    /// then, which it is not.
    pub sliding_grip: f32,
}

/// Where each axle's tyre block sits inside the record.
const TYRE_FRONT: usize = 0x1E0;
const TYRE_REAR: usize = 0x200;

/// Both axles' tyre blocks, front then rear.
///
/// `None` when the chunk, the car or the bytes are not there, so a caller
/// keeps whatever it was using rather than driving a car with no grip.
pub fn find_tyres(globalb: &[u8], car_name: &str) -> Option<[AxleTyre; 2]> {
    let record = find_record(globalb, car_name)?;
    let axle = |base: usize| -> Option<AxleTyre> {
        let at = record.checked_add(base)?;
        let tyre = AxleTyre {
            shape: le_f32(globalb, at)?,
            output_scale: le_f32(globalb, at + 0x08)?,
            grip: le_f32(globalb, at + 0x0C)?,
            sliding_grip: le_f32(globalb, at + 0x10)?,
        };
        // A record with no grip is a record this has misread, and driving on
        // it would be worse than keeping the caller's own numbers.
        (tyre.grip.is_finite() && tyre.grip > 0.0 && tyre.sliding_grip.is_finite()).then_some(tyre)
    };
    Some([axle(TYRE_FRONT)?, axle(TYRE_REAR)?])
}

/// A car's index in the `CarTypeInfo` table, which is the same index the
/// stock-paint table in `car_materials` is keyed by. The 240SX is 3.
pub fn car_index(globalb: &[u8], car_name: &str) -> Option<u32> {
    let base = car_table_base(globalb)?;
    let record = find_record(globalb, car_name)?;
    u32::try_from(record.checked_sub(base)? / RECORD_STRIDE).ok()
}

/// The records at the head of the table that are cars a player drives. The
/// engine-sound switch `0x459240` has a case for exactly these 31, and the
/// fifteen after them are traffic (`TAXI` onwards), which it sends to its
/// default. `tools/research-map-cars-shops/cars.py` lists all 46.
pub const PLAYER_CAR_RECORDS: usize = 31;

/// The player cars' collection names with their table index, in table
/// order. Two of them, `PEUGOT106` and `CORSA`, ship no `CARS` folder; the
/// caller checks for one.
pub fn player_car_names(globalb: &[u8]) -> Vec<(u32, String)> {
    let Some(base) = car_table_base(globalb) else {
        return Vec::new();
    };
    (0..PLAYER_CAR_RECORDS)
        .map_while(|index| {
            let record = base.checked_add(index * RECORD_STRIDE)?;
            let name = globalb.get(record + NAME_AT..record + NAME_AT + NAME_MAX)?;
            let end = name.iter().position(|byte| *byte == 0).unwrap_or(NAME_MAX);
            Some((
                index as u32,
                String::from_utf8_lossy(&name[..end]).into_owned(),
            ))
        })
        .filter(|(_, name)| !name.is_empty())
        .collect()
}

/// The front and rear suspension of one car, by collection name.
///
/// `None` when the chunk, the car or the bytes are not there; the caller keeps
/// whatever it was using rather than driving a car with no springs.
pub fn find_car(globalb: &[u8], car_name: &str) -> Option<[AxleSuspension; 2]> {
    let base = car_table_base(globalb)?;
    for index in 0..64 {
        let record = base.checked_add(index * RECORD_STRIDE)?;
        let name = globalb.get(record + NAME_AT..record + NAME_AT + NAME_MAX)?;
        let end = name.iter().position(|byte| *byte == 0).unwrap_or(NAME_MAX);
        if !name[..end].eq_ignore_ascii_case(car_name.as_bytes()) {
            continue;
        }
        return Some([axle_at(globalb, record, 0)?, axle_at(globalb, record, 1)?]);
    }
    None
}

/// The force one corner pushes with, as `Suspension::Update` computes it.
///
/// `compression` is positive into bump. `velocity` is the rate of change of
/// that compression, and its SIGN picks the damper - the retail code branches
/// on the velocity, not on the displacement, which is what makes a car settle
/// differently from how it dives. `partner_compression` is the other end of
/// the same axle, for the anti-roll bar.
///
/// Returns zero outside the travel clamps in extension and never returns a
/// negative force: a spring pushes, and a wheel off the ground pushes nothing.
pub fn corner_force(
    axle: AxleSuspension,
    compression: f32,
    velocity: f32,
    partner_compression: f32,
) -> f32 {
    corner_force_preloaded(axle, compression, velocity, partner_compression, 0.0)
}

/// [`corner_force`] with the corner's static preload, kN, which
/// `Suspension::Update` adds to the spring (`+0x88`): `0x5AB990` sets it each
/// frame through `0x59E0C0` to the corner's share of the car's weight, with
/// the downforce, so the springs carry the car at `x = 0`, the pose the car
/// is modelled in, and work about it at their linear rate. `compression` is
/// that `x`: the wheel's offset from its modelled height, positive into
/// bump, and it may be negative down to `travel_min`.
///
/// Read in full at `0x5A8790`: `x` clamped to the travel, the contact flag
/// cleared only below `travel_min`, `v = (x - x_prev) / dt`, and
/// `max(0, (max(x, 0) lane0 + 1) lane1 x + lane(2 or 3) v + preload +
/// (x - partner x) lane4)`, lane 3 when `v <= 0`.
pub fn corner_force_preloaded(
    axle: AxleSuspension,
    compression: f32,
    velocity: f32,
    partner_compression: f32,
    preload: f32,
) -> f32 {
    if compression <= axle.travel_min {
        return 0.0;
    }
    let travel = compression.min(axle.travel_max);
    // Lane 0 raises the rate with compression, and only in bump: the retail
    // code takes max(x, 0) before multiplying.
    let progressive = 1.0 + axle.progressive * travel.max(0.0);
    let spring = progressive * axle.rate * travel;
    let damper = if velocity > 0.0 {
        axle.damper_positive
    } else {
        axle.damper_negative
    } * velocity;
    // Both corners' travel is clamped before the force pass in the retail
    // code, so the anti-roll bar sees two clamped values and never a raw one.
    let partner = partner_compression.clamp(axle.travel_min, axle.travel_max);
    let anti_roll = axle.anti_roll * (travel - partner);
    (spring + damper + preload + anti_roll).max(0.0)
}

/// The spring's force at the end of bump, kN, with the preload: the most
/// the retail code's clamped `x` can give it.
pub fn full_bump_force(axle: AxleSuspension, preload: f32) -> f32 {
    let travel = axle.travel_max.max(0.0);
    (1.0 + axle.progressive * travel) * axle.rate * travel + preload
}

// ------------------------------------------------- the original's body (O1)

/// `0x7FBEF0`: gravity in the normal movement modes (`0x5A4B09`).
pub const GRAVITY: f32 = 9.8;
/// `0x7843EC`: at or under this step the travel's rate is kept.
pub const RATE_STEP_MIN: f32 = 1.0e-4;
/// `0x7A1B30`: the full-bump impulse's share of mass times closing speed
/// (`0x59E1A0`).
pub const BUMP_IMPULSE: f32 = 0.225;
/// `0x78435C`: the wheel query's least `dot(up, normal)`; under it there is
/// no ground (`0x59D250`).
pub const UPRIGHT_MIN: f32 = 0.001;
/// `0x7A1AE4`: the most angular impulse one application gives, t m^2/s
/// (`0x59BC60`).
pub const ANGULAR_IMPULSE_CAP: f32 = 10.0;
/// `0x7A1B1C`: the most spin, rad/s (`0x59C5F0`).
pub const SPIN_CAP: f32 = 250.0;

/// `0x7A1ADC`: `0x59BB00` holds each force's moment about the centre of
/// gravity to 100 kN m (newton metres here).
pub const WHEEL_TORQUE_CAP: f32 = 100_000.0;

/// The share of a wheel's moment `turn` (its three parts, newton metres) the
/// body takes: all of it up to the cap.
pub fn moment_share(turn: [f32; 3]) -> f32 {
    let size = turn.iter().map(|part| part * part).sum::<f32>().sqrt();
    if size > WHEEL_TORQUE_CAP {
        WHEEL_TORQUE_CAP / size
    } else {
        1.0
    }
}

/// The car's rigid body and its wheels as its record ships them: the
/// `CRigid` handed `record + 0x110` (research note O1, `tools/research-open/
/// OPEN.md`; `o1_compare_spec.json`'s cars).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RigidSpec {
    /// `+0x110`: the centre of gravity in the model's frame, metres.
    pub cog: [f32; 3],
    /// `+0x220`: the mass, tonnes.
    pub mass: f32,
    /// `+0x230`: the inertia tensor's diagonal about the car's x (roll), y
    /// (pitch) and z (yaw), tonne square metres.
    pub inertia: [f32; 3],
    /// `+0x270`: the yaw inertia's factor on the ground.
    pub grounded_yaw: f32,
    /// `+0x120 + 0x30 i`: each wheel's centre in the model's frame, front
    /// left, front right, rear right, rear left.
    pub wheels: [[f32; 3]; 4],
}

/// What a landing's sound holds the four wheels' travel against
/// (`0x47EF67`): the record at `+0x184` and on by an axle block a wheel, so
/// the front axle's top travel, the rear's, then the next block's (4 cm, 5
/// on the Supra) and the front tyre's load scale (about 1), the original's
/// own reading.
pub fn landing_spans(globalb: &[u8], car_name: &str) -> Option<[f32; 4]> {
    let record = find_record(globalb, car_name)?;
    let mut spans = [0.0; 4];
    for (wheel, span) in spans.iter_mut().enumerate() {
        *span = le_f32(globalb, record + 0x184 + 0x20 * wheel)?;
    }
    spans.iter().all(|&span| span > 0.0).then_some(spans)
}

/// One car's rigid body out of `GLOBALB.BUN` (the upgraded record when the
/// caller hands that bundle), or `None` when the numbers are not a car's.
pub fn find_rigid(globalb: &[u8], car_name: &str) -> Option<RigidSpec> {
    let record = find_record(globalb, car_name)?;
    let at = |offset: usize| le_f32(globalb, record + offset);
    let wheel = |index: usize| -> Option<[f32; 3]> {
        let base = 0x120 + 0x30 * index;
        Some([at(base)?, at(base + 4)?, at(base + 8)?])
    };
    let spec = RigidSpec {
        cog: [at(0x110)?, at(0x114)?, at(0x118)?],
        mass: at(0x220)?,
        inertia: [at(0x230)?, at(0x244)?, at(0x258)?],
        grounded_yaw: at(0x270)?,
        wheels: [wheel(0)?, wheel(1)?, wheel(2)?, wheel(3)?],
    };
    let sane = (0.3..20.0).contains(&spec.mass)
        && spec
            .inertia
            .iter()
            .all(|value| (0.01..100.0).contains(value))
        && spec.cog.iter().all(|value| value.abs() < 5.0)
        && spec.wheels[0][0] > spec.wheels[2][0];
    sane.then_some(spec)
}

/// `0x5AB9B3..0x5ABAA3`: each corner's preload, kN, front left, front right,
/// rear right, rear left. The car's weight at 9.8 and the aero lanes'
/// (`front + rear`) share of its forward speed by the record's `+0x37C`,
/// split about the centre of gravity's x (`0x7FC06C` is 1): the rear
/// corners take `q = (front.x - cog.x) / 2 (front.x - rear.x)` each, the
/// front ones `0.5 - q`. `forward_speed` is the one the last frame left
/// (`+0x42C`), negative counting as none.
pub fn corner_preloads(
    rigid: &RigidSpec,
    aero_sum: f32,
    aero_preload: f32,
    forward_speed: f32,
) -> [f32; 4] {
    let c = rigid.cog[0];
    let (front, rear) = (rigid.wheels[0][0], rigid.wheels[2][0]);
    let q = 0.5 * (front - c) / (front - rear);
    let total = rigid.mass * GRAVITY + aero_sum * forward_speed.max(0.0) * aero_preload;
    let front_corner = total * (0.5 - q);
    let rear_corner = total * q;
    [front_corner, front_corner, rear_corner, rear_corner]
}

/// One corner's travel as `0x5A880D..0x5A8887` keeps it: `x` clamped to the
/// axle's travel, its rate, and the contact flag.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Travel {
    pub x: f32,
    pub velocity: f32,
    pub contact: bool,
}

/// The corner's travel from the raw `x` the wheel query gives
/// (`0x5A880D..0x5A8887`): past bump it is `travel_max` and in contact,
/// under droop `travel_min` and out of it, equal to `travel_min` still in;
/// the rate is `(x - x_previous) / dt`, kept when `dt` is
/// [`RATE_STEP_MIN`] or less. The clamped `x` is kept out of contact too,
/// so a wheel's first touch measures its rate from the end of droop.
pub fn travel(axle: AxleSuspension, raw: f32, previous: Travel, dt: f32) -> Travel {
    let (x, contact) = if raw > axle.travel_max {
        (axle.travel_max, true)
    } else if raw < axle.travel_min {
        (axle.travel_min, false)
    } else {
        (raw, true)
    };
    let velocity = if dt > RATE_STEP_MIN {
        (x - previous.x) / dt
    } else {
        previous.velocity
    };
    Travel {
        x,
        velocity,
        contact,
    }
}

/// The corner's force, kN (`0x5A8A90..0x5A8B12`): none out of contact,
/// else `max(0, (1 + lane0 max(x, 0)) lane1 x + lane(2 or 3) v + preload +
/// lane4 (x - partner x))`, with no ceiling. `partner_x` is the partner's
/// `x` as it stands when this corner is updated.
pub fn force(axle: AxleSuspension, travel: Travel, preload: f32, partner_x: f32) -> f32 {
    if !travel.contact {
        return 0.0;
    }
    let x = travel.x;
    let spring = (1.0 + axle.progressive * x.max(0.0)) * axle.rate * x;
    let damper = if travel.velocity > 0.0 {
        axle.damper_positive
    } else {
        axle.damper_negative
    } * travel.velocity;
    (spring + damper + preload + axle.anti_roll * (x - partner_x)).max(0.0)
}

/// The full-bump impulse (`0x59E1A0`), mass units by seconds: a corner at
/// the end of its travel closing on the road at `closing` takes
/// `0.225 x mass x closing` along the road's normal; none when opening.
pub fn bump_impulse(mass: f32, closing: f32) -> f32 {
    if closing > 0.0 {
        BUMP_IMPULSE * closing * mass
    } else {
        0.0
    }
}

/// `0x7FC8F8`: the slow-spin band's coefficient (`0x5A5B60`, its curve
/// (0, 0), (0.4, 0), (2, 20) through `0x576790`). The band acts with fewer
/// than two wheels down and a spin under 0.5 rad/s, so only 0.4 to 0.5
/// rad/s is touched.
pub fn slow_spin(spin: f32) -> f32 {
    if spin >= 0.5 {
        return 0.0;
    }
    (20.0 * (spin - 0.4) / 1.6).clamp(0.0, 20.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 240SX front axle as the file stores it.
    const S14_FRONT: AxleSuspension = AxleSuspension {
        progressive: 5.30,
        rate: 37.0,
        damper_positive: 5.40,
        damper_negative: 5.60,
        anti_roll: 36.0,
        travel_max: 0.16,
        travel_min: -0.16,
    };

    #[test]
    fn a_wheel_hanging_past_full_droop_carries_no_load() {
        assert_eq!(corner_force(S14_FRONT, -0.20, 0.0, 0.0), 0.0);
        assert_eq!(corner_force(S14_FRONT, -0.16, 0.0, 0.0), 0.0);
    }

    #[test]
    fn force_rises_with_compression() {
        let light = corner_force(S14_FRONT, 0.02, 0.0, 0.02);
        let heavy = corner_force(S14_FRONT, 0.10, 0.0, 0.10);
        assert!(heavy > light, "{heavy} should exceed {light}");
    }

    /// Lane 0 is what makes the last centimetre of travel far stiffer than the
    /// first, so the car stops on the bump stop instead of through it.
    #[test]
    fn the_rate_itself_rises_with_compression() {
        let first = corner_force(S14_FRONT, 0.02, 0.0, 0.02) / 0.02;
        let last = corner_force(S14_FRONT, 0.14, 0.0, 0.14) / 0.14;
        assert!(last > first * 1.5, "progressive rate: {first} -> {last}");
    }

    #[test]
    fn compression_past_the_clamp_does_not_keep_adding_force() {
        let at_clamp = corner_force(S14_FRONT, 0.16, 0.0, 0.16);
        let past_clamp = corner_force(S14_FRONT, 0.40, 0.0, 0.40);
        assert_eq!(at_clamp, past_clamp);
    }

    /// The retail code picks the damper on the sign of the velocity, not the
    /// displacement. With equal-and-opposite velocities at the same height the
    /// two must differ, or the asymmetry in the data means nothing.
    #[test]
    fn the_damper_is_asymmetric_in_velocity() {
        let extending = corner_force(S14_FRONT, 0.08, 0.5, 0.08);
        let compressing = corner_force(S14_FRONT, 0.08, -0.5, 0.08);
        assert!(extending > compressing);
        let still = corner_force(S14_FRONT, 0.08, 0.0, 0.08);
        assert!(extending > still && still > compressing);
    }

    #[test]
    fn the_anti_roll_bar_only_acts_on_the_difference_across_an_axle() {
        let level = corner_force(S14_FRONT, 0.08, 0.0, 0.08);
        let rolled = corner_force(S14_FRONT, 0.08, 0.0, 0.02);
        assert!(rolled > level, "the loaded corner must be pushed harder");
    }

    #[test]
    fn a_corner_never_pulls_the_car_down() {
        // A violent extension that would otherwise make the damper term win.
        let force = corner_force(S14_FRONT, 0.001, -50.0, 0.001);
        assert!(force >= 0.0, "got {force}");
    }

    /// What settles the unit of lane 1, and with it whether any of this can be
    /// used at all. The 240SX masses 1.22 t, so a corner carries about 2,992 N.
    /// Reading the rate as kN/m, the retail force expression puts that load at
    /// about 7.7 cm of compression - a normal road car, and comfortably inside
    /// the 16 cm of travel the file gives it. Reading it as N/m would need
    /// eighty metres of travel; as MN/m it would deflect eight hundredths of a
    /// millimetre. Only one reading is a car.
    #[test]
    fn reading_the_rate_in_kilonewtons_per_metre_makes_the_car_sit_where_a_car_sits() {
        const CORNER_LOAD_N: f32 = 1220.0 * 9.81 / 4.0;
        let mut deflection = 0.0f32;
        while deflection < S14_FRONT.travel_max {
            if corner_force(S14_FRONT, deflection, 0.0, deflection) * 1000.0 >= CORNER_LOAD_N {
                break;
            }
            deflection += 0.000_1;
        }
        assert!(
            (0.05..0.11).contains(&deflection),
            "static deflection came out at {deflection} m"
        );
        assert!(
            deflection < S14_FRONT.travel_max * 0.75,
            "a car should not sit three quarters of the way down its own travel"
        );
    }

    /// The same arithmetic across the range of rates in the file: a 106 on 27,
    /// a 240SX on 37, a Mustang on 42 and a Hummer on 60 must all sit down,
    /// neither on the bump stops nor on tiptoe.
    #[test]
    fn every_spring_rate_in_the_file_gives_a_sane_ride_height() {
        for (rate, travel, mass_kg) in [
            (27.0f32, 0.160f32, 950.0f32),
            (37.0, 0.160, 1220.0),
            (42.0, 0.135, 1600.0),
            (60.0, 0.200, 2900.0),
        ] {
            let axle = AxleSuspension {
                progressive: 5.3,
                rate,
                damper_positive: 5.4,
                damper_negative: 5.6,
                anti_roll: 0.0,
                travel_max: travel,
                travel_min: -travel,
            };
            let corner = mass_kg * 9.81 / 4.0;
            let mut deflection = 0.0f32;
            while deflection < travel {
                if corner_force(axle, deflection, 0.0, deflection) * 1000.0 >= corner {
                    break;
                }
                deflection += 0.000_1;
            }
            assert!(
                deflection > 0.01 && deflection < travel * 0.8,
                "rate {rate} kN/m under {mass_kg} kg sat at {deflection} m of {travel} m"
            );
        }
    }

    #[test]
    fn a_missing_chunk_is_reported_rather_than_guessed() {
        assert_eq!(find_car(&[0u8; 64], "240SX"), None);
        assert_eq!(find_car(&[], "240SX"), None);
    }

    /// The reader must land on the lanes the original's code names, so this builds
    /// a record the way the file does - chunk header, 16-byte alignment, the
    /// name at +0x00 and the block at +0x110+0x170 - and checks it comes back.
    #[test]
    fn the_reader_lands_on_the_block_the_code_reads() {
        let mut globalb = vec![0u8; 0x40 + RECORD_STRIDE * 2];
        globalb[0..4].copy_from_slice(&CHUNK_CAR_TYPE_INFO.to_le_bytes());
        globalb[4..8].copy_from_slice(&(RECORD_STRIDE as u32 * 2).to_le_bytes());
        let base = (0x17) & !0xF;
        globalb[base..base + 5].copy_from_slice(b"240SX");
        let block = base + PERFORMANCE_AT + SUSPENSION_AT;
        for (lane, value) in [5.3f32, 37.0, 5.4, 5.6, 36.0, 0.16, -0.16]
            .into_iter()
            .enumerate()
        {
            let at = block + lane * 4;
            globalb[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        let found = find_car(&globalb, "240sx").expect("record 0 should be found");
        assert_eq!(found[0], S14_FRONT);
    }
}

#[cfg(test)]
mod tyre_tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn bundle() -> Option<Vec<u8>> {
        for path in ["../nfsu2/GLOBAL/GLOBALB.BUN"] {
            if Path::new(path).exists() {
                if let Ok(bytes) = fs::read(path) {
                    return Some(bytes);
                }
            }
        }
        None
    }

    /// The numbers the runtime now drives on, read back out of the record.
    #[test]
    fn the_240sx_tyre_blocks_hold_the_shipped_values() {
        let Some(bundle) = bundle() else { return };
        let tyres = find_tyres(&bundle, "240SX").expect("240SX has no tyre blocks");
        let near = |got: f32, want: f32, what: &str| {
            assert!((got - want).abs() <= 1e-4, "{what}: {got} against {want}");
        };
        near(tyres[0].grip, 1.700, "front grip");
        near(tyres[0].sliding_grip, 1.400, "front sliding");
        near(tyres[1].grip, 1.670, "rear grip");
        near(tyres[1].sliding_grip, 1.400, "rear sliding");
        for axle in tyres {
            near(axle.shape, 12.0, "slip-curve shape constant");
            near(axle.output_scale, 1.0, "slip-curve output scale");
        }
    }

    /// The whole point of reading the file. The preset this replaces ran the
    /// rear axle at 1.35x the front.
    #[test]
    fn the_shipped_rear_axle_is_not_grippier_than_the_front() {
        let Some(bundle) = bundle() else { return };
        let tyres = find_tyres(&bundle, "240SX").unwrap();
        let ratio = tyres[1].grip / tyres[0].grip;
        assert!(
            (0.9..1.0).contains(&ratio),
            "the 240SX ships a rear/front grip ratio of {ratio}, and the \
             browser preset used 1.35"
        );
    }

    /// Every car in the table has to read, or the fallback would be silently
    /// carrying cars this cannot parse.
    #[test]
    fn every_car_in_the_table_has_a_readable_tyre_block() {
        let Some(bundle) = bundle() else { return };
        for car in [
            "PEUGOT",
            "240SX",
            "MIATA",
            "HUMMER",
            "SKYLINE",
            "MUSTANGGT",
            "RX7",
            "SUPRA",
        ] {
            let tyres = find_tyres(&bundle, car)
                .unwrap_or_else(|| panic!("{car} has no readable tyre block"));
            for axle in tyres {
                assert!(
                    (1.0..3.5).contains(&axle.grip),
                    "{car} grip {} is outside the range the roster spans",
                    axle.grip
                );
                assert!(
                    axle.sliding_grip < axle.grip,
                    "{car} lateral exceeds primary"
                );
            }
        }
    }
}

#[cfg(test)]
mod player_car_tests {
    use super::*;

    /// The table's head is the 31 cars the sound switch knows, in table
    /// order, and the traffic starts after them.
    #[test]
    fn the_player_cars_are_the_first_31_records() {
        let Some(bundle) = ["../nfsu2/GLOBAL/GLOBALB.BUN"]
            .iter()
            .find_map(|path| std::fs::read(path).ok())
        else {
            return;
        };
        let cars = player_car_names(&bundle);
        assert_eq!(cars.len(), PLAYER_CAR_RECORDS);
        // The drag needle's ends, -43 to 43 on every record.
        for name in ["240SX", "CIVIC", "ESCALADE", "RX7", "LANCEREVO8"] {
            let record = find_record(&bundle, name).unwrap();
            assert_eq!(
                drag_needle_ends(&bundle, record),
                Some((-43.0, 43.0)),
                "{name}"
            );
        }
        let name = |index: u32| {
            cars.iter()
                .find(|(at, _)| *at == index)
                .map(|(_, name)| name.as_str())
        };
        assert_eq!(name(3), Some("240SX"));
        assert_eq!(name(4), Some("MIATA"));
        assert_eq!(name(6), Some("PEUGOT106"));
        assert_eq!(name(30), Some("IMPREZAWRX"));
        assert!(cars.iter().all(|(_, name)| name != "TAXI"));
        assert_eq!(car_index(&bundle, "TAXI"), Some(31));
    }
}

#[cfg(test)]
mod canon_tests {
    use super::*;

    fn bundle() -> Option<Vec<u8>> {
        std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()
    }

    fn close(a: f32, b: f32, tolerance: f32) -> bool {
        (a - b).abs() <= tolerance * b.abs().max(1.0)
    }

    /// The Sentra's front axle as its record ships it (`o1_suspension_spec`).
    const SENTRA_FRONT: AxleSuspension = AxleSuspension {
        progressive: 5.0,
        rate: 35.0,
        damper_positive: 5.25,
        damper_negative: 5.2,
        anti_roll: 33.0,
        travel_max: 0.145,
        travel_min: -0.145,
    };

    /// Research note O1a's corner vectors (`o1_suspension_spec.json`, the
    /// Sentra's front, its static preload 3.6866 kN, steps of 1/240 s): the
    /// travel, its rate, the contact flag and the force, kN.
    #[test]
    fn a_corner_is_the_originals() {
        let preload = 3.686_575;
        let dt = 0.004_166_667;
        let cases: [(&str, f32, f32, f32, f32, f32, f32, bool, f32); 9] = [
            // label, raw, previous x, dt, partner x, previous v, x, contact, force
            ("rest", 0.0, 0.0, dt, 0.0, 0.0, 0.0, true, 3.686_575),
            (
                "droop_out",
                -0.165,
                0.0,
                dt,
                -0.145,
                0.0,
                -0.145,
                false,
                0.0,
            ),
            (
                "droop_equal_closing",
                -0.145,
                -0.225,
                dt,
                -0.145,
                0.0,
                -0.145,
                true,
                99.411_57,
            ),
            (
                "droop_equal_rest",
                -0.145,
                -0.145,
                dt,
                -0.145,
                0.0,
                -0.145,
                true,
                0.0,
            ),
            (
                "droop_return",
                -0.135,
                -0.145,
                dt,
                -0.145,
                0.0,
                -0.135,
                true,
                11.891_58,
            ),
            (
                "bump_fast",
                0.145,
                0.095,
                dt,
                0.145,
                0.0,
                0.145,
                true,
                75.440_95,
            ),
            (
                "bump_over",
                0.245,
                0.145,
                dt,
                0.0,
                0.0,
                0.145,
                true,
                17.225_95,
            ),
            ("extension", -0.02, 0.0, dt, -0.02, 0.0, -0.02, true, 0.0),
            (
                "zero_dt_refresh",
                0.01,
                0.0,
                0.0,
                0.0,
                2.0,
                0.01,
                true,
                14.884_075,
            ),
        ];
        for (label, raw, previous_x, step, partner, previous_v, x, contact, force_kn) in cases {
            let previous = Travel {
                x: previous_x,
                velocity: previous_v,
                contact: true,
            };
            let travel = travel(SENTRA_FRONT, raw, previous, step);
            assert!(close(travel.x, x, 1e-6), "{label}: {travel:?}");
            assert_eq!(travel.contact, contact, "{label}");
            let got = force(SENTRA_FRONT, travel, preload, partner);
            assert!(
                close(got, force_kn, 2e-5),
                "{label}: {got} against {force_kn}"
            );
        }
        // The rates: 38.4 down out of rest, 19.2 closing from past droop.
        let out = travel(SENTRA_FRONT, -0.165, Travel::default(), dt);
        assert!(close(out.velocity, -34.8, 1e-5), "{out:?}");
    }

    /// Research note O1a's preload vectors: the 240SX's 3.1713 and 2.8067 kN a
    /// corner at any speed (`+0x37C` is 0), the Sentra's 3.6866 and 2.6834
    /// at rest and 3.7164 and 2.7051 at 130 km/h (`+0x37C` 0.01 of its
    /// lanes' 0.285).
    #[test]
    fn the_preload_is_the_weight_about_the_centre_of_gravity() {
        let Some(bundle) = bundle() else {
            return;
        };
        let s14 = find_rigid(&bundle, "240SX").expect("the 240SX");
        assert_eq!(s14.cog, [0.245_000_02, 0.0, 0.240_000_02]);
        assert!(close(s14.mass, 1.22, 1e-6));
        assert!(close(s14.inertia[0], 0.459_553_7, 1e-6));
        assert!(close(s14.inertia[1], 2.246_274_2, 1e-6));
        assert!(close(s14.inertia[2], 2.367_461, 1e-6));
        assert!(close(s14.grounded_yaw, 2.2, 1e-6));
        assert!(close(s14.wheels[2][0], -1.048_78, 1e-6));
        let aero = crate::car_aero::find_car(&bundle, "240SX").unwrap();
        for speed in [0.0, 36.111_11, -20.0] {
            let corners = corner_preloads(&s14, aero.front + aero.rear, aero.preload, speed);
            assert!(close(corners[0], 3.171_346_7, 1e-6), "{corners:?}");
            assert!(close(corners[2], 2.806_653_5, 1e-6), "{corners:?}");
        }
        let sentra = find_rigid(&bundle, "SENTRA").expect("the Sentra");
        let aero = crate::car_aero::find_car(&bundle, "SENTRA").unwrap();
        assert!(close(aero.preload, 0.01, 1e-6));
        let rest = corner_preloads(&sentra, aero.front + aero.rear, aero.preload, 0.0);
        assert!(close(rest[1], 3.686_575, 1e-6) && close(rest[3], 2.683_425_4, 1e-6));
        let fast = corner_preloads(&sentra, aero.front + aero.rear, aero.preload, 36.111_11);
        assert!(close(fast[0], 3.716_356, 1e-6) && close(fast[2], 2.705_102_7, 1e-6));
        let total: f32 = fast.iter().sum();
        assert!(close(total, 12.842_917, 1e-6), "{total}");
    }

    /// `0x59E1A0`: the 240SX closing at 11 m/s takes 3.0195 t m/s, at 6 m/s
    /// 1.647; opening, nothing. The slow-spin band's 0.625 at 0.45 rad/s.
    #[test]
    fn a_full_bump_takes_its_impulse() {
        assert!(close(bump_impulse(1.22, 11.0), 3.0195, 1e-6));
        assert!(close(bump_impulse(1.22, 6.0), 1.647, 1e-6));
        assert_eq!(bump_impulse(1.22, -3.0), 0.0);
        assert!(close(slow_spin(0.45), 0.625, 1e-5));
        assert_eq!(slow_spin(0.3), 0.0);
        assert_eq!(slow_spin(0.5), 0.0);
    }
}
