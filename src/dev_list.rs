//! The Developer pages' list drawn to be read (ours: the Author's mark after
//! v87, "I generally have a hard time reading the text in the dev menu", and
//! the Test List's screenshot of 2026-12-12, whose rows were the list's
//! small blue on grey and whose foot ran over the help bar's Back button).
//! The pages keep the original's options list (`feng::options_list`,
//! `UI_PauseOptions.fng`) for its frame, scroll bar, arrows, sliders and
//! touch rows; its rows' words go veiled ([`veil`]) and are drawn here in
//! the Vita's own font instead. The original's own pages are not touched:
//! this is only for `pause_menu::Page::under_developer`.
//!
//! - **Scale 1.0 is the floor.** vita2d's font atlas samples its glyphs with
//!   a point filter going down (`texture_atlas_create`: `min` POINT, `mag`
//!   LINEAR), so a scale under 1.0 drops whole texel rows and columns and
//!   1.0 is pixel for pixel. The pages' old foot (0.82) and note (0.90)
//!   were both under it.
//! - **Contrast.** The world under the list dimmed ([`VEIL`]); names white,
//!   the focused row lime on a band, values light blue at their default and
//!   orange off it, the rows' words over a one-pixel shadow.
//! - **The detail box** ([`place::DETAIL`]): under the seventh row, inside
//!   the panel, the focused row's whole text (the Test List's row, a
//!   setting's note, a name too long for its row) wrapped, [`DETAIL_LINES`]
//!   lines a page, the pages turning every [`PAGE_S`] seconds.
//! - **The help** ([`place::HELP`]): right of the help bar's Back button,
//!   wrapped at its three-space groups, never over the button.
//!
//! **The canon pages** (the pause's Audio, Display, Gameplay, Player and
//! the sticks' pages, [`notes`]): the original's options list draws its own
//! rows there and is left as it is; only the port's own words, the focused
//! setting's note and the key line, which stood at 0.90 and 0.82 over the
//! help bar's Back, take the same detail box and help box at 1.0. On the
//! sticks' pages the box stops short of the port's graph
//! ([`place::detail_beside`]), whose words go in lines beside it
//! ([`stick_lines`]).

use crate::feng::{self, ListRow};

/// The world dimmed under a Developer page, the alpha of a black sheet.
pub const VEIL: u8 = 150;

/// The Vita's font scale for every word on the pages.
pub const SCALE: f32 = 1.0;

/// The font's ink about its baseline at [`SCALE`]: ascenders up to 15
/// pixels over it, descenders 4 under (the screenshot's lines).
pub const ASCENT: f32 = 15.0;
pub const DESCENT: f32 = 4.0;

/// One line to the next in the detail box and the help.
pub const LINE: f32 = 22.0;

/// The detail box's lines a page, and a page's time.
pub const DETAIL_LINES: usize = 4;
pub const PAGE_S: f32 = 4.0;

pub const NAME: [u8; 4] = [242, 242, 242, 255];
pub const GREYED: [u8; 4] = [150, 150, 150, 255];
/// The list's HIGHLIGHT lime (`UI_PauseOptions.fng`'s script, at its peak).
pub const FOCUS: [u8; 4] = [201, 243, 137, 255];
pub const FOCUS_BAND: [u8; 4] = [201, 243, 137, 46];
/// A value at its default, the list's [`feng::list::NOT_ORIGINAL`] lifted.
pub const VALUE: [u8; 4] = [168, 214, 255, 255];
/// A value off its default, the list's [`feng::list::CHANGED`] lifted.
pub const CHANGED: [u8; 4] = [255, 178, 84, 255];
/// The Test List's states.
pub const DONE: [u8; 4] = [140, 232, 140, 255];
pub const PROBLEM: [u8; 4] = [255, 120, 110, 255];
pub const NOTE_OURS: [u8; 4] = VALUE;
pub const NOTE_CANON: [u8; 4] = NAME;
pub const HELP: [u8; 4] = [255, 230, 40, 255];
pub const PAGE_MARK: [u8; 4] = [170, 170, 170, 255];
pub const SHADOW: [u8; 4] = [0, 0, 0, 210];
pub const BOX: [u8; 4] = [6, 8, 10, 225];

/// The list's places on the 960 by 544 screen: the options package's
/// canvas (640 by 480, scaled by 544/480 and centred) at the points
/// `feng::options_list` puts its objects (FENG.md 3.3).
pub mod place {
    const S: f32 = 544.0 / 480.0;
    const M: f32 = (960.0 - 640.0 * S) / 2.0;
    const fn x(canvas: f32) -> f32 {
        canvas * S + M
    }
    const fn y(canvas: f32) -> f32 {
        canvas * S
    }

