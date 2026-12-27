//! The World Map (item 71). The original's in-game screen is
//! `UI_InGame_WorldMap.fng` out of GLOBALB. `0x4E0440` puts the track's
//! own map, `TRACKMAP<track>`, on its image `0x90FE80F3`, a 352.75-unit
//! square at (116, 6) of the centred 640 by 480 canvas; `0x4B09E0` shows a
//! window of the map's 512 texels there, a zoom row's corner and width
//! (`0x7F42C8`, sixteen bytes a row: x, y, width, the label's hash), and
//! puts each marker at the image's centre plus its offset from the window's
//! centre over the window's width, times the image's size: 11 units square
//! on the whole map, 15 nearer. The triggers step the rows the career's
//! stage reaches (`0x4CBDA0`, `0x7F4328`): Full Map, then City Core, Beacon
//! Hill, Jackson Heights and Coal Harbor East and West. The legend lists the
//! markers' categories in the order met (`0x4EE320`, `0x4965F0`); UP and
//! DOWN step it, LEFT and RIGHT the category's markers (`0x4B1060`,
//! `0x4B0E70`).
//!
//! Ours (2026-10-04): the screen opens on the whole map at the
//! car; the left stick moves a cursor over the map and the right zooms about
//! it; X on a marker, or on a place with none, asks GPS or Teleport.

use crate::minimap::Calibration;

/// The image's centre on the centred canvas, and its side.
pub const IMAGE_CENTRE: [f32; 2] = [116.0, 6.0];
pub const IMAGE_SIZE: f32 = 352.75;

/// The map's side in texels, the rows' unit (`0x78F8CC` is its inverse).
pub const TEXELS: f32 = 512.0;

/// One of `0x7F42C8`'s rows: the window's top left corner and width in
/// texels, and its label's hash.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoomRow {
    pub corner: [f32; 2],
    pub width: f32,
    pub label: u32,
}

/// `0x7F42C8`: Full Map (`FULL_MAP_REGION`) and the five regions
/// (`REGION_NAME_1` to `_5`).
pub const ZOOM_ROWS: [ZoomRow; 6] = [
    ZoomRow {
        corner: [0.0, 0.0],
        width: 512.0,
        label: 0xD009_05F2,
    },
    ZoomRow {
        corner: [186.0, 175.0],
        width: 307.0,
        label: 0xC08A_F0B3,
    },
    ZoomRow {
        corner: [147.0, 114.0],
        width: 223.0,
        label: 0xC08A_F0B4,
    },
    ZoomRow {
        corner: [23.0, 0.0],
        width: 233.0,
        label: 0xC08A_F0B5,
    },
    ZoomRow {
        corner: [251.0, 299.0],
        width: 213.0,
        label: 0xC08A_F0B6,
    },
    ZoomRow {
        corner: [132.0, 341.0],
        width: 171.0,
        label: 0xC08A_F0B7,
    },
];

/// The last row each career stage reaches (`0x7F4328`'s pointers into the
/// rows): one region at stages 0 and 1, then one more a stage.
pub const STAGE_LAST_ROW: [usize; 6] = [1, 1, 2, 3, 4, 5];

/// The last row at a stage; past the last stage, all of them.
pub fn last_row(stage: i32) -> usize {
    STAGE_LAST_ROW[stage.clamp(0, 5) as usize]
}

/// `0x4CBDA0`: back a row, from the first to `last`; or on one, from `last`
/// to the first.
pub fn step_row(row: usize, forward: bool, last: usize) -> usize {
    let row = row.min(last);
    if forward {
        (row + 1) % (last + 1)
    } else if row == 0 {
        last
    } else {
        row - 1
    }
}

/// A key type's legend category (`0x4965F0`): the seven race types, the
/// six shops, and the special events together as 13.
pub const CATEGORY: [u8; 16] = [0, 1, 2, 3, 4, 5, 13, 6, 13, 7, 8, 11, 9, 10, 12, 13];

/// The legend's rows (`DATA_A_1` to `DATA_D_14`).
pub const LEGEND_ROWS: usize = 14;

