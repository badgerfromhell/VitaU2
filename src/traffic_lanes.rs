//! The traffic's roads (item 84, `tools/research-traffic/TRAFFIC.md` T2):
//! a route network as the ordinary cars drive it, free roam's in Bayview
//! (`RoutesFreeRoam.bin`) or a race's own file (`Routes<id>F/B.bin`,
//! `0x57F4F0`; the push's groups 42 and 45). A race file's routes are the
//! course and the roads the cook kept beside it, with the race pass's bits
//! cooked in (`0x5E41A0`, `0x5DD7E0`): every route enabled, bit 9 the
//! clearance's straight branch, bit 1 the race's coordinate falling along
//! the route, point bit 29 on the race; read as filed (ours: the pass is
//! not rerun, its walk `0x5E3040` not traced).
//!
//! There is no traffic file. The traffic drives the racing routes' own points
//! (`TRACKS/ROUTESL4RA/RoutesFreeRoam.bin`, `0x34121`), each of which carries
//! its height and ten lanes, a lane being an offset from the route's line and
//! a speed (`0x401C40`, `0x401CA0`, `0x5E2DA0`). Lanes 0 and 1 are the racing
//! lines; 2 to 5 run the route's way and 6 to 9 the other (`0x403D80`,
//! `0x42C950`), and the data has at most three each way. Routes join end to
//! end and fork through the connections (`0x34122`, walked by `0x415130`),
//! and cross at 38 intersections (`0x34123`), every one a yield.
//!
//! Which side of the line a lane lies on is inferred: both directions'
//! offsets are stored positive and `0x42C950` turns the second direction's
//! sign, so each direction's lanes lie on its own right, the right-hand
//! traffic of an American city.
//!
//! What the walk does at a connection (T2.4): one stored on a point applies
//! to one direction of travel (its bit 18 set for the way against the
//! route); its second nibble 2 continues onto the other route (a join), 7 is
//! passed, and 4, 5 and 10 are forks taken half the time; a first nibble of 3
//! ends the road. `0x415130` reads the second nibble only where the point's
//! flag bit 25 is set; this reads it everywhere (ours). Point references past
//! the file's own connections (232 in free roam, into the whole map's table)
//! are passed.

use std::collections::HashMap;

const ROUTES_CHUNK: u32 = 0x0003_4121;
const CONNECTIONS_CHUNK: u32 = 0x0003_4122;
const INTERSECTIONS_CHUNK: u32 = 0x0003_4123;
const ROUTE_HEADER: usize = 0x8C;
const POINT_BYTES: usize = 0x38;
const CONNECTION_BYTES: usize = 0x20;
const INTERSECTION_BYTES: usize = 0x114;
pub const LANES: usize = 10;
/// The first lane of each direction: 2 the route's way, 6 the other.
const FORWARD_LANES: std::ops::RangeInclusive<usize> = 2..=5;
const BACKWARD_LANES: std::ops::RangeInclusive<usize> = 6..=9;
/// The nearest-point grid's cell, metres (ours).
const CELL: f32 = 64.0;
/// [`Network::on_road`]'s search for a route's nearest point, its margin
/// past the road's half-width and its height's, metres (ours).
const ON_ROAD_REACH: f32 = 80.0;
const ON_ROAD_MARGIN: f32 = 3.0;
const ON_ROAD_HEIGHT: f32 = 4.0;
/// The most points a move walks in one call before giving up (ours).
const WALK_LIMIT: usize = 512;
/// [`Network::locate_on_walk`]'s step past a segment's end, so the walk
/// crosses into the next (ours: a millimetre, kept in the distance).
const CROSS_STEP: f32 = 0.001;

/// A route point (0x38 bytes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// x, y of the route's line, and its height: `+0x12` over 8
    /// (`0x401A00`).
    pub position: [f32; 3],
    /// `+0x0C`: bits 0 to 10 the route id; bits 25 and 26 let a car be
    /// placed here, one for each direction (which is which, open).
    pub flags: u32,
    /// The wider of the two half-widths `+0x14`, `+0x16`, metres.
    pub half_width: f32,
    /// The half-widths left and right of the line, `+0x14` and `+0x16` over
    /// 256, metres (`0x40CD00`).
    pub widths: [f32; 2],
    /// `+0x10` over 256: the segment's length to the next point, metres
    /// (`0x40CE10`, `0x420270`).
    pub length: f32,
    /// `+0x18`, `+0x1A` as stored, for the GPS's own arithmetic (`gps`).
    pub direction: [i16; 2],
    /// `+0x18`, `+0x1A` over 32767: the line's way at the point, as the
    /// race's route elements read it (`0x40D160`, its scale `0x81E7FC`).
    pub tangent: [f32; 2],
    /// Up to two connections, indices into the file's `0x34122`; `u16::MAX`
    /// none.
    pub connections: [u16; 2],
    pub lane_offset: [i8; LANES],
    pub lane_speed: [u8; LANES],
    /// `+0x20`, `+0x21`: two signed fractions, over 128 (`0x5DD366`). The
    /// traffic goal's turn test reads `+0x21` (`0x40D0B0`, and the previous
    /// point's negated against the route, `0x40D300`).
    pub fractions: [i8; 2],
    /// `+0x08`: the point's race coordinate, which `0x5D5CD0` compares with
    /// a car's `+0x8FC`. A race file carries it cooked and a race uses it as
    /// filed: `0x5DD7E0`'s projection runs only under `0x5E9E80`'s test of
    /// `0x88A330`, which nothing writes (two reads, `0x57F4F0`, `0x5E9F1F`:
    /// the tool build that cooked the files). Free roam zeroes it at load
    /// (`0x5E41A0`) and `RoutesFreeRoam.bin` holds 0.
    pub coord: f32,
}

impl Point {
    /// Flag bit 29: within the race route's width, and inside the race on a
    /// sprint (`0x5DD7E0`, cooked into a race file).
    pub fn on_race(&self) -> bool {
        self.flags >> 29 & 1 != 0
    }

    /// Lane `lane`'s distance from the line, metres: its byte over 128 of the
    /// wider half-width (`0x401C40`).
    pub fn lane_offset(&self, lane: usize) -> f32 {
        f32::from(self.lane_offset[lane]) / 128.0 * self.half_width
    }

    /// Lane `lane`'s speed, the byte as metres a second (`0x401CA0`; the unit
    /// inferred from the traffic's top speed of 24.59 m/s).
    pub fn lane_speed(&self, lane: usize) -> f32 {
        f32::from(self.lane_speed[lane])
    }
}

/// A route (a 0x8C-byte header and its points).
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub id: u16,
    pub name: String,
    /// Its points in [`Network::points`].
    pub first: usize,
    pub count: usize,
    /// Which lanes it carries (`+0x84 + lane - 2`, lanes 2 to 9); the racing
    /// lines are left out.
    pub lanes: [bool; LANES],
    /// `+0x70` bit 6: enabled in this mode.
    pub enabled: bool,
    /// `+0x0C`: 0 a road, the only kind the GPS seeds on (`0x422B90`).
    pub kind: u16,
    /// `+0x60`: the points' least x and y, then their most (`0x422B90`).
    pub bounds: [f32; 4],
    /// `+0x70` whole: bit 6 enabled; bit 1 the race's coordinate falling
    /// along the route, the side a race's route walk takes (`0x5F6E70`,
    /// N16); bit 9 the clearance's straight branch.
    pub header70: u32,
    /// `+0x74..+0x84`: eight bytes a side; a race's route walk samples a
    /// side whose first or second is nonzero (`0x5F6E70`).
    pub sides: [u8; 16],
}

