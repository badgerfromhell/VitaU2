//! The performance shop's readouts and the car's rating
//! (`tools/research-run46-51/SHOPS2.md` 4.4 and 4.6, `bars.py`): HANDLING
//! (`0x5B5490`), ACCELERATION (`0x5B53A0`), TOP SPEED (`0x5B6A20`), the peak
//! torque (`0x5B5810`) and power (`0x5B56E0`), each against the pair of
//! normalisers `GLOBALB.BUN` ships (`0x80034A30`'s `0x34A32`, copied to
//! `0x86B3D0` by `0x599440`); and the rating sum `0x5B4DC0` stores for the
//! car's class. ACCELERATION and TOP SPEED read the drive curve `0x5B5AB0`
//! builds, step for step, its quirks kept.
//!
//! Everything reads an upgraded record (`car_upgrades::upgrade_record`),
//! whose gearbox the caller names by its block (`+0x2C0` stock, `+0x420 +
//! 0x40 x tier` upgraded) and whose turbo curve `+0x334` is added to the
//! torque curve `+0x310` here, as `0x5A6E30` adds it.

const NORMALISER_CONTAINER: u32 = 0x8003_4A30;
const NORMALISER_CHUNK: u32 = 0x0003_4A32;

/// `0x5B5490`'s weights (`0x7A1A94`).
const HANDLING_WEIGHTS: [f64; 9] = [0.14, 0.10, 0.15, 0.15, 0.10, 0.15, 0.15, 0.08, 0.08];
/// The drive table's step and the sums', 3 mph (`0x7A2768`, `0x7A1A80`).
const STEP: f64 = 1.341_081_857_681_274_4;
/// Radians a second to rpm (`0x7A1D28`).
const RPM_K: f64 = 9.549_304_008_483_887;
/// The acceleration sum stops at 100 mph (`0x788160`).
const A_END: f64 = 44.702_728_271_484_375;
/// A mile an hour in metres a second (`0x7842A8`).
const MPH: f64 = 0.447_027_266_025_543_2;
/// The drive table's size (`0x86B620`).
const TABLE_MAX: usize = 92;
/// The classes' thresholds (`0x7A1A84`), class 3 to 0.
const CLASS: [f64; 4] = [0.0, 273.0, 401.0, 500.0];

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn f(record: &[u8], at: usize) -> f64 {
    u32_at(record, at).map_or(0.0, |bits| f64::from(f32::from_bits(bits)))
}

/// The fifteen pairs at `0x86B3D0`, eight bytes apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Normalisers {
    pairs: [(f64, f64); 15],
}

/// The pairs by their address.
mod pair {
    pub const TOP_SPEED: usize = 0; // 0x86B3D0
    pub const ACCELERATION: usize = 1; // 0x86B3D8
    pub const TORQUE: usize = 2; // 0x86B3E0
    pub const POWER: usize = 3; // 0x86B3E8
    pub const NITROUS: usize = 4; // 0x86B3F0
    pub const RATING: usize = 5; // 0x86B3F8
    pub const SPRINGS: usize = 6; // 0x86B400
    pub const GRIP: usize = 7; // 0x86B408
    pub const BRAKES: usize = 8; // 0x86B410
    pub const MASS: usize = 9; // 0x86B418
    pub const COG: usize = 10; // 0x86B420
    pub const YAW: usize = 11; // 0x86B428
    pub const FRONT_DOWNFORCE: usize = 12; // 0x86B430
    pub const REAR_DOWNFORCE: usize = 13; // 0x86B438
}