/// Whether the maps leave a legend category out (`0x4964D0`). The original
/// keeps 16 bytes in the career (`+0x8869`), one a key type, 1 for shown, a
/// new career's all 1 (`0x5329F3`), saved and read with it (`0x5146A9`,
/// `0x52939C`); the special events' three types are written together and
/// read from the last (`0x496390`). `hidden` is the save's `map_hidden`,
/// the categories whose bytes are 0.
pub fn category_hidden(hidden: &[u8], category: u8) -> bool {
    hidden.contains(&category)
}

/// Whether a key's type is left out: the disc's own test
/// (`0x4CA7B5`, the type's byte not 1).
pub fn key_hidden(hidden: &[u8], key_type: u8) -> bool {
    CATEGORY
        .get(usize::from(key_type))
        .is_some_and(|&category| category_hidden(hidden, category))
}

/// The help bar's words for Accept on a legend row: Show on World Map on
/// one crossed out, else Hide on World Map (`0x52D330`'s bits `0x800_0000`
/// and `0x400_0000`).
pub fn filter_words(hidden: bool) -> u32 {
    if hidden {
        0xC6B7_EB02
    } else {
        0x9DB5_4A80
    }
}

/// The categories a career's 16 bytes leave out ([`category_hidden`]).
pub fn hidden_of(bytes: &[u8]) -> Vec<u8> {
    let mut hidden: Vec<u8> = CATEGORY
        .iter()
        .zip(bytes)
        .filter(|&(_, &byte)| byte == 0)
        .map(|(&category, _)| category)
        .collect();
    hidden.sort_unstable();
    hidden.dedup();
    hidden
}

/// Accept on a legend row (`0x4B0EF0`, `0x496390`): its category left out,
/// or shown again. Returns whether it is now left out.
pub fn toggle_category(hidden: &mut Vec<u8>, category: u8) -> bool {
    match hidden.iter().position(|&each| each == category) {
        Some(at) => {
            hidden.remove(at);
            false
        }
        None => {
            hidden.push(category);
            hidden.sort_unstable();
            true
        }
    }
}

/// The marker picked after row `row`'s Accept (`0x4B0EF0`): a category
/// shown again takes its first marker (`0x4B07F0`), or while the GPS runs
/// (`guided`) the one at its target, if the map has it (`0x4B07B0`); then
/// a marker of a category left out is let go.
pub fn picked_after_toggle(
    rows: &[LegendRow],
    row: usize,
    hidden: &[u8],
    selected: Option<usize>,
    guided: Option<Option<usize>>,
) -> Option<usize> {
    let shown = rows
        .get(row)
        .filter(|row| !category_hidden(hidden, row.category));
    let picked = match (shown, guided) {
        (None, _) => selected,
        (Some(row), None) => row.markers.first().copied(),
        (Some(_), Some(target)) => target.or(selected),
    };
    picked.filter(|&marker| {
        row_of(rows, marker).is_none_or(|row| !category_hidden(hidden, rows[row].category))
    })
}

/// The narrowest window, texels: about 560 m of Bayview across (ours).
pub const NARROWEST: f32 = 48.0;

/// The stick's dead zone, of its travel (ours).
pub const DEAD_ZONE: f32 = 0.2;

/// At full tilt the cursor crosses the window in this long, seconds (ours).
pub const CROSSING_SECONDS: f32 = 1.6;

/// At full tilt the window narrows or widens by this power of two a second
/// (ours).
pub const ZOOM_DOUBLINGS: f32 = 1.5;

/// A marker within this many canvas units of the cursor is under it: about
/// a marker's own half and a little more (ours).
pub const SNAP_UNITS: f32 = 10.0;

/// The part of the window a marker the D-pad picks is brought into, from
/// each side (ours).
pub const SHOW_MARGIN: f32 = 0.1;

/// The window of the map on the image: its top left corner and width, in
/// texels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub corner: [f32; 2],
    pub width: f32,
}

impl View {
    pub fn row(row: &ZoomRow) -> Self {
        View {
            corner: row.corner,
            width: row.width,
        }
    }

