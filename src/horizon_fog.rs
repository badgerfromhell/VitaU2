//! The original's Horizon Fog (item 215; `g_HorizonFogEnable`, `0x870D0C`,
//! on by default from hardware tier 3): the coloured glow over the city in
//! the night sky. `0x5C7470` draws it in the world alone (`0x5CB78D`: the
//! game's state 6), after everything of the world and before the post
//! effects, so Over Bright reads it. Read from `SPEED2.EXE`.
//!
//! **The grid**: ten by ten vertices over the whole screen, two triangles a
//! cell (`0x5BB750`), its row 0 at the bottom, through identity matrices
//! (`IDI_HORIZON_FOG_FX`: vertex colour, no texture, depth tested and not
//! written, no fog, `SRCALPHA / ONE`, colour only). A row's depth is
//! `0.9995 - 0.0001 row`, 937 m to 349 m through the original's projection
//! (0.5 m to 15 km), so what is nearer covers it: it is seen in the sky and
//! over the far scenery. A row's alpha is `(0.1 row - 0.4) x 425`, nothing
//! under row 5.
//!
//! **The sources**: chunk `0x34250` of the region's bundle (`0x5E0190`
//! sorts its 100-byte records by their type; 6 is this list, `0x88F1F8`):
//! a colour, a place and the distances it comes in over, nothing nearer
//! than the first and whole past the second. Bayview (`L4RA`) and Region D
//! have eight each, the test tracks none, and with none nothing is drawn.
//!
//! **A vertex's colour** (`0x5DB900`, `0x5DBB00`): the sources nearest
//! first, each by how near its place on the screen is to the vertex's in
//! pixels (`0x5DBB00`'s octagon: the longer axis and a quarter of the
//! other), the next one taking what the ones before it left; the sum by
//! `1.8 x zone x 1.8`, `zone` the regional resource `Horizon Fog
//! Visibility` at the camera, smoothed over 20 m.
//!
//! **Ours**: the grid's distances are taken to the port's own projection
//! ([`depth`]), no further than just inside its view distance: with that at
//! 300 m the far rows' scenery between 300 m and the row's own distance
//! has the glow over it, where the original's covers it.

use crate::regional_grid::{self, Grid};

/// The chunk and the type of record.
const CHUNK: u32 = 0x0003_4250;
const VERSION: u32 = 2;
const RECORD: usize = 100;
const HORIZON_FOG: u32 = 6;

/// The regional resource, its one field, and the distance its rows are
/// blended over (`0x41A00000`, pushed at `0x5DB992`).
pub const ZONE: &str = "Horizon Fog Visibility";
const ZONE_RADIUS: f64 = 20.0;

/// Vertices along each side.
pub const GRID: usize = 10;
/// The cells whose corners' alphas are not all 0: from this row up.
const FIRST_ROW: usize = 4;
/// What [`HorizonFog::vertices`] writes at most.
pub const MOST_VERTICES: usize = (GRID - 1 - FIRST_ROW) * (GRID - 1) * 6;

/// `0x7A3C58`: a step of the grid across the clip space.
const STEP: f32 = 0.222_222_22;
/// `0x7A3C5C`, `0x7843EC`: a row's depth.
const DEPTH: f32 = 0.999_499_98;
const DEPTH_ROW: f32 = 0.0001;
/// `0x784358`, `0x7A1E4C`, `0x7A3C60`: a row's alpha.
const ALPHA_ROW: f32 = 0.1;
const ALPHA_FROM: f32 = 0.4;
const ALPHA_SCALE: f32 = 425.0;
/// `0x784540`, `0x800E50`, `0x787AF0`: a source's weight by its pixels.
const REACH: f32 = 128.0;
const REACH_PIXEL: f32 = 0.45;
const REACH_SHARE: f32 = 1.0 / 128.0;
/// `0x784260`: a source's colour in the sum.
const SHARE: f32 = 0.5;
/// `0x800E4C`: the sum's scale, twice.
const GAIN: f32 = 1.8;

/// The original's own projection (`0x5CDA00`'s view 1), which its depths
/// are of.
const NEAR: f64 = 0.5;
const FAR: f64 = 15_000.0;
/// The share of the port's view distance the glow stays inside, so it is in
/// front of the sky and behind the last of the world (ours).
const INSIDE: f64 = 0.998;

