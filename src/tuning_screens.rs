//! The tuning's four setting screens as the original draws them (item 80):
//! `UI_PerformanceTuning_Sliders.fng`, `_Drivetrain.fng`, `_Graph.fng` and
//! `_NOS.fng`, all `GLOBAL/InGamePerformanceTuning.bun`'s, over
//! [`tuning_menu`]'s rows.
//!
//! - **The sliders** (`0x55AC10`, `0x557780`, rows `0x549850`, placed by
//!   `0x530AA0`): the suspension's, the aerodynamics', the tires' and
//!   brakes' and, on a page of its own with the gears' speeds along its
//!   top, the drivetrain's. A row is its name, its value, two arrows and a
//!   bar (`0x5273A0`) as long as the setting's whole range: green from the
//!   window's low end to the value, red on to its high end, bare where the
//!   fitted parts do not reach. The words of the two ends and "Tip" stand
//!   under it. Six rows show, the drivetrain's seven.
//! - **The graph** (`0x55AD70`, `0x550580`, `0x549FD0`, `0x549E50`), the
//!   ECU's and the turbo's: nine columns, each the point's value over its
//!   window's two ends, a dot on the value; LEFT and RIGHT pick a point and
//!   UP and DOWN move it.
//! - **The nitrous** (`0x550840`, `0x54A260`, `0x54A190`, `0x5312C0`):
//!   torque up, seconds across, the line the pair moves along and a cross
//!   where it is, over one control from Power to Duration.
//!
//! None has a heading; the help bar has their Back, "Reset to default" and,
//! but on the sliders, whose rows carry it, Tip ([`tuning_menu::tip`]).

use std::collections::HashMap;

use crate::car_dyno;
use crate::fe_touch::{self, Tap};
use crate::feng::{self, feng_hash, Changes, Font, Package, Quad};
use crate::language::Strings;
use crate::sms_screen::{scrollbar_changes, Scrollbar};
use crate::tuning_menu::{self, Category, Row};

pub const SLIDERS: &str = "UI_PerformanceTuning_Sliders.fng";
pub const DRIVETRAIN: &str = "UI_PerformanceTuning_Drivetrain.fng";
pub const GRAPH: &str = "UI_PerformanceTuning_Graph.fng";
pub const NITROUS: &str = "UI_PerformanceTuning_NOS.fng";
pub const PACKAGES: [&str; 4] = [SLIDERS, DRIVETRAIN, GRAPH, NITROUS];

/// `category`'s screen, as Tune Settings opens it (`0x55AB80`).
pub fn package(category: Category) -> &'static str {
    match category {
        Category::Drivetrain => DRIVETRAIN,
        Category::Ecu | Category::Turbo => GRAPH,
        Category::Nitrous => NITROUS,
        _ => SLIDERS,
    }
}

/// Whether `category`'s page plays the sliders' sounds
/// (`fe_screen_sounds::tuning_sliders`, `0x5650C0`): the graph's and the
/// nitrous's handler (`0x5654D0`) plays none, and is one control.
pub fn sounds(category: Category) -> bool {
    !matches!(
        category,
        Category::Ecu | Category::Turbo | Category::Nitrous
    )
}

/// The arrows' textures, which no package names (`0x549850`): a slider's
/// `U2_MENU_MINUS` and `U2_MENU_PLUS`, the brake bias's
/// `U2_MENU_ARROW_WHITE` twice.
const MINUS: u32 = 0x374F_6465;
const PLUS: u32 = 0x760B_DC9D;
pub const ICONS: [u32; 3] = [MINUS, PLUS, feng::list::ARROW];

/// "Tip" (`0x53CD30`), and the notice it opens.
const TIP: u32 = 0xCBBC_B1C5;

/// Rows shown at once (`+0x134`): seven gears' and drive's, six others.
pub fn visible(category: Category) -> usize {
    if category == Category::Drivetrain {
        7
    } else {
        6
    }
}

/// The first row shown once `selected` is current, `first` before
/// (`0x5390E0`): the list moves only as far as shows it.
pub fn first_row(first: usize, selected: usize, visible: usize) -> usize {
    first.clamp((selected + 1).saturating_sub(visible), selected)
}

/// The bar beside the sliders (`0x552780`), its tab at the slider that is
/// current: `0x538080(1, sliders, current)` as the page opens and after
/// every move (`0x5397C8`, `0x53932A`), so any page of two or more has it,
/// whether they all show or not.
const BAR: Scrollbar = Scrollbar {
    name: "ScrollBar",
    vertical: true,
    ends: false,
};

/// A bar's inset at each end (`+0xAC`).
const INSET: f32 = 4.0;
/// Its fill under its top, and the knob's place on it (`0x5273A0`). The
/// open broadcast's `FADEIN` leaves the bars at the knob's own depth, so by
/// the package's order (`feng::quads`) the red covers the knob, which shows
/// only with no red left; the ninth slider's and the nitrous's stand over
/// theirs.
const FILL_DROP: f32 = 5.0;
const KNOB: [f32; 2] = [-4.0, 4.0];
/// Between an arrow and the bar (`0x788210`), the value left of the arrows
/// (`0x785B80`), the texts above their row's top (`0x787ADC`), and a row
/// with words under its bar raised by (`0x530AA0`).
const ARROW_GAP: f32 = 9.0;
const VALUE_LEFT: f32 = 50.0;
const TEXT_RISE: f32 = 3.0;
const ENDS_RISE: f32 = 6.0;
/// The final drive's row, set under the gears'.
const DRIVE_DROP: f32 = 10.0;

