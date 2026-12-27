//! The original's regional resources (item 38's Rain, item 160's neighbours,
//! N7 and W6 of `tools/research-next/NEXT.md` and
//! `tools/research-open/OPEN.md`): a rectangle of the map cut into a
//! quadtree whose leaves name a row of numbers, as `L4RA.BUN` keeps the
//! weather, the wind and the fog.
//!
//! **Container**: `0x8003B600` holds one `0x8003B601` per resource. Its parts
//! are the header (`0x3B602`: the name's `bStringHash`, the bounds as four
//! `f32` (x low, y low, x high, y high), the node count, the row count, the
//! row stride and the field count, nine words), the field types (`0x3B603`,
//! a word each: 0 an `f32`, 1 an `i32`), the field offsets in a row
//! (`0x3B604`, an `i32` each), the rows (`0x3B605`) and the nodes: sixteen
//! bit four-word nodes in `0x3B608` (Rain, Wind, the fog) or eight bit ones
//! in `0x3B607` (Night Raining Fog); a resource with no tree (Fog Blend
//! Distance) has neither. The loader is `0x60B810` (`0x5FA3B0` decodes a
//! resource), the wrappers `0x60B780`.
//!
//! **Query** (`0x5F0A30`, the eight bit twin `0x5F0930`): from node 0, a node
//! whose first word is 0 is a leaf and its second word the row; otherwise
//! the rectangle is cut at its midpoint (the y midpoint stored as an `f32`
//! before the comparison, the x midpoint wide until it becomes a bound) and
//! the child is `2 (x >= mx) + (y >= my)`. The original's first test is an
//! inverted conjunction, `x < low && x > high && y < low && y > high`, which
//! the installed (ordered) bounds never meet; it is kept as it is.
//!
//! **Regional smoothing** (`0x5FA660` over `0x5FA570`): a wrapper that
//! remembers the last query point. The first row it selects is copied whole;
//! later ones are blended in by `amount`, 1 for the first query or a zero
//! radius, else `distance / radius` when the distance from the last point is
//! under the radius, otherwise 1: `F((1 - amount) F(old) + amount F(new))`
//! for an `f32` field. The wrapper's getter hands the remembered row, or
//! zeros where the resource or the buffer is missing.
//!
//! Arithmetic follows `tools/research-next/n7_precip_init.py` and
//! `tools/research-open/w6_weather.py`: wide (`f64`) intermediates, an
//! `f32` store wherever the instructions store.

use crate::sky::bstring_hash;

/// The loader's container (`0x60B810`) and the resource in it.
pub const CONTAINER: u32 = 0x8003_B600;
pub const RESOURCE: u32 = 0x8003_B601;
const HEADER: u32 = 0x0003_B602;
const FIELD_TYPES: u32 = 0x0003_B603;
const FIELD_OFFSETS: u32 = 0x0003_B604;
const ROWS: u32 = 0x0003_B605;
const NODES_8: u32 = 0x0003_B607;
const NODES_16: u32 = 0x0003_B608;

/// A tree deeper than this is malformed; the original's own are 9 levels or
/// fewer (the research asserts 30).
const DEPTH_LIMIT: usize = 30;

/// `x` as an `f32` stores it.
fn f(x: f64) -> f64 {
    f64::from(x as f32)
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

/// One resource: its tree, its rows and how to read a field of a row.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    /// `bStringHash` of the resource's name (`+0x00` of the header).
    pub hash: u32,
    /// x low, y low, x high, y high, `f32`s held wide.
    pub bounds: [f64; 4],
    pub stride: usize,
    /// 0 an `f32`, 1 an `i32`.
    pub field_types: Vec<u32>,
    /// A field's byte offset in a row, negative when it has none.
    pub field_offsets: Vec<i32>,
    /// Each row's fields decoded (an absent field reads 0).
    pub rows: Vec<Vec<f64>>,
    /// The tree's nodes; empty for a resource with no tree.
    pub nodes: Vec<[u16; 4]>,
}

