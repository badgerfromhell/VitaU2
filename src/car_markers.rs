//! The attachment markers a car's geometry carries: chunk `0x0013401A`.
//!
//! This is where a fitted part is seated, and it was called "transform
//! matrices" in the file notes for long enough that three investigations
//! looked past it. Inside every `0x80134010` solid, after the `0x00134011`
//! header, some solids carry a `0x0013401A` chunk of **80-byte records**:
//!
//! | offset | field |
//! |---|---|
//! | `+0` | `bStringHash` of the marker's name |
//! | `+4` | 12 bytes, zero |
//! | `+16` | a 4x4 `f32` matrix, row-major, translation in the last row |
//!
//! The chunk payload is padded to 16 bytes, so a record table may start 8
//! bytes in, behind `0x11111111` filler. The retail lookup, `0x488FA0` in
//! the 1.2 build, walks exactly this: a list at a 0x14-dword stride, comparing
//! the first dword to a name hash.
//!
//! The names are the game's own: `LEFT_EXHAUST` and `RIGHT_EXHAUST` on every
//! rear bumper, `SPOILER` and `ROOF_SCOOP` on the base, `REAR_LICENSE_PLATE`,
//! `LEFT_HEADLIGHT`, `RIGHT_HEADLIGHT`, `LEFT_BRAKELIGHT`, `CENTRE_BRAKELIGHT`,
//! `RIGHT_BRAKELIGHT`, `MARKER_BRAKE` on the wheel, `NOS_PURGE_LEFT`, the
//! `CABIN_NEON_START_n` pairs, `MARKER_AUDIO_COMP_n`. The 240SX's stock rear
//! bumper puts `LEFT_EXHAUST` at `[-1.935, 0.473, 0.096]`: behind the rear
//! axle, on the car's left, at pipe height.
//!
//! # What the matrix means
//!
//! The translation is the seat. The rotation is **not** applied to the part's
//! vertices: an exhaust is modelled with its tip at the origin and its body
//! along +x, and the marker's third row is `(-1, 0, 0)`, so rotating the mesh
//! by it would stand the pipe on end. Read as a frame it makes sense - the
//! third row points out of the pipe, rearward, which is where the smoke goes
//! - and that is the reading this module records. A right-hand marker on a
//! dual-exit car (`TT`, `3000GT`, `RX8`) has its second row negated: a
//! reflection, which mirrors a side-modelled tip across the centreline.
//!
//! Every claim here is pinned by a test against the shipping geometry.

/// The marker chunk, inside a solid.
pub const CHUNK_MARKERS: u32 = 0x0013_401A;
/// The solid header, which names the solid the markers belong to.
pub const CHUNK_SOLID_HEADER: u32 = 0x0013_4011;
/// Bytes per marker.
pub const MARKER_SIZE: usize = 80;
/// Where the full name's hash sits in the solid header.
const HEADER_HASH_AT: usize = 0x10;
/// Where the name sits in the solid header, and how long it can be.
const HEADER_NAME_AT: usize = 0xA4;
const HEADER_NAME_LEN: usize = 0x1C;
/// Guards a corrupt file from consuming the heap.
const MAX_MARKERS: usize = 65_536;

/// Row-major, translation in the last row: `v' = v * M`.
pub type Matrix = [[f32; 4]; 4];

/// The marker names this runtime asks for.
pub mod name {
    pub const LEFT_EXHAUST: &str = "LEFT_EXHAUST";
    pub const RIGHT_EXHAUST: &str = "RIGHT_EXHAUST";
    pub const SPOILER: &str = "SPOILER";
    pub const ROOF_SCOOP: &str = "ROOF_SCOOP";
    pub const REAR_LICENSE_PLATE: &str = "REAR_LICENSE_PLATE";
    pub const LEFT_HEADLIGHT: &str = "LEFT_HEADLIGHT";
    pub const RIGHT_HEADLIGHT: &str = "RIGHT_HEADLIGHT";
    pub const LEFT_BRAKELIGHT: &str = "LEFT_BRAKELIGHT";
    pub const CENTRE_BRAKELIGHT: &str = "CENTRE_BRAKELIGHT";
    pub const RIGHT_BRAKELIGHT: &str = "RIGHT_BRAKELIGHT";
    pub const MARKER_BRAKE: &str = "MARKER_BRAKE";
    pub const MIRROR_BODY_LEFT: &str = "MIRROR_BODY_LEFT";
    pub const MIRROR_BODY_RIGHT: &str = "MIRROR_BODY_RIGHT";
    pub const NOS_PURGE_LEFT: &str = "NOS_PURGE_LEFT";
    pub const NOS_PURGE_RIGHT: &str = "NOS_PURGE_RIGHT";
}