    /// The whole map, `0x7F42C8`'s first row.
    pub fn full() -> Self {
        Self::row(&ZOOM_ROWS[0])
    }

    pub fn centre(&self) -> [f32; 2] {
        [
            self.corner[0] + self.width * 0.5,
            self.corner[1] + self.width * 0.5,
        ]
    }

    /// The image's texture coordinates, top left and bottom right
    /// (`0x4B09E0`'s properties 5 and 6).
    pub fn uv(&self) -> [f32; 4] {
        let [x, y] = self.corner;
        [
            x / TEXELS,
            y / TEXELS,
            (x + self.width) / TEXELS,
            (y + self.width) / TEXELS,
        ]
    }

    /// A texel's place on the canvas, from its centre as the package's
    /// places are (`0x4B09E0`).
    pub fn canvas_of(&self, texel: [f32; 2]) -> [f32; 2] {
        let [cx, cy] = self.centre();
        [
            IMAGE_CENTRE[0] + (texel[0] - cx) / self.width * IMAGE_SIZE,
            IMAGE_CENTRE[1] + (texel[1] - cy) / self.width * IMAGE_SIZE,
        ]
    }

    /// The texel at a place on the canvas.
    pub fn texel_at(&self, canvas: [f32; 2]) -> [f32; 2] {
        let [cx, cy] = self.centre();
        [
            cx + (canvas[0] - IMAGE_CENTRE[0]) / IMAGE_SIZE * self.width,
            cy + (canvas[1] - IMAGE_CENTRE[1]) / IMAGE_SIZE * self.width,
        ]
    }

    /// Whether a texel is strictly inside the window, as `0x496760` tests a
    /// marker's image.
    pub fn contains(&self, texel: [f32; 2]) -> bool {
        (0..2).all(|k| texel[k] > self.corner[k] && texel[k] < self.corner[k] + self.width)
    }

    /// A marker's side on the canvas: 11 on the whole map, 15 nearer
    /// (`0x4B09E0`: the width over 512 against 1).
    pub fn icon_size(&self) -> f32 {
        if self.width / TEXELS >= 1.0 {
            11.0
        } else {
            15.0
        }
    }

    /// Held on the map and between [`NARROWEST`] and the whole of it.
    pub fn clamped(self) -> Self {
        let width = self.width.clamp(NARROWEST, TEXELS);
        let most = TEXELS - width;
        View {
            corner: self.corner.map(|c| c.clamp(0.0, most)),
            width,
        }
    }

    /// Narrowed or widened by `factor` about `texel`, which keeps its place
    /// on the image where the map allows (ours).
    pub fn zoomed(&self, factor: f32, texel: [f32; 2]) -> Self {
        let width = (self.width * factor).clamp(NARROWEST, TEXELS);
        let ratio = width / self.width;
        View {
            corner: std::array::from_fn(|k| texel[k] - (texel[k] - self.corner[k]) * ratio),
            width,
        }
        .clamped()
    }

    /// Moved the least that brings `texel` inside the window's inner part
    /// (ours).
    pub fn showing(&self, texel: [f32; 2]) -> Self {
        let margin = self.width * SHOW_MARGIN;
        let corner = std::array::from_fn(|k| {
            let low = self.corner[k] + margin;
            let high = self.corner[k] + self.width - margin;
            if texel[k] < low {
                self.corner[k] - (low - texel[k])
            } else if texel[k] > high {
                self.corner[k] + (texel[k] - high)
            } else {
                self.corner[k]
            }
        });
        View {
            corner,
            width: self.width,
        }
        .clamped()
    }
}

/// A world point on the map, texels, through the track's calibration.
pub fn texel_of(calibration: &Calibration, world: [f32; 2]) -> [f32; 2] {
    calibration.uv(world[0], world[1]).map(|t| t * TEXELS)
}

/// The world point under a texel.
pub fn world_of(calibration: &Calibration, texel: [f32; 2]) -> [f32; 2] {
    [
        calibration.left + texel[0] / TEXELS * calibration.width,
        calibration.top - texel[1] / TEXELS * calibration.width,
    ]
}