/// What a screen is drawn with beside its rows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Focus {
    /// The slider that is current, and the first one shown.
    pub selected: usize,
    pub first: usize,
    /// The graph's point.
    pub point: usize,
    /// The nitrous control's value (`tuning_menu::Widgets::nitrous`).
    pub nitrous: f32,
    /// Since the slider or the point became current, for its highlight,
    /// which pulses in from nothing (`HIGHLIGHT`, 1,200 ms round).
    pub pulse_ms: f32,
}

impl Focus {
    /// What is current on `category`'s page: the graph's point, else the
    /// slider.
    pub fn current(category: Category, selected: usize, point: usize) -> usize {
        if package(category) == GRAPH {
            point
        } else {
            selected
        }
    }
}

/// `category`'s package filled with `rows`.
pub fn changes(
    package: &Package,
    category: Category,
    rows: &[Row],
    focus: &Focus,
    metric: bool,
    fonts: &HashMap<u32, Font>,
    strings: &Strings,
) -> Changes {
    match category {
        Category::Ecu | Category::Turbo => graph(package, rows, focus, metric, fonts, strings),
        Category::Nitrous => nitrous(package, rows, focus, metric, fonts, strings),
        _ => sliders(package, category, rows, focus, metric, fonts, strings),
    }
}

/// `name`'s size in its package.
fn size(package: &Package, name: &str) -> [f32; 2] {
    feng::master(package, name, ([0.0; 2], [16.0, 16.0])).1
}

/// A text's width as `name` draws it.
fn text_width(package: &Package, fonts: &HashMap<u32, Font>, name: &str, text: &str) -> f32 {
    feng::font_of(package, feng_hash(name), fonts)
        .map_or(0.0, |font| font.text_width(text) * size(package, name)[0])
}

/// Where a text object stands with its text's left edge at `left`: its
/// justification has it hang from its left, its middle or its right.
fn from_left(
    package: &Package,
    fonts: &HashMap<u32, Font>,
    name: &str,
    text: &str,
    left: f32,
) -> f32 {
    let justification = package
        .named(name)
        .first()
        .map_or(0, |&at| package.objects[at].justification);
    match justification & 3 {
        0 => left,
        1 => left + text_width(package, fonts, name, text) * 0.5,
        _ => left + text_width(package, fonts, name, text),
    }
}

/// A slider's bar (`0x5273A0`) on the base `n`, whose left and top are
/// `base`: `value` in `window`, on a bar as long as `range`.
#[allow(clippy::too_many_arguments)]
fn bar(
    changes: &mut Changes,
    package: &Package,
    n: usize,
    base: [f32; 2],
    width: f32,
    value: f32,
    window: (f32, f32),
    range: (f32, f32),
) {
    let travel = width - 2.0 * INSET;
    let scale = if range.1 > range.0 {
        travel / (range.1 - range.0)
    } else {
        0.0
    };
    let start = base[0] + INSET + (window.0 - range.0) * scale;
    let knob = start + (value - window.0) * scale;
    let end = knob + (window.1 - value) * scale;
    let top = base[1] + FILL_DROP;
    for (name, from, to) in [
        (format!("SLIDER_HANDLE_{n}"), start, knob),
        (format!("SLIDER_B_HANDLE_{n}"), knob, end),
    ] {
        let height = size(package, &name)[1];
        let change = changes.object(&name);
        change.hidden = Some(to <= from);
        change.position = Some([(from + to) * 0.5, top + height * 0.5]);
        change.size = Some([(to - from).max(0.0), height]);
    }
    let name = format!("SLIDER_KNOB_{n}");
    let [w, h] = size(package, &name);
    changes.object(&name).position = Some([knob + KNOB[0] + w * 0.5, base[1] + KNOB[1] + h * 0.5]);
}