/// The six markers the render build gathers as exhausts (`0x638190`, its
/// compares at `0x639730` to `0x639828`, each sending the marker to the list
/// at `+0x598`): a pipe and a flame at every one of them on a shown part.
pub const EXHAUSTS: [&str; 6] = [
    name::LEFT_EXHAUST,
    name::RIGHT_EXHAUST,
    "EXHAUST",
    "EXHAUST_LEFT",
    "CENTRE_EXHAUST",
    "EXHAUST_RIGHT",
];

/// One marker: which solid it is on, what it is called, and where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    /// The solid's name as its header spells it, `240SX_KIT00_REAR_BUMPER_A`,
    /// clipped to 27 characters: a long name's levels of detail all read
    /// `MUSTANGGT_KIT00_REAR_BUMPER`.
    pub solid: String,
    /// `bStringHash` of the solid's full name, out of its header (`+0x10`):
    /// what tells those levels of detail apart, and what the original looks
    /// a part's model up by.
    pub solid_hash: u32,
    /// `bStringHash` of the marker's name.
    pub hash: u32,
    pub matrix: Matrix,
}

impl Marker {
    /// The seat, in car space.
    pub fn position(&self) -> [f32; 3] {
        [self.matrix[3][0], self.matrix[3][1], self.matrix[3][2]]
    }

    /// The frame's third axis: for an exhaust, the direction out of the pipe.
    pub fn exit_direction(&self) -> [f32; 3] {
        [self.matrix[2][0], self.matrix[2][1], self.matrix[2][2]]
    }

    /// A reflection: the part is a side-modelled one placed on the other side.
    pub fn mirrored(&self) -> bool {
        det3(&self.matrix) < 0.0
    }
}

/// One exhaust tip's seat: an exhaust marker on a shown part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExhaustSeat {
    /// The tip's frame, `v' = v * frame`: see [`exhaust_frame`].
    pub frame: Matrix,
    /// Whether the frame reflects: a tip modelled for one side placed on the
    /// other, whose triangles are wound back.
    pub mirrored: bool,
    /// The marker's name hash, one of [`EXHAUSTS`].
    pub marker: u32,
}

impl ExhaustSeat {
    /// Where the tip's mouth sits, in car space.
    pub fn translation(&self) -> [f32; 3] {
        [self.frame[3][0], self.frame[3][1], self.frame[3][2]]
    }

    /// A point of the tip placed at the seat.
    pub fn place(&self, point: [f32; 3]) -> [f32; 3] {
        transform(&self.frame, point)
    }
}

/// Determinant of the upper-left 3x3.
pub fn det3(m: &Matrix) -> f32 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// EA's `bStringHash`, the function every marker name is keyed by.
pub fn marker_hash(name: &str) -> u32 {
    let mut hash: u32 = 0xFFFF_FFFF;
    for byte in name.as_bytes() {
        hash = hash.wrapping_mul(33).wrapping_add(*byte as u32);
    }
    hash
}

fn le_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *bytes.get(at)?,
        *bytes.get(at + 1)?,
        *bytes.get(at + 2)?,
        *bytes.get(at + 3)?,
    ]))
}

fn le_f32(bytes: &[u8], at: usize) -> Option<f32> {
    le_u32(bytes, at).map(f32::from_bits)
}

/// Every marker in a `GEOMETRY.BIN`, in file order, each tagged with the
/// solid whose header preceded it.
pub fn parse_markers(geometry: &[u8]) -> Vec<Marker> {
    let mut out = Vec::new();
    let mut solid = (String::new(), 0);
    walk(geometry, 0, geometry.len(), 0, &mut solid, &mut out);
    out
}