/// A stick's axis past the dead zone, rescaled to its whole travel and
/// squared for fine control near the centre (ours).
pub fn stick(axis: f32) -> f32 {
    let travel = axis.abs();
    if travel <= DEAD_ZONE {
        return 0.0;
    }
    let t = ((travel - DEAD_ZONE) / (1.0 - DEAD_ZONE)).min(1.0);
    t * t * axis.signum()
}

/// The cursor after the left stick's `dt`, and the window, which follows it
/// past its edges (ours). The cursor stays on the map.
pub fn move_cursor(cursor: [f32; 2], view: View, stick_xy: [f32; 2], dt: f32) -> ([f32; 2], View) {
    let speed = view.width / CROSSING_SECONDS;
    let cursor: [f32; 2] =
        std::array::from_fn(|k| (cursor[k] + stick_xy[k] * speed * dt).clamp(0.0, TEXELS));
    let corner = std::array::from_fn(|k| {
        if cursor[k] < view.corner[k] {
            cursor[k]
        } else if cursor[k] > view.corner[k] + view.width {
            cursor[k] - view.width
        } else {
            view.corner[k]
        }
    });
    (
        cursor,
        View {
            corner,
            width: view.width,
        }
        .clamped(),
    )
}

/// The marker nearest the cursor within [`SNAP_UNITS`] on the canvas, at
/// the view's scale (ours), of those the map shows (`hidden` by marker,
/// [`category_hidden`]).
pub fn under_cursor(
    markers: &[[f32; 2]],
    hidden: &[bool],
    cursor: [f32; 2],
    view: &View,
) -> Option<usize> {
    under_within(markers, hidden, cursor, view, SNAP_UNITS)
}

/// A fingertip's reach on the canvas, its half and a little more (ours).
pub const TOUCH_SNAP_UNITS: f32 = 20.0;

/// What a tap on the map did (ours: the PC's map takes no mouse; a finger
/// is a cursor and a click).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tapped {
    pub cursor: [f32; 2],
    pub selected: Option<usize>,
    /// The second tap on the place already picked: X's question.
    pub ask: bool,
}

/// A tap at `at` on the canvas, from its centre: on the image the cursor
/// goes there and the marker within a fingertip is picked; a tap on the
/// marker already picked, or with none near on the cursor's own place,
/// asks as X does. `None` off the image. A marker left out takes no tap
/// (`0x4CBE70`).
pub fn tap(
    markers: &[[f32; 2]],
    hidden: &[bool],
    cursor: [f32; 2],
    selected: Option<usize>,
    view: &View,
    at: [f32; 2],
) -> Option<Tapped> {
    let half = IMAGE_SIZE * 0.5;
    if (0..2).any(|k| (at[k] - IMAGE_CENTRE[k]).abs() > half) {
        return None;
    }
    let texel = view.texel_at(at);
    let picked = under_within(markers, hidden, texel, view, TOUCH_SNAP_UNITS);
    let ask = match picked {
        Some(marker) => selected == Some(marker),
        None => {
            let [x, y] = view.canvas_of(cursor);
            selected.is_none() && (at[0] - x).hypot(at[1] - y) <= TOUCH_SNAP_UNITS
        }
    };
    Some(Tapped {
        cursor: picked.map_or(texel, |marker| markers[marker]),
        selected: picked,
        ask,
    })
}

/// The shown marker nearest `cursor` within `units` on the canvas.
fn under_within(
    markers: &[[f32; 2]],
    hidden: &[bool],
    cursor: [f32; 2],
    view: &View,
    units: f32,
) -> Option<usize> {
    let reach = units / IMAGE_SIZE * view.width;
    markers
        .iter()
        .enumerate()
        .filter(|&(index, _)| hidden.get(index) != Some(&true))
        .map(|(index, m)| (index, (m[0] - cursor[0]).hypot(m[1] - cursor[1])))
        .filter(|&(_, d)| d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index)
}

/// One legend row: a category, the key type it was first met as (its
/// label, `0x4966A0`), its markers in the order met, and whether the last
/// of them is a sponsor's race (`0x496A40` shows the cross on `DATA_D` for
/// a sponsor's key and hides it for the next; the last met stands).
#[derive(Clone, Debug, PartialEq)]
pub struct LegendRow {
    pub category: u8,
    pub key_type: u8,
    pub markers: Vec<usize>,
    pub sponsor: bool,
}