impl Normalisers {
    /// Out of an uncompressed `GLOBALB.BUN`.
    pub fn parse(globalb: &[u8]) -> Option<Self> {
        let mut at = 0usize;
        while at + 8 <= globalb.len() {
            let id = u32_at(globalb, at)?;
            let end = at
                .checked_add(8)?
                .checked_add(u32_at(globalb, at + 4)? as usize)?;
            if end > globalb.len() {
                return None;
            }
            if id == NORMALISER_CONTAINER {
                let mut inner = at + 8;
                while inner + 8 <= end {
                    let child = u32_at(globalb, inner)?;
                    let size = u32_at(globalb, inner + 4)? as usize;
                    if child == NORMALISER_CHUNK && size >= 120 {
                        let mut pairs = [(0.0, 0.0); 15];
                        for (k, pair) in pairs.iter_mut().enumerate() {
                            *pair = (
                                f(globalb, inner + 8 + 8 * k),
                                f(globalb, inner + 12 + 8 * k),
                            );
                        }
                        return Some(Self { pairs });
                    }
                    inner = inner.checked_add(8)?.checked_add(size)?;
                }
            }
            at = end;
        }
        None
    }

    fn norm(&self, which: usize, x: f64) -> f64 {
        let (lo, hi) = self.pairs[which];
        (x - lo) / (hi - lo)
    }
}

/// A car's readouts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Readouts {
    pub handling: f64,
    pub acceleration: f64,
    pub top_speed: f64,
    /// Peak torque, kN m, and its bar.
    pub torque: f64,
    pub torque_bar: f64,
    /// Peak power, kW, and its bar.
    pub power: f64,
    pub power_bar: f64,
    /// `0x59A350`'s sum and `0x5B5930`'s top speed, m/s.
    pub acceleration_sum: f64,
    pub top_speed_ms: f64,
    /// `0x5B4DC0`'s rating sum and the class it gives, 0 the best.
    pub rating: f64,
    pub class: u8,
}

/// `0x5764D0` on a curve `{count, lo, hi, inv}`: linear between points, the
/// ends held, the index truncated.
fn lookup(data: &[f64], lo: f64, inv: f64, x: f64) -> f64 {
    let at = (x - lo) * inv;
    let i = at as i64;
    if at < 0.0 || i < 0 {
        return data[0];
    }
    let i = i as usize;
    if i >= data.len() - 1 {
        return data[data.len() - 1];
    }
    let t = at - i as f64;
    (1.0 - t) * data[i] + t * data[i + 1]
}

/// The nine-point torque curve between idle and the limiter, the ends held.
fn curve_at(curve: &[f64; 9], idle: f64, limiter: f64, rpm: f64) -> f64 {
    let x = (rpm - idle) * 8.0 / (limiter - idle);
    if x <= 0.0 {
        return curve[0];
    }
    let i = x as usize;
    if i >= 8 {
        return curve[8];
    }
    curve[i] + (curve[i + 1] - curve[i]) * (x - i as f64)
}

/// What the readouts take out of the record.
struct Car {
    mass: f64,
    curve: [f64; 9],
    idle: f64,
    redline: f64,
    limiter: f64,
    ratios: Vec<f64>,
    fin: [f64; 2],
    bias: f64,
    radius: [f64; 2],
    drag: f64,
    governor: f64,
}

/// `0x5B5AB0`: the drive acceleration at 0, 1.341 ... m/s, changing up at
/// the redline less 100 (the top gear at the limiter plus 500) and stopping
/// past the top gear; the last entry zeroed, the table read as spanning one
/// step more than it covers, and resampled to 64 points.
fn drive_curve(car: &Car) -> (Vec<f64>, f64) {
    let b = car.bias;
    let inv_r = 1.0 / ((1.0 - b) * car.radius[0] + b * car.radius[1]);
    let fin = (1.0 - b) * car.fin[0] + b * car.fin[1];
    let ratios = &car.ratios;
    let mut up = vec![car.redline - 100.0; ratios.len().saturating_sub(1)];
    up.push(car.limiter + 500.0);
    let tinv = 8.0 / (car.limiter - car.idle);
    let (mut gear, mut speed, mut table) = (0usize, 0.0f64, Vec::new());
    loop {
        let rpm = inv_r * speed * ratios[gear] * fin * RPM_K;
        if up[gear] <= rpm {
            gear += 1;
            if gear >= ratios.len() {
                break;
            }
        }
        let t = lookup(&car.curve, car.idle, tinv, rpm);
        table.push(t * ratios[gear] * fin * inv_r / car.mass);
        speed += STEP;
        if table.len() >= TABLE_MAX {
            break;
        }
    }
    let n = table.len();
    if n == 0 {
        return (vec![0.0; 64], STEP);
    }
    table[n - 1] = 0.0;
    let end = speed;
    let src_inv = (n as f64 - 1.0) / end;
    (
        (0..64)
            .map(|j| lookup(&table, 0.0, src_inv, j as f64 * end / 63.0))
            .collect(),
        end,
    )
}