impl Route {
    /// `+0x70` bit 9: the clearance measures straight lines here
    /// (`0x5DCC80` false). In a race file the race pass's output as cooked
    /// (`0x5E41A0`), read as filed (ours); clear on free roam's file.
    pub fn straight(&self) -> bool {
        self.header70 >> 9 & 1 != 0
    }

    /// `+0x70` bit 1: the race's coordinate falls along the route
    /// (`0x5DD7E0`), so a way asked in race-route mode turns (`0x42EB0D`,
    /// `0x411110`, `0x417C60`). Clear on free roam's file.
    pub fn reversed(&self) -> bool {
        self.header70 >> 1 & 1 != 0
    }

    pub fn has_traffic(&self) -> bool {
        self.enabled && self.lanes.iter().any(|&lane| lane)
    }

    /// The lanes it carries one way.
    pub fn lanes_toward(&self, forward: bool) -> Vec<usize> {
        let range = if forward {
            FORWARD_LANES
        } else {
            BACKWARD_LANES
        };
        range.filter(|&lane| self.lanes[lane]).collect()
    }
}

/// A connection (0x20 bytes): stored on its B point, leading to its A point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Connection {
    /// Route id and point index it is stored on.
    pub at: (u16, u16),
    /// Route id and point index it leads to.
    pub to: (u16, u16),
    pub flags: u32,
}

impl Connection {
    /// The second nibble: 2 a join, 7 passed, 4, 5 and 10 forks.
    pub fn kind(&self) -> u32 {
        (self.flags >> 4) & 0xF
    }

    /// The first nibble; 3 ends the road.
    pub fn first_kind(&self) -> u32 {
        self.flags & 0xF
    }

    /// Bit 18: it serves travel against the route's way.
    pub fn backward(&self) -> bool {
        self.flags >> 18 & 1 != 0
    }

    /// Bit 23: the route it leads to is driven against its way.
    pub fn flips(&self) -> bool {
        self.flags >> 23 & 1 != 0
    }
}

/// Whether traffic takes a connection (N19, `0x413BB0` with `0x5DCBE0`
/// mode 1, `n19_direction_spec.json`): the second nibble 2 is a forced join;
/// 4 a fork taken on a draw strictly under 0.5, and with bit 26 only where
/// a last connection exists, the destination carries the lane and the car's
/// lane is the highest of its side (`0x40B0B0`, 5 down to 2); every other
/// kind (5, 10, 7 among them) never. Returns whether it is taken and whether
/// it was forced; `draw` is asked only for a fork. Until this read the port
/// took 5 and 10 as forks too (run 0142: a car turning round mid-road).
pub fn traffic_takes(
    flags: u32,
    lane: usize,
    last_exists: bool,
    destination_lane: bool,
    highest_lane: Option<usize>,
    draw: &mut dyn FnMut() -> f32,
) -> (bool, bool) {
    match (flags >> 4) & 0xF {
        2 => (true, true),
        4 => {
            let roll = draw() < 0.5;
            let gated = flags >> 26 & 1 != 0;
            let allowed = !gated || (last_exists && destination_lane && highest_lane == Some(lane));
            (roll && allowed, false)
        }
        _ => (false, false),
    }
}

/// An intersection (0x114 bytes; the queue after `+0x14` is the runtime's).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Intersection {
    /// 0 none, 1 yield, 2 two-way stop, 3 four-way stop, 4 traffic light:
    /// every one in the data is 1.
    pub kind: u32,
    /// The two crossing routes' ids, side 0 and side 1.
    pub routes: [i16; 2],
    /// (I) the crossing's point on each route.
    pub points: [i16; 2],
}

/// Where a car is: on the segment from point `segment` of route `route` to
/// the next, `along` metres from that point, travelling the route's way
/// (`forward`) or against it, in lane `lane`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub route: usize,
    pub segment: usize,
    pub along: f32,
    pub forward: bool,
    pub lane: usize,
}

/// A route point and a way along its route, as `0x415130` walks the roads
/// ([`Network::walk_roads`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoadPoint {
    pub route: usize,
    pub point: usize,
    pub forward: bool,
}

/// A point of a car's lane ahead ([`Network::ahead`]): where the lane
/// passes it, its distance along the walk, the traffic goal's turn value
/// there and the lane's speed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ahead {
    pub position: [f32; 3],
    pub coord: f32,
    pub turn: f32,
    pub speed: f32,
    pub route: usize,
    pub point: usize,
    /// The offsets of the lanes 2 to 5 of the car's way from the route's
    /// line, on the way's right (NaN where the route does not carry one),
    /// and the road's half-width there: the rows' frame (`traffic_avoid`).
    pub lanes: [f32; 4],
    pub half_width: f32,
}

/// The road ahead of a point, as the walk reads its connections.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Junction {
    Straight,
    Turn {
        route: usize,
        point: usize,
        forward: bool,
    },
    End,
}

/// Who answers the walk's forks: a draw per point, and the connections
/// the car's collection has already decided (`traffic_collection`), which
/// the walk follows as they were decided, so the place it keeps runs the
/// road the car's path runs.
pub trait Forks {
    /// A fork's draw at point `point` of route `route`, in `[0, 1)`.
    fn draw(&mut self, route: usize, point: usize) -> f32;

    /// Connection `connection` taken or not, where already decided.
    fn decided(&self, _connection: u16) -> Option<bool> {
        None
    }
}

impl<F: FnMut(usize, usize) -> f32> Forks for F {
    fn draw(&mut self, route: usize, point: usize) -> f32 {
        self(route, point)
    }
}