    /// A row's name, its left (`TITLE_MASTER`'s, 51.3).
    pub const NAME_LEFT: f32 = x(51.3);
    /// The first row's text band's middle (102.6 to 117.6) and one row to
    /// the next (36).
    pub const ROW_MIDDLE: f32 = y(110.1);
    pub const ROW_PITCH: f32 = y(36.0);
    /// The value's box (`DATA_MASTER`, its arrows' outer edges, 329.1 to
    /// 560.3) and a slider's value, 50 left of it.
    pub const DATA_LEFT: f32 = x(329.1);
    pub const DATA_RIGHT: f32 = x(560.3);
    pub const DATA_MIDDLE: f32 = (DATA_LEFT + DATA_RIGHT) / 2.0;
    pub const SLIDER_VALUE_LEFT: f32 = x(329.1 - 50.0);
    /// The panel (31, 68 to 611, 430) and the scroll bar's left (583).
    pub const PANEL: [f32; 4] = [x(31.0), y(68.0), x(611.0), y(430.0)];
    pub const SCROLL_LEFT: f32 = x(583.0);
    /// The words' right edge, short of the scroll bar.
    pub const TEXT_RIGHT: f32 = SCROLL_LEFT - 6.0;
    /// A row's band, half its height, and the focus bar left of it.
    pub const BAND_LEFT: f32 = NAME_LEFT - 9.0;
    pub const BAND_HALF: f32 = 16.0;
    pub const BAR: [f32; 2] = [PANEL[0] + 6.0, PANEL[0] + 10.0];
    /// The detail box: under the seventh row's band, inside the panel.
    pub const DETAIL: [f32; 4] = [
        BAND_LEFT - 4.0,
        ROW_MIDDLE + 6.0 * ROW_PITCH + BAND_HALF + 4.0,
        TEXT_RIGHT,
        PANEL[3] - 3.0,
    ];
    pub const DETAIL_PAD: f32 = 10.0;
    /// The box's top to its first line's ink.
    pub const DETAIL_TOP_PAD: f32 = 6.0;
    /// The help bar's Back button (`UI_PC_Help_Bar.fng`'s first button
    /// under the options list), as the screenshot of 2026-12-12 shows it.
    pub const BACK: [f32; 4] = [150.0, 493.0, 320.0, 517.0];
    /// The help: right of the button, its first line beside it, a second
    /// under it, on a box of its own.
    pub const HELP: [f32; 4] = [BACK[2] + 6.0, BACK[1] + 2.0, PANEL[2] - 6.0, 541.0];
    pub const HELP_PAD: f32 = 6.0;
    pub const HELP_LINES: usize = 2;

    /// The sticks' pages' graph (`draw_stick_graph`'s left, bottom, width
    /// and height), under the pages' three or four rows, and its words'
    /// first baseline under it.
    pub const STICK_GRAPH: [f32; 4] = [490.0, 400.0, 260.0, 104.0];
    pub const STICK_TEXT_Y: f32 = 424.0;

    /// The detail box stopping 8 short of a figure whose left is `left`.
    pub const fn detail_beside(left: f32) -> [f32; 4] {
        [DETAIL[0], DETAIL[1], left - 8.0, DETAIL[3]]
    }
}

/// The words' room in a row with no value: a test's page wraps its text
/// to it (`test_list::page_rows`), a few pixels to spare.
pub const ROW_TEXT: f32 = place::TEXT_RIGHT - place::NAME_LEFT - 4.0;

/// A sheet under the words.
#[derive(Clone, Debug, PartialEq)]
pub struct Plate {
    /// Left, top, right, bottom.
    pub rect: [f32; 4],
    pub colour: [u8; 4],
}

/// A line of words at its baseline's left.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub at: [i32; 2],
    pub colour: [u8; 4],
    pub shadow: bool,
    pub text: String,
}

impl Text {
    /// Its ink's box by `measure`.
    pub fn rect(&self, measure: &dyn Fn(&str) -> f32) -> [f32; 4] {
        let [x, y] = [self.at[0] as f32, self.at[1] as f32];
        [x, y - ASCENT, x + measure(&self.text), y + DESCENT]
    }
}

/// What a page draws over the list, in order: the plates, then the words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawn {
    pub plates: Vec<Plate>,
    pub texts: Vec<Text>,
}

/// The page's words and what is focused.
pub struct Page<'a> {
    pub rows: &'a [ListRow],
    pub selected: usize,
    pub first: usize,
    /// The focused row's detail and its colour.
    pub detail: Option<(&'a str, [u8; 4])>,
    /// The help line, its groups three spaces apart.
    pub help: &'a str,
}

/// The detail box's page: the first, then the next every [`PAGE_S`]
/// seconds, from the first again when the detail changes.
#[derive(Clone, Debug, Default)]
pub struct Pager {
    shown: String,
    since: f32,
}