fn walk(
    bytes: &[u8],
    start: usize,
    end: usize,
    depth: u32,
    solid: &mut (String, u32),
    out: &mut Vec<Marker>,
) {
    if depth > 6 {
        return;
    }
    let mut at = start;
    while at + 8 <= end {
        let (Some(id), Some(size)) = (le_u32(bytes, at), le_u32(bytes, at + 4)) else {
            return;
        };
        let size = size as usize;
        let payload = at + 8;
        if payload + size > end {
            return;
        }
        match id {
            CHUNK_SOLID_HEADER => {
                if let Some(raw) =
                    bytes.get(payload + HEADER_NAME_AT..payload + HEADER_NAME_AT + HEADER_NAME_LEN)
                {
                    let len = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
                    solid.0 = String::from_utf8_lossy(&raw[..len]).into_owned();
                    solid.1 = le_u32(bytes, payload + HEADER_HASH_AT).unwrap_or(0);
                }
            }
            CHUNK_MARKERS => {
                // The records are 16-byte aligned in the file, so the payload
                // may open with 8 bytes of filler before the first one.
                let prefix = size % MARKER_SIZE;
                let mut record = payload + prefix;
                while record + MARKER_SIZE <= payload + size && out.len() < MAX_MARKERS {
                    let Some(hash) = le_u32(bytes, record) else {
                        return;
                    };
                    let mut matrix = [[0.0f32; 4]; 4];
                    for (row, values) in matrix.iter_mut().enumerate() {
                        for (column, value) in values.iter_mut().enumerate() {
                            let Some(f) = le_f32(bytes, record + 16 + (row * 4 + column) * 4)
                            else {
                                return;
                            };
                            *value = f;
                        }
                    }
                    out.push(Marker {
                        solid: solid.0.clone(),
                        solid_hash: solid.1,
                        hash,
                        matrix,
                    });
                    record += MARKER_SIZE;
                }
            }
            _ => {}
        }
        if id & 0x8000_0000 != 0 && size != 0 {
            walk(bytes, payload, payload + size, depth + 1, solid, out);
        }
        at = payload + size;
    }
}

/// One solid's header: `bStringHash` of its **full** name, and the name as
/// the header keeps it, clipped to 27 characters. The clip loses the level of
/// detail and, on a long car name, the side: `LANCEREVO8_KIT00_HEADLIGHT_LEFT_A`
/// and its right twin both read `LANCEREVO8_KIT00_HEADLIGHT_`. The hash tells
/// them apart, and it is what the original looks a part up by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolidHeader {
    pub hash: u32,
    pub name: String,
}

/// Every solid header in a `GEOMETRY.BIN`, in file order.
pub fn solid_headers(geometry: &[u8]) -> Vec<SolidHeader> {
    let mut out = Vec::new();
    walk_headers(geometry, 0, geometry.len(), 0, &mut out);
    out
}

fn walk_headers(bytes: &[u8], start: usize, end: usize, depth: u32, out: &mut Vec<SolidHeader>) {
    if depth > 6 {
        return;
    }
    let mut at = start;
    while at + 8 <= end {
        let (Some(id), Some(size)) = (le_u32(bytes, at), le_u32(bytes, at + 4)) else {
            return;
        };
        let size = size as usize;
        let payload = at + 8;
        if payload + size > end {
            return;
        }
        if id == CHUNK_SOLID_HEADER {
            let raw =
                bytes.get(payload + HEADER_NAME_AT..payload + HEADER_NAME_AT + HEADER_NAME_LEN);
            if let (Some(hash), Some(raw)) = (le_u32(bytes, payload + HEADER_HASH_AT), raw) {
                let len = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
                out.push(SolidHeader {
                    hash,
                    name: String::from_utf8_lossy(&raw[..len]).into_owned(),
                });
            }
        }
        if id & 0x8000_0000 != 0 && size != 0 {
            walk_headers(bytes, payload, payload + size, depth + 1, out);
        }
        at = payload + size;
    }
}

/// The components a car's solids are named for, `<CAR>_<KIT>_<COMPONENT>_A`,
/// down to `_D`: every one the 29 player cars' geometry holds but the decal
/// layouts'.
const COMPONENTS: [&str; 33] = [
    "BODY",
    "BRAKELIGHT",
    "BRAKELIGHT_TRUNK",
    "DOOR_LEFT",
    "DOOR_PANEL_LEFT",
    "DOOR_PANEL_RIGHT",
    "DOOR_RIGHT",
    "DOOR_SILL_LEFT",
    "DOOR_SILL_RIGHT",
    "ENGINE",
    "ENGINE_UNLIT",
    "EXHAUST",
    "FRONT_BRAKE",
    "FRONT_BUMPER",
    "FRONT_WHEEL",
    "FULLROOF",
    "HEADLIGHT_LEFT",
    "HEADLIGHT_RIGHT",
    "HOOD",
    "HOOD_LEFT",
    "HOOD_RIGHT",
    "HOOD_UNDER",
    "HOOD_UNDER_LEFT",
    "HOOD_UNDER_RIGHT",
    "LEFT_SIDE_MIRROR",
    "REAR_BRAKE",
    "REAR_BUMPER",
    "RIGHT_SIDE_MIRROR",
    "SPOILER_SIDE",
    "TRUNK",
    "TRUNK_AUDIO",
    "TRUNK_AUDIO_UNLIT",
    "TRUNK_UNDER",
];