/// The readouts of an upgraded record. `gearbox` is the gearbox's block
/// (`+0x2C0`, or `+0x420 + 0x40 x tier`); `transmission_level` the
/// transmission's level, `round(3 x amount)`.
/// What the readouts need of a record, its gearbox named by its block.
fn car_of(record: &[u8], gearbox: usize) -> Option<Car> {
    let mass = f(record, 0x220);
    if mass <= 0.0 {
        return None;
    }
    let mut curve = [0.0; 9];
    for (k, point) in curve.iter_mut().enumerate() {
        *point = f(record, 0x310 + 4 * k) + f(record, 0x334 + 4 * k);
    }
    let ratios = (0..6)
        .map(|k| f(record, gearbox + 0x28 + 4 * k))
        .take_while(|&ratio| ratio != 0.0)
        .collect::<Vec<_>>();
    if ratios.is_empty() {
        return None;
    }
    let car = Car {
        mass,
        curve,
        idle: f(record, 0x300),
        redline: f(record, 0x304),
        limiter: f(record, 0x308),
        ratios,
        fin: [f(record, gearbox + 0x08), f(record, gearbox + 0x0C)],
        bias: f(record, gearbox + 0x10),
        radius: [f(record, 0x130), f(record, 0x190)],
        drag: f(record, 0x370),
        governor: f(record, 0x3A0),
    };
    (car.limiter > car.idle).then_some(car)
}

/// `0x5B5930` on the drive curve: the speed where drag meets the drive,
/// held to the speed limiter `+0x3A0` when one is fitted, m/s.
fn top_speed_of(car: &Car, table: &[f64], end: f64) -> f64 {
    let inv = 63.0 / end;
    let force = |s: f64| lookup(table, 0.0, inv, s);
    let drag = |s: f64| s * car.drag * s / car.mass;
    let mut top = 0.0f64;
    while drag(top) <= force(top) {
        top += STEP;
        if top > end {
            break;
        }
    }
    if car.governor > 0.0 && car.governor * MPH < top {
        top = car.governor * MPH;
    }
    top
}

/// The top speed alone, m/s: the dyno's Results show it (`0x523330`).
pub fn top_speed(record: &[u8], gearbox: usize) -> Option<f64> {
    let car = car_of(record, gearbox)?;
    let (table, end) = drive_curve(&car);
    Some(top_speed_of(&car, &table, end))
}

/// The drive curve the car's performance keeps at `+0x55C` (`0x5B4DC0`
/// builds it with `0x5B5AB0`; `0x5B5380` hands it out): 64 points from
/// 0 m/s, one each `end / 63`, m/s², and `end`. The AI's collection seeds
/// its speeds on it (`ai_route::CollectionTuning::acceleration`).
pub fn drive_acceleration(record: &[u8], gearbox: usize) -> Option<(Vec<f64>, f64)> {
    Some(drive_curve(&car_of(record, gearbox)?))
}