impl Pager {
    pub fn page(&mut self, text: &str, pages: usize, now: f32) -> usize {
        if self.shown != text {
            self.shown = text.to_string();
            self.since = now;
        }
        if pages <= 1 {
            return 0;
        }
        ((now - self.since).max(0.0) / PAGE_S) as usize % pages
    }
}

/// The list's own words veiled, their quads kept: the touch rows are
/// measured on them (`fe_touch::list_targets`) and a quad at alpha 0 is not
/// made.
pub fn veil(changes: &mut feng::Changes) {
    for n in 1..=feng::list::SLOTS {
        for stem in ["OPTION_NAME_", "OPTION_DATA_"] {
            changes.object(&format!("{stem}{n}")).colour = Some([255, 255, 255, 1]);
        }
    }
}

/// A Test List row's value colour.
pub fn state_colour(value: &str) -> Option<[u8; 4]> {
    match value {
        // A test's status, and a cheat on (the Cheats page).
        "Done" | "On" => Some(DONE),
        "Problem" => Some(PROBLEM),
        _ => None,
    }
}

/// A value's colour off its focus as the list gives it, lifted.
fn value_colour(row: &ListRow) -> [u8; 4] {
    match row.value_colour {
        _ if row.greyed => GREYED,
        Some(colour) if colour == feng::list::NOT_ORIGINAL => VALUE,
        Some(colour) if colour == feng::list::CHANGED => CHANGED,
        Some(colour) => colour,
        None if row.ours => VALUE,
        None => NAME,
    }
}

/// `text` cut to `max` by `measure` with "...", and whether it was.
pub fn fit(text: &str, max: f32, measure: &dyn Fn(&str) -> f32) -> (String, bool) {
    if measure(text) <= max {
        return (text.to_string(), false);
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let cut: String = chars.iter().collect::<String>().trim_end().to_string() + "...";
        if measure(&cut) <= max {
            return (cut, true);
        }
    }
    ("...".to_string(), true)
}

/// `text` in lines no wider than `max`: at its spaces and `^`s
/// (`text_wrap::wrap`), a word wider than a line broken where it must.
pub fn lines(text: &str, max: f32, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut out = Vec::new();
    for line in crate::text_wrap::wrap(text, max, measure) {
        if measure(&line) <= max {
            out.push(line);
            continue;
        }
        let mut current = String::new();
        for c in line.chars() {
            current.push(c);
            if measure(&current) > max && current.chars().count() > 1 {
                current.pop();
                out.push(std::mem::take(&mut current));
                current.push(c);
            }
        }
        out.push(current);
    }
    out.retain(|line| !line.is_empty());
    out
}

