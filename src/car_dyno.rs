//! The dyno's Chart and Results (item 80, `tools/research-dyno/DYNO.md` 5):
//! what the original shows of a built car on the rollers.
//!
//! Nothing is measured from the rev-up. The Chart (`0x53D0A0`) plots the
//! record's own torque curve and the power it makes, 32 samples from idle to
//! the limiter; its reveal follows the rollers' run (full throttle, a change
//! up at 3,000 rpm to third, on until the averaged rpm reaches the limiter
//! less 200). The Results (`0x523330`) are computed readouts: the top speed
//! (`0x5B5930`, `car_ratings`), the peak torque and power with their rpm
//! (`0x5B5810`, `0x5B56E0`), and 0-60 and 0-100 mph from a fixed-step run
//! (`0x5B06A0`) times a per-car factor out of `SPEED2.EXE`'s `.data` (canon).
//!
//! Every function reads the runtime's form of a built record (upgraded and
//! tuned, `car_upgrades::upgraded_bundle`): the torque curve is `+0x310`
//! plus the turbo's `+0x334`, and the gearbox is the tier's block.

/// The chart's step, `(limiter - idle) / 31` (`0x7880BC`).
const CHART_STEP: f32 = f32::from_bits(0x3D04_2108);
/// kW per N m rpm (`0x79BEF8`) and a kW in hp (the chart's `1.341022`).
const KW_PER_NM_RPM: f64 = 0.000_104_712_038_591_969_76;
const HP_PER_KW: f64 = 1.341_022_09;
/// N m to ft-lb (`0x79BEFC`).
const NM_TO_FTLB: f64 = 0.737_562_119_960_784_9;
/// The run's step, 1/60 s (`0x7A1AC4`), and the quarter mile (`0x7A20B8`).
const DT: f64 = 0.016_666_667_535_901_07;
const QUARTER: f64 = 400.5;
/// Radians a second to rpm (`0x7A1D28`) and m/s to mph (`0x78426C`).
const RPM_K: f64 = 9.549_304_008_483_887;
const MS_TO_MPH: f64 = 2.236_999_988_555_908;
/// The run's steps at most (`0x5B06A0`).
const RUN_STEPS: usize = 999_999;

/// The 0-60 and 0-100 mph factors by the car's record (`0x7FC120`,
/// `0x7FC1D8`), the 31 player cars; the rest read 0.
const FACTOR_60: [u32; 31] = [
    0x3F82_8F5C,
    0x3F94_FDF4,
    0x3F87_2B02,
    0x3FA8_F5C3,
    0x3F93_74BC,
    0x3F88_B439,
    0x3F9F_BE77,
    0x3F85_A1CB,
    0x3F9C_AC08,
    0x3F8A_3D71,
    0x3F8A_3D71,
    0x3F87_2B02,
    0x3F94_FDF4,
    0x3FA2_D0E5,
    0x3FA5_E354,
    0x3F91_EB85,
    0x3F8B_C6A8,
    0x3F9B_22D1,
    0x3F91_EB85,
    0x3F8B_C6A8,
    0x3F9E_353F,
    0x3FA4_5A1D,
    0x3FAC_0831,
    0x3F96_872B,
    0x3F9B_22D1,
    0x3F78_D4FE,
    0x3F75_C28F,
    0x3F81_0625,
    0x3F4F_5C29,
    0x3F81_0625,
    0x3F7B_E76D,
];
const FACTOR_100: [u32; 31] = [
    0x3F9C_28F6,
    0x3FA7_AE14,
    0x3F9C_28F6,
    0x3FA6_6666,
    0x3F93_3333,
    0x3F97_0A3D,
    0x3FA2_8F5C,
    0x3F8B_851F,
    0x3FA1_47AE,
    0x3F9E_B852,
    0x3FB0_A3D7,
    0x3F93_3333,
    0x3F97_0A3D,
    0x3FA3_D70A,
    0x3FA2_8F5C,
    0x3F86_6666,
    0x3F8F_5C29,
    0x3F87_AE14,
    0x3F95_C28F,
    0x3FA7_AE14,
    0x3F80_0000,
    0x3FA3_D70A,
    0x3F97_0A3D,
    0x3F95_C28F,
    0x3FA1_47AE,
    0x3F87_AE14,
    0x3F93_3333,
    0x3F8E_147B,
    0x3F8C_CCCD,
    0x3F9A_E148,
    0x3F80_0000,
];