/// The sliders' page and the drivetrain's.
fn sliders(
    package: &Package,
    category: Category,
    rows: &[Row],
    focus: &Focus,
    metric: bool,
    fonts: &HashMap<u32, Font>,
    strings: &Strings,
) -> Changes {
    let mut changes = Changes::default();
    let left_top = |([x, y], [w, h]): ([f32; 2], [f32; 2])| [x - w * 0.5, y - h * 0.5];
    let title = feng::master(package, "TITLE_MASTER", ([-151.0, -46.0], [251.4, 42.1]));
    let data = feng::master(package, "DATA_MASTER", ([131.0, -45.0], [258.8, 41.6]));
    let (step, data_width) = (title.1[1], data.1[0]);
    let ([title_x, title_y], [data_x, data_y]) = (left_top(title), left_top(data));
    let drivetrain = category == Category::Drivetrain;
    let (on, off) = (feng_hash("HIGHLIGHT"), feng_hash("UNHIGHLIGHT"));
    let visible = visible(category);
    let tip = strings.resolve(TIP);
    for (slot, (index, row)) in rows
        .iter()
        .enumerate()
        .skip(focus.first)
        .take(visible)
        .enumerate()
    {
        let n = index + 1;
        let script = if index == focus.selected {
            (on, focus.pulse_ms.rem_euclid(PULSE_MS))
        } else {
            (off, 0.0)
        };
        let drop = slot as f32 * step
            + if drivetrain && row.setting == 9 {
                DRIVE_DROP
            } else {
                0.0
            };
        let mut text = |name: String, text: &str, left: f32, top: f32| {
            let x = from_left(package, fonts, &name, text, left);
            let change = changes.object(&name);
            change.text = Some(text.to_string());
            change.position = Some([x, top]);
            change.script = Some(script);
        };
        text(
            format!("OPTION_NAME_{n}"),
            &row.name,
            title_x,
            title_y + drop - TEXT_RISE,
        );
        text(
            format!("OPTION_DATA_{n}"),
            &row.value,
            data_x - VALUE_LEFT,
            data_y + drop - TEXT_RISE,
        );
        let ends = !(row.low.is_empty() && row.high.is_empty());
        let top = data_y + drop - if ends { ENDS_RISE } else { 0.0 };
        let base = format!("SLIDER_BASE_{n}");
        let arrow = size(package, &format!("LEFT_ARROW_{n}"));
        let height = size(package, &base)[1];
        let (left, right) = (data_x, data_x + data_width);
        let base_left = left + arrow[0] + ARROW_GAP;
        let width = data_width - 2.0 * (arrow[0] + ARROW_GAP);
        // The words under the bar, the high end's hung from its right.
        let under = top + height;
        if ends {
            text(format!("OPTION_DATA_B_{n}"), &row.low, left, under);
            let name = format!("OPTION_DATA_C_{n}");
            let wide = text_width(package, fonts, &name, &row.high);
            text(name, &row.high, right - wide, under);
        }
        if !drivetrain {
            let name = format!("TIP_TEXT_{n}");
            let wide = text_width(package, fonts, &name, tip);
            text(name, tip, base_left + (width - wide) * 0.5, under);
        }
        let arrows = if row.setting == 18 {
            [feng::list::ARROW; 2]
        } else {
            [MINUS, PLUS]
        };
        for (name, x, texture) in [
            (format!("LEFT_ARROW_{n}"), left + arrow[0] * 0.5, arrows[0]),
            (
                format!("RIGHT_ARROW_{n}"),
                right - arrow[0] * 0.5,
                arrows[1],
            ),
        ] {
            let change = changes.object(&name);
            change.texture = Some(texture);
            change.position = Some([x, top + arrow[1] * 0.5]);
            change.script = Some(if script.0 == on {
                (on, ARROW_ON_MS)
            } else {
                script
            });
        }
        let change = changes.object(&base);
        change.position = Some([base_left + width * 0.5, top + height * 0.5]);
        change.size = Some([width, height]);
        bar(
            &mut changes,
            package,
            n,
            [base_left, top],
            width,
            row.at,
            row.window,
            row.range,
        );
    }
    if drivetrain {
        // The speeds over the bars, eight a seventh of the gears' range
        // apart: 60 km/h or 35 mph.
        let step = if metric { 60 } else { 35 };
        for n in 0..8 {
            changes.by_hash.entry(SPEEDS + n).or_default().text = Some((n * step).to_string());
        }
    } else {
        let bar = scrollbar_changes(package, BAR, 1, rows.len(), focus.selected + 1);
        changes.by_hash.extend(bar.by_hash);
    }
    changes
}

/// The focused text's pulse, and an arrow's highlight run out.
const PULSE_MS: f32 = 1200.0;
const ARROW_ON_MS: f32 = 180.0;
/// The drivetrain's speeds, `#AEA3C019` the first of eight.
const SPEEDS: u32 = 0xAEA3_C019;

/// The graph's box on the canvas from its centre: left, bottom, width,
/// height (`0x799380`, `0x8637C0`), and its share between two of the nine
/// points.
const GRAPH_LEFT: f32 = -227.0;
const GRAPH_BOTTOM: f32 = 164.0;
const GRAPH_WIDTH: f32 = 455.0;
const GRAPH_HEIGHT: f32 = 241.0;
const COLUMN: f32 = GRAPH_WIDTH / 9.0;
/// The numbers across run over nine tenths of it, 9000 rpm at most.
const RPM_SHARE: f32 = 0.9;
const RPM_MOST: i64 = 9000;
/// The two captions, the graph's and the nitrous's.
const ACROSS_CAPTION: u32 = 0x8384_1A5E;
const UP_CAPTION: u32 = 0xCB9A_2C64;
/// "RPM (x1000)" and "Duration (s)".
const RPM_WORDS: u32 = 0x3389_F685;
const DURATION_WORDS: u32 = 0x035C_9376;

/// "Torque ( Nm )" up the side, by the units shown.
fn torque_caption(metric: bool, strings: &Strings) -> String {
    car_dyno::caption(
        strings.resolve(car_dyno::TORQUE_CAPTION),
        strings.resolve(car_dyno::caption_units(metric).0),
    )
}

/// The graph's bottom and top: the curve's range out to the fifties about
/// it (`0x550580`).
fn graph_range(range: (f32, f32)) -> (f32, f32) {
    let fifties = |value: f32| (value.trunc() as i64) / 50;
    (
        (fifties(range.0) as f32 * 50.0).max(0.0),
        (fifties(range.1) + 1) as f32 * 50.0,
    )
}

/// The ECU's and the turbo's page over its nine points.
fn graph(
    package: &Package,
    rows: &[Row],
    focus: &Focus,
    metric: bool,
    fonts: &HashMap<u32, Font>,
    strings: &Strings,
) -> Changes {
    let mut changes = Changes::default();
    let Some(first) = rows.first() else {
        return changes;
    };
    let (low, high) = graph_range(first.range);
    let up = |value: f32| ((value - low) / (high - low)).clamp(0.0, 1.0) * GRAPH_HEIGHT;
    for (point, row) in rows.iter().enumerate() {
        let n = point + 1;
        let x = GRAPH_LEFT + (point as f32 + 0.5) * COLUMN;
        for (stem, value) in [
            ("GRAPHBAR_", row.at),
            ("GRAPHBAR_B_", row.window.0),
            ("GRAPHBAR_C_", row.window.1),
        ] {
            let height = up(value);
            let change = changes.object(&format!("{stem}{n}"));
            change.position = Some([x, GRAPH_BOTTOM - height * 0.5]);
            change.size = Some([COLUMN, height]);
        }
        let dot = changes.object(&format!("PULLPOINT_{n}"));
        dot.position = Some([x, GRAPH_BOTTOM - up(row.at)]);
        dot.script = Some(if point == focus.point {
            (feng_hash("HIGHLIGHT"), focus.pulse_ms.rem_euclid(PULSE_MS))
        } else {
            (feng_hash("UNHIGHLIGHT"), 0.0)
        });
    }
    let fifth = ((high - low) * 0.2) as i64;
    for n in 0..6 {
        changes.object(&format!("TORQUE_DATA_{}", n + 1)).text =
            Some((low as i64 + n * fifth).to_string());
    }
    // The curve ends at the limiter, the last point's rpm.
    let rpm = rows.last().map_or(RPM_MOST, |row| row.rpm as i64);
    let rpm = rpm.clamp(1, RPM_MOST) as f32;
    let span = GRAPH_WIDTH * RPM_SHARE;
    for n in 0..10 {
        let name = format!("RPM_DATA_{n}");
        let text = n.to_string();
        let left = span * (n as f32 * 1000.0 / rpm);
        let x = from_left(package, fonts, &name, &text, GRAPH_LEFT + left);
        let change = changes.object(&name);
        change.hidden = Some(left > span);
        change.text = Some(text);
        change.position = Some([x, GRAPH_BOTTOM + 3.0]);
    }
    changes.by_hash.entry(ACROSS_CAPTION).or_default().text =
        Some(tuning_menu::label_text(strings, RPM_WORDS));
    changes.by_hash.entry(UP_CAPTION).or_default().text = Some(torque_caption(metric, strings));
    changes
}