/// The help's lines: its three-space groups packed to the box's width, a
/// group wider than a line wrapped on its own.
pub fn help_lines(help: &str, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    let max = place::HELP[2] - place::HELP[0] - 2.0 * place::HELP_PAD;
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    for group in help.split("   ").map(str::trim).filter(|g| !g.is_empty()) {
        let joined = if current.is_empty() {
            group.to_string()
        } else {
            format!("{current}   {group}")
        };
        if measure(&joined) <= max {
            current = joined;
            continue;
        }
        if !current.is_empty() {
            out.push(std::mem::take(&mut current));
        }
        if measure(group) <= max {
            current = group.to_string();
        } else {
            let mut wrapped = lines(group, max, measure);
            current = wrapped.pop().unwrap_or_default();
            out.extend(wrapped);
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// A row's text band's middle, slot `k` from the top.
pub fn row_middle(k: usize) -> f32 {
    place::ROW_MIDDLE + k as f32 * place::ROW_PITCH
}

/// A line's baseline whose capitals sit on `middle`.
fn baseline_on(middle: f32) -> i32 {
    (middle + 7.0).round() as i32
}

/// What `page` draws: the focused row's band, each shown row's name and
/// value, the detail box with its page, and the help; `measure` a line's
/// width at [`SCALE`], `now` seconds on any steady clock.
pub fn layout(page: &Page, pager: &mut Pager, now: f32, measure: &dyn Fn(&str) -> f32) -> Drawn {
    let mut drawn = Drawn::default();
    let mut long_name = None;
    for (k, row) in page
        .rows
        .iter()
        .enumerate()
        .skip(page.first)
        .take(feng::list::VISIBLE)
    {
        let slot = k - page.first;
        let middle = row_middle(slot);
        let focused = k == page.selected;
        if focused {
            let top = middle - place::BAND_HALF;
            let bottom = middle + place::BAND_HALF;
            drawn.plates.push(Plate {
                rect: [place::BAND_LEFT, top, place::TEXT_RIGHT, bottom],
                colour: FOCUS_BAND,
            });
            drawn.plates.push(Plate {
                rect: [place::BAR[0], top, place::BAR[1], bottom],
                colour: FOCUS,
            });
        }
        let baseline = baseline_on(middle);
        // The value first: the name has what is left of it.
        let mut name_right = place::TEXT_RIGHT;
        if !row.value.is_empty() {
            let widest = place::DATA_RIGHT - place::NAME_LEFT - 140.0;
            let (value, _) = fit(&row.value, widest, measure);
            let width = measure(&value);
            let left = if row.slider.is_some() {
                place::SLIDER_VALUE_LEFT
            } else if width <= 2.0 * (place::DATA_RIGHT - place::DATA_MIDDLE) {
                place::DATA_MIDDLE - width / 2.0
            } else {
                place::DATA_RIGHT - width
            };
            name_right = left - 14.0;
            drawn.texts.push(Text {
                at: [left.round() as i32, baseline],
                colour: value_colour(row),
                shadow: true,
                text: value,
            });
        }
        let (name, cut) = fit(&row.name, name_right - place::NAME_LEFT, measure);
        if cut && focused {
            long_name = Some(row.name.trim().to_string());
        }
        drawn.texts.push(Text {
            at: [place::NAME_LEFT.round() as i32, baseline],
            colour: if row.greyed {
                GREYED
            } else if focused {
                FOCUS
            } else {
                NAME
            },
            shadow: true,
            text: name,
        });
    }
    // The detail: the focused row's name when its row cut it, then its own.
    let detail = match (long_name, page.detail) {
        (Some(name), Some((text, colour))) if !text.contains(name.as_str()) => {
            Some((format!("{name}^{text}"), colour))
        }
        (Some(name), None) => Some((name, NAME)),
        (_, Some((text, colour))) => Some((text.to_string(), colour)),
        (None, None) => None,
    };
    foot(
        &mut drawn,
        detail,
        place::DETAIL,
        page.help,
        pager,
        now,
        measure,
    );
    drawn
}

/// A canon page's own words (ours): the original's options list draws its
/// rows, untouched; the focused setting's `note` goes in the detail box
/// under them and the `help` beside Back, as a Developer page's. `beside`
/// is the left of a figure the port draws in the box's way (the sticks'
/// graph, [`place::STICK_GRAPH`]): the box stops short of it.
pub fn notes(
    note: Option<(&str, [u8; 4])>,
    beside: Option<f32>,
    help: &str,
    pager: &mut Pager,
    now: f32,
    measure: &dyn Fn(&str) -> f32,
) -> Drawn {
    let mut drawn = Drawn::default();
    let rect = beside.map_or(place::DETAIL, place::detail_beside);
    foot(
        &mut drawn,
        note.map(|(text, colour)| (text.to_string(), colour)),
        rect,
        help,
        pager,
        now,
        measure,
    );
    drawn
}

/// The sticks' graph's words (`draw_stick_graph`), one figure a line so
/// each fits beside the detail box at [`SCALE`]: the stick's travel and
/// what it steers, the dead zone, and the break between the fine range and
/// the rest, as percentages.
pub fn stick_lines(raw: f32, out: f32, dead: f32, fine: Option<(f32, f32)>) -> [String; 3] {
    [
        format!("Stick {:.0}%  steers {:.0}%", raw * 100.0, out * 100.0),
        format!("dead zone to {:.0}%", dead * 100.0),
        match fine {
            Some((from, to)) => format!("break at {:.0}% -> {:.0}%", from * 100.0, to * 100.0),
            None => "no break".to_string(),
        },
    ]
}

/// The detail box at `rect` with `detail` wrapped and paged in it, and the
/// help in its box beside Back.
fn foot(
    drawn: &mut Drawn,
    detail: Option<(String, [u8; 4])>,
    rect: [f32; 4],
    help: &str,
    pager: &mut Pager,
    now: f32,
    measure: &dyn Fn(&str) -> f32,
) {
    if let Some((text, colour)) = detail.filter(|(text, _)| !text.trim().is_empty()) {
        let [left, top, right, _] = rect;
        let width = right - left - 2.0 * place::DETAIL_PAD;
        let mut wrapped = lines(&text, width, measure);
        let mut pages = wrapped.len().div_ceil(DETAIL_LINES);
        let mark_width = measure("00/00") + 10.0;
        if pages > 1 {
            wrapped = lines(&text, width - mark_width, measure);
            pages = wrapped.len().div_ceil(DETAIL_LINES);
        }
        let shown = pager.page(&text, pages, now);
        drawn.plates.push(Plate { rect, colour: BOX });
        let first_baseline = top + place::DETAIL_TOP_PAD + ASCENT;
        for (k, line) in wrapped
            .iter()
            .skip(shown * DETAIL_LINES)
            .take(DETAIL_LINES)
            .enumerate()
        {
            drawn.texts.push(Text {
                at: [
                    (left + place::DETAIL_PAD).round() as i32,
                    (first_baseline + k as f32 * LINE).round() as i32,
                ],
                colour,
                shadow: false,
                text: line.clone(),
            });
        }
        if pages > 1 {
            let mark = format!("{}/{}", shown + 1, pages);
            drawn.texts.push(Text {
                at: [
                    (right - place::DETAIL_PAD - measure(&mark)).round() as i32,
                    first_baseline.round() as i32,
                ],
                colour: PAGE_MARK,
                shadow: false,
                text: mark,
            });
        }
    }
    // The help beside the Back button.
    let help = help_lines(help, measure);
    if !help.is_empty() {
        let [left, top, right, bottom] = place::HELP;
        let shown = help.len().min(place::HELP_LINES);
        let first_baseline = (place::BACK[1] + place::BACK[3]) / 2.0 + 7.0;
        let last_bottom = first_baseline + (shown - 1) as f32 * LINE + DESCENT + 2.0;
        drawn.plates.push(Plate {
            rect: [left, top, right, last_bottom.min(bottom)],
            colour: BOX,
        });
        for (k, line) in help.into_iter().take(shown).enumerate() {
            drawn.texts.push(Text {
                at: [
                    (left + place::HELP_PAD).round() as i32,
                    (first_baseline + k as f32 * LINE).round() as i32,
                ],
                colour: HELP,
                shadow: false,
                text: line,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_wrap::model_width;

    fn measure(text: &str) -> f32 {
        model_width(text, SCALE)
    }

    fn overlap(a: [f32; 4], b: [f32; 4]) -> bool {
        a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
    }

    fn inside(a: [f32; 4], b: [f32; 4]) -> bool {
        a[0] >= b[0] - 0.5 && a[1] >= b[1] - 0.5 && a[2] <= b[2] + 0.5 && a[3] <= b[3] + 0.5
    }

    const TEST_HELP: &str = "UP/DOWN select   X open the test   SQUARE marks name it   CIRCLE back";
    const ITEM_HELP: &str =
        "UP/DOWN scroll   X on Status or Comment   SQUARE marks name it   CIRCLE back";
    const PAGE_HELP: &str = "UP/DOWN select   LEFT/RIGHT change   X enter   CIRCLE back";

    fn test_rows() -> Vec<(ListRow, String)> {
        crate::test_list::parse(crate::test_list::BUILT_IN)
            .iter()
            .map(|item| {
                let value = item.list_value().to_string();
                (
                    ListRow {
                        name: item.whole(),
                        value_colour: state_colour(&value),
                        value,
                        ours: true,
                        ..Default::default()
                    },
                    item.summary().to_string(),
                )
            })
            .collect()
    }

    /// Every word on the page where it belongs, whatever row is focused:
    /// the rows in the panel left of the scroll bar, the detail inside its
    /// box, the help inside its own and never over the Back button, and no
    /// two of the rows, the box and the help over each other.
    fn check(page: &Page, drawn: &Drawn) {
        let screen = [0.0, 0.0, 960.0, 544.0];
        let rows_area = [
            place::PANEL[0],
            place::PANEL[1],
            place::TEXT_RIGHT,
            place::DETAIL[1],
        ];
        let mut row_texts = Vec::new();
        for text in &drawn.texts {
            let rect = text.rect(&measure);
            assert!(inside(rect, screen), "{text:?} {rect:?}");
            assert!(!overlap(rect, place::BACK), "{text:?} over Back {rect:?}");
            let in_rows = inside(rect, rows_area);
            let in_detail = inside(rect, place::DETAIL);
            let in_help = inside(rect, place::HELP) && text.colour == HELP;
            assert!(
                in_rows || in_detail || in_help,
                "{text:?} {rect:?} outside the rows, the box and the help"
            );
            if in_rows {
                row_texts.push(rect);
            }
        }
        for (k, a) in row_texts.iter().enumerate() {
            for b in &row_texts[k + 1..] {
                assert!(!overlap(*a, *b), "{a:?} over {b:?}");
            }
        }
        assert!(!overlap(place::DETAIL, place::HELP));
        assert!(!overlap(place::HELP, place::BACK));
        for plate in &drawn.plates {
            assert!(inside(plate.rect, screen), "{plate:?}");
        }
        let help = drawn.texts.iter().filter(|t| t.colour == HELP).count();
        assert!(
            (1..=place::HELP_LINES).contains(&help),
            "{help} help lines for {:?}",
            page.help
        );
    }

    /// The scale is the font's own pixels (the atlas's point filter under
    /// 1.0), and every place is on the panel the package draws.
    #[test]
    fn the_pages_draw_at_the_fonts_own_size_inside_the_panel() {
        assert!(SCALE >= 1.0);
        assert!(
            (place::NAME_LEFT - 175.5).abs() < 0.2,
            "{}",
            place::NAME_LEFT
        );
        assert!((place::DATA_LEFT - 490.3).abs() < 0.2);
        assert!((place::DATA_RIGHT - 752.3).abs() < 0.2);
        assert!((place::SCROLL_LEFT - 778.1).abs() < 0.2);
        assert!((row_middle(0) - 124.8).abs() < 0.2);
        // The seventh row's band clears the box; the box stays in the
        // panel and tall enough for its lines.
        assert!(row_middle(6) + place::BAND_HALF < place::DETAIL[1]);
        assert!(place::DETAIL[3] <= place::PANEL[3]);
        let lines_height = (DETAIL_LINES - 1) as f32 * LINE + ASCENT + DESCENT;
        assert!(
            place::DETAIL_TOP_PAD + lines_height + 3.0 <= place::DETAIL[3] - place::DETAIL[1],
            "{lines_height}"
        );
    }

    /// The Test List: every one of its tests focused in turn, its title
    /// whole in its row, every page of its first paragraph in the box.
    #[test]
    #[cfg(not(feature = "public"))] // the development build's pages or bindings
    fn every_test_list_row_reads_whole() {
        let rows = test_rows();
        // The build's own list parsed; how many it holds is each build's.
        assert!(rows.len() >= 5, "{}", rows.len());
        // Whole beside the widest status, which stands in the value box's
        // middle as `layout` puts it.
        let room = place::DATA_MIDDLE - measure("Problem") / 2.0 - 14.0 - place::NAME_LEFT;
        let cut: Vec<&str> = rows
            .iter()
            .filter(|(row, _)| fit(&row.name, room, &measure).1)
            .map(|(row, _)| row.name.as_str())
            .collect();
        assert!(cut.is_empty(), "cut in their rows: {cut:?}");
        let list: Vec<ListRow> = rows.iter().map(|(row, _)| row.clone()).collect();
        let mut most_pages = 0;
        for (selected, (_, whole)) in rows.iter().enumerate() {
            let page = Page {
                rows: &list,
                selected,
                first: crate::pause_menu::menu_window_start(
                    selected,
                    list.len(),
                    feng::list::VISIBLE,
                ),
                detail: Some((whole, NAME)),
                help: TEST_HELP,
            };
            let mut pager = Pager::default();
            let mut seen = String::new();
            let mut pages = 1;
            for turn in 0..8 {
                let drawn = layout(&page, &mut pager, turn as f32 * PAGE_S + 0.1, &measure);
                check(&page, &drawn);
                let detail: Vec<&Text> = drawn
                    .texts
                    .iter()
                    .filter(|t| inside(t.rect(&measure), place::DETAIL) && t.colour == NAME)
                    .collect();
                assert!(detail.len() <= DETAIL_LINES);
                if let Some(mark) = drawn.texts.iter().find(|t| t.colour == PAGE_MARK) {
                    pages = mark.text.split('/').nth(1).unwrap().parse().unwrap();
                }
                if turn < pages {
                    for line in detail {
                        seen.push_str(&line.text);
                        seen.push(' ');
                    }
                }
            }
            most_pages = most_pages.max(pages);
            let squash = |text: &str| text.split_whitespace().collect::<String>();
            assert_eq!(squash(&seen), squash(whole), "row {selected}");
        }
        assert!(most_pages <= 3, "{most_pages}");
    }

    /// A test's own page: every line of every test whole in its row (none
    /// cut by the row), every row focused in turn drawn where it belongs.
    #[test]
    fn every_tests_page_reads_whole() {
        for item in crate::test_list::parse(crate::test_list::BUILT_IN) {
            let rows: Vec<ListRow> = crate::test_list::page_rows(&item, ROW_TEXT, &measure)
                .into_iter()
                .map(|row| ListRow {
                    value_colour: state_colour(&row.value),
                    name: row.name,
                    value: row.value,
                    ours: true,
                    ..Default::default()
                })
                .collect();
            for row in rows.iter().filter(|row| row.value.is_empty()) {
                let (_, cut) = fit(&row.name, place::TEXT_RIGHT - place::NAME_LEFT, &measure);
                assert!(!cut, "test {}: {:?} cut", item.label, row.name);
            }
            for selected in 0..rows.len() {
                let detail = crate::test_list::page_rows(&item, ROW_TEXT, &measure)
                    .get(selected)
                    .and_then(|row| crate::test_list::page_detail(row.kind));
                let page = Page {
                    rows: &rows,
                    selected,
                    first: crate::pause_menu::menu_window_start(
                        selected,
                        rows.len(),
                        feng::list::VISIBLE,
                    ),
                    detail: detail.map(|text| (text, NAME)),
                    help: ITEM_HELP,
                };
                let drawn = layout(&page, &mut Pager::default(), 0.1, &measure);
                check(&page, &drawn);
            }
        }
    }

    /// A Developer setting: its value in the box's middle, its name cut
    /// short of it and then whole in the detail over its note; a slider's
    /// value left of its bar; the help in one line beside Back.
    #[test]
    fn a_setting_row_keeps_its_name_clear_of_its_value() {
        let rows = vec![
            ListRow {
                name: "A setting whose name runs on far past its value's box".into(),
                value: "Original".into(),
                arrows: true,
                ours: true,
                value_colour: Some(feng::list::CHANGED),
                ..Default::default()
            },
            ListRow {
                name: "Slider".into(),
                value: "0.75".into(),
                arrows: true,
                slider: Some(0.75),
                value_colour: Some(feng::list::NOT_ORIGINAL),
                ..Default::default()
            },
            ListRow {
                name: "Greyed".into(),
                value: "Off".into(),
                greyed: true,
                ..Default::default()
            },
        ];
        let note = "Where the setting's default comes from, a note that runs on for more than one line of the box at the font's own size.";
        let page = Page {
            rows: &rows,
            selected: 0,
            first: 0,
            detail: Some((note, NOTE_OURS)),
            help: PAGE_HELP,
        };
        let drawn = layout(&page, &mut Pager::default(), 0.0, &measure);
        check(&page, &drawn);
        let find = |text: &str| drawn.texts.iter().find(|t| t.text == text).unwrap();
        assert_eq!(find("Original").colour, CHANGED);
        assert_eq!(find("0.75").colour, VALUE);
        assert_eq!(find("0.75").at[0], place::SLIDER_VALUE_LEFT.round() as i32);
        assert_eq!(find("Off").colour, GREYED);
        let name = drawn
            .texts
            .iter()
            .find(|t| t.text.starts_with("A setting") && t.text.ends_with("..."))
            .unwrap();
        assert_eq!(name.colour, FOCUS);
        assert!(name.rect(&measure)[2] < find("Original").rect(&measure)[0] - 10.0);
        let box_lines: Vec<&str> = drawn
            .texts
            .iter()
            .filter(|t| inside(t.rect(&measure), place::DETAIL))
            .map(|t| t.text.as_str())
            .collect();
        assert!(
            box_lines[0].starts_with("A setting whose name"),
            "{box_lines:?}"
        );
        assert!(box_lines.len() >= 3, "{box_lines:?}");
        assert_eq!(drawn.texts.iter().filter(|t| t.colour == HELP).count(), 2);
        assert_eq!(drawn.plates[0].colour, FOCUS_BAND);
    }

    /// The canon pages' notes (`notes`): every setting's note on the
    /// pause's Audio, Display, Gameplay, Player and the sticks' pages,
    /// read whole across its pages in the box under the original's rows,
    /// the help in its own box, nothing over Back, the rows or the sticks'
    /// graph and its words.
    #[test]
    fn every_canon_note_reads_whole_in_its_box() {
        use crate::pause_menu::{Entry, Page as P, Source};
        let [gl, gb, gw, gh] = place::STICK_GRAPH;
        let graph = [gl, gb - gh, gl + gw, gb];
        let worst = stick_lines(1.0, 1.0, 0.9, Some((1.0, 1.0)));
        let stick_words: Vec<[f32; 4]> = worst
            .iter()
            .enumerate()
            .map(|(k, line)| {
                Text {
                    at: [gl as i32, (place::STICK_TEXT_Y + k as f32 * LINE) as i32],
                    colour: NAME,
                    shadow: false,
                    text: line.clone(),
                }
                .rect(&measure)
            })
            .collect();
        let mut notes_seen = 0;
        let mut most_pages = 0;
        for page in [
            P::Audio,
            P::Display,
            P::Gameplay,
            P::Player,
            P::Stick,
            P::RightStick,
        ] {
            assert!(!page.under_developer(), "{page:?}");
            let beside = matches!(page, P::Stick | P::RightStick).then_some(gl);
            let rect = beside.map_or(place::DETAIL, place::detail_beside);
            for entry in page.entries() {
                let Entry::Setting(key) = *entry else {
                    continue;
                };
                let spec = key.spec();
                let colour = if spec.source == Source::Canon {
                    NOTE_CANON
                } else {
                    NOTE_OURS
                };
                notes_seen += 1;
                let mut pager = Pager::default();
                let mut seen = String::new();
                let mut pages = 1;
                for turn in 0..12 {
                    let drawn = notes(
                        Some((spec.note, colour)),
                        beside,
                        PAGE_HELP,
                        &mut pager,
                        turn as f32 * PAGE_S + 0.1,
                        &measure,
                    );
                    for text in &drawn.texts {
                        let ink = text.rect(&measure);
                        assert!(!overlap(ink, place::BACK), "{key:?} {text:?} over Back");
                        assert!(ink[1] >= place::DETAIL[1], "{key:?} {text:?} on the rows");
                        if beside.is_some() {
                            assert!(!overlap(ink, graph), "{key:?} {text:?} on the graph");
                            for words in &stick_words {
                                assert!(!overlap(ink, *words), "{key:?} {text:?}");
                            }
                        }
                        let in_box = inside(ink, rect);
                        let in_help = inside(ink, place::HELP) && text.colour == HELP;
                        assert!(in_box || in_help, "{key:?} {text:?} {ink:?}");
                    }
                    for plate in &drawn.plates {
                        assert!(!overlap(plate.rect, place::BACK), "{key:?}");
                        assert!(beside.is_none() || !overlap(plate.rect, graph), "{key:?}");
                    }
                    let lines: Vec<&Text> = drawn
                        .texts
                        .iter()
                        .filter(|t| t.colour == colour && inside(t.rect(&measure), rect))
                        .collect();
                    assert!(lines.len() <= DETAIL_LINES, "{key:?}");
                    if let Some(mark) = drawn.texts.iter().find(|t| t.colour == PAGE_MARK) {
                        pages = mark.text.split('/').nth(1).unwrap().parse().unwrap();
                    }
                    if turn < pages {
                        for line in lines {
                            seen.push_str(&line.text);
                            seen.push(' ');
                        }
                    }
                    let help = drawn.texts.iter().filter(|t| t.colour == HELP).count();
                    assert!((1..=place::HELP_LINES).contains(&help), "{key:?}");
                }
                most_pages = most_pages.max(pages);
                let squash = |text: &str| text.split_whitespace().collect::<String>();
                assert_eq!(squash(&seen), squash(spec.note), "{key:?}");
            }
        }
        assert!(notes_seen >= 25, "{notes_seen}");
        // A note pages every four seconds: the longest takes three.
        assert!(most_pages <= 3, "{most_pages}");
    }

    /// The sticks' graph's words at the font's size, a line each, beside
    /// the box and under the graph, inside the panel short of the scroll
    /// bar.
    #[test]
    fn the_stick_graph_s_words_fit_beside_the_box() {
        let [gl, gb, _, _] = place::STICK_GRAPH;
        assert_eq!(
            stick_lines(0.5, 0.25, 0.1, Some((0.6, 0.3))),
            [
                "Stick 50%  steers 25%",
                "dead zone to 10%",
                "break at 60% -> 30%"
            ]
        );
        assert_eq!(stick_lines(0.0, 0.0, 0.0, None)[2], "no break");
        let lines = stick_lines(1.0, 1.0, 0.9, Some((1.0, 1.0)));
        for (k, line) in lines.iter().enumerate() {
            let ink = Text {
                at: [gl as i32, (place::STICK_TEXT_Y + k as f32 * LINE) as i32],
                colour: NAME,
                shadow: false,
                text: line.clone(),
            }
            .rect(&measure);
            assert!(ink[1] > gb, "{line} under the graph");
            assert!(ink[2] <= place::TEXT_RIGHT, "{line} {ink:?}");
            assert!(ink[3] <= place::DETAIL[3], "{line} {ink:?}");
            assert!(ink[0] >= place::detail_beside(gl)[2], "{line}");
        }
    }

    /// The pages turn on their clock and start again at the first when the
    /// detail changes.
    #[test]
    fn the_detail_pages_turn_and_restart() {
        let mut pager = Pager::default();
        assert_eq!(pager.page("a", 3, 10.0), 0);
        assert_eq!(pager.page("a", 3, 10.0 + PAGE_S + 0.1), 1);
        assert_eq!(pager.page("a", 3, 10.0 + 3.0 * PAGE_S + 0.1), 0);
        assert_eq!(pager.page("b", 3, 30.0), 0);
        assert_eq!(pager.page("b", 1, 99.0), 0);
    }

    /// The help's groups stay whole, and both pages' lines fit two lines.
    #[test]
    fn the_help_packs_its_groups() {
        for help in [TEST_HELP, ITEM_HELP] {
            let lines = help_lines(help, &measure);
            assert!(lines.len() <= place::HELP_LINES, "{lines:?}");
            let squash = |text: &str| text.split_whitespace().collect::<String>();
            assert_eq!(squash(&lines.join(" ")), squash(help));
        }
        let other = help_lines(PAGE_HELP, &measure);
        assert!(other.len() <= place::HELP_LINES, "{other:?}");
        let long = lines("abcdefghij", 50.0, &|t: &str| t.len() as f32 * 10.0);
        assert_eq!(long, ["abcde", "fghij"]);
    }
}