fn f(record: &[u8], at: usize) -> f64 {
    record.get(at..at + 4).map_or(0.0, |b| {
        f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    })
}

/// The engine as the dyno reads it: idle, redline and limiter, rpm, and the
/// nine-point torque curve with the turbo's, kN m.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Engine {
    pub idle: f64,
    pub redline: f64,
    pub limiter: f64,
    pub curve: [f64; 9],
}

impl Engine {
    pub fn of(record: &[u8]) -> Self {
        let mut curve = [0.0; 9];
        for (k, point) in curve.iter_mut().enumerate() {
            *point = f64::from((f(record, 0x310 + 4 * k) + f(record, 0x334 + 4 * k)) as f32);
        }
        Self {
            idle: f(record, 0x300),
            redline: f(record, 0x304),
            limiter: f(record, 0x308),
            curve,
        }
    }

    /// `0x5764D0` over the curve: linear, the ends held, the index truncated.
    pub fn torque(&self, rpm: f64) -> f64 {
        let inverse = f64::from((8.0 / (self.limiter - self.idle)) as f32);
        let at = (rpm - self.idle) * inverse;
        let i = at as i64;
        if at < 0.0 || i < 0 {
            return self.curve[0];
        }
        let i = i as usize;
        if i >= 8 {
            return self.curve[8];
        }
        let t = at - i as f64;
        (1.0 - t) * self.curve[i] + t * self.curve[i + 1]
    }
}

/// One of the chart's samples: rpm, torque and power in the screen's units
/// (N m and kW, or ft-lb and hp).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub rpm: f64,
    pub torque: f64,
    pub power: f64,
}

/// The chart's 32 samples, idle to the limiter (`0x53D0A0`).
pub fn chart(engine: &Engine, metric: bool) -> Vec<Sample> {
    let step = (engine.limiter - engine.idle) * f64::from(CHART_STEP);
    let mut out = Vec::with_capacity(32);
    let mut rpm = engine.idle;
    while rpm <= engine.limiter && out.len() < 64 {
        let torque = engine.torque(rpm) * 1000.0;
        let power = torque * rpm * KW_PER_NM_RPM;
        out.push(if metric {
            Sample { rpm, torque, power }
        } else {
            Sample {
                rpm,
                torque: torque * NM_TO_FTLB,
                power: power * HP_PER_KW,
            }
        });
        rpm += step;
    }
    out
}

/// The chart's axes (`0x53D0A0`): 0 to 10,000 rpm, torque to 813.49 N m or
/// 600 ft-lb, power to 447.42 kW or 600 hp.
pub fn chart_top(metric: bool) -> (f64, f64) {
    if metric {
        (813.49, 447.42)
    } else {
        (600.0, 600.0)
    }
}

/// The chart's two captions (`0x53D0A0`): the power object (`0xE2A8254C`)
/// printed from `LABEL_TUNING_HORSEPOWER` ("Power ( %s )") and the torque
/// object (`0x2345F69E`) from `LABEL_TUNING_TORQUE` ("Torque ( %s )"),
/// each with its unit ([`caption_units`]).
pub const POWER_CAPTION: u32 = 0x0628_5E80;
pub const TORQUE_CAPTION: u32 = 0x38D5_48D2;

/// The captions' units (`0x53D0A0`, `0x5EA8B0` the metric switch): the
/// torque's `DYNO_NM` or `DYNO_FTLBS`, the power's `DYNO_KW` or
/// `DYNO_BHP`, as language hashes.
pub fn caption_units(metric: bool) -> (u32, u32) {
    if metric {
        (0x5B81_D613, 0x5B81_D5BA)
    } else {
        (0xACB8_DFF3, 0xCBBC_6512)
    }
}

