//! The car's collision hull and rigid body, as the original's chassis contact
//! has them (research note O1c, `tools/research-open/OPEN.md`).
//!
//! Each car's own `GEOMETRY.BIN` carries one or more hulls as chunk triples
//! `0x39200` (the header: hash and name), `0x39201` (the vertices, 48 bytes
//! each) and `0x39202` (the adjacency, signed 16-bit vertex ids), which
//! `0x5A1750` loads. The stock hull is `<CAR>_CV` (`0x610310`, the suffix at
//! `0x7A8460`); a flagged body part can name another through its `CV`
//! attribute (`0x61C320`). The collision body subtracts the record's centre
//! of gravity from every vertex (`0x5A1970`, shape flag `+0x3E`), bounds
//! them into a box (`0x5A19F0`, `0x598760`) and derives its padded extents
//! (`0x5AE520`); the support search walks the adjacency (`0x5AFBA0`).
//!
//! The rigid body is the record's: its mass (`+0x220`), centre of gravity
//! (`+0x110`), inertia tensor (`+0x230`, sixteen lanes) and the yaw factor on
//! the ground (`+0x270`); `0x59B940` inverts the tensor with `0x43C7C0`.
//!
//! Arithmetic: the executable keeps intermediates on the x87 stack and stores
//! `f32` at the points the research names; this module keeps them in `f64`
//! and stores `f32` at the same points, which agrees with the research's
//! vectors to well within their 4e-6 tolerance.

use crate::car_parts_db::bstring_hash;

/// The header chunk of a hull triple.
pub const CHUNK_HULL_HEADER: u32 = 0x0003_9200;
/// Its vertices, 48 bytes each.
pub const CHUNK_HULL_VERTICES: u32 = 0x0003_9201;
/// Its adjacency, signed 16-bit vertex ids.
pub const CHUNK_HULL_ADJACENCY: u32 = 0x0003_9202;

const VERTEX_STRIDE: usize = 0x30;

/// `0x7A1880`: the padding on the collider's extents, metres.
pub const EXTENT_PADDING: f32 = 0.05;
/// `0x7A1884`: the least mass the collision response works with, tonnes.
pub const COLLISION_MIN_MASS: f32 = 1.85;
/// `0x7A1888`: the collision's scale on the inverse tensor in the normal
/// movement modes; mode 1 takes 1.
pub const COLLISION_TENSOR_SCALE: f32 = 0.4;
/// The hull size whose support search runs on the stack (ours, item 62);
/// a larger hull takes the heap as before.
pub const STACK_VERTICES: usize = 128;

/// One hull vertex record: its adjacency run, its id and its model-space
/// position. A record with no neighbours keeps its zero fields as authored.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HullVertex {
    /// `+0x08`: how many neighbours.
    pub neighbours: u16,
    /// `+0x0A`: the first neighbour's index into the adjacency.
    pub first: u16,
    /// `+0x0C`: the vertex id, which the loader leaves as the storage index.
    pub id: u16,
    /// `+0x0E`: the runtime's search stamp, 0 in the file.
    pub stamp: u16,
    /// `+0x10`: the position in the model's frame, metres.
    pub xyz: [f32; 3],
}

/// One hull out of a car's `GEOMETRY.BIN`.
#[derive(Clone, Debug, PartialEq)]
pub struct Hull {
    pub name: String,
    pub hash: u32,
    pub vertices: Vec<HullVertex>,
    /// Signed 16-bit vertex ids, the neighbours of each vertex in its run.
    pub adjacency: Vec<i16>,
}

impl Hull {
    /// The neighbours of vertex `index`, in the adjacency's order.
    pub fn neighbours(&self, index: usize) -> &[i16] {
        let vertex = &self.vertices[index];
        let first = usize::from(vertex.first);
        let end = first + usize::from(vertex.neighbours);
        self.adjacency.get(first..end).unwrap_or(&[])
    }
}

