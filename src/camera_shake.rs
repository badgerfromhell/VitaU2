//! The car's cameras' shake (`0x452ED0`, run each frame by the car camera's
//! mover `0x453570` for every view; item 68's nitrous shake with it).
//!
//! Two groups of four noises, each a rate and an amplitude, their sums a
//! small move and turn of the view (`0x441340`): the first two sums move it
//! right and up, the second two turn it about its right and its up, in
//! degrees, the turn scaled to the view's field (`0x4412E0`).
//!
//! - **By speed**: a row of the table `0x7EC430` at speed x 4 / top speed
//!   (`0x7844F8`; the anchor's top speed, 100 when it has none, `0x784258`)
//!   gives the speed group's amplitude and rate and the road group's; outside
//!   a drag race the speed group's amplitude is a fifth (`0x7870B8`).
//! - **By the road**: the four wheels' surfaces (`0x800EF8`, `0x800EFC`,
//!   averaged) give the road group's rate and roughness, none on the road
//!   itself, so only dirt, grass, gravel, cobblestone and the like shake it.
//! - **Nitrous**: while boosting (`0x5ECDB0`) the speed group's amplitude
//!   takes 0.2 more (`0x7870B0`) and its rate 1.4 times (`0x7870B4`).
//!
//! Each noise is six octaves of a value noise (`0x441270`, `0x4411B0`: Hugo
//! Elias's integer hash, linear between the integers, each octave twice the
//! rate and half the size) over the race clock in seconds (`0x86518C` over
//! 4000). The phase is taken in `f64` here, where the original's `f32` loses
//! its top octave's fraction after hours (ours).
//!
//! Every view's own weights, `0x7EBE90` and `0x7EBEA8`, are 1.

/// `0x7EC430`, five rows from standstill to top speed: the speed group's
/// amplitude, the road group's amplitude, the speed group's rate and the
/// road group's rate.
pub const SPEED_ROWS: [[f32; 4]; 5] = [
    [0.0, 0.0, 1.0, 1.0],
    [0.1, 0.5, 1.2, 1.1],
    [0.3, 0.8, 1.5, 1.2],
    [0.6, 1.0, 2.0, 1.3],
    [1.0, 1.0, 3.0, 1.4],
];

/// `0x7844F8`: the rows span speed over top speed times this.
pub const ROW_SPAN: f32 = 4.0;

/// `0x784258`: the top speed when the anchor has none, m/s.
pub const DEFAULT_TOP_SPEED: f32 = 100.0;

/// `0x7EC480` and `0x7EC490`: the speed group's four rates and amplitudes.
pub const SPEED_RATES: [f32; 4] = [7.5, 6.875, 6.125, 5.0];
pub const SPEED_AMPLITUDES: [f32; 4] = [0.003, 0.002, 0.7, 0.5];

/// `0x7EC4A0` and `0x7EC4B0`: the road group's.
pub const ROAD_RATES: [f32; 4] = [3.0, 5.0, 7.0, 5.5];
pub const ROAD_AMPLITUDES: [f32; 4] = [0.007, 0.01, 0.6, 0.8];

/// `0x7870B0` and `0x7870B4`: what the nitrous adds to the speed group's
/// amplitude and multiplies its rate by.
pub const NITROUS_AMPLITUDE: f32 = 0.2;
pub const NITROUS_RATE: f32 = 1.4;

/// `0x7870B8`: the speed group's amplitude outside a drag race.
pub const OUTSIDE_DRAG: f32 = 0.2;

/// `0x7870BC`: the surfaces' roughness to the road group's amplitude.
pub const ROUGHNESS: f32 = 10.0;

/// `0x7EC1F0`: the field the turns are sized for, 60 degrees in 16-bit
/// units (10922).
pub const REFERENCE_FIELD_DEGREES: f32 = 10922.0 * 360.0 / 65536.0;

/// `0x786F6C`: each octave's size against the one before.
const PERSISTENCE: f64 = 0.5;

/// What a frame's shake asks of the view: a move right and up, metres, and
/// a turn about the view's right (`pitch`) and up (`yaw`), degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shake {
    pub right: f32,
    pub up: f32,
    pub pitch: f32,
    pub yaw: f32,
}

/// A frame's inputs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Input {
    /// The race clock, seconds.
    pub seconds: f64,
    /// The car's speed and its top speed, m/s.
    pub speed: f32,
    pub top_speed: f32,
    /// Each wheel's surface's shake rate and roughness (`car_surface`).
    pub surfaces: [(f32, f32); 4],
    pub boosting: bool,
    pub drag: bool,
    /// The view's stored field of view, degrees (`car_camera`).
    pub field_degrees: f32,
}

/// `0x4411B0`'s lattice value at an integer, in (-1, 1].
fn lattice(n: i32) -> f64 {
    let n = n as u32;
    let v = (n << 13) ^ n;
    let hash = v
        .wrapping_mul(v)
        .wrapping_mul(15_731)
        .wrapping_add(789_221)
        .wrapping_mul(v)
        .wrapping_add(0xD208_DD0D)
        & 0x7FFF_FFFF;
    1.0 - f64::from(hash) * (1.0 / 1_073_741_824.0)
}

/// `0x4411B0`: the lattice, linear between the integers.
pub fn noise(x: f64) -> f64 {
    let n = x as i32;
    let f = x - f64::from(n);
    lattice(n) * (1.0 - f) + lattice(n.wrapping_add(1)) * f
}