/// The Results' units (`0x54A970`): the times' `HUD_SECONDS_ABBREVIATION`
/// ("Sec.", `0x54A9E3`), the top speed's `DYNO_KMH` or `HUD_MPH`
/// (`0x54ABEB`); the peaks' are the captions' ([`caption_units`]).
pub const SECONDS_UNIT: u32 = 0x29F4_BF03;

pub fn speed_unit(metric: bool) -> u32 {
    if metric {
        0xCBBC_8BF8
    } else {
        0x8569_AB44
    }
}

/// A caption's text: its format's `%s` the unit (`0x537B80`).
pub fn caption(format: &str, unit: &str) -> String {
    format.replacen("%s", unit, 1)
}

/// The individual parts screen's two figures (`0x562530`, objects
/// `0x18531358` and `0x6BB32446`): `%$2.2f %s` (`0x79D800`) of the change
/// the highlighted part makes, the torque in N m or ft-lbs (`0x784550`'s
/// 1000, `0x79BEFC`'s 0.7375621 unless metric) and the power in kW or bhp
/// (`0x79BEF0`'s 1.341022 unless metric), the units the captions'
/// ([`caption_units`], `0x83AA1A` the switch). No sign but a negative's.
pub const PART_FIGURE_FORMAT: &str = "%$2.2f %s";

pub fn part_figures(
    torque_nm: f64,
    power_kw: f64,
    metric: bool,
    word: &dyn Fn((u32, &str)) -> String,
) -> [String; 2] {
    let (torque_unit, power_unit) = caption_units(metric);
    let (torque, torque_english, power, power_english) = if metric {
        (torque_nm, "Nm", power_kw, "kW")
    } else {
        (
            torque_nm * 0.737_562_1,
            "ft-lbs",
            power_kw * 1.341_022,
            "bhp",
        )
    };
    let figure = |value: f64, unit: (u32, &str)| {
        let digits = crate::g_meter::text_places(value.abs() as f32, 2);
        let sign = if value < 0.0 { "-" } else { "" };
        format!("{sign}{digits} {}", word(unit))
    };
    [
        figure(torque, (torque_unit, torque_english)),
        figure(power, (power_unit, power_english)),
    ]
}

/// The Results' peaks' formats (`0x54A970`): `TUNING_MAX_TORQUE_FORMAT`
/// (`0x54AD30`) and `TUNING_MAX_HP_FORMAT` (`0x54AE7A`), both
/// "%$3.1f %s^@%$d rpm", the `^` a line break.
pub const TORQUE_FORMAT: (u32, &str) = (0x76F2_BC60, "%$3.1f %s^@%$d rpm");
pub const POWER_FORMAT: (u32, &str) = (0x43AE_EF78, "%$3.1f %s^@%$d rpm");
/// A time's row, `%s %s` (`0x794FD8`): the time and its unit.
pub const TIME_FORMAT: &str = "%s %s";
/// The top speed's, `%$3.1f %s` (`0x7951F0`).
pub const SPEED_FORMAT: &str = "%$3.1f %s";
/// What a row with nothing to show reads (`0x54AA6E` and the rows'
/// like it): `DISCOUNT_NOT_APPLICABLE`, "n/a".
pub const NOT_APPLICABLE: (u32, &str) = (0xA4C0_2484, "n/a");