fn le_u32(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn le_u16(bytes: &[u8], at: usize) -> Option<u16> {
    bytes
        .get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn le_f32(bytes: &[u8], at: usize) -> Option<f32> {
    le_u32(bytes, at).map(f32::from_bits)
}

/// The payload base of a chunk whose header starts at `chunk`: the loader
/// aligns `chunk + 0x17` down to 16 bytes (`0x5A1750`).
fn aligned_base(chunk: usize) -> usize {
    (chunk + 0x17) & !15
}

/// Every hull triple in `geometry`, in file order (`0x5A1750`): the header
/// chunk, then the vertices and adjacency chunks that follow it.
pub fn read_hulls(geometry: &[u8]) -> Vec<Hull> {
    let mut out = Vec::new();
    walk(geometry, 0, geometry.len(), 0, &mut out);
    out
}

fn walk(bytes: &[u8], start: usize, end: usize, depth: u32, out: &mut Vec<Hull>) {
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
        if id == CHUNK_HULL_HEADER {
            if let Some(hull) = read_triple(bytes, at, end) {
                out.push(hull);
            }
        }
        if id & 0x8000_0000 != 0 && size != 0 {
            walk(bytes, payload, payload + size, depth + 1, out);
        }
        at = payload + size;
    }
}

/// One triple whose header chunk starts at `header`.
fn read_triple(bytes: &[u8], header: usize, end: usize) -> Option<Hull> {
    let header_size = le_u32(bytes, header + 4)? as usize;
    let base = aligned_base(header);
    let hash = le_u32(bytes, base + 0x18)?;
    let raw_name = bytes.get(base + 0x1C..base + 0x3C)?;
    let name_len = raw_name
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(raw_name.len());
    let name = String::from_utf8_lossy(&raw_name[..name_len]).into_owned();
    let vertices_chunk = header + 8 + header_size;
    if le_u32(bytes, vertices_chunk)? != CHUNK_HULL_VERTICES {
        return None;
    }
    let vertices_size = le_u32(bytes, vertices_chunk + 4)? as usize;
    let vertices_base = aligned_base(vertices_chunk);
    let adjacency_chunk = vertices_chunk + 8 + vertices_size;
    if adjacency_chunk > end || le_u32(bytes, adjacency_chunk)? != CHUNK_HULL_ADJACENCY {
        return None;
    }
    let adjacency_size = le_u32(bytes, adjacency_chunk + 4)? as usize;
    let adjacency_base = aligned_base(adjacency_chunk);
    let adjacency_end = adjacency_chunk + 8 + adjacency_size;
    if adjacency_end > end || adjacency_base > adjacency_end {
        return None;
    }
    let count = adjacency_chunk.checked_sub(vertices_base)? / VERTEX_STRIDE;
    let mut vertices = Vec::with_capacity(count);
    for index in 0..count {
        let at = vertices_base + index * VERTEX_STRIDE;
        vertices.push(HullVertex {
            neighbours: le_u16(bytes, at + 0x08)?,
            first: le_u16(bytes, at + 0x0A)?,
            id: le_u16(bytes, at + 0x0C)?,
            stamp: le_u16(bytes, at + 0x0E)?,
            xyz: [
                le_f32(bytes, at + 0x10)?,
                le_f32(bytes, at + 0x14)?,
                le_f32(bytes, at + 0x18)?,
            ],
        });
    }
    let mut adjacency = Vec::with_capacity((adjacency_end - adjacency_base) / 2);
    let mut at = adjacency_base;
    while at + 2 <= adjacency_end {
        adjacency.push(le_u16(bytes, at)? as i16);
        at += 2;
    }
    // Every neighbour run must lie inside the adjacency and name a vertex.
    for vertex in &vertices {
        let first = usize::from(vertex.first);
        let end = first + usize::from(vertex.neighbours);
        if end > adjacency.len()
            || adjacency[first..end]
                .iter()
                .any(|&n| n < 0 || n as usize >= vertices.len())
        {
            return None;
        }
    }
    Some(Hull {
        name,
        hash,
        vertices,
        adjacency,
    })
}

/// The stock hull's hash: `bStringHash` of the car's name and `_CV`
/// (`0x610310`, the suffix at `0x7A8460`).
pub fn stock_hull_hash(car_name: &str) -> u32 {
    bstring_hash(&format!("{car_name}_CV"))
}

/// The hull the collision body selects (`0x5A18C0` over the loaded list):
/// `override_hash`, a flagged body part's `CV` attribute (`0x61C320`),
/// when given, else the stock hull. `None` when neither resolves, where the
/// original falls back to a fixed box (`0x5AEC20`).
pub fn select_hull<'a>(
    hulls: &'a [Hull],
    car_name: &str,
    override_hash: Option<u32>,
) -> Option<&'a Hull> {
    let wanted = override_hash.unwrap_or_else(|| stock_hull_hash(car_name));
    hulls.iter().find(|hull| hull.hash == wanted)
}

