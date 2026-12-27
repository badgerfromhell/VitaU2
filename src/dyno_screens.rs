//! The dyno's Chart and its Results as the original draws them (item 80):
//! `UI_PerformanceDyno_Chart.fng` and `UI_PerformanceDyno_Results.fng`, both
//! `GLOBAL/InGamePerformanceTuning.bun`'s.
//!
//! - **The Chart** (`0x557A10`, `0x53D0A0`): the package's grid, 0 to 10
//!   thousand rpm across, with the axes' numbers written over it, the power's
//!   on the left (`HP_DATA_1` to `_6`) and the torque's on the right
//!   (`TORQUE_DATA_1` to `_6`), each axis's two captions, and, at the run's
//!   end, the peaks in `CHART_LEGEND`. While the run goes the board is at
//!   125 of 255, the car on its rollers seen through it, and it is whole at
//!   the end (`FULL`, `0x54A800`).
//! - **The curves** (`0x50DE90`) are lines of one pixel drawn over the
//!   package in its own 640 by 480 canvas (`0x5378C0`: the packages, then
//!   `0x510090`), inside the box at `0x7FA3C0`. That box stands about ten
//!   units right of the package's grid and eleven under it: the original's
//!   own misfit, kept.
//! - **The Results** (`0x54A970`): three columns of five, the Current run's,
//!   the Previous's and the First Run's, "n/a" for a run not made, over the
//!   car's three bars (`0x5103D0`).

use crate::car_dyno::{self, Results, Sample};
use crate::feng::{self, feng_hash, Changes, Package};
use crate::language::Strings;

pub const CHART: &str = "UI_PerformanceDyno_Chart.fng";
pub const RESULTS: &str = "UI_PerformanceDyno_Results.fng";

/// The Chart's board, sent `FadeIn` at a run's start (its chain leaves it at
/// 125) and `FULL` at the run's end or over a run already made.
const BOARD: u32 = 0x11BF_9934;
/// The two captions beside the board (`0x53D0A0`).
const POWER_CAPTION: u32 = 0xE2A8_254C;
const TORQUE_CAPTION: u32 = 0x2345_F69E;
/// The numbers up each side: six, a fifth of the top apart (`0x784554`).
const NUMBERS: i64 = 6;
const NUMBER_SHARE: f64 = 0.2;

/// Where the curves go on the canvas, `0x7FA3C0` and `0x7FA3C8`: left, top,
/// width, height.
pub const BOX: [f32; 4] = [79.0, 73.0, 486.0, 312.0];
/// The rpm at the box's right edge (`0x461C4000`).
const RPM_TOP: f64 = 10_000.0;

/// The front end's program doubles what a vertex colour gives (`fx/fe.efx`),
/// and the curves' go to it whole where a package's are halved first
/// (`0x536A50`): what the screen shows of an ARGB, as RGBA.
const fn shown(argb: u32) -> [u8; 4] {
    const fn doubled(byte: u32) -> u8 {
        let twice = (byte & 0xFF) * 2;
        if twice > 255 {
            255
        } else {
            twice as u8
        }
    }
    [
        doubled(argb >> 16),
        doubled(argb >> 8),
        doubled(argb),
        (argb >> 24) as u8,
    ]
}

/// The run's own pair, the first run's behind it, and the cursor.
const TORQUE: [u8; 4] = shown(0xFFAA_8000);
const POWER: [u8; 4] = shown(0xFF1A_95AF);
const FIRST_TORQUE: [u8; 4] = shown(0x82AA_8000);
const FIRST_POWER: [u8; 4] = shown(0x821A_95AF);
const CURSOR: [u8; 4] = shown(0xFFFF_FF00);