/// One of the Results' values as `0x54A970` prints it, in the language
/// `word` reads (a hash and its English): the times `%s %s`
/// (`0x577240`'s flags 0 and `HUD_SECONDS_ABBREVIATION`), the top speed
/// `%$3.1f %s`, the peaks their format with the unit and the rpm rounded
/// (`0x784260`'s 0.5 added, `0x75BED4`); "n/a" where the run has none (a
/// time of 0, a speed or peak not over 0).
pub fn result_text(
    results: &Results,
    row: usize,
    metric: bool,
    word: &dyn Fn((u32, &str)) -> String,
) -> String {
    use crate::test_panel::{printf, Arg};
    let not_applicable = || word(NOT_APPLICABLE);
    let (torque_unit, power_unit) = caption_units(metric);
    let time = |seconds: f64| {
        let ticks = (seconds * 4000.0).round() as i64;
        if ticks <= 0 {
            return not_applicable();
        }
        printf(
            TIME_FORMAT,
            &[
                Arg::Text(crate::race_hud::time_text(ticks, 0)),
                Arg::Text(word((SECONDS_UNIT, "Sec."))),
            ],
        )
    };
    let peak = |format: (u32, &str), value: f64, unit: (u32, &str), rpm: f64| {
        if value <= 0.0 {
            return not_applicable();
        }
        printf(
            &word(format),
            &[
                Arg::Float(value as f32),
                Arg::Text(word(unit)),
                Arg::Int((rpm + 0.5) as i64),
            ],
        )
    };
    match row {
        0 => time(results.zero_to_60),
        1 => time(results.zero_to_100),
        2 => {
            if results.top_speed <= 0.0 {
                return not_applicable();
            }
            let (speed, english) = if metric {
                (results.top_speed * 3.6, "KM/H")
            } else {
                (results.top_speed * 2.237, "MPH")
            };
            printf(
                SPEED_FORMAT,
                &[
                    Arg::Float(speed as f32),
                    Arg::Text(word((speed_unit(metric), english))),
                ],
            )
        }
        3 => {
            let nm = results.peak_torque * 1000.0;
            let (value, english) = if metric {
                (nm, "Nm")
            } else {
                (nm * 0.737_562, "ft-lbs")
            };
            peak(
                TORQUE_FORMAT,
                value,
                (torque_unit, english),
                results.peak_torque_rpm,
            )
        }
        _ => {
            let (value, english) = if metric {
                (results.peak_power, "kW")
            } else {
                (results.peak_power * 1.341_022, "bhp")
            };
            peak(
                POWER_FORMAT,
                value,
                (power_unit, english),
                results.peak_power_rpm,
            )
        }
    }
}

/// A run's Results (`0x523330`'s record).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Results {
    /// m/s.
    pub top_speed: f64,
    /// Seconds, the car's factor applied; 0 when the run never got there.
    pub zero_to_60: f64,
    pub zero_to_100: f64,
    /// kN m and kW, each with its rpm.
    pub peak_torque: f64,
    pub peak_torque_rpm: f64,
    pub peak_power: f64,
    pub peak_power_rpm: f64,
    pub limiter: f64,
    /// The quarter mile, 400.5 m: seconds and m/s.
    pub quarter: f64,
    pub quarter_speed: f64,
}

/// The peaks, every 50 rpm from idle (`0x5B5810`, `0x5B56E0`).
fn peaks(engine: &Engine) -> (f64, f64, f64, f64) {
    let (mut torque, mut torque_rpm, mut power, mut power_rpm) = (0.0, 0.0, 0.0, 0.0);
    let mut rpm = engine.idle;
    while rpm < engine.limiter {
        let t = engine.torque(rpm);
        let p = t * 1000.0 * rpm * KW_PER_NM_RPM;
        if torque < t {
            (torque, torque_rpm) = (t, rpm);
        }
        if power < p {
            (power, power_rpm) = (p, rpm);
        }
        rpm += 50.0;
    }
    (torque, torque_rpm, power, power_rpm)
}