/// A column-major affine matrix, sixteen lanes: columns 0, 4, 8 the axes and
/// lane 12 the translation, as the original's rigid bodies hold theirs.
pub type Mat = [f32; 16];

pub const IDENTITY: Mat = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// `0x441000`: `m` applied to `v` with the translation added, each lane's
/// products summed in the instruction order (x: z + y + x; y and z: z + x +
/// y), each output stored `f32`.
pub fn transform(m: &Mat, v: [f32; 3]) -> [f32; 3] {
    let m = m.map(f64::from);
    let v = v.map(f64::from);
    let x = m[8] * v[2] + m[4] * v[1] + m[0] * v[0] + m[12];
    let y = m[9] * v[2] + m[1] * v[0] + m[5] * v[1] + m[13];
    let z = m[10] * v[2] + m[2] * v[0] + m[6] * v[1] + m[14];
    [x as f32, y as f32, z as f32]
}

/// The transpose of `m`'s sixteen lanes (`0x43C9D0`), which the witness
/// keeps as a rotation's inverse; the translation lanes are not negated.
pub fn transpose(m: &Mat) -> Mat {
    std::array::from_fn(|lane| m[(lane % 4) * 4 + lane / 4])
}

/// The witness's forward and inverse matrices of a body (`0x598620`): the
/// rotation's sixteen lanes copied and transposed, then the forward's
/// translation overwritten with the position and its lane 15 with 1.
pub fn body_matrices(rotation: &Mat, position: [f32; 3]) -> (Mat, Mat) {
    let inverse = transpose(rotation);
    let mut forward = *rotation;
    forward[12] = position[0];
    forward[13] = position[1];
    forward[14] = position[2];
    forward[15] = 1.0;
    (forward, inverse)
}

/// What a support search returns: the vertex and where it stands in the
/// world (`+0x10`), its id (`+0x0C`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Support {
    pub id: i16,
    pub xyz: [f32; 3],
}

/// The collision body's shape over a hull: the vertices about the centre of
/// gravity, their bounds box and the padded extents.
#[derive(Clone, Debug)]
pub struct BodyShape {
    /// The hull's vertices as authored, in the model's frame.
    pub raw: Vec<[f32; 3]>,
    /// The same less the centre of gravity (`0x5A1970`, flag `+0x3E`).
    pub relative: Vec<[f32; 3]>,
    pub neighbours: Vec<(u16, u16)>,
    pub adjacency: Vec<i16>,
    pub ids: Vec<i16>,
    /// The centre of gravity subtracted (`shape + 0x40`).
    pub cog: [f32; 3],
    /// The bounds box (`0x598760`): its centre and half extents.
    pub box_centre: [f32; 3],
    pub box_half: [f32; 3],
    /// `0x5AE520`: the longest vertex (`+0x1C`), the longest in the ground
    /// plane and the padding (`+0xD8`), the padded reach below (`+0xD0`) and
    /// above (`+0xD4`), and the bounds including zero (`+0xE0`, `+0xF0`).
    pub radius: f32,
    pub horizontal: f32,
    pub lower: f32,
    pub upper: f32,
    pub max: [f32; 3],
    pub min: [f32; 3],
}

impl BodyShape {
    /// The shape over `hull` about `cog`.
    pub fn new(hull: &Hull, cog: [f32; 3]) -> Self {
        let raw: Vec<[f32; 3]> = hull.vertices.iter().map(|v| v.xyz).collect();
        let relative: Vec<[f32; 3]> = raw
            .iter()
            .map(|v| std::array::from_fn(|axis| v[axis] - cog[axis]))
            .collect();
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for v in &relative {
            for axis in 0..3 {
                lo[axis] = lo[axis].min(v[axis]);
                hi[axis] = hi[axis].max(v[axis]);
            }
        }
        if relative.is_empty() {
            lo = [0.0; 3];
            hi = [0.0; 3];
        }
        // `0x598760`: extended sums, then the halves stored f32.
        let box_centre =
            std::array::from_fn(|axis| ((f64::from(lo[axis]) + f64::from(hi[axis])) * 0.5) as f32);
        let box_half =
            std::array::from_fn(|axis| ((f64::from(hi[axis]) - f64::from(lo[axis])) * 0.5) as f32);
        // `0x5AE520`: the full norm compared extended and stored f32 when it
        // grows; the ground-plane norm stored f32 before its maximum.
        let mut radius = 0.0f32;
        let mut horizontal = 0.0f32;
        for v in &relative {
            let (x, y, z) = (f64::from(v[0]), f64::from(v[1]), f64::from(v[2]));
            let xy = y * y + x * x;
            horizontal = horizontal.max(xy.sqrt() as f32);
            let r = (z * z + xy).sqrt();
            if r > f64::from(radius) {
                radius = r as f32;
            }
        }
        let min = std::array::from_fn(|axis| lo[axis].min(0.0));
        let max = std::array::from_fn(|axis| hi[axis].max(0.0));
        let pad = f64::from(EXTENT_PADDING);
        Self {
            raw,
            relative,
            neighbours: hull
                .vertices
                .iter()
                .map(|v| (v.neighbours, v.first))
                .collect(),
            adjacency: hull.adjacency.clone(),
            ids: hull.vertices.iter().map(|v| v.id as i16).collect(),
            cog,
            box_centre,
            box_half,
            radius,
            horizontal: (pad + f64::from(horizontal)) as f32,
            lower: (pad - f64::from(min[2])) as f32,
            upper: (pad + f64::from(max[2])) as f32,
            max,
            min,
        }
    }