/// The legend (`0x4EE320`): each category in the order its first marker is
/// met, at most [`LEGEND_ROWS`]; a key type with no category has no row.
pub fn legend(markers: &[(u8, bool)]) -> Vec<LegendRow> {
    let mut rows: Vec<LegendRow> = Vec::new();
    for (index, &(key_type, sponsor)) in markers.iter().enumerate() {
        let Some(&category) = CATEGORY.get(usize::from(key_type)) else {
            continue;
        };
        match rows.iter().position(|row| row.category == category) {
            Some(at) => {
                rows[at].markers.push(index);
                rows[at].sponsor = sponsor;
            }
            None if rows.len() < LEGEND_ROWS => rows.push(LegendRow {
                category,
                key_type,
                markers: vec![index],
                sponsor,
            }),
            None => {}
        }
    }
    rows
}

/// The legend row holding a marker.
pub fn row_of(rows: &[LegendRow], marker: usize) -> Option<usize> {
    rows.iter().position(|row| row.markers.contains(&marker))
}

/// UP or DOWN on the legend, wrapping (`0x4B1060`); from none, DOWN takes
/// the first row and UP the last.
pub fn step_legend(row: Option<usize>, down: bool, count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    Some(match (row, down) {
        (None, true) => 0,
        (None, false) => count - 1,
        (Some(row), true) => (row + 1) % count,
        (Some(row), false) => (row + count - 1) % count,
    })
}

/// LEFT or RIGHT through a row's markers, wrapping (`0x4B0E70`); from a
/// marker not in it, its first or its last.
pub fn step_marker(row: &LegendRow, marker: Option<usize>, right: bool) -> Option<usize> {
    let count = row.markers.len();
    if count == 0 {
        return None;
    }
    let at = marker.and_then(|m| row.markers.iter().position(|&each| each == m));
    let next = match (at, right) {
        (None, true) => 0,
        (None, false) => count - 1,
        (Some(at), true) => (at + 1) % count,
        (Some(at), false) => (at + count - 1) % count,
    };
    Some(row.markers[next])
}

#[cfg(test)]
mod tests {
    use super::*;

    const FREE_ROAM: Calibration = Calibration {
        left: -3425.43,
        top: 3287.26,
        width: 5633.16,
        zoom: 1.5,
    };

    #[test]
    fn the_triggers_step_the_rows_the_stage_reaches() {
        assert_eq!(last_row(0), 1);
        assert_eq!(last_row(5), 5);
        assert_eq!(last_row(6), 5);
        // Stage 0: Full Map and City Core, back and forth.
        assert_eq!(step_row(0, true, 1), 1);
        assert_eq!(step_row(1, true, 1), 0);
        assert_eq!(step_row(0, false, 1), 1);
        // Stage 5: from the last back to Full Map, and backwards round.
        assert_eq!(step_row(5, true, 5), 0);
        assert_eq!(step_row(0, false, 5), 5);
        assert_eq!(step_row(3, false, 5), 2);
    }

    #[test]
    fn a_marker_sits_where_the_original_projects_it() {
        // `0x4B09E0`: the image's centre plus the offset from the window's
        // centre over its width, times the image's size.
        let full = View::full();
        assert_eq!(full.canvas_of([256.0, 256.0]), IMAGE_CENTRE);
        let corner = full.canvas_of([0.0, 0.0]);
        assert!((corner[0] - (116.0 - 176.375)).abs() < 1e-4);
        assert!((corner[1] - (6.0 - 176.375)).abs() < 1e-4);
        let core = View::row(&ZOOM_ROWS[1]);
        let texel = [300.0, 250.0];
        let back = core.texel_at(core.canvas_of(texel));
        assert!((back[0] - texel[0]).abs() < 1e-3 && (back[1] - texel[1]).abs() < 1e-3);
        assert_eq!(full.icon_size(), 11.0);
        assert_eq!(core.icon_size(), 15.0);
        // A world point through the calibration and back.
        let world = [-120.0, 480.0];
        let there = world_of(&FREE_ROAM, texel_of(&FREE_ROAM, world));
        assert!((there[0] - world[0]).abs() < 1e-2 && (there[1] - world[1]).abs() < 1e-2);
    }