/// What a query found.
#[derive(Clone, Debug, PartialEq)]
pub struct Query {
    pub row: usize,
    /// The leaf node, `None` where the inverted guard answered.
    pub leaf: Option<usize>,
    /// The nodes visited, the leaf last.
    pub path: Vec<usize>,
}

impl Grid {
    /// One `0x8003B601` container's body (its children, after the 8-byte
    /// chunk header).
    pub fn parse(body: &[u8]) -> Option<Self> {
        let mut parts = std::collections::BTreeMap::<u32, &[u8]>::new();
        let mut at = 0usize;
        while at + 8 <= body.len() {
            let tag = u32_at(body, at)?;
            let size = u32_at(body, at + 4)? as usize;
            let payload = body.get(at + 8..at + 8 + size)?;
            parts.insert(tag, payload);
            at += 8 + size;
        }
        let header = *parts.get(&HEADER)?;
        let word = |index: usize| u32_at(header, 4 * index);
        let hash = word(0)?;
        let bounds = [
            f64::from(f32::from_bits(word(1)?)),
            f64::from(f32::from_bits(word(2)?)),
            f64::from(f32::from_bits(word(3)?)),
            f64::from(f32::from_bits(word(4)?)),
        ];
        let node_count = word(5)? as usize;
        let row_count = word(6)? as usize;
        let stride = word(7)? as usize;
        let field_count = word(8)? as usize;
        let types_part = *parts.get(&FIELD_TYPES)?;
        let offsets_part = *parts.get(&FIELD_OFFSETS)?;
        let rows_part = *parts.get(&ROWS)?;
        let field_types = (0..field_count)
            .map(|i| u32_at(types_part, 4 * i))
            .collect::<Option<Vec<_>>>()?;
        let field_offsets = (0..field_count)
            .map(|i| u32_at(offsets_part, 4 * i).map(|word| word as i32))
            .collect::<Option<Vec<_>>>()?;
        let mut rows = Vec::with_capacity(row_count);
        for row in 0..row_count {
            let base = row * stride;
            let mut values = Vec::with_capacity(field_count);
            for (kind, offset) in field_types.iter().zip(&field_offsets) {
                let value = if *offset < 0 {
                    0.0
                } else {
                    let word = u32_at(rows_part, base + *offset as usize)?;
                    match kind {
                        0 => f64::from(f32::from_bits(word)),
                        1 => f64::from(word as i32),
                        _ => 0.0,
                    }
                };
                values.push(value);
            }
            rows.push(values);
        }
        let nodes = if let Some(part) = parts.get(&NODES_16) {
            (0..node_count)
                .map(|n| {
                    Some([
                        u16_at(part, 8 * n)?,
                        u16_at(part, 8 * n + 2)?,
                        u16_at(part, 8 * n + 4)?,
                        u16_at(part, 8 * n + 6)?,
                    ])
                })
                .collect::<Option<Vec<_>>>()?
        } else if let Some(part) = parts.get(&NODES_8) {
            (0..node_count)
                .map(|n| {
                    let b = part.get(4 * n..4 * n + 4)?;
                    Some([
                        u16::from(b[0]),
                        u16::from(b[1]),
                        u16::from(b[2]),
                        u16::from(b[3]),
                    ])
                })
                .collect::<Option<Vec<_>>>()?
        } else {
            Vec::new()
        };
        Some(Grid {
            hash,
            bounds,
            stride,
            field_types,
            field_offsets,
            rows,
            nodes,
        })
    }