    /// The hull's vertex `id` in the world (`0x5A1970`): the authored
    /// position less the centre of gravity, through `forward`.
    pub fn getter(&self, forward: &Mat, id: i16) -> Option<[f32; 3]> {
        let local = *self.relative.get(usize::try_from(id).ok()?)?;
        Some(transform(forward, local))
    }

    /// `0x5AFBA0`: the vertex furthest along `direction`, found from vertex
    /// `start` through its neighbours. The direction is taken into the
    /// body's frame by `inverse`; each vertex scores the centre-relative
    /// position against it (summed y + z + x, stored f32). The start's
    /// neighbours that score strictly higher are queued while the hull has
    /// more than 16 vertices, and after the first vertex no more are
    /// (`0x86B2D8`, loader-zero, is the enable from then on); a vertex with
    /// no better neighbour is the answer, and a queue run dry without one
    /// means a scan of every vertex for the strictly greatest score.
    ///
    /// The returned position is the **authored** vertex through `forward`,
    /// not the centre-relative one (`0x5AFED5` to `0x5AFF1A` write the
    /// subtracted position and then overwrite it with the raw transform),
    /// which differs from the getter's by the rotated centre of gravity.
    /// Preserved as read; the witness's warm passes use the getter.
    pub fn support(
        &self,
        direction: [f32; 3],
        start: i16,
        forward: &Mat,
        inverse: &Mat,
    ) -> Support {
        let local = transform(inverse, direction);
        let local = local.map(f64::from);
        let count = self.relative.len();
        // The search's scratch on the stack for a hull of up to
        // `STACK_VERTICES` (ours, item 62: three heap calls a support, six a
        // witness iteration, under newlib's one lock on the Vita).
        let chosen = if count <= STACK_VERTICES {
            let mut scores = [f32::NAN; STACK_VERTICES];
            let mut seen = [false; STACK_VERTICES];
            let mut queue = [0usize; STACK_VERTICES];
            self.search(
                local,
                start,
                &mut scores[..count],
                &mut seen[..count],
                &mut queue[..count],
            )
        } else {
            self.search(
                local,
                start,
                &mut vec![f32::NAN; count],
                &mut vec![false; count],
                &mut vec![0usize; count],
            )
        };
        Support {
            id: self.ids[chosen],
            xyz: transform(forward, self.raw[chosen]),
        }
    }