/// `0x5B06A0`: full torque in each gear at 1/60 s steps; a change once the
/// rpm reaches the change point less 100 takes a third of a second down and
/// two thirds up with no drive; drag `v^2 +0x370 / m`. Returns 0-60, 0-100,
/// the quarter's time and speed, unscaled.
fn run(record: &[u8], gearbox: usize, engine: &Engine) -> (f64, f64, f64, f64) {
    let mass = f(record, 0x220);
    let drag = f(record, 0x370);
    let bias = f(record, gearbox + 0x10);
    let fin = (1.0 - bias) * f(record, gearbox + 0x08) + bias * f(record, gearbox + 0x0C);
    let radius = (1.0 - bias) * f(record, 0x130) + bias * f(record, 0x190);
    let ratios: Vec<f64> = (0..6)
        .map(|k| f(record, gearbox + 0x28 + 4 * k))
        .take_while(|&ratio| ratio != 0.0)
        .collect();
    if mass <= 0.0 || radius <= 0.0 || ratios.is_empty() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    // `0x5AC7D0`: each change at the redline less 100, the top gear's at
    // the limiter plus 500.
    let mut up = vec![engine.redline - 100.0; ratios.len() - 1];
    up.push(engine.limiter + 500.0);
    let (mut v, mut t, mut x) = (0.0f64, 0.0f64, 0.0f64);
    let (mut gear, mut shifting, mut state, mut down) = (0usize, false, 1.0f64, true);
    let (mut t60, mut t100, mut tq, mut vq) = (0.0, 0.0, 0.0, 0.0);
    let mut stalled = 0usize;
    for _ in 0..RUN_STEPS {
        // Past the top gear the original reads on into the record; the car
        // coasts, which is what that reads as.
        let ratio = ratios.get(gear).copied().unwrap_or(0.0);
        let rpm = v / radius * ratio * fin * RPM_K;
        let change = up.get(gear).copied().unwrap_or(engine.limiter + 500.0);
        let force = if shifting || rpm < change - 100.0 {
            shifting = false;
            engine.torque(rpm) * ratio * fin / radius / mass
        } else {
            shifting = true;
            state += DT * if down { -3.0 } else { 1.5 };
            if state <= 0.0 {
                state = 0.0;
                down = false;
            } else if state >= 1.0 {
                shifting = false;
                gear += 1;
                state = 1.0;
                down = true;
            }
            0.0
        };
        let a = force - v * drag * v / mass;
        t += DT;
        let dv = a * DT;
        x += (0.5 * dv + v) * DT;
        v += dv;
        if t60 == 0.0 && v * MS_TO_MPH >= 60.0 {
            t60 = t;
        }
        if t100 == 0.0 && v * MS_TO_MPH >= 100.0 {
            t100 = t;
        }
        if tq == 0.0 && x >= QUARTER {
            (tq, vq) = (t, v);
        }
        if t60 != 0.0 && t100 != 0.0 && tq != 0.0 {
            break;
        }
        // A car that will never get there stops gaining; the original runs
        // its 999,999 steps to the same zeros (ours: a minute of that ends
        // it).
        stalled = if dv <= 0.0 { stalled + 1 } else { 0 };
        if stalled > 3600 {
            break;
        }
    }
    (t60, t100, tq, vq)
}

/// A built car's Results. `gearbox` is its gearbox's block (`+0x2C0` or
/// `+0x420 + 0x40 x tier`), `car` its record's index for the factors.
pub fn results(record: &[u8], gearbox: usize, car: usize) -> Option<Results> {
    let engine = Engine::of(record);
    if engine.limiter <= engine.idle {
        return None;
    }
    let top_speed = crate::car_ratings::top_speed(record, gearbox)?;
    let (peak_torque, peak_torque_rpm, peak_power, peak_power_rpm) = peaks(&engine);
    let (t60, t100, quarter, quarter_speed) = run(record, gearbox, &engine);
    let factor = |table: &[u32; 31]| {
        table
            .get(car)
            .map_or(0.0, |&bits| f64::from(f32::from_bits(bits)))
    };
    Some(Results {
        top_speed,
        zero_to_60: t60 * factor(&FACTOR_60),
        zero_to_100: t100 * factor(&FACTOR_100),
        peak_torque,
        peak_torque_rpm,
        peak_power,
        peak_power_rpm,
        limiter: engine.limiter,
        quarter,
        quarter_speed,
    })
}

/// The Results' three records (`0x83A65C`, `0x83A6C8`, `0x83A734`): Current,
/// Previous and First Run.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Board {
    pub current: Option<Results>,
    pub previous: Option<Results>,
    pub first: Option<Results>,
}