    #[test]
    fn zooming_keeps_the_cursor_in_place_and_the_window_on_the_map() {
        let view = View::full();
        let cursor = [300.0, 200.0];
        let near = view.zoomed(0.25, cursor);
        assert_eq!(near.width, 128.0);
        let before = view.canvas_of(cursor);
        let after = near.canvas_of(cursor);
        assert!((before[0] - after[0]).abs() < 1e-3 && (before[1] - after[1]).abs() < 1e-3);
        // Never narrower than the least, never past the map's edge.
        let tight = near.zoomed(0.01, [5.0, 5.0]);
        assert_eq!(tight.width, NARROWEST);
        assert!(tight.corner[0] >= 0.0 && tight.corner[1] >= 0.0);
        let wide = tight.zoomed(100.0, [500.0, 500.0]);
        assert_eq!(wide, View::full());
    }

    #[test]
    fn the_cursor_moves_by_the_window_and_drags_it_at_the_edge() {
        let view = View {
            corner: [100.0, 100.0],
            width: 128.0,
        };
        // Full tilt right for a second: 128 / 1.6 texels, inside the window.
        let (cursor, same) = move_cursor([150.0, 150.0], view, [1.0, 0.0], 1.0);
        assert!((cursor[0] - 230.0).abs() < 1e-3);
        assert_eq!(same.corner[0], 100.0 + (230.0 - 228.0));
        // At the map's edge it stops, and so does the window.
        let (cursor, edge) = move_cursor([510.0, 150.0], view, [1.0, 0.0], 1.0);
        assert_eq!(cursor[0], 512.0);
        assert_eq!(edge.corner[0], 512.0 - 128.0);
        assert_eq!(stick(0.1), 0.0);
        assert_eq!(stick(-1.0), -1.0);
        assert!((stick(0.6) - 0.25).abs() < 1e-6);
    }

    #[test]
    fn the_legend_lists_categories_as_met_and_steps_round() {
        // Garage (14), a circuit (0), a sponsor's circuit, a car lot (13),
        // a special event as a message (6) and as a place (15).
        let markers = [
            (14, false),
            (0, false),
            (0, true),
            (13, false),
            (6, false),
            (15, false),
        ];
        let rows = legend(&markers);
        assert_eq!(
            rows.iter().map(|row| row.category).collect::<Vec<_>>(),
            vec![12, 0, 10, 13]
        );
        assert_eq!(rows[1].markers, vec![1, 2]);
        assert!(rows[1].sponsor);
        assert_eq!(rows[3].markers, vec![4, 5]);
        assert_eq!(row_of(&rows, 5), Some(3));
        assert_eq!(step_legend(None, true, 4), Some(0));
        assert_eq!(step_legend(Some(0), false, 4), Some(3));
        assert_eq!(step_legend(Some(3), true, 4), Some(0));
        assert_eq!(step_marker(&rows[1], None, true), Some(1));
        assert_eq!(step_marker(&rows[1], Some(2), true), Some(1));
        assert_eq!(step_marker(&rows[1], Some(1), false), Some(2));
        let points = [[100.0, 100.0], [104.0, 100.0], [300.0, 300.0]];
        let view = View::full();
        // 10 units at the whole map is 14.5 texels.
        assert_eq!(under_cursor(&points, &[], [103.0, 101.0], &view), Some(1));
        assert_eq!(under_cursor(&points, &[], [200.0, 200.0], &view), None);
        // A marker left out is under nothing: the next nearest is.
        let left_out = [false, true, false];
        assert_eq!(
            under_cursor(&points, &left_out, [103.0, 101.0], &view),
            Some(0)
        );
        let shown = View {
            corner: [0.0, 0.0],
            width: 100.0,
        }
        .showing([150.0, 50.0]);
        assert_eq!(shown.corner, [60.0, 0.0]);
    }