    /// [`Self::support`]'s search over `scores` (each vertex's, NaN until
    /// scored), `seen` and a first-in first-out `queue`, one slot a vertex:
    /// only the start's own neighbours are ever queued, each once.
    fn search(
        &self,
        local: [f64; 3],
        start: i16,
        scores: &mut [f32],
        seen: &mut [bool],
        queue: &mut [usize],
    ) -> usize {
        let count = self.relative.len();
        let score = |index: usize, scores: &mut [f32]| -> f32 {
            if scores[index].is_nan() {
                let p = self.relative[index].map(f64::from);
                scores[index] = (p[1] * local[1] + p[2] * local[2] + p[0] * local[0]) as f32;
            }
            scores[index]
        };
        let start = usize::try_from(start)
            .ok()
            .filter(|&s| s < count)
            .unwrap_or(0);
        queue[0] = start;
        let (mut head, mut tail) = (0usize, 1usize);
        let mut enable = count > 16;
        let mut chosen = None;
        while head < tail {
            let index = queue[head];
            head += 1;
            seen[index] = true;
            let best = score(index, scores);
            let (neighbours, first) = self.neighbours[index];
            if neighbours == 0 {
                continue;
            }
            chosen = Some(index);
            let first = usize::from(first);
            for &n in &self.adjacency[first..first + usize::from(neighbours)] {
                let n = n as usize;
                if score(n, scores) > best {
                    chosen = None;
                    if enable && !seen[n] && !queue[head..tail].contains(&n) {
                        queue[tail] = n;
                        tail += 1;
                    }
                }
                seen[n] = true;
            }
            enable = false;
            if chosen.is_some() {
                break;
            }
        }
        chosen.unwrap_or_else(|| {
            let mut best = 0usize;
            let mut best_score = f32::NEG_INFINITY;
            for index in 0..count {
                let s = score(index, scores);
                if s > best_score {
                    best_score = s;
                    best = index;
                }
            }
            best
        })
    }
}

/// The bounds box as a shape of its own (type 3, eight corners): a vertex id
/// is three bits, each set choosing the negative side of its axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxShape {
    pub centre: [f32; 3],
    pub half: [f32; 3],
}

impl BoxShape {
    /// `0x5987D0`: corner `id`'s local position.
    pub fn local(&self, id: i16) -> [f32; 3] {
        std::array::from_fn(|axis| {
            let half = if id & (1 << axis) != 0 {
                -f64::from(self.half[axis])
            } else {
                f64::from(self.half[axis])
            };
            (f64::from(self.centre[axis]) + half) as f32
        })
    }

    /// The corner in the world.
    pub fn getter(&self, forward: &Mat, id: i16) -> [f32; 3] {
        transform(forward, self.local(id))
    }

    /// `0x5A2280`: the corner furthest along `direction`, each axis's bit
    /// set only where the body-frame direction is strictly negative.
    pub fn support(&self, direction: [f32; 3], forward: &Mat, inverse: &Mat) -> Support {
        let local = transform(inverse, direction);
        let mut id = 0i16;
        for axis in 0..3 {
            if local[axis] < 0.0 {
                id |= 1 << axis;
            }
        }
        Support {
            id,
            xyz: self.getter(forward, id),
        }
    }
}

/// The car's rigid body out of its `CarTypeInfo` record.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RigidBody {
    /// `+0x220`, tonnes.
    pub mass: f32,
    /// `+0x110`, the model's frame, metres.
    pub cog: [f32; 3],
    /// `+0x230`: the inertia tensor's sixteen lanes, tonne square metres.
    pub tensor: Mat,
    /// `+0x270`: the yaw lane's factor on the ground.
    pub grounded_yaw: f32,
}

impl RigidBody {
    /// `car_name`'s body in `globalb` (the upgraded record when the caller
    /// hands that bundle); `None` when the record is missing.
    pub fn read(globalb: &[u8], car_name: &str) -> Option<Self> {
        let record = crate::car_suspension::find_record(globalb, car_name)?;
        let at = |offset: usize| le_f32(globalb, record + offset);
        let mut tensor = IDENTITY;
        for (lane, value) in tensor.iter_mut().enumerate() {
            *value = at(0x230 + lane * 4)?;
        }
        Some(Self {
            mass: at(0x220)?,
            cog: [at(0x110)?, at(0x114)?, at(0x118)?],
            tensor,
            grounded_yaw: at(0x270)?,
        })
    }

    /// `1 / mass`, stored f32 (`0x59B940`).
    pub fn inverse_mass(&self) -> f32 {
        (1.0f64 / f64::from(self.mass)) as f32
    }

    /// `0x593A00`: the inverse mass the response works with, at most
    /// `1 / 1.85`.
    pub fn collision_inverse_mass(&self) -> f32 {
        self.inverse_mass()
            .min((1.0f64 / f64::from(COLLISION_MIN_MASS)) as f32)
    }

    /// The tensor `0x59B940` inverts: the record's, with its yaw lane times
    /// `+0x270` when the car is on the ground.
    pub fn source_tensor(&self, grounded: bool) -> Mat {
        let mut source = self.tensor;
        if grounded {
            source[10] = (f64::from(source[10]) * f64::from(self.grounded_yaw)) as f32;
        }
        source
    }

    /// The body's inverse tensor (`0x43C7C0` over [`Self::source_tensor`]).
    pub fn inverse_tensor(&self, grounded: bool) -> Mat {
        inverse_affine(&self.source_tensor(grounded))
    }