/// The Chart's package filled: `progress` the run's, 0 to 1, and `results`
/// the run's own once it is whole.
pub fn chart(metric: bool, progress: f32, results: Option<&Results>, strings: &Strings) -> Changes {
    let mut changes = Changes::default();
    let (torque_unit, power_unit) = car_dyno::caption_units(metric);
    for (object, format, unit) in [
        (POWER_CAPTION, car_dyno::POWER_CAPTION, power_unit),
        (TORQUE_CAPTION, car_dyno::TORQUE_CAPTION, torque_unit),
    ] {
        changes.by_hash.entry(object).or_default().text = Some(car_dyno::caption(
            strings.resolve(format),
            strings.resolve(unit),
        ));
    }
    let (torque_top, power_top) = car_dyno::chart_top(metric);
    for (name, top) in [("HP_DATA_", power_top), ("TORQUE_DATA_", torque_top)] {
        let step = (top * NUMBER_SHARE) as i64;
        for row in 0..NUMBERS {
            changes.object(&format!("{name}{}", row + 1)).text = Some((step * row).to_string());
        }
    }
    if progress >= 1.0 {
        changes.by_hash.entry(BOARD).or_default().script = Some((feng_hash("FULL"), 0.0));
        // `0x54A620`: the two peaks, then the legend's `Show`.
        for (name, row) in [("MAX_TORQUE_DATA", 3), ("MAX_HP_DATA", 4)] {
            changes.object(name).text = Some(result(results, row, metric, strings));
        }
        changes.object("CHART_LEGEND").script = Some((feng_hash("SHOW"), 0.0));
    }
    changes
}

/// One of a run's figures, "n/a" of a run not made.
fn result(results: Option<&Results>, row: usize, metric: bool, strings: &Strings) -> String {
    let word = |key: u32| strings.resolve(key).to_string();
    results.map_or_else(
        || word(car_dyno::NOT_APPLICABLE),
        |results| car_dyno::result_text(results, row, metric, &word),
    )
}