/// One record of the list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    /// Red, green and blue, 0 to 255.
    pub colour: [f32; 3],
    pub position: [f32; 3],
    /// Nothing nearer than this, whole past the next.
    pub near: f32,
    pub far: f32,
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn f32_at(bytes: &[u8], at: usize) -> Option<f32> {
    u32_at(bytes, at).map(f32::from_bits)
}

/// One chunk's records of this list. Its header is aligned to 16 bytes on
/// the address it was loaded at, which the file does not say: it is found by
/// its version.
fn parse_chunk(payload: &[u8], out: &mut Vec<Source>) {
    let Some(head) = (0..16)
        .step_by(4)
        .find(|&pad| u32_at(payload, pad + 8) == Some(VERSION))
    else {
        return;
    };
    let count = u32_at(payload, head + 12).unwrap_or(0) as usize;
    let records = payload.get(head + 16..).unwrap_or(&[]);
    for record in records.chunks_exact(RECORD).take(count) {
        if u32_at(record, 8) != Some(HORIZON_FOG) {
            continue;
        }
        let float = |at: usize| f32_at(record, at).unwrap_or(0.0);
        out.push(Source {
            colour: [float(0x0C), float(0x10), float(0x14)],
            position: [float(0x20), float(0x24), float(0x28)],
            near: float(0x34),
            far: float(0x2C),
        });
    }
}

fn walk(bytes: &[u8], out: &mut Vec<Source>) {
    let mut at = 0usize;
    while let (Some(tag), Some(size)) = (u32_at(bytes, at), u32_at(bytes, at + 4)) {
        let Some(payload) = bytes.get(at + 8..at + 8 + size as usize) else {
            return;
        };
        if tag == CHUNK {
            parse_chunk(payload, out);
        } else if tag & 0x8000_0000 != 0 {
            walk(payload, out);
        }
        at += 8 + size as usize;
    }
}

/// The region bundle's sources, in the file's order.
pub fn read_sources(bundle: &[u8]) -> Vec<Source> {
    let mut out = Vec::new();
    walk(bundle, &mut out);
    out
}

/// A row's alpha, 0 to 255 (`0x5C75E1`).
pub fn alpha(row: usize) -> u8 {
    let share = f64::from(ALPHA_ROW) * row as f64;
    if share < f64::from(ALPHA_FROM) {
        0
    } else {
        ((share - f64::from(ALPHA_FROM)) * f64::from(ALPHA_SCALE)) as i32 as u8
    }
}

/// How far a row stands in the original's projection, metres.
pub fn distance(row: usize) -> f64 {
    let z = f64::from(DEPTH) - row as f64 * f64::from(DEPTH_ROW);
    FAR * NEAR / (FAR - z * (FAR - NEAR))
}

/// The row's clip depth in a projection from `near` to `far` metres whose
/// depth runs from -1 to 1: at its own distance, or just inside `far`.
pub fn depth(row: usize, near: f32, far: f32) -> f32 {
    let (near, far) = (f64::from(near), f64::from(far));
    let distance = distance(row).min(far * INSIDE);
    ((far + near) / (far - near) - 2.0 * far * near / ((far - near) * distance)) as f32
}

/// A source as the frame's camera has it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    colour: [f32; 3],
    /// Its place on the screen, whole pixels.
    pixel: [i32; 2],
    /// How far it has come in, 0 to 1.
    ramp: f32,
    distance: f32,
}

/// The weight of a source `dx`, `dy` pixels away; negative out of reach.
fn weight(dx: u32, dy: u32) -> f32 {
    let far = if dx > dy {
        dx.saturating_add(dy >> 2)
    } else {
        dy.saturating_add(dx >> 2)
    };
    (REACH - far as f32 * REACH_PIXEL) * REACH_SHARE
}