    /// A tap puts the cursor on the marker under the finger; a second on
    /// it, or on the bare place the cursor stands, asks; off the image
    /// nothing.
    #[test]
    fn a_tap_picks_and_a_second_asks() {
        let view = View::full();
        let markers = [[100.0, 100.0], [400.0, 300.0]];
        let on = |texel| view.canvas_of(texel);
        let first = tap(
            &markers,
            &[],
            [256.0, 256.0],
            None,
            &view,
            on([104.0, 98.0]),
        )
        .unwrap();
        assert_eq!(first.selected, Some(0));
        assert_eq!(first.cursor, markers[0]);
        assert!(!first.ask);
        let second = tap(
            &markers,
            &[],
            first.cursor,
            first.selected,
            &view,
            on([99.0, 101.0]),
        )
        .unwrap();
        assert!(second.ask);
        // A bare place: the cursor there, then asked on it.
        let bare = tap(
            &markers,
            &[],
            [256.0, 256.0],
            Some(1),
            &view,
            on([250.0, 50.0]),
        )
        .unwrap();
        assert_eq!((bare.selected, bare.ask), (None, false));
        let again = tap(&markers, &[], bare.cursor, None, &view, on([251.0, 51.0])).unwrap();
        assert!(again.ask);
        let off = [IMAGE_CENTRE[0] + IMAGE_SIZE, IMAGE_CENTRE[1]];
        assert_eq!(tap(&markers, &[], [0.0; 2], None, &view, off), None);
        // A marker left out takes no tap: the place under it does.
        let gone = tap(
            &markers,
            &[true, false],
            [256.0, 256.0],
            None,
            &view,
            on([104.0, 98.0]),
        )
        .unwrap();
        assert_eq!((gone.selected, gone.ask), (None, false));
    }

    /// The legend's filter: a category left out and shown again, the
    /// special events' three key types as one, a career's bytes read into
    /// it.
    #[test]
    fn a_category_is_left_out_and_shown_again() {
        let mut hidden = Vec::new();
        assert!((0..16).all(|key| !key_hidden(&hidden, key)));
        assert!(toggle_category(&mut hidden, 13));
        assert!(toggle_category(&mut hidden, 0));
        assert_eq!(hidden, vec![0, 13]);
        let gone: Vec<u8> = (0..16).filter(|&key| key_hidden(&hidden, key)).collect();
        assert_eq!(gone, vec![0, 6, 8, 15]);
        // A key of no type (16) has no byte.
        assert!(!key_hidden(&hidden, 16));
        assert!(!toggle_category(&mut hidden, 0));
        assert_eq!(hidden, vec![13]);
        let mut bytes = [1u8; 16];
        assert!(hidden_of(&bytes).is_empty());
        for at in [6, 8, 15, 12] {
            bytes[at] = 0;
        }
        assert_eq!(hidden_of(&bytes), vec![9, 13]);
    }

    /// What Accept on the legend leaves picked (`0x4B0EF0`).
    #[test]
    fn a_toggle_picks_as_the_original() {
        // Two circuits, a drag, the garage.
        let rows = legend(&[(0, false), (0, false), (1, false), (14, false)]);
        let pick = |row, hidden: &[u8], selected, guided| {
            picked_after_toggle(&rows, row, hidden, selected, guided)
        };
        // Left out: its picked marker let go, another row's kept.
        assert_eq!(pick(0, &[0], Some(1), None), None);
        assert_eq!(pick(0, &[0], Some(2), None), Some(2));
        // Shown again: its first marker, whatever was picked.
        assert_eq!(pick(0, &[], None, None), Some(0));
        assert_eq!(pick(0, &[], Some(2), None), Some(0));
        // The GPS running: its target's marker, unless that is left out,
        // and the pick unchanged when the map has none there.
        assert_eq!(pick(0, &[], None, Some(Some(3))), Some(3));
        assert_eq!(pick(0, &[12], None, Some(Some(3))), None);
        assert_eq!(pick(0, &[], Some(2), Some(None)), Some(2));
    }
}