/// The whole name of a car's solid whose header keeps it clipped to 27
/// letters: `LANCEREVO8_KIT00_TRUNK_AUDI` is `..._TRUNK_AUDIO_A`. The one of
/// [`COMPONENTS`] the clipped name starts whose name has the header's hash,
/// which is of the whole name; `None` for a name that is whole already, or
/// that no component finishes.
pub fn full_name(clipped: &str, hash: u32) -> Option<String> {
    if clipped.len() < HEADER_NAME_LEN - 1 || marker_hash(clipped) == hash {
        return None;
    }
    let seps = clipped.match_indices('_').map(|(at, _)| at + 1);
    for start in seps {
        let tail = &clipped[start..];
        for component in COMPONENTS {
            for level in ["_A", "_B", "_C", "_D"] {
                // The clipped tail is all of the component, or its start.
                let whole = component.bytes().chain(level.bytes());
                if tail.len() > component.len() + level.len()
                    || !tail.bytes().eq(whole.take(tail.len()))
                {
                    continue;
                }
                let name = format!("{}{component}{level}", &clipped[..start]);
                if marker_hash(&name) == hash {
                    return Some(name);
                }
            }
        }
    }
    None
}

/// A solid's material runs (`0x00134B02`): the trailing `n x 60` bytes of
/// the chunk, one entry a run in the order `gizmo_nfs` reads them.
pub const CHUNK_MATERIAL_RUNS: u32 = 0x0013_4B02;
const RUN_ENTRY: usize = 60;
/// Where a run's flags sit in its entry: the last dword. `0x100` binds the
/// environment map, `0x8000` marks a blended run (item 40's reading).
const RUN_FLAGS_AT: usize = 56;
/// The flag that binds the environment map to a run (item 14).
pub const RUN_ENVMAP: u32 = 0x100;

/// Every solid's run flags in a `GEOMETRY.BIN`, by the solid's header, whose
/// hash tells a clipped name's levels apart, each run's in file
/// order (item 14: which runs take the car's environment term). The solids
/// come in file order, as `gizmo_nfs::parse_geometry`'s parts do.
pub fn run_flags(geometry: &[u8]) -> Vec<(SolidHeader, Vec<u32>)> {
    let mut out = Vec::new();
    walk_runs(geometry, 0, geometry.len(), 0, &mut None, &mut out);
    out
}

fn walk_runs(
    bytes: &[u8],
    start: usize,
    end: usize,
    depth: u32,
    solid: &mut Option<SolidHeader>,
    out: &mut Vec<(SolidHeader, Vec<u32>)>,
) {
    if depth > 6 {
        return;
    }
    let mut at = start;
    while at + 8 <= end {
        let (Some(id), Some(size)) = (le_u32(bytes, at), le_u32(bytes, at + 4)) else {
            return;
        };
        let size = size as usize;
        let payload = at + 8;
        if payload + size > end {
            return;
        }
        if id == CHUNK_SOLID_HEADER {
            *solid = bytes
                .get(payload + HEADER_NAME_AT..payload + HEADER_NAME_AT + HEADER_NAME_LEN)
                .map(|raw| {
                    let len = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
                    SolidHeader {
                        hash: le_u32(bytes, payload + HEADER_HASH_AT).unwrap_or(0),
                        name: String::from_utf8_lossy(&raw[..len]).into_owned(),
                    }
                });
        } else if id == CHUNK_MATERIAL_RUNS {
            if let Some(header) = solid.clone() {
                let count = size / RUN_ENTRY;
                let first = payload + size - count * RUN_ENTRY;
                let flags = (0..count)
                    .filter_map(|run| le_u32(bytes, first + run * RUN_ENTRY + RUN_FLAGS_AT))
                    .collect();
                out.push((header, flags));
            }
        }
        if id & 0x8000_0000 != 0 && size != 0 {
            walk_runs(bytes, payload, payload + size, depth + 1, solid, out);
        }
        at = payload + size;
    }
}

/// The marker called `name` on the car's base (`<CAR>_BASE_A`), where the
/// shared parts sit (`0x634800`): the spoiler, the roof scoop, the mirrors.
pub fn on_base<'a>(markers: &'a [Marker], name: &str) -> Option<&'a Marker> {
    let hash = marker_hash(name);
    markers
        .iter()
        .find(|marker| marker.hash == hash && marker.solid.to_ascii_uppercase().contains("_BASE"))
}