    /// `0x593A40`: what the response's denominator takes, the inverse
    /// tensor's first twelve lanes times 0.4 (1 in movement mode 1), the
    /// last four copied.
    pub fn collision_tensor(&self, grounded: bool, mode_one: bool) -> Mat {
        let inverse = self.inverse_tensor(grounded);
        let scale = if mode_one {
            1.0
        } else {
            f64::from(COLLISION_TENSOR_SCALE)
        };
        std::array::from_fn(|lane| {
            if lane < 12 {
                (f64::from(inverse[lane]) * scale) as f32
            } else {
                inverse[lane]
            }
        })
    }
}

/// `0x43C7C0`: the inverse of a column-major affine matrix's upper 3 x 3 by
/// cofactors, with its reciprocal and two cofactors stored f32 on the way,
/// each output lane f32, and the inverse translation after it. No guard
/// against a singular matrix, as the original has none.
pub fn inverse_affine(m: &Mat) -> Mat {
    let m = m.map(f64::from);
    let (a, b, c, d, e, f, g, h, i) = (m[0], m[1], m[2], m[4], m[5], m[6], m[8], m[9], m[10]);
    let q0 = e * i - h * f;
    let q1 = f64::from((i * d - g * f) as f32);
    let q2 = f64::from((h * d - g * e) as f32);
    let determinant = (q0 * a - q1 * b) + q2 * c;
    let r = f64::from((1.0 / determinant) as f32);
    let wide10 = (e * a - d * b) * r;
    let mut out = [0.0f32; 16];
    out[0] = (q0 * r) as f32;
    out[1] = (-(i * b - h * c) * r) as f32;
    out[2] = ((f * b - e * c) * r) as f32;
    out[4] = (-q1 * r) as f32;
    out[5] = ((i * a - g * c) * r) as f32;
    out[6] = (-(f * a - d * c) * r) as f32;
    out[8] = (q2 * r) as f32;
    out[9] = (-(h * a - g * b) * r) as f32;
    out[10] = wide10 as f32;
    out[15] = 1.0;
    for row in 0..3 {
        let z = if row == 2 {
            wide10
        } else {
            f64::from(out[8 + row])
        };
        out[12 + row] =
            (-((z * m[14] + f64::from(out[4 + row]) * m[13]) + f64::from(out[row]) * m[12])) as f32;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stock hash is the name and `_CV`; an override takes precedence,
    /// a missing one leaves nothing.
    #[test]
    fn the_hull_is_selected_by_hash() {
        let hull = |name: &str| Hull {
            name: name.to_string(),
            hash: bstring_hash(name),
            vertices: Vec::new(),
            adjacency: Vec::new(),
        };
        let hulls = [hull("240SX_CV"), hull("240SX_W01_CV")];
        assert_eq!(stock_hull_hash("240SX"), bstring_hash("240SX_CV"));
        assert_eq!(
            select_hull(&hulls, "240SX", None).map(|h| h.name.as_str()),
            Some("240SX_CV")
        );
        assert_eq!(
            select_hull(&hulls, "240SX", Some(bstring_hash("240SX_W01_CV")))
                .map(|h| h.name.as_str()),
            Some("240SX_W01_CV")
        );
        assert!(select_hull(&hulls, "240SX", Some(0)).is_none());
        assert!(select_hull(&hulls, "CIVIC", None).is_none());
    }

    /// The matrix helpers: a transform adds its translation, the transpose
    /// of a rotation undoes it, and the witness matrices put the position in
    /// the forward's translation only.
    #[test]
    fn the_matrix_helpers_follow_the_originals() {
        let tilted: Mat = [
            1.0, 0.0, 0.0, 0.0, 0.0, 0.8, 0.6, 0.0, 0.0, -0.6, 0.8, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let (forward, inverse) = body_matrices(&tilted, [1.0, 2.0, 3.0]);
        assert_eq!(&forward[12..16], &[1.0, 2.0, 3.0, 1.0]);
        assert_eq!(&inverse[12..15], &[0.0, 0.0, 0.0]);
        let point = [0.3, -0.4, 0.5];
        let world = transform(&forward, point);
        let local = transform(&inverse, [world[0] - 1.0, world[1] - 2.0, world[2] - 3.0]);
        for axis in 0..3 {
            assert!((local[axis] - point[axis]).abs() < 1e-6);
        }
    }
}