/// The curves out to the run's progress and the cursor there (`0x50DE90`),
/// each line handed to `line` as its two ends on the canvas and its colour:
/// the run's torque and power, then the `first` run's, once there is one
/// behind it. All of them stop at one rpm: `progress` of the way from the
/// first sample to the last of the longest curve.
pub fn curves(
    live: &[Sample],
    first: Option<&[Sample]>,
    metric: bool,
    progress: f32,
    mut line: impl FnMut([f32; 2], [f32; 2], [u8; 4]),
) {
    let (torque_top, power_top) = car_dyno::chart_top(metric);
    let [left, top, width, height] = BOX;
    let across = |rpm: f64| left + width * (rpm / RPM_TOP).clamp(0.0, 1.0) as f32;
    let up = |value: f64, most: f64| top + height - height * (value / most).clamp(0.0, 1.0) as f32;
    // The longest curve's ends; the first of two as long.
    let (mut from, mut to) = (0.0, 0.0);
    for samples in [Some(live), first].into_iter().flatten() {
        if let (Some(begin), Some(end)) = (samples.first(), samples.last()) {
            if end.rpm > to {
                (from, to) = (begin.rpm, end.rpm);
            }
        }
    }
    let reach = across(from + (to - from) * f64::from(progress));
    type Pick = fn(&Sample) -> f64;
    let torque: (Pick, f64) = (|sample| sample.torque, torque_top);
    let power: (Pick, f64) = (|sample| sample.power, power_top);
    let first = first.unwrap_or_default();
    for (samples, (pick, most), colour) in [
        (live, torque, TORQUE),
        (live, power, POWER),
        (first, torque, FIRST_TORQUE),
        (first, power, FIRST_POWER),
    ] {
        for pair in samples.windows(2) {
            let at = |sample: &Sample| [across(sample.rpm), up(pick(sample), most)];
            let (a, b) = (at(&pair[0]), at(&pair[1]));
            if reach < a[0] {
                break;
            }
            if reach < b[0] {
                let share = ((reach - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0);
                line(a, [reach, a[1] + (b[1] - a[1]) * share], colour);
                break;
            }
            line(a, b, colour);
        }
    }
    if progress < 1.0 {
        line([reach, top + height], [reach, top], CURSOR);
    }
}

/// The Results' package filled (`0x54A970`): the runs in their columns and
/// the car's three bars, acceleration, top speed and handling, 0 to 1.
pub fn results(
    package: &Package,
    metric: bool,
    current: Option<&Results>,
    previous: Option<&Results>,
    first: Option<&Results>,
    bars: [f32; 3],
    strings: &Strings,
) -> Changes {
    let mut changes = Changes::default();
    for (column, run) in [
        ("CURRENT_DATA_", current),
        ("PREV_DATA_", previous),
        ("FR_DATA_", first),
    ] {
        for row in 0..5 {
            changes.object(&format!("{column}{}", row + 1)).text =
                Some(result(run, row, metric, strings));
        }
    }
    for (bar, value) in feng::PACKAGE_BARS.iter().zip(bars) {
        feng::stat_bar(&mut changes, package, bar, value, value);
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_dyno::Engine;
    use crate::feng::rest_check;

    const BUNDLE: &str = "GLOBAL/InGamePerformanceTuning.bun";

    fn engine(limiter: f64) -> Engine {
        Engine {
            idle: 800.0,
            redline: limiter - 500.0,
            limiter,
            curve: [0.20, 0.24, 0.28, 0.31, 0.33, 0.33, 0.31, 0.28, 0.24],
        }
    }

    fn drawn(
        live: &[Sample],
        first: Option<&[Sample]>,
        progress: f32,
    ) -> Vec<([f32; 2], [f32; 2], [u8; 4])> {
        let mut out = Vec::new();
        curves(live, first, true, progress, |a, b, colour| {
            out.push((a, b, colour))
        });
        out
    }

    /// The run's curves reach its progress and stop there with the cursor;
    /// whole, there is no cursor and the last point is the limiter's.
    #[test]
    fn the_curves_stop_at_the_runs_progress() {
        let live = car_dyno::chart(&engine(8000.0), true);
        let half = drawn(&live, None, 0.5);
        let last = live.last().unwrap().rpm;
        let reach = 79.0 + 486.0 * ((800.0 + (last - 800.0) * 0.5) / 10_000.0) as f32;
        let (cursor, lines) = half.split_last().unwrap();
        assert_eq!(cursor.2, [255, 255, 0, 255]);
        assert_eq!((cursor.0[1], cursor.1[1]), (385.0, 73.0));
        assert!((cursor.0[0] - reach).abs() < 0.01, "{cursor:?} {reach}");
        for (_, b, _) in lines {
            assert!(b[0] <= reach + 0.01);
        }
        assert!(lines.iter().any(|(_, b, _)| (b[0] - reach).abs() < 0.01));
        let whole = drawn(&live, None, 1.0);
        assert_eq!(whole.len(), 2 * (live.len() - 1), "no cursor");
        let right = whole.iter().map(|(_, b, _)| b[0]).fold(0.0, f32::max);
        assert!((right - (79.0 + 486.0 * last as f32 / 10_000.0)).abs() < 0.01);
    }

    /// The first run's pair goes behind at half the alpha and is drawn out
    /// to the same rpm as the run's own.
    #[test]
    fn the_first_run_is_drawn_out_with_it() {
        let live = car_dyno::chart(&engine(9000.0), true);
        let first = car_dyno::chart(&engine(7000.0), true);
        let lines = drawn(&live, Some(&first), 0.25);
        let furthest = |alpha: u8| {
            lines
                .iter()
                .filter(|(_, _, colour)| colour[3] == alpha && *colour != CURSOR)
                .map(|(_, b, _)| b[0])
                .fold(0.0, f32::max)
        };
        assert!((furthest(0xFF) - furthest(0x82)).abs() < 0.01);
        assert!(furthest(0x82) > 79.0);
    }

    /// No run, no line but the cursor at the box's left.
    #[test]
    fn nothing_to_draw_draws_no_curve() {
        assert_eq!(drawn(&[], None, 1.0), []);
    }

    fn sample_results() -> Results {
        Results {
            top_speed: 60.0,
            zero_to_60: 6.5,
            zero_to_100: 15.25,
            peak_torque: 0.33,
            peak_torque_rpm: 5200.0,
            peak_power: 210.0,
            peak_power_rpm: 7100.0,
            ..Results::default()
        }
    }

    /// The Chart's package: the numbers climb both sides, the power's on the
    /// left, the legend hidden until the run is whole, the board seen
    /// through until then.
    #[test]
    fn the_chart_is_the_packages() {
        let (Some(package), Some((fonts, strings))) = (
            rest_check::package(BUNDLE, CHART),
            rest_check::fonts_and_strings(),
        ) else {
            return;
        };
        let at = |name: &str| feng::canvas_position(&package, package.named(name)[0]);
        for row in 1..6 {
            for side in ["HP_DATA", "TORQUE_DATA"] {
                let (low, high) = (
                    at(&format!("{side}_{row}")),
                    at(&format!("{side}_{}", row + 1)),
                );
                assert!(high[1] < low[1], "{side} {row}");
            }
        }
        assert!(at("HP_DATA_1")[0] < at("TORQUE_DATA_1")[0]);
        let run = sample_results();
        for (progress, legend) in [(0.5, false), (1.0, true)] {
            let changes = chart(false, progress, Some(&run), &strings);
            assert_eq!(
                changes.by_hash[&feng_hash("HP_DATA_6")].text.as_deref(),
                Some("600")
            );
            let quads = feng::quads(&package, &changes, &fonts, &strings);
            let seen = |name: &str| {
                let object = package.named(name)[0];
                quads
                    .iter()
                    .filter(|quad| quad.object == object)
                    .map(|quad| quad.colours[0][3])
                    .max()
                    .unwrap_or(0)
            };
            assert_eq!(seen("MAX_TORQUE_DATA") > 0, legend, "{progress}");
            assert_eq!(seen("MAX_HP_DATA") > 0, legend, "{progress}");
            let board = seen("TORQUE_DATA_1");
            assert!(if legend { board > 200 } else { board < 130 }, "{board}");
        }
        let metric = chart(true, 0.0, None, &strings);
        assert_eq!(
            metric.by_hash[&feng_hash("HP_DATA_6")].text.as_deref(),
            Some("445")
        );
        assert_eq!(
            metric.by_hash[&feng_hash("TORQUE_DATA_2")].text.as_deref(),
            Some("162")
        );
        assert!(metric.by_hash[&POWER_CAPTION]
            .text
            .as_deref()
            .is_some_and(|text| !text.contains('%')));
    }

    /// The Results' three columns are the package's own objects, a run not
    /// made "n/a".
    #[test]
    fn the_results_fill_three_columns() {
        let (Some(package), Some((_, strings))) = (
            rest_check::package(BUNDLE, RESULTS),
            rest_check::fonts_and_strings(),
        ) else {
            return;
        };
        let run = sample_results();
        let changes = results(
            &package,
            false,
            Some(&run),
            None,
            Some(&run),
            [0.5, 0.25, 0.75],
            &strings,
        );
        let x = |name: &str| feng::canvas_position(&package, package.named(name)[0])[0];
        assert!(x("CURRENT_DATA_1") < x("PREV_DATA_1") && x("PREV_DATA_1") < x("FR_DATA_1"));
        for row in 1..=5 {
            for column in ["CURRENT", "PREV", "FR"] {
                let name = format!("{column}_DATA_{row}");
                assert_eq!(package.named(&name).len(), 1, "{name}");
                let text = changes.by_hash[&feng_hash(&name)].text.as_deref().unwrap();
                assert_eq!(
                    text == strings.resolve(car_dyno::NOT_APPLICABLE),
                    column == "PREV"
                );
            }
        }
        let width = |name: &str| changes.by_hash[&feng_hash(name)].size.unwrap()[0];
        assert!(width("TOP_SPEED_CUR") < width("ACCEL_CUR"));
        assert!(width("ACCEL_CUR") < width("HANDLING_CUR"));
    }
}