/// A point placed by a marker's whole frame, `v' = v * M`.
pub fn place(marker: &Marker, point: [f32; 3]) -> [f32; 3] {
    transform(&marker.matrix, point)
}

/// A point through a row-major affine matrix, `v' = v * M`.
pub fn transform(m: &Matrix, point: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|axis| {
        point[0] * m[0][axis] + point[1] * m[1][axis] + point[2] * m[2][axis] + m[3][axis]
    })
}

/// The frame the car's draw puts an exhaust tip in at an exhaust marker
/// (`0x620AE0`, `0x6244E7` to `0x62497E`): the identity turned a quarter
/// about y (`0x5BADA0` with `0x4000`, rows `(c, 0, -s)`, `(0, 1, 0)`,
/// `(s, 0, c)`), times the marker's matrix. A tip is modelled with its mouth
/// at the origin and its body along +x; the turn takes +x to -z, and the
/// marker's third row, the way out of the pipe, rearward, takes it back to
/// +x. On most shipped markers the product is `diag(1, +-1, 1)` and the
/// marker's seat: the tip as modelled, moved there, reflected across the
/// centreline on a reflecting marker. The rest angle their tip a few degrees,
/// splayed out by up to 20 about z or tipped by 3 about y (the 240SX's
/// `KIT13` bumper 10 out), which only the whole frame keeps.
pub fn exhaust_frame(marker: &Marker) -> Matrix {
    let m = &marker.matrix;
    let row = |r: usize, sign: f32| [m[r][0] * sign, m[r][1] * sign, m[r][2] * sign, 0.0];
    [row(2, -1.0), row(1, 1.0), row(0, 1.0), m[3]]
}

/// The marker called `name` on the solid called `solid`, if there is one.
/// `solid` is the full name; a header keeps it clipped to 27 characters, so
/// both are compared clipped.
pub fn find<'a>(markers: &'a [Marker], solid: &str, name: &str) -> Option<&'a Marker> {
    let hash = marker_hash(name);
    fn clip(name: &str) -> &str {
        name.get(..HEADER_NAME_LEN - 1).unwrap_or(name)
    }
    markers
        .iter()
        .find(|marker| marker.hash == hash && clip(&marker.solid).eq_ignore_ascii_case(clip(solid)))
}