/// The nitrous's box from the canvas's centre: left, bottom, width, height.
const NITROUS_LEFT: f32 = -148.0;
const NITROUS_BOTTOM: f32 = 122.0;
const NITROUS_WIDTH: f32 = 315.0;
const NITROUS_HEIGHT: f32 = 198.0;
/// The two lines of the cross and what stands on it.
const UPRIGHT: u32 = 0x0118_3698;
const LEVEL: u32 = 0xD35A_7923;
const CROSS: u32 = 0x9C90_D375;
/// The control's arrows.
const POWER_ARROW: u32 = 0xD1CD_A594;
const DURATION_ARROW: u32 = 0x9345_E4A7;

/// Where the pair stands in the box: seconds across, torque up, each over
/// the most a bottle gives.
fn nitrous_at(seconds: f32, torque: f32, most: [f32; 2]) -> [f32; 2] {
    [
        NITROUS_LEFT + seconds / most[0] * NITROUS_WIDTH,
        NITROUS_BOTTOM - torque / most[1] * NITROUS_HEIGHT,
    ]
}

/// The nitrous's page over its pair: the seconds (setting 16) and the
/// torque (17).
fn nitrous(
    package: &Package,
    rows: &[Row],
    focus: &Focus,
    metric: bool,
    fonts: &HashMap<u32, Font>,
    strings: &Strings,
) -> Changes {
    let mut changes = Changes::default();
    let [seconds, torque] = rows else {
        return changes;
    };
    let most = [seconds.range.1, torque.range.1];
    // The line from the most torque for the least time to the other end.
    let from = nitrous_at(seconds.window.0, torque.window.1, most);
    let to = nitrous_at(seconds.window.1, torque.window.0, most);
    let run = [to[0] - from[0], to[1] - from[1]];
    let line = changes.object("NOS_LINE");
    line.position = Some([(from[0] + to[0]) * 0.5, (from[1] + to[1]) * 0.5]);
    line.size = Some([run[0].hypot(run[1]), size(package, "NOS_LINE")[1]]);
    line.rotation = Some(run[1].atan2(run[0]).to_degrees());
    let [x, y] = nitrous_at(seconds.at, torque.at, most);
    let own = |hash: u32| {
        package
            .objects
            .iter()
            .find(|object| object.hash == hash)
            .map(|object| object.init_state())
            .filter(|words| words.len() >= 17)
            .map_or([3.0, 3.0], |words| {
                [f32::from_bits(words[14]), f32::from_bits(words[15])]
            })
    };
    let mut place = |hash: u32, position: [f32; 2], size: Option<[f32; 2]>| {
        let change = changes.by_hash.entry(hash).or_default();
        change.position = Some(position);
        change.size = size;
    };
    place(
        UPRIGHT,
        [x - 1.0, NITROUS_BOTTOM - NITROUS_HEIGHT * 0.5],
        Some([own(UPRIGHT)[0], NITROUS_HEIGHT]),
    );
    place(
        LEVEL,
        [NITROUS_LEFT + NITROUS_WIDTH * 0.5, y - 1.0],
        Some([NITROUS_WIDTH, own(LEVEL)[1]]),
    );
    place(CROSS, [x, y], None);
    // The seconds across, two apart, as far as the box goes.
    for n in 0..10 {
        let name = format!("RPM_DATA_{n}");
        let text = (2 * n).to_string();
        let left = 2.0 * n as f32 / most[0] * NITROUS_WIDTH;
        let x = from_left(package, fonts, &name, &text, NITROUS_LEFT + left);
        if package.named(&name).is_empty() {
            continue;
        }
        let change = changes.object(&name);
        change.hidden = Some(left >= NITROUS_WIDTH);
        change.text = Some(text);
        change.position = Some([x, NITROUS_BOTTOM + 6.0]);
    }
    // The torque up the side, a hundred of the page's to one of the
    // record's: fifties, hundreds or two hundreds, five at most. The
    // package has two `TORQUE_DATA_2`, of which the original moves the
    // first; the other stays parked off the canvas.
    let top = torque.range.1 * 100.0;
    let step = match top as i64 {
        whole if whole / 50 < 5 => 50,
        whole if whole / 100 > 4 => 200,
        _ => 100,
    };
    for n in 0..5 {
        let up = (NITROUS_HEIGHT - 16.0) * (n * step) as f32 / top;
        if let Some(&at) = package.named(&format!("TORQUE_DATA_{}", n + 1)).first() {
            let change = changes.by_index.entry(at).or_default();
            change.hidden = Some(up > NITROUS_HEIGHT);
            change.text = Some((n * step).to_string());
            change.position = Some([NITROUS_LEFT - 8.0, NITROUS_BOTTOM - up]);
        }
    }
    changes.by_hash.entry(ACROSS_CAPTION).or_default().text =
        Some(tuning_menu::label_text(strings, DURATION_WORDS));
    changes.by_hash.entry(UP_CAPTION).or_default().text = Some(torque_caption(metric, strings));
    // The control, its base where the package has it.
    let base = feng::master(package, "SLIDER_BASE_1", ([10.0, 176.0], [256.0, 16.0]));
    let corner = [base.0[0] - base.1[0] * 0.5, base.0[1] - base.1[1] * 0.5];
    bar(
        &mut changes,
        package,
        1,
        corner,
        base.1[0],
        focus.nitrous.clamp(seconds.window.0, seconds.window.1),
        seconds.window,
        (seconds.window.0, seconds.range.1),
    );
    changes
}