/// `0x441270`: six octaves.
pub fn octaves(x: f64) -> f64 {
    let mut sum = 0.0;
    let mut rate = 1.0;
    let mut size = 1.0;
    for _ in 0..6 {
        sum += noise(rate * x) * size;
        rate *= 2.0;
        size *= PERSISTENCE;
    }
    sum
}

/// `0x446D00` over the table: the row at `x`, linear between rows, the
/// ends held.
pub fn speed_row(speed: f32, top_speed: f32) -> [f32; 4] {
    let top = if top_speed > 0.0 {
        top_speed
    } else {
        DEFAULT_TOP_SPEED
    };
    let x = speed * (ROW_SPAN / top);
    let index = x as i32;
    if index < 0 {
        return SPEED_ROWS[0];
    }
    let last = SPEED_ROWS.len() - 1;
    if index as usize >= last {
        return SPEED_ROWS[last];
    }
    let mut floor = index as f32;
    if x < floor {
        floor -= 1.0;
    }
    let t = x - floor;
    let (a, b) = (SPEED_ROWS[index as usize], SPEED_ROWS[index as usize + 1]);
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

/// `0x4412E0`: a turn sized to the view's field, `asin(sin a sin(f/2) /
/// sin 30)`.
pub fn field_turn(degrees: f32, field_degrees: f32) -> f32 {
    let half = (field_degrees * 0.5).to_radians().sin();
    let reference = (REFERENCE_FIELD_DEGREES * 0.5).to_radians().sin();
    let s = (degrees.to_radians().sin() * half / reference).clamp(-1.0, 1.0);
    s.asin().to_degrees()
}

/// A frame's shake.
pub fn shake(input: &Input) -> Shake {
    let row = speed_row(input.speed, input.top_speed);
    let rate_road = input.surfaces.iter().map(|s| s.0).sum::<f32>() * 0.25;
    let roughness = ROUGHNESS * input.surfaces.iter().map(|s| s.1).sum::<f32>() * 0.25;
    let mut speed_amplitude = row[0] * if input.drag { 1.0 } else { OUTSIDE_DRAG };
    let mut speed_rate = row[2];
    if input.boosting {
        speed_amplitude += NITROUS_AMPLITUDE;
        speed_rate *= NITROUS_RATE;
    }
    let road_rate = row[3] * rate_road;
    let road_amplitude = row[1] * roughness;
    let sums: [f32; 4] = std::array::from_fn(|k| {
        let by_speed = octaves(f64::from(SPEED_RATES[k] * speed_rate) * input.seconds)
            * f64::from(SPEED_AMPLITUDES[k] * speed_amplitude);
        let by_road = octaves(f64::from(ROAD_RATES[k] * road_rate) * input.seconds)
            * f64::from(ROAD_AMPLITUDES[k] * road_amplitude);
        (by_speed + by_road) as f32
    });
    Shake {
        right: sums[0],
        up: sums[1],
        pitch: field_turn(sums[2], input.field_degrees),
        yaw: field_turn(sums[3], input.field_degrees),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hugo Elias's lattice: the first integers' values, and the noise
    /// between them a straight line.
    #[test]
    fn the_noise_is_the_lattice_between_integers() {
        // n = 0: v = 0, hash = 0x5208DD0D.
        assert!((lattice(0) - (1.0 - 1_376_312_589.0 / 1_073_741_824.0)).abs() < 1e-12);
        assert_eq!(noise(3.0), lattice(3));
        let mid = noise(3.25);
        assert!((mid - (0.75 * lattice(3) + 0.25 * lattice(4))).abs() < 1e-12);
        for step in 0..200 {
            let x = f64::from(step) * 0.37;
            assert!(octaves(x).abs() < 2.0, "{x}");
        }
    }

    /// Still, on the road, off the nitrous: nothing. The nitrous shakes it
    /// even at a standstill; dirt shakes it at speed where the road does not
    /// move it off the speed group's.
    #[test]
    fn the_road_is_still_and_the_nitrous_shakes() {
        let road = (1.0, 0.0);
        let dirt = (1.0, 0.05);
        let input = |speed: f32, boosting: bool, surface: (f32, f32)| Input {
            seconds: 12.345,
            speed,
            top_speed: 70.0,
            surfaces: [surface; 4],
            boosting,
            drag: false,
            field_degrees: 71.52,
        };
        assert_eq!(shake(&input(0.0, false, road)), Shake::default());
        let boost = shake(&input(0.0, true, road));
        assert!(boost.pitch != 0.0 && boost.yaw != 0.0);
        let fast = shake(&input(60.0, false, road));
        let rough = shake(&input(60.0, false, dirt));
        assert!(rough.pitch != fast.pitch);
        assert_eq!(speed_row(35.0, 70.0), SPEED_ROWS[2]);
        assert_eq!(speed_row(200.0, 70.0), SPEED_ROWS[4]);
        let between = speed_row(8.75, 70.0);
        assert!((between[0] - 0.05).abs() < 1e-6, "{between:?}");
        // At the reference field the turn is its own; wider, larger.
        assert!((field_turn(0.5, 60.0) - 0.5).abs() < 1e-4);
        assert!(field_turn(0.5, 90.0) > 0.5);
    }
}