    /// `0x5F0A30`: the leaf holding `(x, y)`. A resource with no tree
    /// answers row 0 and no leaf, as the fog's distance resource does.
    pub fn query(&self, x: f64, y: f64) -> Query {
        let (x, y) = (f(x), f(y));
        let [mut xlo, mut ylo, mut xhi, mut yhi] = self.bounds;
        if self.nodes.is_empty() {
            return Query {
                row: 0,
                leaf: None,
                path: Vec::new(),
            };
        }
        // The original's own test, inverted, not an ordinary bounds guard.
        if x < xlo && x > xhi && y < ylo && y > yhi {
            return Query {
                row: 0,
                leaf: None,
                path: Vec::new(),
            };
        }
        let mut node = 0usize;
        let mut path = Vec::new();
        while self.nodes.get(node).is_some_and(|n| n[0] != 0) {
            path.push(node);
            if path.len() > DEPTH_LIMIT {
                return Query {
                    row: 0,
                    leaf: None,
                    path,
                };
            }
            let mx = (xlo + xhi) * 0.5;
            let my = f((ylo + yhi) * 0.5);
            let right = x >= mx;
            let up = y >= my;
            if right {
                xlo = f(mx);
            } else {
                xhi = f(mx);
            }
            if up {
                ylo = my;
            } else {
                yhi = my;
            }
            node = usize::from(self.nodes[node][2 * usize::from(right) + usize::from(up)]);
        }
        path.push(node);
        let row = self.nodes.get(node).map_or(0, |n| usize::from(n[1]));
        Query {
            row,
            leaf: Some(node),
            path,
        }
    }

    /// [`Grid::query`]'s row alone, for a caller that asks every frame: the
    /// same walk with nothing allocated.
    pub fn row_at(&self, x: f64, y: f64) -> usize {
        let (x, y) = (f(x), f(y));
        let [mut xlo, mut ylo, mut xhi, mut yhi] = self.bounds;
        if x < xlo && x > xhi && y < ylo && y > yhi {
            return 0;
        }
        let mut node = 0usize;
        for _ in 0..=DEPTH_LIMIT {
            let Some(words) = self.nodes.get(node) else {
                return 0;
            };
            if words[0] == 0 {
                return usize::from(words[1]);
            }
            let mx = (xlo + xhi) * 0.5;
            let my = f((ylo + yhi) * 0.5);
            let right = x >= mx;
            let up = y >= my;
            if right {
                xlo = f(mx);
            } else {
                xhi = f(mx);
            }
            if up {
                ylo = my;
            } else {
                yhi = my;
            }
            node = usize::from(words[2 * usize::from(right) + usize::from(up)]);
        }
        0
    }

    /// The row a query names, its fields.
    pub fn row(&self, row: usize) -> &[f64] {
        &self.rows[row.min(self.rows.len().saturating_sub(1))]
    }
}

/// Every resource in an `L4RA.BUN`-shaped bundle: the `0x8003B601`
/// containers anywhere in it, in file order.
pub fn parse_bundle(bundle: &[u8]) -> Vec<Grid> {
    let mut out = Vec::new();
    walk(bundle, 0, bundle.len(), &mut |tag, start, end| {
        if tag == RESOURCE {
            if let Some(grid) = Grid::parse(&bundle[start..end]) {
                out.push(grid);
            }
        }
    });
    out
}

fn walk(bytes: &[u8], from: usize, to: usize, visit: &mut dyn FnMut(u32, usize, usize)) {
    let mut at = from;
    while at + 8 <= to {
        let (Some(tag), Some(size)) = (u32_at(bytes, at), u32_at(bytes, at + 4)) else {
            return;
        };
        let end = at + 8 + size as usize;
        if end > to {
            return;
        }
        visit(tag, at + 8, end);
        if tag & 0x8000_0000 != 0 {
            walk(bytes, at + 8, end, visit);
        }
        at = end;
    }
}

/// The resource a name stands for (`0x60B780` hashes the wrapper's name).
pub fn find<'a>(grids: &'a [Grid], name: &str) -> Option<&'a Grid> {
    let hash = bstring_hash(name);
    grids.iter().find(|grid| grid.hash == hash)
}

/// A wrapper's memory between queries (`0x5FA660`'s object): the row it
/// holds, whether one was ever selected, and the last point it was asked
/// about.
#[derive(Clone, Debug, PartialEq)]
pub struct Smoother {
    pub values: Vec<f64>,
    pub row_initialized: bool,
    pub position_initialized: bool,
    pub previous_xy: [f64; 2],
    pub selected_present: bool,
}