/// The page's targets for a finger, as drawn. The PC's mouse makes the row
/// under it current and then presses what it is on (`0x52D9F0`,
/// `0x565050`), so a row's arrows and its Tip take the finger there first;
/// the graph's columns are picked (`0x522F90`), and the nitrous has its two
/// arrows. `tip` is the menu's bits of the Tip's button.
pub fn touch(
    package: &Package,
    quads: &[Quad],
    category: Category,
    rows: &[Row],
    focus: &Focus,
    tip: u32,
) -> fe_touch::Rows {
    use crate::pad_bindings::MenuAction;
    let (left, right) = (MenuAction::Left.button(), MenuAction::Right.button());
    let mut out = fe_touch::Rows {
        axis: fe_touch::Axis::Down,
        selected: focus.selected,
        ..Default::default()
    };
    let rect = |name: String| {
        package
            .named(&name)
            .iter()
            .find_map(|&at| fe_touch::object_rect(quads, at))
    };
    match category {
        Category::Ecu | Category::Turbo => {
            out.axis = fe_touch::Axis::Across;
            out.selected = focus.point;
            out.targets = (0..rows.len())
                .map(|index| {
                    let x = 320.0 + GRAPH_LEFT + index as f32 * COLUMN;
                    let bottom = 240.0 + GRAPH_BOTTOM;
                    (
                        [x, bottom - GRAPH_HEIGHT, x + COLUMN, bottom],
                        Tap::Row {
                            index,
                            accept: false,
                        },
                    )
                })
                .collect();
        }
        Category::Nitrous => {
            out.targets = fe_touch::hash_targets(
                package,
                quads,
                &[(&[POWER_ARROW], Tap::Left), (&[DURATION_ARROW], Tap::Right)],
            );
        }
        _ => {
            let shown = focus.first..rows.len().min(focus.first + visible(category));
            for index in shown.clone() {
                let n = index + 1;
                for (stem, bits) in [
                    ("LEFT_ARROW_", left),
                    ("RIGHT_ARROW_", right),
                    ("TIP_TEXT_", tip),
                ] {
                    if let Some(rect) = rect(format!("{stem}{n}")).filter(|_| bits != 0) {
                        out.targets.push((
                            fe_touch::at_least_tall(rect, FINGER),
                            Tap::RowKey { index, bits },
                        ));
                    }
                }
            }
            // A row's band, its name to its right arrow.
            for index in shown {
                let n = index + 1;
                let ends = (
                    rect(format!("OPTION_NAME_{n}")),
                    rect(format!("RIGHT_ARROW_{n}")),
                );
                if let (Some(name), Some(arrow)) = ends {
                    out.targets.push((
                        [
                            name[0],
                            name[1].min(arrow[1]),
                            arrow[2],
                            name[3].max(arrow[3]),
                        ],
                        Tap::Row {
                            index,
                            accept: false,
                        },
                    ));
                }
            }
        }
    }
    out
}