impl Board {
    /// A run's results in (`0x523330`): the first run is kept as First Run,
    /// and Current moves down to Previous.
    pub fn record(&mut self, results: Results) {
        if self.first.is_none() {
            self.first = Some(results);
        } else {
            self.previous = self.current;
        }
        self.current = Some(results);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_tuning::Setup;
    use crate::car_upgrades::{Levels, Shop, RECORD_BYTES};

    fn built(globalb: &[u8], car: &str, level: u8) -> (Vec<u8>, usize) {
        let shop = Shop::parse(globalb).unwrap();
        let mut parts = shop.fit(&Levels([level; 9])).parts;
        shop.fit_aero(&mut parts, [level; 4], false);
        let fitted = shop.fit_parts(parts).with_tuning(Some(Setup::default()));
        let bundle = crate::car_upgrades::upgraded_bundle(globalb, car, &fitted).unwrap();
        let tier = fitted.gearbox_tier();
        let gearbox = if (1..=3).contains(&tier) {
            0x420 + 0x40 * tier
        } else {
            0x2C0
        };
        (bundle[0x10..0x10 + RECORD_BYTES].to_vec(), gearbox)
    }

    fn near(value: f64, want: f64, tolerance: f64) -> bool {
        (value - want).abs() <= tolerance
    }

    /// `0x53D0A0`: the power caption's format (`0x53D147`) and its unit,
    /// `DYNO_BHP` plus, metric, `0x8FC570A8` (`0x53D14E`, `0x53D153`), into
    /// object `0xE2A8254C`; the torque's (`0x53D1B9`), `DYNO_FTLBS` plus
    /// `0xAEC8F620`, into `0x2345F69E`. The English the files hold.
    #[test]
    fn the_captions_are_the_charts() {
        let label = |name: &str| crate::car_parts_db::bstring_hash(name);
        assert_eq!(label("LABEL_TUNING_HORSEPOWER"), POWER_CAPTION);
        assert_eq!(label("LABEL_TUNING_TORQUE"), TORQUE_CAPTION);
        assert_eq!(caption_units(true), (label("DYNO_NM"), label("DYNO_KW")));
        assert_eq!(
            caption_units(false),
            (label("DYNO_FTLBS"), label("DYNO_BHP"))
        );
        assert_eq!(caption("Torque ( %s )", "Nm"), "Torque ( Nm )");
        if let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") {
            let strings = crate::language::Strings::parse(&english);
            assert_eq!(strings.get(POWER_CAPTION), Some("Power ( %s )"));
            assert_eq!(strings.get(TORQUE_CAPTION), Some("Torque ( %s )"));
            assert_eq!(strings.get(caption_units(true).0), Some("Nm"));
            assert_eq!(strings.get(caption_units(false).1), Some("bhp"));
        }
    }

    /// `vectors_dyno.txt`'s 240SX, stock and Extreme: the chart's samples
    /// and every number the Results show.
    #[test]
    fn the_240sx_on_the_dyno() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let (record, gearbox) = built(&globalb, "240SX", 0);
        let samples = chart(&Engine::of(&record), true);
        assert_eq!(samples.len(), 32);
        assert!(near(samples[0].rpm, 800.0, 1e-3) && near(samples[0].torque, 140.0, 0.01));
        assert!(near(samples[0].power, 11.73, 0.01));
        assert!(near(samples[31].torque, 150.0, 0.01), "{:?}", samples[31]);
        let r = results(&record, gearbox, 3).unwrap();
        assert!(near(r.top_speed, 58.11, 0.01), "{r:?}");
        assert!(near(r.zero_to_60, 8.294, 0.002), "{r:?}");
        assert!(near(r.zero_to_100, 22.273, 0.002), "{r:?}");
        assert!(near(r.peak_torque * 1000.0, 215.6, 0.1) && near(r.peak_torque_rpm, 4700.0, 0.5));
        assert!(near(r.peak_power, 115.8, 0.1) && near(r.peak_power_rpm, 5450.0, 0.5));
        assert!(
            near(r.quarter, 15.050, 0.002) && near(r.quarter_speed, 41.44, 0.01),
            "{r:?}"
        );