/// `0x5DBB00`: the colour at a pixel under the sources, nearest first.
fn colour(sources: &[Seen], pixel: [i32; 2], zone: f32) -> [u8; 3] {
    let mut sum = [0.0f32; 3];
    let mut taken = 0.0f32;
    for source in sources.iter().filter(|source| source.ramp > 0.0) {
        let weight = weight(
            pixel[0].abs_diff(source.pixel[0]),
            pixel[1].abs_diff(source.pixel[1]),
        );
        if weight < 0.0 {
            continue;
        }
        let left = 1.0 - taken;
        let weight = weight * source.ramp;
        if left >= 0.0 {
            for (sum, colour) in sum.iter_mut().zip(source.colour) {
                *sum += colour * SHARE * weight * left;
            }
        }
        taken += weight;
    }
    if taken > 0.0 {
        let gain = GAIN * zone * GAIN;
        sum = sum.map(|channel| (channel * gain).min(255.0));
    }
    sum.map(|channel| channel as u8)
}

/// One vertex, as the runtime's coloured vertices are laid out: the clip
/// space's place and `R | G << 8 | B << 16 | A << 24`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub colour: u32,
}

/// A region's glow and this frame's grid.
#[derive(Clone, Debug)]
pub struct HorizonFog {
    pub sources: Vec<Source>,
    zone: Option<Grid>,
    /// The zone's value and the place it was last asked for at
    /// (`0x5FA660`'s memory).
    held: Option<(f64, [f64; 2])>,
    /// This frame's sources, kept so a frame allocates nothing.
    seen: Vec<Seen>,
    colours: [[u8; 3]; GRID * GRID],
}

/// A region's without any: draws nothing.
impl Default for HorizonFog {
    fn default() -> Self {
        Self::new(&[])
    }
}

impl HorizonFog {
    pub fn new(bundle: &[u8]) -> Self {
        let sources = read_sources(bundle);
        let grids = regional_grid::parse_bundle(bundle);
        Self {
            seen: Vec::with_capacity(sources.len()),
            sources,
            zone: regional_grid::find(&grids, ZONE).cloned(),
            held: None,
            colours: [[0; 3]; GRID * GRID],
        }
    }

    /// Whether the region has the resource its glow is scaled by.
    pub fn has_zone(&self) -> bool {
        self.zone.is_some()
    }

    /// `0x5FA660` at the camera, the resource's one field; 1 without it.
    fn zone_at(&mut self, x: f32, y: f32) -> f32 {
        let Some(grid) = self.zone.as_ref() else {
            return 1.0;
        };
        let (x, y) = (f64::from(x), f64::from(y));
        let row = grid.row_at(x, y);
        let target = grid
            .rows
            .get(row)
            .and_then(|row| row.first())
            .copied()
            .unwrap_or(0.0);
        let value = match self.held {
            Some((was, [px, py])) => {
                let share = (((x - px).hypot(y - py) / ZONE_RADIUS).min(1.0)) as f32;
                f64::from(((1.0 - f64::from(share)) * was + f64::from(share) * target) as f32)
            }
            None => target,
        };
        self.held = Some((value, [x, y]));
        value as f32
    }

    /// The frame's glow for a camera at `eye` looking along `forward`, whose
    /// view and projection are `matrix` (column major, the clip's w the
    /// depth), on a screen of `screen` pixels; whether any of it shows.
    pub fn step(
        &mut self,
        eye: [f32; 3],
        forward: [f32; 3],
        matrix: &[f32; 16],
        screen: [f32; 2],
    ) -> bool {
        if self.sources.is_empty() {
            return false;
        }
        let zone = self.zone_at(eye[0], eye[1]);
        self.seen.clear();
        for source in &self.sources {
            let place = source.position;
            let away: [f32; 3] = std::array::from_fn(|axis| place[axis] - eye[axis]);
            let distance = away.iter().map(|a| a * a).sum::<f32>().sqrt();
            let facing: f32 = away.iter().zip(forward).map(|(a, f)| a * f).sum();
            let ramp = if facing <= 0.0 || distance < source.near {
                0.0
            } else if distance < source.far {
                (distance - source.near) / (source.far - source.near)
            } else {
                1.0
            };
            let clip = |row: usize| {
                matrix[row] * place[0]
                    + matrix[4 + row] * place[1]
                    + matrix[8 + row] * place[2]
                    + matrix[12 + row]
            };
            let w = clip(3);
            let pixel = if ramp > 0.0 && w != 0.0 {
                [
                    ((clip(0) / w + 1.0) * screen[0] * 0.5) as i32,
                    ((clip(1) / w - 1.0) * screen[1] * -0.5) as i32,
                ]
            } else {
                [0; 2]
            };
            // Nearest first, one as far as another after it.
            let at = self.seen.partition_point(|seen| seen.distance <= distance);
            self.seen.insert(
                at,
                Seen {
                    colour: source.colour,
                    pixel,
                    ramp,
                    distance,
                },
            );
        }
        // The grid's step in pixels, a whole division.
        let cell = screen.map(|side| (side as i32 / (GRID as i32 - 1)).max(1));
        let mut shows = false;
        for row in FIRST_ROW..GRID {
            for column in 0..GRID {
                let pixel = [column as i32 * cell[0], (GRID - 1 - row) as i32 * cell[1]];
                let colour = colour(&self.seen, pixel, zone);
                shows |= alpha(row) > 0 && colour != [0; 3];
                self.colours[row * GRID + column] = colour;
            }
        }
        shows
    }