/// A tip's words are 10 units tall: a finger's target is this at least
/// (ours).
const FINGER: f32 = 16.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_tuning::{Setup, Tuner, SETTING_COUNT, SETUP_BYTES};
    use crate::car_upgrades::{Levels, Shop};
    use crate::feng::rest_check;
    use crate::tuning_menu::Widgets;

    struct Bench {
        tuner: Tuner,
        fonts: HashMap<u32, Font>,
        strings: Strings,
    }

    /// A 240SX with every Extreme part, tuned as `setup`.
    fn bench(setup: Setup) -> Option<Bench> {
        let globalb = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()?;
        let (fonts, strings) = rest_check::fonts_and_strings()?;
        let shop = Shop::parse(&globalb)?;
        let mut parts = shop.fit(&Levels([3; 9])).parts;
        shop.fit_aero(&mut parts, [3; 4], false);
        let tuner = Tuner::for_car(&globalb, "240SX", &shop.fit_parts(parts), setup)?;
        Some(Bench {
            tuner,
            fonts,
            strings,
        })
    }

    struct Drawn {
        package: Package,
        rows: Vec<Row>,
        focus: Focus,
        changes: Changes,
        quads: Vec<Quad>,
    }

    impl Bench {
        fn draw(&self, category: Category, selected: usize, widgets: &Widgets) -> Drawn {
            let package = rest_check::package(tuning_menu::BUNDLE, package(category)).unwrap();
            let rows = tuning_menu::rows(&self.tuner, category, &self.strings);
            let focus = Focus {
                selected,
                first: first_row(0, selected, visible(category)),
                point: widgets.point,
                nitrous: widgets.nitrous(&self.tuner),
                pulse_ms: PULSE_MS * 0.5,
            };
            let changes = changes(
                &package,
                category,
                &rows,
                &focus,
                self.tuner.metric,
                &self.fonts,
                &self.strings,
            );
            let quads = feng::quads(&package, &changes, &self.fonts, &self.strings);
            Drawn {
                package,
                rows,
                focus,
                changes,
                quads,
            }
        }
    }

    impl Drawn {
        /// `name`'s bounds from the canvas's centre: left, top, right,
        /// bottom.
        fn rect(&self, name: &str) -> Option<[f32; 4]> {
            let at = *self.package.named(name).first()?;
            let [l, t, r, b] = fe_touch::object_rect(&self.quads, at)?;
            Some([l - 320.0, t - 240.0, r - 320.0, b - 240.0])
        }

        fn text(&self, name: &str) -> &str {
            self.changes.by_hash[&feng_hash(name)]
                .text
                .as_deref()
                .unwrap()
        }
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.1
    }

    /// Everything the pages fill is the package's own object.
    #[test]
    fn the_pages_fill_their_packages() {
        let Some(bench) = bench(Setup::default()) else {
            return;
        };
        for category in Category::ALL {
            for selected in 0..tuning_menu::row_count(&bench.tuner, category) {
                let drawn = bench.draw(category, selected, &Widgets::default());
                for hash in drawn.changes.by_hash.keys() {
                    assert!(
                        drawn.package.objects.iter().any(|o| o.hash == *hash),
                        "{category:?}: {hash:08X}"
                    );
                }
            }
        }
    }

    /// A slider's parts stand as `0x530AA0` and `0x5273A0` put them: the
    /// name and the value on the row's two columns, the bar between the
    /// arrows, green then red with the knob where they meet, and six rows
    /// shown of the suspension's nine, the seventh bringing the second up.
    #[test]
    fn a_sliders_row_is_the_originals() {
        let Some(bench) = bench(Setup::default()) else {
            return;
        };
        let top = bench.draw(Category::Suspension, 0, &Widgets::default());
        assert_eq!(top.rows.len(), 9);
        let (left, right) = (
            top.rect("LEFT_ARROW_3").unwrap(),
            top.rect("RIGHT_ARROW_3").unwrap(),
        );
        let base = top.rect("SLIDER_BASE_3").unwrap();
        assert!(near(base[0] - left[2], ARROW_GAP) && near(right[0] - base[2], ARROW_GAP));
        // The front springs: 0 to 10 whole, all of it theirs, at 8.75.
        let row = &top.rows[2];
        assert_eq!((row.setting, row.value.as_str()), (0, "8.75"));
        let (green, red) = (
            top.rect("SLIDER_HANDLE_3").unwrap(),
            top.rect("SLIDER_B_HANDLE_3").unwrap(),
        );
        assert!(near(green[2], red[0]) && green[1] == red[1]);
        let travel = base[2] - base[0] - 2.0 * INSET;
        assert!(near(green[2] - (base[0] + INSET), row.share() * travel));
        let knob = top.rect("SLIDER_KNOB_3").unwrap();
        assert!(near(knob[0], green[2] - 4.0));
        // The words under the bar and the tip between them.
        assert_eq!(top.text("OPTION_DATA_B_3"), "Soft");
        assert_eq!(top.text("OPTION_DATA_C_3"), "Hard");
        assert_eq!(top.text("TIP_TEXT_3"), "Tip");
        let step = feng::master(&top.package, "TITLE_MASTER", ([0.0; 2], [0.0; 2])).1[1];
        for n in 1..6 {
            let (this, next) = (
                top.rect(&format!("SLIDER_BASE_{n}")).unwrap(),
                top.rect(&format!("SLIDER_BASE_{}", n + 1)).unwrap(),
            );
            assert!(near(next[1] - this[1], step), "{n}");
        }
        let shown = |drawn: &Drawn, n: usize| {
            drawn
                .rect(&format!("OPTION_NAME_{n}"))
                .is_some_and(|rect| rect[1] < 240.0)
        };
        assert!(shown(&top, 6) && !shown(&top, 7));
        // The bar's tab runs from its top to its foot with the slider that
        // is current, on a page all of whose rows show too.
        let tab = |drawn: &Drawn| {
            let (tab, back) = (
                drawn.rect("SCROLLBAR_HANDLE").unwrap(),
                drawn.rect("SCROLLBAR_BACKING").unwrap(),
            );
            assert!(drawn.rect("SCROLLBAR_ARROW_1").is_some());
            assert!(drawn.rect("SCROLLBAR_ARROW_2").is_some());
            (tab[1] - back[1], back[3] - tab[3])
        };
        assert!(near(tab(&top).0, 0.0));
        let last = bench.draw(Category::Suspension, 8, &Widgets::default());
        assert!(near(tab(&last).1, 0.0));
        let tires = bench.draw(Category::TiresBrakes, 1, &Widgets::default());
        assert!(near(tab(&tires).0, tab(&tires).1));
        let lower = bench.draw(Category::Suspension, 6, &Widgets::default());
        assert!(!shown(&lower, 1) && shown(&lower, 2) && shown(&lower, 7));
        assert_eq!(first_row(3, 2, 6), 2);
        assert_eq!(first_row(3, 8, 6), 3);
        assert_eq!(first_row(0, 8, 6), 3);
    }

    /// The drivetrain: six gears then the final drive a little lower, no
    /// words nor tip on the gears, the speeds over the bars by the units.
    #[test]
    fn the_drivetrain_is_the_originals() {
        let Some(mut bench) = bench(Setup::default()) else {
            return;
        };
        for (metric, last) in [(true, "420"), (false, "245")] {
            bench.tuner.metric = metric;
            let drawn = bench.draw(Category::Drivetrain, 6, &Widgets::default());
            let base = |n: usize| drawn.rect(&format!("SLIDER_BASE_{n}")).unwrap()[1];
            assert!(near(base(2) - base(1), 29.0));
            assert!(near(base(7) - base(6), 29.0 + DRIVE_DROP - ENDS_RISE));
            assert_eq!(drawn.changes.by_hash[&SPEEDS].text.as_deref(), Some("0"));
            assert_eq!(
                drawn.changes.by_hash[&(SPEEDS + 7)].text.as_deref(),
                Some(last)
            );
            assert_eq!(drawn.text("OPTION_DATA_B_7"), "Top Speed");
            assert!(!drawn
                .changes
                .by_hash
                .contains_key(&feng_hash("OPTION_DATA_B_1")));
        }
    }

    /// The graph: nine columns side by side over the box, the value between
    /// its window's ends, the dot on it and the current one lit, the
    /// torque's numbers climbing and no rpm past the limiter.
    #[test]
    fn the_graph_is_the_originals() {
        let Some(mut bench) = bench(Setup::default()) else {
            return;
        };
        for (category, metric, caption) in [
            (Category::Ecu, false, "Torque ( ft-lbs )"),
            (Category::Turbo, true, "Torque ( Nm )"),
        ] {
            bench.tuner.metric = metric;
            let mut widgets = Widgets::default();
            widgets.pick(-1);
            assert_eq!(widgets.point, 8);
            widgets.pick(1);
            assert_eq!(widgets.point, 0);
            widgets.pick(1);
            let drawn = bench.draw(category, 0, &widgets);
            for n in 1..=9usize {
                let value = drawn.rect(&format!("GRAPHBAR_{n}")).unwrap();
                let low = drawn.rect(&format!("GRAPHBAR_B_{n}"));
                let high = drawn.rect(&format!("GRAPHBAR_C_{n}")).unwrap();
                assert!(near(value[0], GRAPH_LEFT + (n - 1) as f32 * COLUMN));
                assert!(near(value[3], GRAPH_BOTTOM) && near(high[3], GRAPH_BOTTOM));
                assert!(high[1] <= value[1] + 0.1, "{category:?} {n}");
                assert!(low.map_or(true, |low| low[1] >= value[1] - 0.1));
                let dot = drawn.rect(&format!("PULLPOINT_{n}")).unwrap();
                assert!(near((dot[1] + dot[3]) * 0.5, value[1]));
                let script = drawn.changes.by_hash[&feng_hash(&format!("PULLPOINT_{n}"))].script;
                assert_eq!(
                    script.unwrap().0,
                    feng_hash(if n == 2 { "HIGHLIGHT" } else { "UNHIGHLIGHT" })
                );
            }
            let up = |n: usize| {
                drawn
                    .text(&format!("TORQUE_DATA_{n}"))
                    .parse::<i64>()
                    .unwrap()
            };
            assert!((1..6).all(|n| up(n + 1) > up(n)));
            let limiter = drawn.rows[8].rpm;
            for n in 0..10usize {
                let hidden = drawn.changes.by_hash[&feng_hash(&format!("RPM_DATA_{n}"))].hidden;
                assert_eq!(hidden, Some(n as f32 * 1000.0 > limiter.trunc()), "{n}");
            }
            assert_eq!(
                drawn.changes.by_hash[&UP_CAPTION].text.as_deref(),
                Some(caption)
            );
        }
        assert_eq!(graph_range((0.0, 312.0)), (0.0, 350.0));
        assert_eq!(graph_range((120.0, 350.0)), (100.0, 400.0));
    }

    /// The nitrous: the line falls from the most torque to the longest
    /// time, and the cross stays on it wherever the control goes.
    #[test]
    fn the_nitrous_cross_stays_on_its_line() {
        let Some(mut bench) = bench(Setup::default()) else {
            return;
        };
        let mut widgets = Widgets::default();
        let mut before = None;
        for _ in 0..12 {
            let drawn = bench.draw(Category::Nitrous, 0, &widgets);
            let line = &drawn.changes.by_hash[&feng_hash("NOS_LINE")];
            let ([cx, cy], [length, _]) = (line.position.unwrap(), line.size.unwrap());
            let turn = line.rotation.unwrap().to_radians();
            assert!(turn > 0.0 && turn < std::f32::consts::FRAC_PI_2);
            let [x, y] = drawn.changes.by_hash[&CROSS].position.unwrap();
            let along = (x - cx) * turn.cos() + (y - cy) * turn.sin();
            let off = (y - cy) * turn.cos() - (x - cx) * turn.sin();
            assert!(off.abs() < 1.5, "{off}");
            assert!(along.abs() <= length * 0.5 + 1.0);
            // As drawn, the line's ends are where the numbers say.
            let rect = drawn.rect("NOS_LINE").unwrap();
            assert!((rect[2] - rect[0] - length * turn.cos()).abs() < 4.0);
            if let Some((px, py)) = before.replace((x, y)) {
                assert!(x >= px && y >= py, "more time, less torque");
            }
            widgets.step(&mut bench.tuner, 16, 0, 1);
        }
        let drawn = bench.draw(Category::Nitrous, 0, &widgets);
        assert_eq!(
            drawn.changes.by_hash[&ACROSS_CAPTION].text.as_deref(),
            Some("Duration (s)")
        );
        // One of the package's two `TORQUE_DATA_2` is moved into the box.
        let twins = drawn.package.named("TORQUE_DATA_2");
        assert_eq!(twins.len(), 2);
        assert!(drawn.changes.by_index.contains_key(&twins[0]));
        assert!(!drawn.changes.by_index.contains_key(&twins[1]));
    }

    /// Bytes from all over their span: rest, both ends and a scatter.
    fn setups() -> Vec<Setup> {
        let mut out = vec![
            Setup::default(),
            Setup([0; SETUP_BYTES]),
            Setup([200; SETUP_BYTES]),
        ];
        let mut seed = 0x2F6E_2B1Du32;
        for _ in 0..24 {
            let mut bytes = [0u8; SETUP_BYTES];
            for byte in &mut bytes {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *byte = ((seed >> 16) % 201) as u8;
            }
            out.push(Setup(bytes));
        }
        out
    }

    /// Opening every page and drawing it, wherever its cursor is, moves no
    /// byte of the tuning, and the value printed is the byte's as ever.
    #[test]
    fn opening_the_pages_changes_no_setting() {
        for setup in setups() {
            let Some(bench) = bench(setup) else {
                return;
            };
            let kept = bench.tuner.setup;
            for category in Category::ALL {
                let mut widgets = Widgets::default();
                widgets.pick(4);
                let drawn = bench.draw(category, 0, &widgets);
                for row in &drawn.rows {
                    let value = bench.tuner.byte_value(row.setting, row.point, true);
                    assert_eq!(row.at, value);
                    let digits = usize::from(!(10..=15).contains(&row.setting)) + 1;
                    assert_eq!(row.value, format!("{value:.digits$}"));
                }
            }
            assert_eq!(bench.tuner.setup, kept);
        }
    }

    /// The 13 tips are `DYNO_TIP_*`, each setting's its own, each in the
    /// language file.
    #[test]
    fn the_tips_are_the_originals() {
        let named: [(&str, &[usize]); 13] = [
            ("SPRINGS", &[0, 4]),
            ("SHOCKS", &[1, 5]),
            ("SWAYBARS", &[2, 6]),
            ("RIDE_HEIGHT", &[3, 7]),
            ("STEERING_RATIO", &[8]),
            ("FINAL_DRIVE_RATIO", &[9]),
            ("GEAR_RATIOS", &[10, 11, 12, 13, 14, 15]),
            ("BRAKE_BIAS", &[18]),
            ("TIRE_GRIP", &[19, 20]),
            ("DOWNFORCE", &[21, 22]),
            ("ECU", &[crate::car_tuning::ECU_CURVE]),
            ("TURBO", &[crate::car_tuning::TURBO_CURVE]),
            ("NITROUS", &[16, 17]),
        ];
        let strings = rest_check::fonts_and_strings().map(|(_, strings)| strings);
        let mut seen = 0;
        for (name, settings) in named {
            let hash = crate::car_materials::bstring_hash(&format!("DYNO_TIP_{name}"));
            for &setting in settings {
                assert_eq!(tuning_menu::tip(setting), hash, "{setting}");
                seen += 1;
            }
            if let Some(strings) = strings.as_ref() {
                assert!(strings.get(hash).is_some_and(|text| text.len() > 80));
            }
        }
        assert_eq!(seen, SETTING_COUNT);
    }

    /// The help bar's Tip is on every page but the sliders', whose rows
    /// carry it; a finger on either presses the pad's button for it, a
    /// row's after the cursor has gone there.
    #[test]
    fn a_finger_finds_the_tips_the_arrows_and_the_points() {
        let Some(bench) = bench(Setup::default()) else {
            return;
        };
        let tip = fe_touch::menu_bits(fe_touch::message::PAD_BUTTON4);
        for name in PACKAGES {
            let mask = crate::help_bar::mask(name);
            assert_eq!(mask & 0x40_0000 != 0, name != SLIDERS, "{name}");
            assert_eq!(mask & crate::help_bar::bit::QUIT, 0, "SELECT is free");
            assert_eq!(
                crate::help_bar::press(crate::help_bar::bit::RESET, mask),
                Some(crate::help_bar::Press::Message(
                    fe_touch::message::PAD_BUTTON1
                ))
            );
        }
        let middle = |[l, t, r, b]: [f32; 4]| [(l + r) * 0.5 + 320.0, (t + b) * 0.5 + 240.0];
        let taps = |drawn: &Drawn, category| {
            [touch(
                &drawn.package,
                &drawn.quads,
                category,
                &drawn.rows,
                &drawn.focus,
                tip,
            )]
        };
        use crate::fe_touch::Step;
        let page = bench.draw(Category::Suspension, 1, &Widgets::default());
        let at = |name: &str| {
            let rows = taps(&page, Category::Suspension);
            fe_touch::tap(&rows, middle(page.rect(name).unwrap())).map(|(_, steps)| steps)
        };
        use crate::pad_bindings::MenuAction;
        let left = MenuAction::Left.button();
        assert_eq!(at("TIP_TEXT_3"), Some(vec![Step::Down, Step::Key(tip)]));
        assert_eq!(at("LEFT_ARROW_2"), Some(vec![Step::Key(left)]));
        assert_eq!(at("OPTION_NAME_4"), Some(vec![Step::Down, Step::Down]));
        // The bar itself only makes its row current (ours: a finger is
        // wider than the mouse's point).
        assert_eq!(at("SLIDER_BASE_1"), Some(vec![Step::Up]));

        let graph = bench.draw(Category::Ecu, 0, &Widgets::default());
        let rows = taps(&graph, Category::Ecu);
        let bar = graph.rect("GRAPHBAR_4").unwrap();
        assert_eq!(
            fe_touch::tap(&rows, middle(bar)).map(|(_, steps)| steps),
            Some(vec![Step::Right; 3])
        );
        let nitrous = bench.draw(Category::Nitrous, 0, &Widgets::default());
        let rows = taps(&nitrous, Category::Nitrous);
        assert_eq!(rows[0].targets.len(), 2);
        assert_eq!(rows[0].targets[1].1, Tap::Right);
        assert!(rows[0].targets[0].0[0] < rows[0].targets[1].0[0]);
    }
}