impl Smoother {
    /// A wrapper nothing has asked yet, for a resource of `fields` fields.
    pub fn new(fields: usize) -> Self {
        Smoother {
            values: vec![0.0; fields],
            row_initialized: false,
            position_initialized: false,
            previous_xy: [0.0; 2],
            selected_present: false,
        }
    }
}

/// What the getter reads of a wrapper with no row.
static NO_ROW: [f64; 32] = [0.0; 32];

impl Smoother {
    /// What the getter reads: the remembered row, or zeros where the last
    /// query found no `resource` or no row.
    pub fn getter_values(&self, resource: bool) -> &[f64] {
        if resource && self.selected_present {
            &self.values
        } else {
            &NO_ROW[..self.values.len().min(NO_ROW.len())]
        }
    }
}

/// What `0x5FA660` answered; the row itself is the memory's
/// ([`Smoother::getter_values`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Regional {
    /// How far the new row is blended in.
    pub amount: f64,
    /// The distance from the last point, where it was measured.
    pub wide_distance: Option<f64>,
    /// The grid's row there.
    pub selected: Option<usize>,
}

/// `0x5FA660` at `(x, y)` with `radius` (50 for the weather's resources).
/// `resource` and `buffer` say whether the wrapper has its resource and its
/// row buffer: without either the memory keeps its row. The weather asks
/// several of these every frame, dry or not: nothing here is allocated but a
/// wrapper's first row.
pub fn regional(
    grid: &Grid,
    state: &mut Smoother,
    x: f64,
    y: f64,
    radius: f64,
    resource: bool,
    buffer: bool,
) -> Regional {
    let (x, y, radius) = (f(x), f(y), f(radius));
    let mut amount = 1.0;
    let mut distance = None;
    let mut selected = None;
    if state.position_initialized && radius != 0.0 {
        let dx = x - f(state.previous_xy[0]);
        let dy = y - f(state.previous_xy[1]);
        let wide = (dy * dy + dx * dx).sqrt();
        distance = Some(wide);
        if wide < radius {
            amount = f(wide / radius);
        }
    }
    if resource && buffer {
        let query = grid.row_at(x, y);
        let row = grid.row(query);
        if !state.row_initialized {
            state.values.clear();
            state.values.extend_from_slice(row);
        } else {
            for (i, value) in row.iter().enumerate() {
                if grid.field_offsets.get(i).copied().unwrap_or(-1) < 0 {
                    continue;
                }
                match grid.field_types.get(i).copied().unwrap_or(0) {
                    0 => {
                        state.values[i] =
                            f((1.0 - amount) * f(state.values[i]) + amount * f(*value));
                    }
                    1 => {
                        let old = f64::from(state.values[i] as i32);
                        let new = f64::from(*value as i32);
                        state.values[i] =
                            f64::from(((1.0 - amount) * old + amount * new).trunc() as i64 as i32);
                    }
                    _ => {}
                }
            }
        }
        state.row_initialized = true;
        state.selected_present = true;
        selected = Some(query);
    } else {
        state.selected_present = false;
    }
    state.previous_xy = [x, y];
    state.position_initialized = true;
    Regional {
        amount,
        wide_distance: distance,
        selected,
    }
}