    /// The frame's triangles into `out`, a projection from `near` to `far`
    /// metres; how many vertices, at most [`MOST_VERTICES`]. A cell with no
    /// colour at a corner that has any alpha is left out.
    pub fn vertices(&self, near: f32, far: f32, out: &mut [Vertex]) -> usize {
        let depths: [f32; GRID] = std::array::from_fn(|row| depth(row, near, far));
        let vertex = |row: usize, column: usize| {
            let [r, g, b] = self.colours[row * GRID + column].map(u32::from);
            Vertex {
                x: column as f32 * STEP - 1.0,
                y: row as f32 * STEP - 1.0,
                z: depths[row],
                colour: r | g << 8 | b << 16 | u32::from(alpha(row)) << 24,
            }
        };
        let mut count = 0usize;
        for row in FIRST_ROW..GRID - 1 {
            for column in 0..GRID - 1 {
                // `0x5BB750`'s two triangles.
                let corners = [
                    vertex(row, column),
                    vertex(row + 1, column),
                    vertex(row + 1, column + 1),
                    vertex(row, column + 1),
                ];
                if corners
                    .iter()
                    .all(|v| v.colour >> 24 == 0 || v.colour & 0x00FF_FFFF == 0)
                {
                    continue;
                }
                let Some(slot) = out.get_mut(count..count + 6) else {
                    return count;
                };
                let [a, b, c, d] = corners;
                slot.copy_from_slice(&[a, b, c, c, d, a]);
                count += 6;
            }
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regional_grid::test_support::game_file;

    const SCREEN: [f32; 2] = [960.0, 544.0];

    /// A level camera at `eye` looking along `forward` (level, unit), as
    /// `main.rs` builds its matrix: 63 degrees over the port's 300 m.
    fn view(eye: [f32; 3], forward: [f32; 3]) -> [f32; 16] {
        let right = [forward[1], -forward[0], 0.0];
        let up = [0.0, 0.0, 1.0];
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let f = 1.0 / (1.1024f32 * 0.5).tan();
        let aspect = SCREEN[0] / SCREEN[1];
        let (near, far) = (0.35f32, 300.0f32);
        let scale = (far + near) / (far - near);
        let offset = -2.0 * far * near / (far - near);
        let mut m = [0.0f32; 16];
        for axis in 0..3 {
            m[axis * 4] = right[axis] * f / aspect;
            m[axis * 4 + 1] = up[axis] * f;
            m[axis * 4 + 2] = forward[axis] * scale;
            m[axis * 4 + 3] = forward[axis];
        }
        m[12] = -dot(eye, right) * f / aspect;
        m[13] = -dot(eye, up) * f;
        m[14] = -dot(eye, forward) * scale + offset;
        m[15] = -dot(eye, forward);
        m
    }

    /// Bayview's and Region D's eight, the other regions' none.
    #[test]
    fn the_sources_are_the_bundles() {
        let read = |name: &str| game_file(&format!("nfsu2/TRACKS/{name}.BUN"));
        let Some(bayview) = read("L4RA") else {
            return;
        };
        let sources = read_sources(&bayview);
        assert_eq!(sources.len(), 8);
        let first = sources[0];
        assert_eq!(first.colour.map(f32::round), [93.0, 93.0, 128.0]);
        assert!((first.position[0] + 1949.0).abs() < 0.1, "{first:?}");
        assert_eq!([first.near, first.far], [300.0, 600.0]);
        for source in &sources {
            assert!(source.near > 0.0 && source.far == 2.0 * source.near);
            assert!(source.colour.iter().all(|c| (1.0..=255.0).contains(c)));
        }
        let fog = HorizonFog::new(&bayview);
        assert!(fog.has_zone(), "its visibility");
        for (region, count) in [("L4RD", 8), ("L4RB", 0), ("L4RC", 0), ("L4RF", 0)] {
            if let Some(bundle) = read(region) {
                assert_eq!(read_sources(&bundle).len(), count, "{region}");
            }
        }
    }

    /// The walk that allocates nothing finds the query's row, over Bayview's
    /// own resource and past its edges.
    #[test]
    fn the_zones_row_is_the_querys() {
        let Some(bayview) = game_file("nfsu2/TRACKS/L4RA.BUN") else {
            return;
        };
        let grids = regional_grid::parse_bundle(&bayview);
        let zone = regional_grid::find(&grids, ZONE).expect("the resource");
        assert_eq!(zone.field_types, [0]);
        let mut rows = std::collections::BTreeSet::new();
        for i in -30..=30 {
            for j in -30..=30 {
                let (x, y) = (f64::from(i) * 101.7, f64::from(j) * 97.3);
                assert_eq!(zone.row_at(x, y), zone.query(x, y).row, "{x} {y}");
                rows.insert(zone.row_at(x, y));
            }
        }
        assert!(rows.iter().all(|&row| row < zone.rows.len()));
        for row in &zone.rows {
            assert!((0.0..=1.0).contains(&row[0]), "{row:?}");
        }
    }

    /// The rows: nothing to the middle of the screen, then to 212 at the
    /// top; 349 m to 536 m away.
    #[test]
    fn the_rows_are_the_originals() {
        let alphas: Vec<u8> = (0..GRID).map(alpha).collect();
        assert_eq!(alphas, [0, 0, 0, 0, 0, 42, 85, 127, 170, 212]);
        let metres: Vec<f64> = (0..GRID).map(|row| distance(row).round()).collect();
        assert_eq!(metres[9], 349.0);
        assert_eq!(metres[4], 536.0);
        assert!(metres.windows(2).all(|pair| pair[0] > pair[1]));
    }

    /// The glow stands in front of the sky's plane, 0.999999 after the
    /// horizon's reset, and behind the world within a metre of the view
    /// distance, at every view distance the menu has; past the row's own
    /// distance it stays there.
    #[test]
    fn the_glow_is_between_the_world_and_the_sky() {
        let near = 0.35f32;
        let of = |distance: f64, far: f32| {
            let (n, f) = (f64::from(near), f64::from(far));
            ((f + n) / (f - n) - 2.0 * f * n / ((f - n) * distance)) as f32
        };
        for far in [150.0f32, 225.0, 300.0, 450.0] {
            for row in FIRST_ROW..GRID {
                let z = depth(row, near, far);
                assert!(z < 0.999_999, "{far} row {row}: {z}");
                let world = distance(row).min(f64::from(far) * INSIDE) - 1.0;
                assert!(z > of(world, far), "{far} row {row}: {z}");
            }
        }
        assert!(depth(9, near, 450.0) < depth(4, near, 450.0));
        assert_eq!(depth(9, near, 450.0), of(distance(9), 450.0));
    }

    /// `0x5DBB00` by hand: one source at the vertex, half in; a second
    /// behind it with what it left; out of reach nothing.
    #[test]
    fn a_vertexs_colour_is_the_sources_by_their_pixels() {
        let near = Seen {
            colour: [100.0, 50.0, 20.0],
            pixel: [300, 200],
            ramp: 0.5,
            distance: 400.0,
        };
        // 100 x 0.5 x 0.5 x 1.8 x 1.8, whose float is just under it: 80.99,
        // cut to a whole number.
        assert_eq!(colour(&[near], [300, 200], 1.0), [80, 40, 16]);
        assert_eq!(colour(&[near], [300, 200], 0.5), [40, 20, 8]);
        let far = Seen {
            colour: [0.0, 0.0, 200.0],
            ramp: 1.0,
            distance: 900.0,
            ..near
        };
        // The second's half: 200 x 0.5 x 1 x 0.5, on the first's 5.
        assert_eq!(colour(&[near, far], [300, 200], 1.0)[2], 178);
        // The octagon: 100 across and 40 down are 110, a weight of 0.6133.
        assert!((weight(100, 40) - (128.0 - 49.5) / 128.0).abs() < 1.0e-6);
        assert_eq!(weight(100, 40), weight(40, 100));
        // 284 pixels are the last with any.
        assert!(weight(284, 0) > 0.0 && weight(285, 0) < 0.0);
        assert_eq!(colour(&[near], [300 + 285, 200], 1.0), [0; 3]);
        assert_eq!(colour(&[], [300, 200], 1.0), [0; 3]);
        // Bright ones stop at white.
        let white = Seen {
            colour: [255.0; 3],
            ramp: 1.0,
            ..near
        };
        assert_eq!(colour(&[white], [300, 200], 1.0), [255; 3]);
    }

    /// Over Bayview's streets: a source ahead past its far distance lights
    /// the top of the screen round it, one behind does not; the triangles
    /// are the grid's, inside the clip space; nothing with no source.
    #[test]
    fn bayviews_glow_lies_over_the_sources_ahead() {
        let Some(bayview) = game_file("nfsu2/TRACKS/L4RA.BUN") else {
            return;
        };
        let mut fog = HorizonFog::new(&bayview);
        // 900 m south of the city core's warm one, looking north at it.
        let core = [-680.9f32, -220.8, 28.1];
        let eye = [core[0], core[1] - 900.0, 20.0];
        let north = [0.0f32, 1.0, 0.0];
        assert!(fog.step(eye, north, &view(eye, north), SCREEN));
        let middle = fog.colours[5 * GRID + 5];
        assert!(middle[0] > middle[2], "warm over the core: {middle:?}");
        let mut out = [Vertex::default(); MOST_VERTICES];
        let count = fog.vertices(0.35, 300.0, &mut out);
        assert!(count > 0 && count % 6 == 0, "{count}");
        for vertex in &out[..count] {
            assert!((-1.0..=1.000_01).contains(&vertex.x));
            assert!((-0.2..=1.000_01).contains(&vertex.y));
            assert!(vertex.z < 0.999_999);
        }
        // The matrix of the test looks where it says: right is right.
        let m = view(eye, north);
        let clip_x = m[0] * (eye[0] + 10.0) + m[4] * (eye[1] + 100.0) + m[12];
        assert!(clip_x > 0.0);
        // A region with none.
        let mut none = HorizonFog::default();
        assert!(!none.step(eye, north, &view(eye, north), SCREEN));
        assert_eq!(none.vertices(0.35, 300.0, &mut out), 0);
    }

    /// Standing still the zone holds; moving on it comes in over 20 m.
    #[test]
    fn the_zone_comes_in_over_twenty_metres() {
        let grid = Grid {
            hash: 0,
            bounds: [0.0, 0.0, 200.0, 200.0],
            stride: 4,
            field_types: vec![0],
            field_offsets: vec![0],
            rows: vec![vec![0.0], vec![1.0]],
            nodes: vec![[1, 1, 2, 2], [0, 0, 0, 0], [0, 1, 0, 0]],
        };
        let mut fog = HorizonFog {
            zone: Some(grid),
            ..Default::default()
        };
        assert_eq!(fog.zone_at(99.0, 50.0), 0.0);
        assert_eq!(fog.zone_at(104.0, 50.0), 0.25);
        assert_eq!(fog.zone_at(104.0, 50.0), 0.25);
        assert_eq!(fog.zone_at(150.0, 50.0), 1.0);
        fog.zone = None;
        assert_eq!(fog.zone_at(0.0, 0.0), 1.0);
    }
}