        let (record, gearbox) = built(&globalb, "240SX", 3);
        let r = results(&record, gearbox, 3).unwrap();
        assert!(near(r.top_speed, 97.90, 0.01), "{r:?}");
        assert!(near(r.zero_to_60, 3.476, 0.002), "{r:?}");
        assert!(near(r.zero_to_100, 7.995, 0.002), "{r:?}");
        assert!(near(r.peak_torque * 1000.0, 454.5, 0.1) && near(r.peak_torque_rpm, 6950.0, 0.5));
        assert!(near(r.peak_power, 364.4, 0.1) && near(r.peak_power_rpm, 8450.0, 0.5));
        assert!(near(r.quarter, 10.517, 0.002), "{r:?}");
    }

    /// The first run stays as First Run; later ones push Current to
    /// Previous.
    #[test]
    fn the_board_keeps_three_runs() {
        let run = |s: f64| Results {
            top_speed: s,
            ..Results::default()
        };
        let mut board = Board::default();
        board.record(run(1.0));
        assert_eq!(
            (board.current, board.previous, board.first),
            (Some(run(1.0)), None, Some(run(1.0)))
        );
        board.record(run(2.0));
        board.record(run(3.0));
        assert_eq!(board.current, Some(run(3.0)));
        assert_eq!(board.previous, Some(run(2.0)));
        assert_eq!(board.first, Some(run(1.0)));
    }

    /// The Results as `0x54A970` prints them: each row's format and unit by
    /// the keys it pushes, in English and German, "n/a" for a row with
    /// nothing.
    #[test]
    fn the_results_print_as_the_original() {
        let r = Results {
            top_speed: 70.0,
            zero_to_60: 5.235,
            zero_to_100: 0.0,
            peak_torque: 0.4545,
            peak_torque_rpm: 6950.0,
            peak_power: 0.0,
            peak_power_rpm: 0.0,
            ..Results::default()
        };
        let english = |(_, text): (u32, &str)| text.to_string();
        let rows: Vec<String> = (0..5)
            .map(|row| result_text(&r, row, true, &english))
            .collect();
        assert_eq!(
            rows,
            [
                " 5.23 Sec.",
                "n/a",
                "252.0 KM/H",
                "454.5 Nm^@6,950 rpm",
                "n/a"
            ]
        );
        assert_eq!(
            result_text(&r, 3, false, &english),
            "335.2 ft-lbs^@6,950 rpm"
        );
        let bstring = crate::car_materials::bstring_hash;
        assert_eq!(bstring("TUNING_MAX_TORQUE_FORMAT"), TORQUE_FORMAT.0);
        assert_eq!(bstring("TUNING_MAX_HP_FORMAT"), POWER_FORMAT.0);
        assert_eq!(bstring("DISCOUNT_NOT_APPLICABLE"), NOT_APPLICABLE.0);
        for (name, language) in [
            ("English", crate::language::Language::English),
            ("German", crate::language::Language::German),
        ] {
            let Ok(bytes) = std::fs::read(format!("../nfsu2/LANGUAGES/{name}.bin")) else {
                return;
            };
            let strings = crate::language::Strings::parse_wide(&bytes);
            if language == crate::language::Language::English {
                assert_eq!(strings.get(TORQUE_FORMAT.0), Some(TORQUE_FORMAT.1));
                assert_eq!(strings.get(POWER_FORMAT.0), Some(POWER_FORMAT.1));
                assert_eq!(strings.get(NOT_APPLICABLE.0), Some(NOT_APPLICABLE.1));
            }
            for key in [TORQUE_FORMAT.0, POWER_FORMAT.0, NOT_APPLICABLE.0] {
                assert!(
                    strings.get(key).is_some_and(|text| !text.is_empty()),
                    "{name}"
                );
            }
        }
    }

    /// The parts screen's figures (`0x562530`): `%$2.2f %s`, no plus sign,
    /// the units by the captions' keys picked by `0x83AA1A`.
    #[test]
    fn the_parts_figures_print_as_the_original() {
        let english = |(_, text): (u32, &str)| text.to_string();
        assert_eq!(
            part_figures(12.5, -3.25, true, &english),
            ["12.50 Nm", "-3.25 kW"]
        );
        assert_eq!(
            part_figures(1000.0, 10.0, false, &english),
            ["737.56 ft-lbs", "13.41 bhp"]
        );
        assert_eq!(part_figures(0.0, -0.001, true, &english)[1], "-0.00 kW");
    }
}