/// Helpers the other weather modules' tests read the research packets by.
#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use crate::spec_json::Json;

    pub fn game_file(path: &str) -> Option<Vec<u8>> {
        std::fs::read(format!("../{path}")).ok()
    }

    /// A grid out of a packet's resource record (`rain_grid`, `wind_grid`
    /// or one of the fog's `resources`): bounds, field layout, rows and
    /// nodes as the research decoded them.
    pub fn grid_of(resource: &Json, row_values: &dyn Fn(&Json) -> Vec<f64>) -> Grid {
        let bounds = resource.at("bounds").floats();
        Grid {
            hash: resource
                .get("hash")
                .filter(|v| !v.is_null())
                .map_or(0, |v| v.f64() as u32),
            bounds: [bounds[0], bounds[1], bounds[2], bounds[3]],
            stride: resource.at("stride").usize(),
            field_types: resource.get("field_types").map_or_else(
                || vec![0, 0],
                |v| v.floats().iter().map(|&t| t as u32).collect(),
            ),
            field_offsets: resource.get("field_offsets").map_or_else(
                || vec![0, 4],
                |v| v.floats().iter().map(|&t| t as i32).collect(),
            ),
            rows: resource.at("rows").array().iter().map(row_values).collect(),
            nodes: resource
                .at("nodes")
                .array()
                .iter()
                .map(|node| {
                    let words = node.floats();
                    [
                        words[0] as u16,
                        words[1] as u16,
                        words[2] as u16,
                        words[3] as u16,
                    ]
                })
                .collect(),
        }
    }

    /// A grid whose rows carry a `values` list (Wind and the fog).
    pub fn grid_with_values(resource: &Json) -> Grid {
        grid_of(resource, &|row| row.at("values").floats())
    }

    /// The W6 packet's Rain grid, whose rows carry `intensity` and
    /// `threshold` rather than a `values` list.
    pub fn rain_grid(spec: &Json) -> Grid {
        let resource = spec.at("rain_grid");
        let mut grid = grid_of(resource, &|row| {
            vec![row.at("intensity").f64(), row.at("threshold").f64()]
        });
        grid.hash = bstring_hash("Rain");
        grid
    }

    /// A smoother's memory as a packet writes it.
    pub fn smoother_of(state: &Json) -> Smoother {
        Smoother {
            values: state.at("values").floats(),
            row_initialized: state.at("row_initialized").bool(),
            position_initialized: state.at("position_initialized").bool(),
            previous_xy: {
                let xy = state.at("previous_xy").floats();
                [xy[0], xy[1]]
            },
            selected_present: state.at("selected_present").bool(),
        }
    }

    pub fn smoother_matches(got: &Smoother, expected: &Json, id: &str) {
        assert_eq!(got.values, expected.at("values").floats(), "{id} values");
        assert_eq!(
            got.row_initialized,
            expected.at("row_initialized").bool(),
            "{id} row_initialized"
        );
        assert_eq!(
            got.position_initialized,
            expected.at("position_initialized").bool(),
            "{id} position_initialized"
        );
        assert_eq!(
            got.previous_xy.to_vec(),
            expected.at("previous_xy").floats(),
            "{id} previous_xy"
        );
        assert_eq!(
            got.selected_present,
            expected.at("selected_present").bool(),
            "{id} selected_present"
        );
    }

    /// A query's answer against a packet's `{row, leaf, path}`.
    pub fn query_matches(got: &Query, expected: &Json, id: &str) {
        assert_eq!(got.row, expected.at("row").usize(), "{id} row");
        let path: Vec<usize> = expected
            .at("path")
            .array()
            .iter()
            .map(Json::usize)
            .collect();
        assert_eq!(got.path, path, "{id} path");
        match expected.get("leaf") {
            Some(leaf) if !leaf.is_null() => {
                assert_eq!(got.leaf, Some(leaf.usize()), "{id} leaf");
            }
            _ => assert_eq!(got.leaf, None, "{id} leaf"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;

    /// The names the weather reads are all in the bundle, and each parsed
    /// grid is as large as its header says.
    #[test]
    fn the_bundles_regional_resources_are_found() {
        let Some(bundle) = game_file("nfsu2/TRACKS/L4RA.BUN") else {
            return;
        };
        let grids = parse_bundle(&bundle);
        for (name, nodes, rows) in [
            ("Rain", 469, 7),
            ("Wind", 258, 6),
            ("Normal Fog", 474, 17),
            ("Night Normal Fog", 460, 16),
            ("Night Raining Fog", 16, 2),
            ("Fog Blend Distance", 0, 1),
        ] {
            let grid = find(&grids, name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(grid.rows.len(), rows, "{name} rows");
            assert!(grid.nodes.len() == nodes || nodes == 0, "{name} nodes");
        }
    }
}