/// The network.
#[derive(Clone, Debug, Default)]
pub struct Network {
    pub routes: Vec<Route>,
    pub points: Vec<Point>,
    /// Each point's route, by index.
    point_route: Vec<u32>,
    index: HashMap<u16, usize>,
    pub connections: Vec<Connection>,
    pub intersections: Vec<Intersection>,
    /// The points of the routes with traffic, by grid cell.
    grid: HashMap<(i32, i32), Vec<u32>>,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn i16_at(bytes: &[u8], at: usize) -> Option<i16> {
    Some(i16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn f32_at(bytes: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// Each top-level chunk of `id`: its payload's offset and size.
fn chunk(bytes: &[u8], id: u32) -> Option<(usize, usize)> {
    let mut at = 0usize;
    while at + 8 <= bytes.len() {
        let (this, size) = (u32_at(bytes, at)?, u32_at(bytes, at + 4)? as usize);
        let end = at.checked_add(8)?.checked_add(size)?;
        if end > bytes.len() {
            return None;
        }
        if this == id {
            return Some((at + 8, size));
        }
        at = end;
    }
    None
}

fn cell(position: [f32; 2]) -> (i32, i32) {
    (
        (position[0] / CELL).floor() as i32,
        (position[1] / CELL).floor() as i32,
    )
}

fn distance2(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// `0x5D5CD0`: `a - b` in race coordinate, wrapped by the lap's length past
/// half of it on a lap race (`lap` Some), as is on a sprint.
pub fn race_delta(a: f32, b: f32, lap: Option<f32>) -> f32 {
    let d = a - b;
    match lap {
        Some(length) if d > 0.5 * length => d - length,
        Some(length) if d < -0.5 * length => d + length,
        _ => d,
    }
}

/// `0x415130`'s queue: a ring of [`QUEUE`] that ignores pushes when full.
const QUEUE: usize = 20;

/// A path of [`Network::walk_queue`]: its point, way and what is left.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Path {
    at: RoadPoint,
    remaining: f32,
}

impl Network {
    /// A `Routes*.bin` file's routes, connections and intersections.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let (payload, size) = chunk(bytes, ROUTES_CHUNK).ok_or("no routes chunk (0x34121)")?;
        let end = payload + size;
        let mut network = Self::default();
        let mut at = payload;
        while at + ROUTE_HEADER <= end {
            let count = i16_at(bytes, at + 0x34).ok_or("a route's point count")?;
            let count = usize::try_from(count).map_err(|_| "a negative point count")?;
            let points_end = at + ROUTE_HEADER + POINT_BYTES * count;
            if points_end > end {
                return Err(format!("a route of {count} points runs past its chunk"));
            }
            let id = u16_at(bytes, at + 0x0A).ok_or("a route's id")?;
            let name = bytes[at + 0x10..at + 0x30]
                .split(|&byte| byte == 0)
                .next()
                .map(|name| String::from_utf8_lossy(name).into_owned())
                .unwrap_or_default();
            let mut lanes = [false; LANES];
            for (lane, present) in lanes.iter_mut().enumerate().skip(2) {
                *present = bytes[at + 0x82 + lane] != 0;
            }
            let flags = u32_at(bytes, at + 0x70).ok_or("a route's flags")?;
            let route_index = network.routes.len();
            network.index.insert(id, route_index);
            let first = network.points.len();
            for index in 0..count {
                let p = at + ROUTE_HEADER + POINT_BYTES * index;
                let widths = [u16_at(bytes, p + 0x14), u16_at(bytes, p + 0x16)];
                let widths = widths.map(|width| f32::from(width.unwrap_or(0)) / 256.0);
                let half_width = widths[0].max(widths[1]);
                let direction = [
                    i16_at(bytes, p + 0x18).unwrap_or(0),
                    i16_at(bytes, p + 0x1A).unwrap_or(0),
                ];
                let mut lane_offset = [0i8; LANES];
                let mut lane_speed = [0u8; LANES];
                for lane in 0..LANES {
                    lane_offset[lane] = bytes[p + 0x22 + lane] as i8;
                    lane_speed[lane] = bytes[p + 0x2C + lane];
                }
                network.points.push(Point {
                    position: [
                        f32_at(bytes, p).unwrap_or(0.0),
                        f32_at(bytes, p + 4).unwrap_or(0.0),
                        f32::from(i16_at(bytes, p + 0x12).unwrap_or(0)) / 8.0,
                    ],
                    flags: u32_at(bytes, p + 0x0C).unwrap_or(0),
                    half_width,
                    widths,
                    length: f32::from(u16_at(bytes, p + 0x10).unwrap_or(0)) / 256.0,
                    direction,
                    tangent: [
                        f32::from(direction[0]) / 32_767.0,
                        f32::from(direction[1]) / 32_767.0,
                    ],
                    connections: [
                        u16_at(bytes, p + 0x1C).unwrap_or(u16::MAX),
                        u16_at(bytes, p + 0x1E).unwrap_or(u16::MAX),
                    ],
                    lane_offset,
                    lane_speed,
                    fractions: [bytes[p + 0x20] as i8, bytes[p + 0x21] as i8],
                    coord: f32_at(bytes, p + 0x08).unwrap_or(0.0),
                });
                network.point_route.push(route_index as u32);
            }
            network.routes.push(Route {
                id,
                name,
                first,
                count,
                lanes,
                enabled: flags >> 6 & 1 != 0,
                kind: u16_at(bytes, at + 0x0C).unwrap_or(0),
                bounds: [0x60, 0x64, 0x68, 0x6C]
                    .map(|offset| f32_at(bytes, at + offset).unwrap_or(0.0)),
                header70: flags,
                sides: std::array::from_fn(|i| bytes[at + 0x74 + i]),
            });
            at = points_end;
        }
        if let Some((payload, size)) = chunk(bytes, CONNECTIONS_CHUNK) {
            // A 4-byte head, then the records (`0x5DEB80`).
            let count = size.saturating_sub(4) / CONNECTION_BYTES;
            for index in 0..count {
                let c = payload + 4 + CONNECTION_BYTES * index;
                let word = |offset: usize| u16_at(bytes, c + offset).unwrap_or(u16::MAX);
                network.connections.push(Connection {
                    at: (word(0x0A), word(0x06)),
                    to: (word(0x08), word(0x04)),
                    flags: u32_at(bytes, c + 0x0C).unwrap_or(0),
                });
            }
        }
        if let Some((payload, size)) = chunk(bytes, INTERSECTIONS_CHUNK) {
            for index in 0..size / INTERSECTION_BYTES {
                let r = payload + INTERSECTION_BYTES * index;
                let half = |offset: usize| i16_at(bytes, r + offset).unwrap_or(-1);
                network.intersections.push(Intersection {
                    kind: u32_at(bytes, r).unwrap_or(0),
                    routes: [half(0x04), half(0x06)],
                    points: [half(0x0A), half(0x0C)],
                });
            }
        }
        for (route_index, route) in network.routes.iter().enumerate() {
            if !route.has_traffic() {
                continue;
            }
            for point in route.first..route.first + route.count {
                let position = network.points[point].position;
                network
                    .grid
                    .entry(cell([position[0], position[1]]))
                    .or_default()
                    .push(point as u32);
            }
            let _ = route_index;
        }
        Ok(network)
    }

    /// The id and point maps of a network built by hand (tests).
    #[cfg(test)]
    pub fn index_routes(&mut self) {
        self.index = self
            .routes
            .iter()
            .enumerate()
            .map(|(at, route)| (route.id, at))
            .collect();
        self.point_route = self
            .routes
            .iter()
            .enumerate()
            .flat_map(|(at, route)| std::iter::repeat(at as u32).take(route.count))
            .collect();
    }

    /// The route an id names.
    pub fn route_index(&self, id: u16) -> Option<usize> {
        self.index.get(&id).copied()
    }

    /// Point `point` of route `route`.
    pub fn point(&self, route: usize, point: usize) -> Option<&Point> {
        let route = self.routes.get(route)?;
        (point < route.count)
            .then(|| self.points.get(route.first + point))
            .flatten()
    }

    /// The straight distance from point `segment` of a route to the next.
    pub fn segment_length(&self, route: usize, segment: usize) -> f32 {
        match (self.point(route, segment), self.point(route, segment + 1)) {
            (Some(a), Some(b)) => distance2(
                [a.position[0], a.position[1]],
                [b.position[0], b.position[1]],
            )
            .max(0.01),
            _ => 0.01,
        }
    }

    /// The nearest point of a route with traffic within `reach` of
    /// `position`: its route, its index on the route and its distance.
    pub fn nearest(&self, position: [f32; 2], reach: f32) -> Option<(usize, usize, f32)> {
        let (cx, cy) = cell(position);
        let rings = (reach / CELL).ceil() as i32;
        let mut best: Option<(usize, f32)> = None;
        for dx in -rings..=rings {
            for dy in -rings..=rings {
                let Some(points) = self.grid.get(&(cx + dx, cy + dy)) else {
                    continue;
                };
                for &point in points {
                    let p = self.points[point as usize].position;
                    let d = distance2([p[0], p[1]], position);
                    if d <= reach && best.is_none_or(|(_, best)| d < best) {
                        best = Some((point as usize, d));
                    }
                }
            }
        }
        let (point, d) = best?;
        let route = self.point_route[point] as usize;
        Some((route, point - self.routes[route].first, d))
    }

    /// Whether `position` stands on a road the traffic drives (item 121,
    /// ours): within the wider half-width and [`ON_ROAD_MARGIN`] of a
    /// segment beside the nearest point of a route with traffic, and within
    /// [`ON_ROAD_HEIGHT`] of its height there. A fenced yard under a shortcut
    /// is no such road, so a reset never puts the car back in it.
    pub fn on_road(&self, position: [f32; 3]) -> bool {
        let here = [position[0], position[1]];
        let Some((route, point, _)) = self.nearest(here, ON_ROAD_REACH) else {
            return false;
        };
        let route = &self.routes[route];
        let at = |index: usize| (index < route.count).then(|| &self.points[route.first + index]);
        let mut pairs = Vec::with_capacity(2);
        if let (Some(before), Some(this)) = (point.checked_sub(1).and_then(at), at(point)) {
            pairs.push((before, this));
        }
        if let (Some(this), Some(after)) = (at(point), at(point + 1)) {
            pairs.push((this, after));
        }
        if pairs.is_empty() {
            if let Some(this) = at(point) {
                pairs.push((this, this));
            }
        }
        pairs.into_iter().any(|(a, b)| {
            let (pa, pb) = (a.position, b.position);
            let along = [pb[0] - pa[0], pb[1] - pa[1]];
            let length2 = along[0] * along[0] + along[1] * along[1];
            let t = if length2 > 1e-6 {
                (((here[0] - pa[0]) * along[0] + (here[1] - pa[1]) * along[1]) / length2)
                    .clamp(0.0, 1.0)
            } else {
                0.0
            };
            let nearest = [pa[0] + along[0] * t, pa[1] + along[1] * t];
            let height = pa[2] + (pb[2] - pa[2]) * t;
            distance2(here, nearest) <= a.half_width.max(b.half_width) + ON_ROAD_MARGIN
                && (position[2] - height).abs() <= ON_ROAD_HEIGHT
        })
    }

    /// The side of the line lane `lane`'s offset lies toward: +1 on the
    /// right of the route's way for lanes 2 to 5, -1 for 6 to 9, so each on
    /// its own direction's right (inferred; the module's note).
    fn lane_side(lane: usize) -> f32 {
        if BACKWARD_LANES.contains(&lane) {
            -1.0
        } else {
            1.0
        }
    }

    /// Where `place` is, and the unit direction of travel there.
    pub fn locate(&self, place: &Place) -> Option<([f32; 3], [f32; 2])> {
        let a = self.point(place.route, place.segment)?;
        let b = self.point(place.route, place.segment + 1)?;
        let length = self.segment_length(place.route, place.segment);
        let t = (place.along / length).clamp(0.0, 1.0);
        let line = [
            (b.position[0] - a.position[0]) / length,
            (b.position[1] - a.position[1]) / length,
        ];
        let right = [line[1], -line[0]];
        let offset = (a.lane_offset(place.lane)
            + (b.lane_offset(place.lane) - a.lane_offset(place.lane)) * t)
            * Self::lane_side(place.lane);
        let reference: [f32; 3] = std::array::from_fn(|axis| {
            a.position[axis] + (b.position[axis] - a.position[axis]) * t
        });
        let position = [
            reference[0] + right[0] * offset,
            reference[1] + right[1] * offset,
            reference[2],
        ];
        let travel = if place.forward {
            line
        } else {
            [-line[0], -line[1]]
        };
        Some((position, travel))
    }

    /// The speed of `place`'s lane there, m/s: the nearer point's.
    pub fn lane_speed(&self, place: &Place) -> f32 {
        let length = self.segment_length(place.route, place.segment);
        let point = if place.along * 2.0 < length {
            place.segment
        } else {
            place.segment + 1
        };
        self.point(place.route, point)
            .map_or(0.0, |point| point.lane_speed(place.lane))
    }

    /// Whether a car in `lane` (the route's own numbering, 2 to 9)
    /// travelling `forward` on route `route` takes `connection`, one of its
    /// point's, as [`traffic_takes`] reads it: the lane counted on the
    /// route's own way (2 to 5) and its side's highest, and whether the
    /// target carries it the way the car goes. [`Network::junction`]'s
    /// walk and the collection's policy (`traffic_collection`) ask it
    /// alike, so both take the same branch with the same `chance`.
    pub fn takes(
        &self,
        route: usize,
        forward: bool,
        lane: usize,
        connection: &Connection,
        chance: &mut dyn FnMut() -> f32,
    ) -> bool {
        let Some(target) = self.route_index(connection.to.0) else {
            return false;
        };
        let side = |lane: usize| {
            if BACKWARD_LANES.contains(&lane) {
                lane - 4
            } else {
                lane
            }
        };
        let highest = self
            .routes
            .get(route)
            .and_then(|r| r.lanes_toward(forward).into_iter().map(side).max());
        let towards = forward != connection.flips();
        let destination = self.routes.get(target).is_some_and(|r| {
            r.lanes_toward(towards)
                .into_iter()
                .any(|l| side(l) == side(lane))
        });
        traffic_takes(
            connection.flags,
            side(lane),
            true,
            destination,
            highest,
            chance,
        )
        .0
    }

    /// The road on from point `point` of `route` for a car travelling
    /// `forward`, as its connections say: one already decided as decided,
    /// else by [`Network::takes`] on the point's draw.
    fn junction(
        &self,
        route: usize,
        point: usize,
        forward: bool,
        lane: usize,
        forks: &mut dyn Forks,
    ) -> Junction {
        let Some(at) = self.point(route, point) else {
            return Junction::End;
        };
        for &index in &at.connections {
            let Some(connection) = self.connections.get(usize::from(index)) else {
                continue;
            };
            if connection.backward() == forward {
                continue;
            }
            if connection.first_kind() == 3 {
                return Junction::End;
            }
            let Some(target) = self.route_index(connection.to.0) else {
                continue;
            };
            let take = match forks.decided(index) {
                Some(take) => take,
                None => self.takes(route, forward, lane, connection, &mut || {
                    forks.draw(route, point)
                }),
            };
            if !take {
                continue;
            }
            let target_point = usize::from(connection.to.1);
            if self.point(target, target_point).is_none() || !self.routes[target].has_traffic() {
                continue;
            }
            return Junction::Turn {
                route: target,
                point: target_point,
                forward: forward != connection.flips(),
            };
        }
        Junction::Straight
    }

    /// `0x415130`'s walk (T2.4) from `start`, point by point along its way,
    /// until at least `distance` metres of road: at each point, each of its
    /// connections serving the way (bit 18 against the walk's) is read as
    /// [`Network::junction`] reads them but with no lane in it: a first
    /// nibble of 3 ends the road; a second of 7 is passed; 2 is a join, onto
    /// its other point (the way turned with bit 23); any other a fork,
    /// taken when `chance()` is under 0.5 (free roam's odds; the original
    /// records both ways for its caller, in a random order). The point
    /// reached, or `None` where the road ends first. The second nibble is
    /// read at every point, as [`Network::walk`] reads it (ours).
    pub fn walk_roads(
        &self,
        start: RoadPoint,
        distance: f32,
        chance: &mut dyn FnMut() -> f32,
    ) -> Option<RoadPoint> {
        let mut at = start;
        let mut walked = 0.0f32;
        let mut arrived = false;
        for _ in 0..WALK_LIMIT {
            if walked >= distance {
                return Some(at);
            }
            let point = self.point(at.route, at.point)?;
            let mut turned = None;
            if !arrived {
                for &index in &point.connections {
                    let Some(connection) = self.connections.get(usize::from(index)) else {
                        continue;
                    };
                    if connection.backward() == at.forward {
                        continue;
                    }
                    if connection.first_kind() == 3 {
                        return None;
                    }
                    let kind = connection.kind();
                    if kind == 7 || (kind != 2 && chance() >= 0.5) {
                        continue;
                    }
                    let Some(target) = self.route_index(connection.to.0) else {
                        continue;
                    };
                    let target_point = usize::from(connection.to.1);
                    if self.point(target, target_point).is_some() {
                        turned = Some(RoadPoint {
                            route: target,
                            point: target_point,
                            forward: at.forward != connection.flips(),
                        });
                        break;
                    }
                }
            }
            arrived = false;
            if let Some(next) = turned {
                at = next;
                arrived = true;
                continue;
            }
            let count = self.routes.get(at.route)?.count;
            if at.forward {
                if at.point + 1 >= count {
                    return None;
                }
                walked += self.segment_length(at.route, at.point);
                at.point += 1;
            } else {
                if at.point == 0 {
                    return None;
                }
                walked += self.segment_length(at.route, at.point - 1);
                at.point -= 1;
            }
        }
        None
    }

    /// `place` moved onto point `point` of `route`, travelling `forward`, in
    /// the lane of that direction nearest the one it had; false when the
    /// route carries none that way or ends there.
    fn enter(&self, place: &mut Place, route: usize, point: usize, forward: bool) -> bool {
        let lanes = self.routes[route].lanes_toward(forward);
        // The same lane counted from the line, on the new road's side.
        let from_line = if BACKWARD_LANES.contains(&place.lane) {
            place.lane - 6
        } else {
            place.lane.saturating_sub(2)
        };
        let wanted = from_line + if forward { 2 } else { 6 };
        let Some(&lane) = lanes.iter().min_by_key(|&&lane| lane.abs_diff(wanted)) else {
            return false;
        };
        let count = self.routes[route].count;
        if forward {
            if point + 1 >= count {
                return false;
            }
            *place = Place {
                route,
                segment: point,
                along: 0.0,
                forward,
                lane,
            };
        } else {
            if point == 0 {
                return false;
            }
            *place = Place {
                route,
                segment: point - 1,
                along: self.segment_length(route, point - 1),
                forward,
                lane,
            };
        }
        true
    }

    /// A place standing on the point its way starts from (forward, at
    /// along 0) moved onto the road that point's connections take, as
    /// [`Network::walk`] takes a point it reaches: a placed car's collection
    /// decides the forks of the point it stands on (`0x42C950` hands the
    /// controller that point), which the walk, starting past it, would
    /// otherwise never meet. Whether it moved.
    pub fn turn_here(&self, place: &mut Place, forks: &mut dyn Forks) -> bool {
        if !place.forward || place.along > 0.0 {
            return false;
        }
        let Junction::Turn {
            route,
            point,
            forward,
        } = self.junction(place.route, place.segment, true, place.lane, forks)
        else {
            return false;
        };
        let mut moved = *place;
        if !self.enter(&mut moved, route, point, forward) {
            return false;
        }
        *place = moved;
        true
    }

    /// Moves `place` `distance` metres on along its lane, over the joins and
    /// forks it meets; false where the road ends (it is left there).
    pub fn advance(
        &self,
        place: &mut Place,
        distance: f32,
        chance: &mut dyn FnMut() -> f32,
    ) -> bool {
        self.walk(place, distance, &mut |_, _| chance())
    }

    /// How far along its walk `place` the car at `at` stands: the walk's
    /// lane, from the place on as far as `reach` (the collection's extent,
    /// `ai_route::reach`), the segment nearest the car across, as the
    /// collection's locator takes the nearest element (`0x4198C0`); the
    /// distance along the walk to the car's foot on it, 0 for the place
    /// itself, past the road's end for a car past it. A car is located on
    /// what lies ahead of it each refresh (`0x428030`), so its place cannot
    /// lag it round a corner and be left on a road it never took. The
    /// locator's height term (ten times the height between) is left out:
    /// a traffic car's height is stood from its place's road, so it would
    /// only hold the place where it was (ours). The forks by `draw`, as
    /// [`Network::walk`] takes them.
    pub fn locate_on_walk(
        &self,
        place: &Place,
        at: [f32; 2],
        reach: f32,
        draw: &mut dyn Forks,
    ) -> f32 {
        let mut p = *place;
        let mut walked = 0.0f32;
        let mut best = (f32::INFINITY, 0.0f32);
        for _ in 0..WALK_LIMIT {
            // The whole segment, from the end the way leaves to the end it
            // meets; the place's share of it already run, and what is left.
            let length = self.segment_length(p.route, p.segment);
            let (start, end) = if p.forward {
                (0.0, length)
            } else {
                (length, 0.0)
            };
            let (Some((a, _)), Some((b, _))) = (
                self.locate(&Place { along: start, ..p }),
                self.locate(&Place { along: end, ..p }),
            ) else {
                break;
            };
            let done = if length > 0.0 {
                ((p.along - start).abs() / length).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let room = (1.0 - done) * length;
            let d = [b[0] - a[0], b[1] - a[1]];
            let span = d[0] * d[0] + d[1] * d[1];
            let raw = if span > 0.0 {
                ((at[0] - a[0]) * d[0] + (at[1] - a[1]) * d[1]) / span
            } else {
                1.0
            };
            let t = raw.clamp(done, 1.0);
            let score = (at[0] - a[0] - d[0] * t).hypot(at[1] - a[1] - d[1] * t);
            let last = score < best.0;
            if last {
                best = (score, walked + (t - done) * length);
            }
            if walked + room >= reach {
                break;
            }
            // Over the segment's end into the next, as the walk crosses it.
            let step = room + CROSS_STEP;
            if !self.walk(&mut p, step, draw) {
                // The road ends: a car past its end is past it, so the
                // walk that follows meets the end as it did.
                if last && raw > 1.0 {
                    best.1 = walked + (raw - done) * length;
                }
                break;
            }
            walked += step;
        }
        best.1
    }

    /// [`Network::advance`] with each fork's draw asked of `draw(route,
    /// point)`, the junction's own: a car that keys its draws by the
    /// junction takes the same branch each time it meets it, as the
    /// original's controller keeps a connection's decision in its cache
    /// (`0x41CFA0`, R4).
    pub fn walk(&self, place: &mut Place, distance: f32, draw: &mut dyn Forks) -> bool {
        let mut left = distance.max(0.0);
        for _ in 0..WALK_LIMIT {
            let length = self.segment_length(place.route, place.segment);
            let count = self.routes.get(place.route).map_or(0, |route| route.count);
            if place.forward {
                let room = length - place.along;
                if left <= room {
                    place.along += left;
                    return true;
                }
                left -= room;
                let point = place.segment + 1;
                let route = place.route;
                match self.junction(route, point, true, place.lane, draw) {
                    Junction::Turn {
                        route,
                        point,
                        forward,
                    } => {
                        if !self.enter(place, route, point, forward) {
                            return false;
                        }
                    }
                    Junction::End => return false,
                    Junction::Straight => {
                        if point + 1 >= count {
                            place.along = length;
                            return false;
                        }
                        place.segment = point;
                        place.along = 0.0;
                    }
                }
            } else {
                if left <= place.along {
                    place.along -= left;
                    return true;
                }
                left -= place.along;
                let point = place.segment;
                let route = place.route;
                match self.junction(route, point, false, place.lane, draw) {
                    Junction::Turn {
                        route,
                        point,
                        forward,
                    } => {
                        if !self.enter(place, route, point, forward) {
                            return false;
                        }
                    }
                    Junction::End => return false,
                    Junction::Straight => {
                        if point == 0 {
                            place.along = 0.0;
                            return false;
                        }
                        place.segment = point - 1;
                        place.along = self.segment_length(place.route, point - 1);
                    }
                }
            }
        }
        false
    }

    /// The lane's points from the one behind `place` on, as [`Network::walk`]
    /// would take the car over them with `draw`: each route point passed
    /// (and a connection's far point where it stands apart), its distance
    /// along the walk from the first, until `reach` metres or `most` points.
    /// The road's end ends it.
    pub fn ahead(
        &self,
        place: &Place,
        reach: f32,
        most: usize,
        draw: &mut dyn Forks,
    ) -> Vec<Ahead> {
        let mut out: Vec<Ahead> = Vec::new();
        let mut p = *place;
        let mut coord = 0.0f32;
        let push = |network: &Self, p: &Place, point: usize, coord: f32, out: &mut Vec<Ahead>| {
            let Some(at) = network.point(p.route, point) else {
                return;
            };
            let count = network.routes[p.route].count;
            let spot = if point + 1 < count {
                Place {
                    segment: point,
                    along: 0.0,
                    ..*p
                }
            } else {
                Place {
                    segment: point.saturating_sub(1),
                    along: network.segment_length(p.route, point.saturating_sub(1)),
                    ..*p
                }
            };
            let Some((position, _)) = network.locate(&spot) else {
                return;
            };
            // `0x40D0B0` with the route, `0x40D300` against it: the
            // previous point's, the point's own at the route's first.
            let turn = if p.forward {
                f32::from(at.fractions[1]) / 128.0
            } else {
                let previous = point
                    .checked_sub(1)
                    .and_then(|previous| network.point(p.route, previous))
                    .unwrap_or(at);
                -f32::from(previous.fractions[1]) / 128.0
            };
            // The way's own lanes 2 to 5 (6 to 9 against the route), on its
            // right: `locate`'s offsets, the side turned with the way.
            let carried = &network.routes[p.route].lanes;
            let lanes = std::array::from_fn(|k| {
                let lane = k + 2 + if p.forward { 0 } else { 4 };
                if carried[lane] {
                    at.lane_offset(lane)
                } else {
                    f32::NAN
                }
            });
            out.push(Ahead {
                position,
                coord,
                turn,
                speed: at.lane_speed(p.lane),
                route: p.route,
                point,
                lanes,
                half_width: at.half_width,
            });
        };
        let behind = if p.forward { p.segment } else { p.segment + 1 };
        push(self, &p, behind, coord, &mut out);
        for _ in 0..WALK_LIMIT {
            if out.len() >= most || coord > reach {
                break;
            }
            let length = self.segment_length(p.route, p.segment);
            let count = self.routes.get(p.route).map_or(0, |route| route.count);
            coord += length;
            let point = if p.forward { p.segment + 1 } else { p.segment };
            push(self, &p, point, coord, &mut out);
            let route = p.route;
            match self.junction(route, point, p.forward, p.lane, draw) {
                Junction::Turn {
                    route,
                    point: target,
                    forward,
                } => {
                    if !self.enter(&mut p, route, target, forward) {
                        break;
                    }
                    // The connection's far point, where it stands apart.
                    let from = out.last().map_or([0.0; 3], |last| last.position);
                    let before = out.len();
                    push(self, &p, target, coord, &mut out);
                    if out.len() > before {
                        let last = out.len() - 1;
                        let gap = distance2(
                            [from[0], from[1]],
                            [out[last].position[0], out[last].position[1]],
                        );
                        if gap < 0.01 {
                            out.pop();
                        } else {
                            coord += gap;
                            out[last].coord = coord;
                        }
                    }
                }
                Junction::End => break,
                Junction::Straight => {
                    if p.forward {
                        if point + 1 >= count {
                            break;
                        }
                        p.segment = point;
                        p.along = 0.0;
                    } else {
                        if point == 0 {
                            break;
                        }
                        p.segment = point - 1;
                        p.along = self.segment_length(p.route, point - 1);
                    }
                }
            }
        }
        out
    }

    /// A place on point `point` of `route`, travelling `forward`, in `lane`
    /// if the route carries it that way.
    pub fn place_at(
        &self,
        route: usize,
        point: usize,
        forward: bool,
        lane: usize,
    ) -> Option<Place> {
        let routes = self.routes.get(route)?;
        if !routes.lanes_toward(forward).contains(&lane) {
            return None;
        }
        if point + 1 < routes.count {
            Some(Place {
                route,
                segment: point,
                along: 0.0,
                forward,
                lane,
            })
        } else if point > 0 && point < routes.count {
            Some(Place {
                route,
                segment: point - 1,
                along: self.segment_length(route, point - 1),
                forward,
                lane,
            })
        } else {
            None
        }
    }

    /// Point `point` of `route`: whether a car may be placed there heading
    /// that way (flag bit 25 or 26; which is which is open, so either).
    pub fn placeable(&self, route: usize, point: usize) -> bool {
        self.point(route, point)
            .is_some_and(|point| point.flags & (3 << 25) != 0)
    }

    /// Whether any car can be placed on this network (the push's group 42):
    /// some enabled road (kind 0) with a lane has a point with flag bit 25
    /// or 26 (`0x417C60`'s test). `enabled` is the filed bit 6, which a
    /// race's load recomputes (`0x5E41A0`); on every drag file both say
    /// every route (ours). Bits 25 and 26 are never written at load.
    pub fn has_placements(&self) -> bool {
        self.routes.iter().any(|route| {
            route.has_traffic()
                && route.kind == 0
                && (0..route.count).any(|point| self.placeable_route_point(route, point))
        })
    }

    fn placeable_route_point(&self, route: &Route, point: usize) -> bool {
        self.points
            .get(route.first + point)
            .is_some_and(|point| point.flags & (3 << 25) != 0)
    }

    /// A place's race coordinate: its segment's two points' `+0x08`,
    /// interpolated by `along` over the segment's length as [`Self::locate`]
    /// does, whichever way the car travels; on a lap race (`lap` Some) the
    /// step taken through [`race_delta`] and the result brought into
    /// `[0, lap)`, so a segment across the seam does not read the middle of
    /// the lap. Ours: it stands for each car's `+0x8FC` from the race
    /// route's projection (`0x5DA410`), exact at the points.
    pub fn coord(&self, place: &Place, lap: Option<f32>) -> f32 {
        let (Some(a), Some(b)) = (
            self.point(place.route, place.segment),
            self.point(place.route, place.segment + 1),
        ) else {
            return self
                .point(place.route, place.segment)
                .map_or(0.0, |point| point.coord);
        };
        let t = (place.along / self.segment_length(place.route, place.segment)).clamp(0.0, 1.0);
        let coord = a.coord + race_delta(b.coord, a.coord, lap) * t;
        match lap {
            Some(length) if length > 0.0 => coord.rem_euclid(length),
            _ => coord,
        }
    }

    /// `0x415130(results, 1, start, distance, dir, 0)`, the exact walk
    /// (canon 8 of the push's group 45). `remaining` is `distance`, plus the
    /// start's own segment going against the route; each step takes the
    /// current point's segment (`+0x10`, to the next point in the route's
    /// order) and arrives at the point once under 0, so a forward walk stops
    /// at the point before the distance and a backward one at the point past
    /// it. Otherwise the point's connections serving the way (bit 18 against
    /// it, under the file's count) are read in order: a first nibble of 3 is
    /// a dead end, arriving at the point itself; at a point with bit 25 a
    /// second nibble of 7 is passed and 2 is a join onto its point, the way
    /// turned by bit 23 and `remaining` carried by the stored direction;
    /// anything else, and every connection at a point without bit 25, is a
    /// fork: the straight on is pushed at the queue's front, the branch at
    /// the front when its first nibble is 0, else at the back (`race`; free
    /// roam draws at 0.5), and the path ends there. Moving on, the point
    /// reached must carry bit 11, 25 or 27 for a forward call, 18, 26 or 28
    /// for a backward one (the call's way, `0x5D8BF0`, `0x5D8C40`), as must
    /// a join's point, or the path is dropped and the queue's front popped.
    /// None when the queue empties, after more pops than connections, or
    /// after the road list's routes x 1024 steps. `walk_roads` stays the
    /// outrun's.
    pub fn walk_queue(
        &self,
        start: RoadPoint,
        distance: f32,
        race: bool,
        draw: &mut dyn FnMut() -> f32,
    ) -> Option<RoadPoint> {
        let segment = |at: RoadPoint| self.point(at.route, at.point).map_or(0.0, |p| p.length);
        let call_forward = start.forward;
        let continues = |at: RoadPoint| {
            let bits = if call_forward {
                1 << 11 | 1 << 25 | 1 << 27
            } else {
                1 << 18 | 1 << 26 | 1 << 28
            };
            self.point(at.route, at.point)
                .is_some_and(|p| p.flags & bits != 0)
        };
        let mut queue: std::collections::VecDeque<Path> = std::collections::VecDeque::new();
        let mut path = Some(Path {
            at: start,
            remaining: distance + if start.forward { 0.0 } else { segment(start) },
        });
        let mut pops = 0usize;
        let limit = self
            .routes
            .iter()
            .filter(|route| route.enabled && route.kind == 0)
            .count()
            * 1024;
        for _ in 0..limit.max(1) {
            let Some(mut current) = path.take() else {
                pops += 1;
                if pops > self.connections.len() {
                    return None;
                }
                path = Some(queue.pop_front()?);
                continue;
            };
            let point = self.point(current.at.route, current.at.point)?;
            current.remaining -= point.length;
            if current.remaining < 0.0 {
                return Some(current.at);
            }
            // The connections serving the way.
            let mut next: Option<Path> = None;
            let mut forked = false;
            let mut dead = false;
            for &index in &point.connections {
                let Some(connection) = self.connections.get(usize::from(index)) else {
                    continue;
                };
                if connection.backward() == current.at.forward {
                    continue;
                }
                if connection.first_kind() == 3 {
                    current.remaining = -1.0;
                    dead = true;
                    break;
                }
                let Some(route) = self.route_index(connection.to.0) else {
                    continue;
                };
                let target = RoadPoint {
                    route,
                    point: usize::from(connection.to.1),
                    forward: current.at.forward != connection.flips(),
                };
                let Some(q) = self.point(target.route, target.point) else {
                    continue;
                };
                let carried = point.length + current.remaining
                    - ((q.position[0] - point.position[0]) * point.tangent[0]
                        + (q.position[1] - point.position[1]) * point.tangent[1]);
                let bit25 = point.flags >> 25 & 1 != 0;
                if bit25 && connection.kind() == 7 {
                    continue;
                }
                if bit25 && connection.kind() == 2 {
                    next = Some(Path {
                        at: target,
                        remaining: carried,
                    });
                    break;
                }
                // A fork: the straight on at the front, the branch at the
                // front or the back.
                let ahead = self.step_on(current.at);
                if let Some(at) = ahead {
                    if queue.len() < QUEUE {
                        queue.push_front(Path {
                            at,
                            remaining: current.remaining,
                        });
                    }
                }
                let front = if race {
                    connection.first_kind() == 0
                } else {
                    draw() < 0.5
                };
                if queue.len() < QUEUE {
                    let branch = Path {
                        at: target,
                        remaining: carried,
                    };
                    if front {
                        queue.push_front(branch);
                    } else {
                        queue.push_back(branch);
                    }
                }
                forked = true;
                break;
            }
            if forked {
                continue;
            }
            if dead {
                path = continues(current.at).then_some(current);
                continue;
            }
            if let Some(joined) = next {
                path = continues(joined.at).then_some(joined);
                continue;
            }
            path = self
                .step_on(current.at)
                .filter(|&at| continues(at))
                .map(|at| Path {
                    at,
                    remaining: current.remaining,
                });
        }
        None
    }

    /// The next point in `at`'s way (`0x401CC0`), none at the route's end.
    fn step_on(&self, at: RoadPoint) -> Option<RoadPoint> {
        let count = self.routes.get(at.route)?.count;
        let point = if at.forward {
            (at.point + 1 < count).then_some(at.point + 1)?
        } else {
            at.point.checked_sub(1)?
        };
        Some(RoadPoint { point, ..at })
    }
}

#[cfg(test)]
mod on_road_tests {
    /// Run 0085's yard under the shortcut's jump, record 139, is no road
    /// the traffic drives, nor the tunnel or the ramp past it; the road the
    /// Miata rolled off in record 220 and the hill road the Sentra rolled
    /// on in record 40 are.
    #[test]
    fn the_yard_is_no_road() {
        let Ok(bytes) = std::fs::read("../nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin") else {
            return;
        };
        let network = super::Network::parse(&bytes).expect("the routes");
        assert!(!network.on_road([-1034.0, -1402.1, 13.77]), "the yard");
        assert!(!network.on_road([-988.0, -1406.0, 20.4]), "the tunnel");
        assert!(network.on_road([-235.0, -304.0, 22.3]), "record 220's road");
        assert!(
            network.on_road([-2139.4, 1988.6, 209.5]),
            "record 40's hill road"
        );
        // The same road 20 m under it is not.
        assert!(!network.on_road([-235.0, -304.0, 2.3]));
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    const FREE_ROAM: &str = "../nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin";

    fn network() -> Option<Network> {
        let bytes = std::fs::read(FREE_ROAM).ok()?;
        Some(Network::parse(&bytes).expect("the free-roam routes"))
    }

    /// A place located on its walk (`0x4198C0` over what lies ahead): at
    /// the Casino's 127-degree fork from route 444 into 784 (the sweep's
    /// turn-round, item 168), a car past the corner on 784 has its place
    /// carried onto 784 beside it, where the old progress along 444's line
    /// left it short of the corner; a car behind its place leaves it.
    #[test]
    fn a_place_is_located_on_its_walk() {
        let Some(network) = network() else {
            return;
        };
        let (Some(from), Some(to)) = (network.route_index(444), network.route_index(784)) else {
            return;
        };
        let place = Place {
            route: from,
            segment: 10,
            along: 14.3,
            forward: true,
            lane: 4,
        };
        let mut take = |_: usize, _: usize| 0.0;
        let beyond = Place {
            route: to,
            segment: 11,
            along: 0.5 * network.segment_length(to, 11),
            forward: true,
            lane: 4,
        };
        let (at, _) = network.locate(&beyond).unwrap();
        let progress = network.locate_on_walk(&place, [at[0], at[1]], 125.0, &mut take);
        let mut walked = place;
        assert!(network.walk(&mut walked, progress, &mut take));
        assert_eq!(walked.route, to, "{walked:?}");
        let (there, _) = network.locate(&walked).unwrap();
        assert!(
            (there[0] - at[0]).hypot(there[1] - at[1]) < 1.0,
            "{there:?} {at:?}"
        );
        let (behind, _) = network
            .locate(&Place {
                along: 2.0,
                ..place
            })
            .unwrap();
        assert_eq!(
            network.locate_on_walk(&place, [behind[0], behind[1]], 125.0, &mut take),
            0.0
        );
    }

    /// The counts TRAFFIC.md T2 reads, and route 101's first point.
    #[test]
    fn the_network_reads() {
        let Some(network) = network() else {
            return;
        };
        assert_eq!(network.routes.len(), 855);
        assert_eq!(network.points.len(), 10_603);
        assert_eq!(network.connections.len(), 3_289);
        assert_eq!(network.intersections.len(), 38);
        assert!(network
            .intersections
            .iter()
            .all(|crossing| crossing.kind == 1));
        let with_lanes = network
            .routes
            .iter()
            .filter(|route| route.has_traffic())
            .count();
        assert_eq!(with_lanes, 477);
        let route = network.route_index(101).expect("route 101");
        let point = network.point(route, 0).expect("its first point");
        assert!((point.position[0] + 2396.58).abs() < 0.01);
        assert!((point.position[2] - 204.125).abs() < 0.001);
        assert!((point.lane_offset(4) - 3.35).abs() < 0.01);
        assert!((point.lane_offset(8) - 3.58).abs() < 0.01);
        assert_eq!((point.lane_speed(4), point.lane_speed(8)), (20.0, 20.0));
        assert_eq!(network.routes[route].lanes_toward(true), vec![4]);
        assert_eq!(network.routes[route].lanes_toward(false), vec![8]);
    }

    /// Each direction's lane lies on its own right: the two cars on route
    /// 101's first point stand on opposite sides of the line, each with the
    /// line on its left.
    #[test]
    fn each_lane_lies_on_its_own_right() {
        let Some(network) = network() else {
            return;
        };
        let route = network.route_index(101).unwrap();
        let ahead = network.place_at(route, 0, true, 4).expect("lane 4");
        let back = Place {
            lane: 8,
            forward: false,
            ..ahead
        };
        let line = network.point(route, 0).unwrap().position;
        for place in [ahead, back] {
            let (position, travel) = network.locate(&place).expect("located");
            let right = [travel[1], -travel[0]];
            let across = (position[0] - line[0]) * right[0] + (position[1] - line[1]) * right[1];
            assert!(across > 3.0, "lane {} stands {across} m right", place.lane);
        }
    }

    /// A car in lane 4 near route 101's end drives over the join at point
    /// 55 onto route 102 and on along it.
    #[test]
    fn a_car_drives_over_a_join() {
        let Some(network) = network() else {
            return;
        };
        let route = network.route_index(101).unwrap();
        let mut place = network
            .place_at(route, 50, true, 4)
            .expect("lane 4 at point 50");
        let mut never = || 1.0;
        let mut driven = vec![101u16];
        let mut last = network.locate(&place).unwrap().0;
        for _ in 0..40 {
            if !network.advance(&mut place, 10.0, &mut never) {
                break;
            }
            let id = network.routes[place.route].id;
            if driven.last() != Some(&id) {
                driven.push(id);
            }
            let (position, _) = network.locate(&place).unwrap();
            let step = (position[0] - last[0]).hypot(position[1] - last[1]);
            assert!(step < 25.0, "a {step} m jump onto {id}");
            last = position;
        }
        assert_eq!(&driven[..2], &[101, 102], "{driven:?}");
    }

    /// The nearest traffic point to route 101's first is itself.
    #[test]
    fn the_nearest_point_is_found() {
        let Some(network) = network() else {
            return;
        };
        let route = network.route_index(101).unwrap();
        let position = network.point(route, 0).unwrap().position;
        let (found, point, distance) = network
            .nearest([position[0] + 1.0, position[1]], 30.0)
            .expect("a point");
        assert!(distance <= 1.01, "{distance}");
        let at = network.point(found, point).unwrap().position;
        assert!((at[0] - position[0]).hypot(at[1] - position[1]) < 2.1);
    }
}