/// Every exhaust tip's seat on the shown parts (`0x638190`): each marker
/// named in [`EXHAUSTS`] on a solid `shown` takes, by the solid's full-name
/// hash, in file order. The original gathers them from the top level of
/// detail of each shown slot's first model, and the caller's `shown` says
/// which those are. A marker repeated at one place, which two shown solids
/// could carry, seats one pipe (ours: the original would draw it twice, to
/// the same pixels).
pub fn exhaust_seats(markers: &[Marker], shown: impl Fn(u32) -> bool) -> Vec<ExhaustSeat> {
    let hashes = EXHAUSTS.map(marker_hash);
    let mut seats = Vec::<ExhaustSeat>::new();
    for marker in markers {
        if !hashes.contains(&marker.hash) || !shown(marker.solid_hash) {
            continue;
        }
        let at = marker.position();
        if seats.iter().any(|seat| {
            let seen = seat.translation();
            (0..3).all(|axis| (seen[axis] - at[axis]).abs() < 1e-3)
        }) {
            continue;
        }
        seats.push(ExhaustSeat {
            frame: exhaust_frame(marker),
            mirrored: marker.mirrored(),
            marker: marker.hash,
        });
    }
    seats
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn geometry(car: &str) -> Option<Vec<u8>> {
        fs::read(format!("../nfsu2/CARS/{car}/GEOMETRY.BIN")).ok()
    }

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 0.002)
    }

    /// The pipes the stock rear bumper seats, `<CAR>_KIT00_REAR_BUMPER_A`.
    fn stock_seats(markers: &[Marker], car: &str) -> Vec<ExhaustSeat> {
        let bumper = marker_hash(&format!("{car}_KIT00_REAR_BUMPER_A"));
        exhaust_seats(markers, |solid| solid == bumper)
    }

    /// Every header's hash is its full name's: where the name fits in 27
    /// characters, the hash of the name as kept.
    #[test]
    fn a_header_carries_its_full_names_hash() {
        let Some(bytes) = geometry("240SX") else {
            return;
        };
        let headers = solid_headers(&bytes);
        assert_eq!(headers.len(), 609);
        assert!(headers
            .iter()
            .filter(|h| h.name.len() < 27)
            .all(|h| h.hash == marker_hash(&h.name)));
        let Some(bytes) = geometry("LANCEREVO8") else {
            return;
        };
        let headers = solid_headers(&bytes);
        let left = marker_hash("LANCEREVO8_KIT00_HEADLIGHT_LEFT_A");
        let right = marker_hash("LANCEREVO8_KIT00_HEADLIGHT_RIGHT_A");
        let clipped: Vec<_> = headers
            .iter()
            .filter(|h| h.hash == left || h.hash == right)
            .collect();
        assert_eq!(clipped.len(), 2);
        assert!(clipped.iter().all(|h| h.name.len() == 27));
    }

    /// The long-named cars find their stock exhaust seat through the clipped
    /// names of their rear bumpers.
    #[test]
    fn long_named_cars_find_their_exhaust_seat() {
        for car in [
            "MUSTANGGT",
            "NAVIGATOR",
            "LANCEREVO8",
            "IMPREZAWRX",
            "ESCALADE",
        ] {
            let Some(bytes) = geometry(car) else {
                return;
            };
            assert!(
                !stock_seats(&parse_markers(&bytes), car).is_empty(),
                "{car}"
            );
        }
    }

    /// The names hash to the values the retail code compares against.
    #[test]
    fn the_names_hash_as_the_executable_expects() {
        assert_eq!(marker_hash(name::LEFT_EXHAUST), 0xBCF8_A18B);
        assert_eq!(marker_hash(name::RIGHT_EXHAUST), 0xBD7C_F15E);
        assert_eq!(marker_hash(name::SPOILER), 0xC93B_73FD);
        assert_eq!(marker_hash(name::ROOF_SCOOP), 0x90C8_1258);
        assert_eq!(marker_hash(name::REAR_LICENSE_PLATE), 0xC805_F7E0);
        assert_eq!(marker_hash(name::MARKER_BRAKE), 0xEA8D_FB05);
    }

    /// The six exhaust markers hash to the values `0x638190` compares.
    #[test]
    fn the_exhaust_names_hash_as_the_render_build_compares() {
        assert_eq!(
            EXHAUSTS.map(marker_hash),
            [
                0xBCF8_A18B,
                0xBD7C_F15E,
                0xA5B2_8001,
                0xA279_9C2B,
                0xDF06_6A41,
                0xF21B_E91E
            ]
        );
    }

    /// Every shipped car's exhaust markers give a rigid tip frame, reflected
    /// exactly where the marker reflects: mostly `diag(1, +-1, 1)`, the
    /// tip as modelled; some kits angle it, the 240SX's `KIT08` 5 degrees
    /// about z.
    #[test]
    fn every_exhaust_frame_is_the_tip_as_modelled() {
        let Ok(cars) = fs::read_dir("../nfsu2/CARS") else {
            return;
        };
        let hashes = EXHAUSTS.map(marker_hash);
        let (mut seen, mut angled) = (0, 0);
        for car in cars.flatten() {
            let Ok(bytes) = fs::read(car.path().join("GEOMETRY.BIN")) else {
                continue;
            };
            for marker in parse_markers(&bytes) {
                if !hashes.contains(&marker.hash) {
                    continue;
                }
                seen += 1;
                let frame = exhaust_frame(&marker);
                let dot =
                    |a: usize, b: usize| (0..3).map(|i| frame[a][i] * frame[b][i]).sum::<f32>();
                for a in 0..3 {
                    for b in 0..3 {
                        let want = if a == b { 1.0 } else { 0.0 };
                        assert!(
                            (dot(a, b) - want).abs() < 0.01,
                            "{} {:08X}: {frame:?}",
                            marker.solid,
                            marker.hash
                        );
                    }
                }
                assert_eq!(det3(&frame) < 0.0, marker.mirrored(), "{}", marker.solid);
                let side = if marker.mirrored() { -1.0 } else { 1.0 };
                if (frame[0][0] - 1.0).abs() > 0.01 || (frame[1][1] - side).abs() > 0.01 {
                    angled += 1;
                }
            }
        }
        if seen > 0 {
            // The 240SX's KIT08 among them.
            assert!(angled > 0 && angled < seen / 4, "{angled} of {seen}");
        }
    }

    /// The stock exhaust's seat, on the stock rear bumper, on the left.
    #[test]
    fn the_240sx_exhaust_is_seated_by_its_bumper() {
        let Some(bytes) = geometry("240SX") else {
            return;
        };
        let markers = parse_markers(&bytes);
        assert_eq!(markers.len(), 1_035, "the 240SX carries this many markers");
        let seats = stock_seats(&markers, "240SX");
        assert_eq!(seats.len(), 1, "{seats:?}");
        let seat = seats[0];
        assert_eq!(seat.marker, marker_hash(name::LEFT_EXHAUST));
        assert!(!seat.mirrored);
        assert!(
            close(seat.translation(), [-1.935, 0.473, 0.096]),
            "{seat:?}"
        );
        // Behind the rear axle at x = -1.049, on the car's left (+y).
        assert!(seat.translation()[0] < -1.049);
        assert!(seat.translation()[1] > 0.0);
        // The frame points out of the pipe, rearward: this is why the
        // rotation is a direction and not something to apply to the mesh.
        let marker = find(&markers, "240SX_KIT00_REAR_BUMPER_A", name::LEFT_EXHAUST).unwrap();
        assert!(close(marker.exit_direction(), [-1.0, 0.0, 0.0]));
        // Every kit bumper carries its own seat; there is no bumper without
        // one. The 240SX ships 26 rear bumpers (the catalogue's 31 is the
        // roster-wide count): 21 exit on the left, 5 on the right, none both.
        let left = marker_hash(name::LEFT_EXHAUST);
        let right = marker_hash(name::RIGHT_EXHAUST);
        let mut bumpers = std::collections::BTreeMap::<&str, (bool, bool)>::new();
        for m in &markers {
            if m.solid.contains("_REAR_BUMPER_A") {
                let entry = bumpers.entry(m.solid.as_str()).or_default();
                entry.0 |= m.hash == left;
                entry.1 |= m.hash == right;
            }
        }
        assert_eq!(bumpers.len(), 26, "one rear bumper per shipped kit");
        assert!(
            bumpers.values().all(|(l, r)| *l != *r),
            "a bumper without exactly one exhaust seat: {bumpers:?}"
        );
        assert_eq!(bumpers.values().filter(|(l, _)| *l).count(), 21);
    }

    /// The spoiler marker is where the stock spoiler's own transform puts it,
    /// which ties the marker table to a placement the file already makes.
    #[test]
    fn the_spoiler_marker_matches_the_spoiler_transform() {
        let Some(bytes) = geometry("240SX") else {
            return;
        };
        let markers = parse_markers(&bytes);
        let spoiler = find(&markers, "240SX_BASE_A", name::SPOILER).expect("SPOILER on the base");
        assert!(
            close(spoiler.position(), [-1.852, 0.0, 0.717]),
            "{:?}",
            spoiler.position()
        );
        let parts = gizmo_nfs::parse_geometry(&bytes).expect("geometry");
        let solid = parts
            .iter()
            .find(|p| p.name == "240SX_KIT00_SPOILER_A")
            .expect("stock spoiler");
        let placed = [
            solid.transform[3][0],
            solid.transform[3][1],
            solid.transform[3][2],
        ];
        assert!(close(placed, spoiler.position()), "{placed:?}");
        // And the brake disc marker sits on the wheel, off its centre.
        let brake = find(&markers, "240SX_KIT00_FRONT_WHEEL_A", name::MARKER_BRAKE).expect("brake");
        assert!(
            close(brake.position(), [0.0, 0.093, 0.0]),
            "{:?}",
            brake.position()
        );
    }

    /// A dual-exit car has both seats, and the second is the reflection.
    #[test]
    fn a_dual_exit_car_mirrors_one_side() {
        let Some(bytes) = geometry("TT") else {
            return;
        };
        let markers = parse_markers(&bytes);
        let left = find(&markers, "TT_KIT00_REAR_BUMPER_A", name::LEFT_EXHAUST).expect("left");
        let right = find(&markers, "TT_KIT00_REAR_BUMPER_A", name::RIGHT_EXHAUST).expect("right");
        assert!(close(left.position(), [-2.026, 0.298, 0.057]));
        assert!(close(right.position(), [-2.026, -0.298, 0.057]));
        assert!(!left.mirrored());
        assert!(right.mirrored());
        // Both are pipes, the right one the left's reflection.
        let seats = stock_seats(&markers, "TT");
        assert_eq!(seats.len(), 2, "{seats:?}");
        assert!(!seats[0].mirrored && seats[1].mirrored);
        let tip = [0.1, 0.05, 0.02];
        let (left, right) = (seats[0].place(tip), seats[1].place(tip));
        assert!(
            close(left, [-2.026 + 0.1, 0.298 + 0.05, 0.057 + 0.02]),
            "{left:?}"
        );
        assert!(
            close(right, [-2.026 + 0.1, -0.298 - 0.05, 0.057 + 0.02]),
            "{right:?}"
        );
    }

    /// A car that exits on the right seats through `RIGHT_EXHAUST`, and the
    /// runtime does not invent a left one.
    #[test]
    fn a_right_exit_car_uses_the_right_marker() {
        let Some(bytes) = geometry("CELICA") else {
            return;
        };
        let markers = parse_markers(&bytes);
        let seats = stock_seats(&markers, "CELICA");
        assert_eq!(seats.len(), 1, "{seats:?}");
        assert_eq!(seats[0].marker, marker_hash(name::RIGHT_EXHAUST));
        assert!(seats[0].translation()[1] < 0.0);
        assert!(find(&markers, "CELICA_KIT00_REAR_BUMPER_A", name::LEFT_EXHAUST).is_none());
    }

    /// The record table is padded to 16 bytes, so a chunk may open with eight
    /// bytes of `0x11` filler; the records are still 80 bytes from there.
    #[test]
    fn the_filler_prefix_is_skipped() {
        let Some(bytes) = geometry("240SX") else {
            return;
        };
        let markers = parse_markers(&bytes);
        // No marker hash is the filler, and none is a small float: a
        // misaligned read produces exactly those.
        for marker in &markers {
            assert_ne!(
                marker.hash, 0x1111_1111,
                "filler read as a marker on {}",
                marker.solid
            );
            assert_ne!(marker.hash, 0, "zero read as a marker on {}", marker.solid);
            // The last column of the rotation rows is zero and the matrix
            // ends in one, as an affine matrix must.
            assert_eq!(marker.matrix[0][3], 0.0);
            assert_eq!(marker.matrix[1][3], 0.0);
            assert_eq!(marker.matrix[2][3], 0.0);
            assert_eq!(
                marker.matrix[3][3], 1.0,
                "{}: {:?}",
                marker.solid, marker.matrix
            );
        }
    }

    /// Item 14: every solid's run flags, in the order `gizmo_nfs` reads the
    /// parts, and the environment's flag on the 240SX's base, whose body
    /// paint takes it.
    #[test]
    fn the_runs_say_which_take_the_environment() {
        let Ok(bytes) = std::fs::read("../nfsu2/CARS/240SX/GEOMETRY.BIN") else {
            return;
        };
        let flags = run_flags(&bytes);
        let parts = gizmo_nfs::parse_geometry(&bytes).expect("parts");
        assert_eq!(flags.len(), parts.len());
        for (part, (header, runs)) in parts.iter().zip(&flags) {
            assert_eq!(part.name, header.name);
            assert_eq!(part.materials.len(), runs.len(), "{}", header.name);
        }
        let (_, base) = &flags[0];
        assert_eq!(flags[0].0.name, "240SX_BASE_A");
        assert!(base.iter().any(|run| run & RUN_ENVMAP != 0));
        assert!(base.iter().any(|run| run & RUN_ENVMAP == 0));
    }

    /// Every clipped solid of the 29 cars has its whole name but the decal
    /// layouts, which are found by hash.
    #[test]
    fn a_clipped_solid_has_its_whole_name() {
        assert_eq!(
            full_name(
                "LANCEREVO8_KIT00_TRUNK_AUDI",
                marker_hash("LANCEREVO8_KIT00_TRUNK_AUDIO_UNLIT_A")
            )
            .as_deref(),
            Some("LANCEREVO8_KIT00_TRUNK_AUDIO_UNLIT_A")
        );
        assert_eq!(
            full_name("240SX_KIT00_BODY_A", marker_hash("240SX_KIT00_BODY_A")),
            None
        );
        let mut clipped = 0;
        for car in crate::car_body::UG1_CARS
            .iter()
            .chain(&crate::car_body::UG2_CARS)
            .chain(&crate::car_body::SUV_CARS)
        {
            // Two of the names are cars the disc does not hold.
            let Ok(bytes) = std::fs::read(format!("../nfsu2/CARS/{car}/GEOMETRY.BIN")) else {
                continue;
            };
            for header in solid_headers(&bytes) {
                if marker_hash(&header.name) == header.hash || header.name.contains("_DECAL") {
                    continue;
                }
                let name = full_name(&header.name, header.hash);
                assert!(name.is_some(), "{}", header.name);
                clipped += 1;
            }
        }
        assert!(clipped == 0 || clipped > 1000, "{clipped}");
    }
}