pub fn readouts(
    record: &[u8],
    gearbox: usize,
    transmission_level: usize,
    n: &Normalisers,
) -> Option<Readouts> {
    let car = car_of(record, gearbox)?;
    let mass = car.mass;
    // HANDLING, 0x5B5490: nine features, unclamped, then weighed.
    let grip = [0x1EC, 0x1F0, 0x20C, 0x210]
        .iter()
        .map(|&at| f(record, at))
        .sum::<f64>();
    let axle = |block: usize| f(record, block) * f(record, block + 4) + f(record, block + 16);
    let bias = car.bias;
    let features = [
        n.norm(pair::GRIP, grip * 0.5 / mass * 0.5),
        n.norm(
            pair::BRAKES,
            (f(record, 0x384) * 0.65 + f(record, 0x388) * 0.35) / mass,
        ),
        n.norm(
            pair::SPRINGS,
            (axle(0x280) + axle(0x2A0)) * 0.5 / mass * 0.5,
        ),
        1.0 - n.norm(pair::MASS, mass),
        if bias <= 0.6 {
            (bias + 0.2) * 1.25
        } else {
            (1.0 - bias) * 2.5
        },
        1.0 - n.norm(pair::COG, f(record, 0x118)),
        1.0 - n.norm(pair::YAW, f(record, 0x270)),
        n.norm(pair::FRONT_DOWNFORCE, f(record, 0x374)),
        n.norm(pair::REAR_DOWNFORCE, f(record, 0x378)),
    ];
    let handling = HANDLING_WEIGHTS
        .iter()
        .zip(features)
        .map(|(w, x)| w * x)
        .sum::<f64>()
        .clamp(0.03, 1.0);
    // Torque and power, 0x5B5810 and 0x5B56E0: peaks every 50 rpm.
    let (mut torque, mut power, mut rpm) = (0.0f64, 0.0f64, car.idle);
    while rpm < car.limiter {
        let t = curve_at(&car.curve, car.idle, car.limiter, rpm);
        torque = torque.max(t);
        power = power.max(t * 1000.0 * rpm * 0.000_104_712);
        rpm += 50.0;
    }
    let bar = |which: usize, x: f64| {
        let (lo, hi) = n.pairs[which];
        (x.clamp(lo, hi) - lo) / (hi - lo)
    };
    // ACCELERATION and TOP SPEED on the drive curve, drag v^2 +0x370 / m.
    let (table, end) = drive_curve(&car);
    let inv = 63.0 / end;
    let force = |s: f64| lookup(&table, 0.0, inv, s);
    let drag = |s: f64| s * car.drag * s / car.mass;
    let (mut a_sum, mut s) = (0.0f64, 0.0f64);
    loop {
        let here = force(s);
        if here < drag(s) {
            break;
        }
        a_sum += (here - drag(s)) * STEP;
        s += STEP;
        if A_END <= s {
            break;
        }
    }
    let top = top_speed_of(&car, &table, end);
    let (mut rating, mut x) = (0.0f64, 0.0f64);
    while x <= end {
        let here = force(x);
        if here < drag(x) {
            break;
        }
        rating += (here - drag(x)) * STEP;
        x += STEP;
    }
    let nitrous = n.norm(pair::NITROUS, f(record, 0x3B0) * f(record, 0x3BC));
    let acceleration = (0.82 * n.norm(pair::ACCELERATION, a_sum)
        + 0.10 * nitrous
        + transmission_level as f64 / 3.0 * 0.08)
        .clamp(0.03, 1.0);
    let top_speed = (0.915 * n.norm(pair::TOP_SPEED, top) + 0.085 * nitrous).clamp(0.03, 1.0);
    let class = (0..4)
        .rev()
        .find(|&i| CLASS[i] < rating)
        .map_or(3, |i| (3 - i) as u8);
    Some(Readouts {
        handling,
        acceleration,
        top_speed,
        torque,
        torque_bar: bar(pair::TORQUE, torque),
        power,
        power_bar: bar(pair::POWER, power),
        acceleration_sum: a_sum,
        top_speed_ms: top,
        rating,
        class,
    })
}

/// The rating on 0 to 10 (`0x5B6990` without its handling term).
pub fn rating_of_ten(rating: f64, n: &Normalisers) -> f64 {
    n.norm(pair::RATING, rating) * 10.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_upgrades::{Category, Levels, Shop, RECORD_BYTES};

    fn globalb() -> Option<Vec<u8>> {
        std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()
    }

    /// A car at one level of every category, as `bars.py` fits it (aero,
    /// which the body kits give, stays stock: no category sells it).
    fn at_level(globalb: &[u8], car: &str, level: usize) -> Option<Readouts> {
        let shop = Shop::parse(globalb)?;
        let mut levels = Levels::default();
        for category in Category::ALL {
            levels.set(category, level);
        }
        let fitted = shop.fit(&levels);
        let at = crate::car_suspension::find_record(globalb, car)?;
        let mut record = globalb.get(at..at + RECORD_BYTES)?.to_vec();
        crate::car_upgrades::upgrade_record(&mut record, &fitted);
        let tier = fitted.gearbox_tier();
        let gearbox = if (1..=3).contains(&tier) {
            0x420 + 0x40 * tier
        } else {
            0x2C0
        };
        let transmission = (3.0 * fitted.amount(Category::Transmission) + 0.5) as usize;
        readouts(
            &record,
            gearbox,
            transmission,
            &Normalisers::parse(globalb)?,
        )
    }

    /// Run 0315's STAGE_1_DRAG_1 (found nearly impossible to win):
    /// each car at its fitted parts, its rating and its time over the
    /// 1,711 m strip on the drive curve the rating integrates (flat, no
    /// shift time, no launch), against the player's Miata. A census, not a
    /// check: `cargo test --bin pcdrive drag_match -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn drag_match() {
        let Some(globalb) = globalb() else {
            return;
        };
        let shop = Shop::parse(&globalb).unwrap();
        let n = Normalisers::parse(&globalb).unwrap();
        let run = |name: &str, fitted: crate::car_upgrades::Fitted| {
            let at = crate::car_suspension::find_record(&globalb, name).unwrap();
            let mut record = globalb[at..at + RECORD_BYTES].to_vec();
            crate::car_upgrades::upgrade_record(&mut record, &fitted);
            let tier = fitted.gearbox_tier();
            let gearbox = if (1..=3).contains(&tier) {
                0x420 + 0x40 * tier
            } else {
                0x2C0
            };
            let transmission = (3.0 * fitted.amount(Category::Transmission) + 0.5) as usize;
            let r = readouts(&record, gearbox, transmission, &n).unwrap();
            let car = car_of(&record, gearbox).unwrap();
            let (table, end) = drive_curve(&car);
            let inv = 63.0 / end;
            let (mut t, mut x, mut v) = (0.0f64, 0.0f64, 0.0f64);
            let mut at400 = None;
            let mut at100 = None;
            let mut marks = Vec::new();
            let dt = 0.001;
            while x < 1711.0 && t < 120.0 {
                let a = lookup(&table, 0.0, inv, v) - v * car.drag * v / car.mass;
                v = (v + a * dt).max(0.0);
                x += v * dt;
                t += dt;
                if at400.is_none() && x >= 402.0 {
                    at400 = Some(t);
                }
                if at100.is_none() && v * 3.6 >= 100.0 {
                    at100 = Some(t);
                }
                if marks.len() < 6 && t >= 2.3 + 5.0 * marks.len() as f64 {
                    marks.push((v * 3.6) as i32);
                }
            }
            println!(
                "{name:8} 0-100 {:.2} s, km/h at 2.3 s and every 5 s {marks:?}",
                at100.unwrap_or(f64::NAN)
            );
            println!(
                "{name:8} rating {:6.1} acc {:.3} top {:.3} ({:5.1} m/s) handling {:.3} power {:5.1} kW  400 m {:5.2} s  1711 m {:5.2} s at {:5.1} km/h",
                r.rating,
                r.acceleration,
                r.top_speed,
                r.top_speed_ms,
                r.handling,
                r.power,
                at400.unwrap_or(f64::NAN),
                t,
                v * 3.6
            );
        };
        let mut levels = crate::car_upgrades::Levels::default();
        run("MIATA", shop.fit(&levels));
        levels.set(Category::Ecu, 1);
        run("MIATA", shop.fit(&levels));
        for (name, parts) in [
            ("MIATA", &[16, 38, 48, 50][..]),
            ("CIVIC", &[16, 18, 30, 38, 48, 50][..]),
            ("GOLF", &[48][..]),
            ("PEUGOT", &[26, 30, 38, 48][..]),
            ("CELICA", &[48][..]),
            ("240SX", &[26, 30, 38, 48][..]),
            ("SUPRA", &[48, 50][..]),
            (
                "FOCUS",
                &[0, 6, 7, 8, 17, 26, 29, 30, 38, 40, 49, 53, 56, 59, 62][..],
            ),
        ] {
            let mut mask = [false; crate::car_upgrades::PART_COUNT];
            for &part in parts {
                mask[part] = true;
            }
            run(name, shop.fit_parts(mask));
        }
    }

    /// SHOPS2.md 4.4's table for the 240SX, stock and Extreme.
    #[test]
    fn the_240sx_reads_as_bars_py() {
        let Some(globalb) = globalb() else {
            return;
        };
        let stock = at_level(&globalb, "240SX", 0).expect("the 240SX stock");
        let close = |a: f64, b: f64, tolerance: f64| (a - b).abs() < tolerance;
        assert!(close(stock.handling, 0.347, 0.001), "{stock:?}");
        assert!(close(stock.acceleration, 0.124, 0.001), "{stock:?}");
        assert!(close(stock.acceleration_sum, 181.65, 0.01), "{stock:?}");
        assert!(close(stock.top_speed, 0.046, 0.001), "{stock:?}");
        assert!(close(stock.top_speed_ms, 58.11, 0.01), "{stock:?}");
        assert!(close(stock.torque * 1000.0, 216.0, 0.5), "{stock:?}");
        assert!(close(stock.torque_bar, 0.145, 0.001), "{stock:?}");
        assert!(close(stock.power, 115.8, 0.05), "{stock:?}");
        assert!(close(stock.power_bar, 0.098, 0.001), "{stock:?}");
        assert!(close(stock.rating, 195.9, 0.05), "{stock:?}");
        assert_eq!(stock.class, 3);
        let extreme = at_level(&globalb, "240SX", 3).expect("the 240SX at Extreme");
        assert!(close(extreme.handling, 0.742, 0.001), "{extreme:?}");
        assert!(close(extreme.acceleration, 0.991, 0.001), "{extreme:?}");
        assert!(close(extreme.acceleration_sum, 460.58, 0.01), "{extreme:?}");
        assert!(close(extreme.top_speed, 0.988, 0.001), "{extreme:?}");
        assert!(close(extreme.top_speed_ms, 97.90, 0.01), "{extreme:?}");
        assert!(close(extreme.torque * 1000.0, 455.0, 0.5), "{extreme:?}");
        assert!(close(extreme.power, 364.4, 0.05), "{extreme:?}");
        assert!(close(extreme.rating, 610.0, 0.05), "{extreme:?}");
        assert_eq!(extreme.class, 0);
    }

    /// The pairs' ends and a PC save: the Navigator's stock sum
    /// 127.63, the Corolla's and the Impreza WRX's stock ratings 144.1 and
    /// 333.7 (SAVES.md 3.1).
    #[test]
    fn the_pairs_and_the_save_agree() {
        let Some(globalb) = globalb() else {
            return;
        };
        let navigator = at_level(&globalb, "NAVIGATOR", 0).expect("the Navigator");
        assert!(
            (navigator.acceleration_sum - 127.63).abs() < 0.01,
            "{navigator:?}"
        );
        let corolla = at_level(&globalb, "COROLLA", 0).expect("the Corolla");
        assert!((corolla.rating - 144.1).abs() < 0.05, "{corolla:?}");
        let wrx = at_level(&globalb, "IMPREZAWRX", 0).expect("the Impreza WRX");
        assert!((wrx.rating - 333.7).abs() < 0.05, "{wrx:?}");
    }
}
