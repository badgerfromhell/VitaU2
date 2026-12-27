//! A race's route and a car's place on it (item 127): the path network of
//! the track's `Paths<id>.bin`, the race's route built through it from the
//! track's waypoints as the original builds it, a car's coordinate along
//! it, its laps and progress, and whether it is going the wrong way
//! (`tools/research-races/RACES.md` R2, checked here against
//! `SPEED2.EXE`).
//!
//! **The network** (`0x5D9A90`, `0x5D5630`): the path points (`0x34148`,
//! 0x18 bytes: x and y, the route at `+0x08`, two distances at `+0x0A`
//! and `+0x0B`, three neighbouring points from `+0x0C`), the path routes
//! (`0x34149`, 0xDC bytes: their points from `+0x1C` to `+0x1E`, up to
//! four routes on at each end from `+0x24` and `+0x44` with the way each is
//! entered, a cost `+0x64`, the end points `+0x88` and `+0x90`, a box
//! `+0x98`, the tracks let in or kept out `+0xAC`, and the barrier links
//! `+0xBC`), the tracks' waypoints (`0x3414C`, 0x110 bytes: the track at
//! `+0`, the count `+2`, a loop `+3`, the points from `+8`), the barrier
//! links (`0x3414D`: up to four group hashes from `+0x14`) and the zones
//! (`0x3414A`, `shops::parse_zones`).
//!
//! **The route** (`0x5E5BB0`): for each pair of the track's waypoints in
//! turn, the path route nearest each (`0x5D57A0` over every point), and a
//! search from the first to the second through the routes on at each end
//! (`0x5D53D0`: at most 16 routes and 10 deep, the cheapest by `+0x64`,
//! none twice, none a track's filter keeps out, none with an active
//! barrier link); the routes found appended in order, each with the way it
//! is driven, the first pair's taken from the waypoints' way against the
//! route's own. Each route is then a Catmull-Rom curve (`0x5D5090`) through
//! its points, the controls past its ends from its neighbours in the race
//! (`0x5E48B0`), measured in 16 steps an interval (`0x5778D0`), and laid
//! end to end (`0x5D52C0`): a route starts where its entry point projects
//! onto the routes before it. The total is the last route's end.
//!
//! **The branches** (`0x5E5BB0`'s second half, when the track's byte `+4`
//! is set): the shortcuts and parallel roads, laid as groups past the first
//! (at most 16 groups, 128 routes). For each route of each group in turn
//! (the groups added included), each route on from the end it leaves by
//! that has no curve yet: its entry end projected on everything laid
//! (`0x5DED90`) is the entry coordinate, and a search from it (`0x5D53D0`,
//! 15 deep, no target) ends at the first laid route it meets entered the
//! way the race drives it, never through one; that route's coordinate where
//! the race enters it (`+0x74` or `+0x78`, 0 allowed only on a loop, as
//! the total) is the exit, taken when it is at or past the entry and the
//! coordinate gained is at least half the routes' cost. The group is laid
//! as the first (`0x5E48B0`, not wrapped, its neighbours within the group),
//! then laid again with the scale (exit - entry) / its length, so its
//! coordinate runs from the entry to the exit along its own curve
//! (`0x5D52C0`). The total, the checkpoints and the minimap's line are the
//! first group's; a car's place is sought over every group. The track's
//! byte `+5` is the race's width (`+0x20`, `0x88F2B8`).
//!
//! **A car's place** (`0x5D9E30`): the nearest path point of the race's
//! routes, kept while the car is within 128 m of where it was; the nearer
//! end of the nearer segment beside it (`0x5D5A00`, `0x5D4E30`); a
//! neighbour or a point within 128 m if it is nearer by its distance plus 1
//! and a quarter of every metre of route coordinate past 40 between them
//! (bytes `+0x0A` and `+0x0B`); then the curve's parameter by Newton's steps
//! from that point (`0x5774C0`, within 0.05 m), the coordinate
//! `(w - origin) x scale + start`, its share of the total, and the curve's
//! way there in the race's direction.
//!
//! **Progress** (`0x5F7C30`): the car's share as a percentage crosses a
//! checkpoint forward when it was behind it and is now within 25 of it at
//! or past it (`0x5EE150`, the difference wrapped at 50 on a loop,
//! `0x5D5D10`), backward the other way; the finish's checkpoint (the start's
//! on a circuit) counts a lap forward and takes one back backward, never
//! under the most made less one. The progress is the lap and the share
//! since the start (`0x5EE9B0`). The start's checkpoint is the
//! `ForwardStartLine` marker projected (`0x5EE4F0`, `0x5EE620`), the
//! finish's on a sprint `ForwardFinishLine`.
//!
//! **The wrong way** (`0x600710`, kept by the player's update `0x602650` at
//! the player's `+0x248`): the car's heading 110 degrees or more off the
//! route's way, 10 more allowed once warned; under 10 mph that holds as it
//! was; above, its travel too must be 110 off, and a new warning wants all
//! four wheels down (the car's `+0x424`, inferred). A zone of type 0 (the
//! first containing of types 0 to 3, `0x5DED10`) clears it and one of type 1
//! gives the way instead; Region G has none. Ours: the angles by `atan2`,
//! not the original's arcsine table (`0x43E6D0`), a few units of 65,536
//! apart. A zone of type 3 puts the car back on its way ([`recovery`],
//! `0x5FBE00`, N84), Bayview's PCDEMO ones placing nothing; no zone of
//! type 2 is authored.

use crate::shops::{parse_zones, Zone};

const POINTS: u32 = 0x0003_4148;
const ROUTES: u32 = 0x0003_4149;
const LAYOUTS: u32 = 0x0003_414C;
const LINKS: u32 = 0x0003_414D;
const POINT_BYTES: usize = 0x18;
const ROUTE_BYTES: usize = 0xDC;
const LAYOUT_BYTES: usize = 0x110;
const LINK_BYTES: usize = 0x24;

/// `0x5D53D0`'s limits: routes in a search and its depth (`0x5E5BB0`).
const SEARCH_ROUTES: usize = 16;
const SEARCH_DEPTH: i32 = 10;
/// `0x5E5BB0`'s branch search: 15 deep (its fourth local word), the coordinate
/// gained at least half the cost (`0x784260`), at most 16 groups and 128
/// routes.
const BRANCH_DEPTH: i32 = 15;
const BRANCH_GAIN: f32 = 0.5;
const GROUPS: usize = 16;
const GROUPED_ROUTES: usize = 128;
/// `0x5778D0(0x10)`: samples an interval.
const SAMPLES: usize = 16;
/// `0x5D9E30`'s Newton tolerance (`0x3D4CCCCD`) and `0x5774C0`'s passes.
const TOLERANCE: f64 = 0.05;
const PASSES: usize = 998;
/// `0x784540`: past this from where a place was, its point is sought again.
const RESEEK: f32 = 128.0;
/// `0x7864D8`, `0x784D28`: an alternate seed's allowance.
const ALTERNATE_FREE: f32 = 40.0;
const ALTERNATE_RATE: f32 = 0.25;
/// `0x78B018`: a checkpoint's reach, percent.
const CROSSING_REACH: f32 = 25.0;
/// `0x7A51C0`, `0x785B80`: a loop's percentage wraps past these.
const WRAP: f32 = 50.0;
/// `0x5EE620`'s fallbacks: the start at 5, a sprint's finish 95 on.
const START_FALLBACK: f32 = 5.0;
const FINISH_FALLBACK: f32 = 95.0;
/// `0x600710`: 110 and 10 degrees as 65,536ths of a turn
/// (`trunc(trunc(a x 65536) / 360)`), and 10 mph (`0x7A5580`, `0x78426C`).
pub const WRONG: u16 = 20_024;
pub const STILL_WRONG: u16 = 1_820;
pub const WRONG_SPEED_MPH: f32 = 10.0;
pub const MPH: f32 = 2.237;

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
    u32_at(bytes, at).map(f32::from_bits)
}

/// Every chunk `id`'s payload, through the containers.
fn chunk(bytes: &[u8], id: u32) -> Option<(usize, usize)> {
    fn walk(bytes: &[u8], start: usize, end: usize, id: u32) -> Option<(usize, usize)> {
        let mut at = start;
        while at + 8 <= end {
            let (chunk, size) = (u32_at(bytes, at)?, u32_at(bytes, at + 4)? as usize);
            let next = (at + 8).checked_add(size).filter(|next| *next <= end)?;
            if chunk == id {
                return Some((at + 8, size));
            }
            if chunk & 0x8000_0000 != 0 {
                if let Some(found) = walk(bytes, at + 8, next, id) {
                    return Some(found);
                }
            }
            at = next;
        }
        None
    }
    walk(bytes, 0, bytes.len(), id)
}

/// A path point (`0x34148`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathPoint {
    pub position: [f32; 2],
    pub route: usize,
    /// `+0x0A`, `+0x0B`: from twice the first a car's seed tries the
    /// neighbours, from twice the second the points within 128 m; 0xFF in
    /// the first, neither.
    pub near: u8,
    pub far: u8,
    /// `+0x0C`, `+0x0E`, `+0x10`, -1 none.
    pub neighbours: [i16; 3],
    /// `+0x14`: its coordinate along the race, stamped as the route is
    /// built (`0x5D52C0`).
    pub coordinate: f32,
}

/// A route on from one end of another, and the way it is entered (0 its own
/// way, 1 against it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adjacent {
    pub route: usize,
    pub direction: u8,
}

/// A path route (`0x34149`).
#[derive(Clone, Debug, PartialEq)]
pub struct PathRoute {
    pub name: String,
    /// Its points, `first..end` of the network's.
    pub first: usize,
    pub end: usize,
    /// The routes on before its first point (0) and after its last (1).
    pub sides: [Vec<Adjacent>; 2],
    /// `+0x64`.
    pub cost: f32,
    /// `+0x88`, `+0x90`: where it begins and ends.
    pub ends: [[f32; 2]; 2],
    /// `+0x98`, `+0xA0`.
    pub bounds: [[f32; 2]; 2],
    /// `+0xAC`, `+0xAD`, `+0xAE`: the tracks let in, or kept out.
    pub include: Vec<u16>,
    pub exclude: Vec<u16>,
    /// `+0xBC`, `+0xBE`: its barrier links.
    pub links: Vec<usize>,
}

impl PathRoute {
    /// `0x5D4F60`: whether track `id` may take it.
    pub fn admits(&self, id: u16) -> bool {
        if !self.include.is_empty() {
            return self.include.contains(&id);
        }
        !self.exclude.contains(&id)
    }
}

/// A track's waypoints (`0x3414C`).
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub id: u16,
    pub waypoints: Vec<[f32; 2]>,
    /// `+3`: the route closes on itself.
    pub looped: bool,
    /// `+4`: the branch groups are laid past the first.
    pub branches: bool,
    /// `+5`: the race's width, metres (`0x5E5BB0`'s `+0x20`).
    pub width: f32,
}

/// A `Paths<id>.bin`.
#[derive(Clone, Debug, PartialEq)]
pub struct Paths {
    pub points: Vec<PathPoint>,
    pub routes: Vec<PathRoute>,
    pub layouts: Vec<Layout>,
    /// Each barrier link's group hashes.
    pub links: Vec<Vec<u32>>,
    pub zones: Vec<Zone>,
}

impl Paths {
    pub fn parse(bytes: &[u8]) -> Option<Paths> {
        let (at, size) = chunk(bytes, POINTS)?;
        let points = (0..size / POINT_BYTES)
            .map(|index| {
                let p = at + POINT_BYTES * index;
                Some(PathPoint {
                    position: [f32_at(bytes, p)?, f32_at(bytes, p + 4)?],
                    route: usize::from(u16_at(bytes, p + 0x08)?),
                    near: *bytes.get(p + 0x0A)?,
                    far: *bytes.get(p + 0x0B)?,
                    neighbours: [
                        i16_at(bytes, p + 0x0C)?,
                        i16_at(bytes, p + 0x0E)?,
                        i16_at(bytes, p + 0x10)?,
                    ],
                    coordinate: f32_at(bytes, p + 0x14)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let (at, size) = chunk(bytes, ROUTES)?;
        let routes = (0..size / ROUTE_BYTES)
            .map(|index| {
                let r = at + ROUTE_BYTES * index;
                let name = bytes
                    .get(r..r + 0x10)?
                    .split(|&b| b == 0)
                    .next()
                    .map(|name| String::from_utf8_lossy(name).into_owned())
                    .unwrap_or_default();
                let side = |which: usize| -> Option<Vec<Adjacent>> {
                    let count = usize::from((*bytes.get(r + 0x22 + which)?).min(4));
                    (0..count)
                        .map(|k| {
                            let e = r + 0x24 + 0x20 * which + 8 * k;
                            Some(Adjacent {
                                route: usize::from(u16_at(bytes, e)?),
                                direction: *bytes.get(e + 2)?,
                            })
                        })
                        .collect()
                };
                let (include, exclude) = (*bytes.get(r + 0xAC)?, *bytes.get(r + 0xAD)?);
                let ids = |count: u8| -> Option<Vec<u16>> {
                    (0..usize::from(count))
                        .map(|k| u16_at(bytes, r + 0xAE + 2 * k))
                        .collect()
                };
                let links = i16_at(bytes, r + 0xBC)?.clamp(0, 15) as usize;
                Some(PathRoute {
                    name,
                    first: i16_at(bytes, r + 0x1C)?.max(0) as usize,
                    end: i16_at(bytes, r + 0x1E)?.max(0) as usize,
                    sides: [side(0)?, side(1)?],
                    cost: f32_at(bytes, r + 0x64)?,
                    ends: [
                        [f32_at(bytes, r + 0x88)?, f32_at(bytes, r + 0x8C)?],
                        [f32_at(bytes, r + 0x90)?, f32_at(bytes, r + 0x94)?],
                    ],
                    bounds: [
                        [f32_at(bytes, r + 0x98)?, f32_at(bytes, r + 0x9C)?],
                        [f32_at(bytes, r + 0xA0)?, f32_at(bytes, r + 0xA4)?],
                    ],
                    include: if include > 0 {
                        ids(include)?
                    } else {
                        Vec::new()
                    },
                    exclude: if include == 0 && exclude > 0 {
                        ids(exclude)?
                    } else {
                        Vec::new()
                    },
                    links: (0..links)
                        .map(|k| i16_at(bytes, r + 0xBE + 2 * k).map(|l| l.max(0) as usize))
                        .collect::<Option<Vec<_>>>()?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let layouts = chunk(bytes, LAYOUTS).map_or_else(Vec::new, |(at, size)| {
            (0..size / LAYOUT_BYTES)
                .filter_map(|index| {
                    let l = at + LAYOUT_BYTES * index;
                    let count = usize::from(*bytes.get(l + 2)?).min(32);
                    Some(Layout {
                        id: u16_at(bytes, l)?,
                        waypoints: (0..count)
                            .map(|k| {
                                Some([
                                    f32_at(bytes, l + 8 + 8 * k)?,
                                    f32_at(bytes, l + 12 + 8 * k)?,
                                ])
                            })
                            .collect::<Option<Vec<_>>>()?,
                        looped: *bytes.get(l + 3)? != 0,
                        branches: *bytes.get(l + 4)? != 0,
                        width: f32::from(*bytes.get(l + 5)?),
                    })
                })
                .collect()
        });
        let links = chunk(bytes, LINKS).map_or_else(Vec::new, |(at, size)| {
            (0..size / LINK_BYTES)
                .map(|index| {
                    let k = at + LINK_BYTES * index;
                    let count = usize::from(bytes.get(k + 0x11).copied().unwrap_or(0).min(4));
                    (0..count)
                        .filter_map(|h| u32_at(bytes, k + 0x14 + 4 * h))
                        .collect()
                })
                .collect()
        });
        Some(Paths {
            points,
            routes,
            layouts,
            links,
            zones: parse_zones(bytes),
        })
    }

    /// `0x5D57A0` over every route (mode 0): the nearest point, the first
    /// of equals.
    fn nearest_any(&self, q: [f32; 2]) -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for route in &self.routes {
            for index in route.first..route.end.min(self.points.len()) {
                let d = distance(self.points[index].position, q);
                if best.is_none_or(|(_, b)| d < b) {
                    best = Some((index, d));
                }
            }
        }
        best.map(|(index, _)| index)
    }
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn normalise(v: [f32; 2]) -> [f32; 2] {
    let length = v[0].hypot(v[1]);
    if length > 0.0 {
        [v[0] / length, v[1] / length]
    } else {
        [1.0, 0.0]
    }
}

/// A route's curve (`0x56FFA0`'s Catmull-Rom, mode 2): controls of x, y, a
/// height 0 and the length along it so far, the parameter unclamped.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    controls: Vec<[f64; 4]>,
}

impl Curve {
    /// Control `k`, the ends run straight on beyond the first and last.
    fn control(&self, k: i64) -> [f64; 4] {
        let n = self.controls.len() as i64;
        if k < 0 {
            let (a, b) = (self.controls[0], self.controls[1]);
            std::array::from_fn(|j| a[j] + k as f64 * (b[j] - a[j]))
        } else if k >= n {
            let (a, b) = (self.controls[n as usize - 2], self.controls[n as usize - 1]);
            std::array::from_fn(|j| b[j] + (k - n + 1) as f64 * (b[j] - a[j]))
        } else {
            self.controls[k as usize]
        }
    }

    /// `0x570640`: the curve at `t`, or its slope.
    fn eval(&self, t: f64, slope: bool) -> [f64; 4] {
        let index = t.floor();
        let u = t - index;
        let i = index as i64;
        let [p0, p1, p2, p3] = [i - 1, i, i + 1, i + 2].map(|k| self.control(k));
        std::array::from_fn(|j| {
            let c1 = (p2[j] - p0[j]) * 0.5;
            let c2 = p0[j] - 2.5 * p1[j] + 2.0 * p2[j] - 0.5 * p3[j];
            let c3 = -0.5 * p0[j] + 1.5 * p1[j] - 1.5 * p2[j] + 0.5 * p3[j];
            if slope {
                c1 + 2.0 * c2 * u + 3.0 * c3 * u * u
            } else {
                p1[j] + c1 * u + c2 * u * u + c3 * u * u * u
            }
        })
    }

    /// `0x5778D0(16)`: each control's length along the curve from the
    /// first, sixteen straight steps an interval.
    fn measure(&mut self) {
        let mut total = 0.0;
        let last = self.controls.len() - 1;
        for k in 0..self.controls.len() {
            self.controls[k][3] = total;
            if k < last {
                let mut previous = self.eval(k as f64, false);
                for step in 1..=SAMPLES {
                    let point = self.eval(k as f64 + step as f64 / SAMPLES as f64, false);
                    total += ((point[0] - previous[0]).powi(2)
                        + (point[1] - previous[1]).powi(2)
                        + (point[2] - previous[2]).powi(2))
                    .sqrt();
                    previous = point;
                }
            }
        }
    }

    /// The curve's points between lengths `a` and `b`, four to a control
    /// interval (ours, for the minimap's line).
    fn points_between(&self, a: f64, b: f64) -> Vec<[f32; 2]> {
        let (lo, hi) = (a.min(b), a.max(b));
        let n = self.controls.len();
        let mut out = Vec::new();
        for step in 0..(n.saturating_sub(1) * 4 + 1) {
            let t = step as f64 / 4.0;
            let k = (t.floor() as usize).min(n - 1);
            let next = (k + 1).min(n - 1);
            let u = t - k as f64;
            let length = self.controls[k][3] + (self.controls[next][3] - self.controls[k][3]) * u;
            if length + 0.5 < lo || length - 0.5 > hi {
                continue;
            }
            let point = self.eval(t, false);
            out.push([point[0] as f32, point[1] as f32]);
        }
        out
    }

    /// `0x5774C0`: the parameter nearest `q`, from `t0`, by Newton's steps
    /// held to 1 and halved each time they turn back.
    fn project(&self, q: [f32; 2], t0: f64) -> f64 {
        let mut t = t0;
        let (mut limit, mut previous_step, mut previous_error) = (1.0f64, 0.0f64, 0.0f64);
        for _ in 0..PASSES {
            let point = self.eval(t, false);
            let slope = self.eval(t, true);
            let speed = (slope[0].powi(2) + slope[1].powi(2) + slope[2].powi(2)).sqrt();
            if speed == 0.0 {
                return t;
            }
            let error = ((f64::from(q[0]) - point[0]) * slope[0]
                + (f64::from(q[1]) - point[1]) * slope[1]
                - point[2] * slope[2])
                / speed;
            if error.abs() < TOLERANCE {
                return t;
            }
            if previous_step != 0.0 && -((error - previous_error) / previous_step) == 0.0 {
                return t;
            }
            let step = (error / speed).clamp(-limit, limit);
            t += step;
            if step * previous_step < 0.0 {
                limit *= 0.5;
            }
            previous_step = step;
            previous_error = error;
        }
        t
    }
}

/// A path route as the race drives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub route: usize,
    /// 0 its own way, 1 against it.
    pub direction: u8,
    pub curve: Curve,
    /// `+0x70`, `+0x6C`: the curve's length at its first point, and from
    /// there to its last.
    pub origin: f32,
    pub span: f32,
    /// `+0x74`, `+0x7C`: its coordinate at its first point, and the way the
    /// coordinate runs along it.
    pub start: f32,
    pub scale: f32,
    /// `+0x80`: the coordinate where the race enters it (`0x5D52C0`'s
    /// third argument), which a branch's search reads as its exit.
    pub entry: f32,
}

/// A branch group (`0x5E5BB0`'s groups past the first, `+0x30 + 0x18 n`):
/// its routes, its length laid at scale 1 (`+0x08`), the coordinates it
/// leaves and rejoins the race at (`+0x0C`, `+0x10`) and its scale
/// (`+0x14`).
#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    pub sections: Vec<Section>,
    pub length: f32,
    pub entry: f32,
    pub exit: f32,
    pub scale: f32,
}

/// What a branch's search ends at: each route laid, with the way the race
/// drives it and its coordinate where the race enters it; the entry's
/// coordinate; and the loop's total.
struct Goal {
    laid: Vec<Option<(u8, f32)>>,
    entry: f32,
    looped: bool,
    total: f32,
}

/// A car's place on the route (the car's `+0x8D8`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    /// `+0x18`: its point, none off the route.
    seed: Option<usize>,
    /// `+0x1C`: the curve's parameter.
    t: f64,
    /// `+0x08`: where it was asked for.
    query: [f32; 2],
    /// `+0x10`: the curve's point.
    pub point: [f32; 2],
    /// `+0x24`, `+0x20`: its coordinate and that over the route's total.
    pub coordinate: f32,
    pub share: f32,
    /// `+0x28`: the route's way there, the race's.
    pub tangent: [f32; 2],
}

impl Place {
    pub fn on_route(&self) -> bool {
        self.seed.is_some()
    }

    /// `+0x08`: where it was last asked for (`0x5DA330`'s query).
    pub fn query(&self) -> [f32; 2] {
        self.query
    }

    /// `0x5DA3D0`'s `+0x18 = 0`: its point forgotten, so the next
    /// projection seeks the nearest point over every route (`0x5D57A0`).
    pub fn forget(&mut self) {
        self.seed = None;
    }

    /// Its share as a percentage, as the race reads it (`+0x8F8 x 100`).
    pub fn percent(&self) -> f32 {
        self.share * 100.0
    }

    /// The road its point lies on, the path point's `+0x08` (`0x5DA330`'s
    /// cached point); 0 off the route.
    pub fn road(&self, route: &RaceRoute) -> i32 {
        self.seed
            .and_then(|seed| route.paths.points.get(seed))
            .map_or(0, |point| point.route as i32)
    }
}

/// The race's route.
#[derive(Clone, Debug, PartialEq)]
pub struct RaceRoute {
    pub paths: Paths,
    pub sections: Vec<Section>,
    /// The groups past the first, when the track's `+4` lays them.
    pub branches: Vec<Branch>,
    /// `+0x18`: the last route's end.
    pub total: f32,
    pub looped: bool,
    /// The track's `+5`, metres.
    pub width: f32,
}

impl RaceRoute {
    /// The route's line for the minimap (ours: the original's highlight is
    /// not read): each section's stretch of its curve, in the race's order.
    pub fn lines(&self) -> Vec<Vec<[f32; 2]>> {
        self.sections
            .iter()
            .map(|section| {
                let a = f64::from(section.origin);
                let mut points = section.curve.points_between(a, a + f64::from(section.span));
                if section.direction == 1 {
                    points.reverse();
                }
                points
            })
            .filter(|points| points.len() >= 2)
            .collect()
    }

    /// The route of track `id` (`0x5E5BB0`, the first section), driven
    /// forward, the barrier links holding any of `active` closed.
    pub fn build(paths: Paths, id: u16, active: &[u32]) -> Option<RaceRoute> {
        Self::build_way(paths, id, active, false)
    }

    /// The route of track `id` the way it is raced: backward, its
    /// waypoints' pairs traversed the other way (`0x5E5BB0` under its
    /// direction argument, R2).
    pub fn build_way(paths: Paths, id: u16, active: &[u32], backward: bool) -> Option<RaceRoute> {
        let mut layout = paths.layouts.iter().find(|layout| layout.id == id)?.clone();
        if backward {
            layout.waypoints.reverse();
        }
        let closed: Vec<bool> = paths
            .links
            .iter()
            .map(|hashes| hashes.iter().any(|hash| active.contains(hash)))
            .collect();
        let mut list: Vec<(usize, u8)> = Vec::new();
        for pair in layout.waypoints.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let from = paths.nearest_any(a)?;
            let route_a = paths.points[from].route;
            let direction = match list.last() {
                Some(&(_, direction)) => direction,
                None => {
                    let route = paths.routes.get(route_a)?;
                    let p = |k: usize| paths.points[k].position;
                    let way = if from + 1 < route.end {
                        normalise([p(from + 1)[0] - p(from)[0], p(from + 1)[1] - p(from)[1]])
                    } else {
                        normalise([p(from)[0] - p(from - 1)[0], p(from)[1] - p(from - 1)[1]])
                    };
                    let towards = normalise([b[0] - a[0], b[1] - a[1]]);
                    u8::from(towards[0] * way[0] + towards[1] * way[1] <= 0.0)
                }
            };
            let to = paths.points[paths.nearest_any(b)?].route;
            let mut search = Search {
                cost: 0.0,
                bound: 9_999_999.0,
                target: Some(to),
                limit: SEARCH_DEPTH,
                exit: 0.0,
                path: Vec::new(),
            };
            if !search.run(&paths, &closed, id, route_a, direction, 0, None) {
                return None;
            }
            for (route, direction) in search.path {
                if list.last().is_some_and(|&(last, _)| last == route)
                    || (layout.looped && list.first().is_some_and(|&(first, _)| first == route))
                {
                    continue;
                }
                if list.iter().any(|&(seen, _)| seen == route) {
                    return None;
                }
                list.push((route, direction));
            }
        }
        if list.is_empty() {
            return None;
        }
        let mut built = RaceRoute {
            paths,
            sections: Vec::new(),
            branches: Vec::new(),
            total: 1.0,
            looped: layout.looped,
            width: layout.width,
        };
        built.lay(&list)?;
        if layout.branches {
            built.lay_branches(&closed, id, list.len());
        }
        Some(built)
    }

    /// `0x5E48B0` for the first group: each route's curve and its place
    /// along the race, wrapped on a loop.
    fn lay(&mut self, list: &[(usize, u8)]) -> Option<()> {
        let count = list.len();
        let mut end = 0.0f32;
        for k in 0..count {
            let section = self.lay_one(list, k, count, self.looped, 1.0)?;
            end = section.entry + section.span;
            self.stamp(&section);
            self.sections.push(section);
        }
        self.total = end.max(1.0);
        Some(())
    }

    /// `0x5E48B0`'s route `k` of `list` at `scale`: its controls from its
    /// neighbours in the list (indices taken modulo `modulo`, the first
    /// group's count, as `0x5E48B0` takes them for every group), wrapped
    /// when `wrap`; its start where its entry projects on every route laid
    /// but itself (`0x5DED90`), and its coordinate `0x5D52C0`'s.
    fn lay_one(
        &self,
        list: &[(usize, u8)],
        k: usize,
        modulo: usize,
        wrap: bool,
        scale: f32,
    ) -> Option<Section> {
        let count = list.len();
        let (route_index, direction) = list[k];
        let paths = &self.paths;
        let route = paths.routes.get(route_index)?;
        let p = |index: usize| paths.points[index].position;
        let delta = |a: [f32; 2], b: [f32; 2]| [a[0] - b[0], a[1] - b[1]];
        // The neighbour's points by the junction: back into the route
        // before, on into the route after.
        let outward = |neighbour: usize, entered: u8, before: bool| {
            let r = &paths.routes[neighbour];
            let at_end = (entered == 0) == before;
            if at_end {
                delta(p(r.end - 2), p(r.end - 1))
            } else {
                delta(p(r.first + 1), p(r.first))
            }
        };
        let modulo = modulo.max(1);
        let previous = (k > 0 || wrap).then(|| list[(k + modulo - 1) % modulo]);
        let next = (k + 1 < count || wrap).then(|| list[(k + 1) % modulo]);
        let add = |a: [f32; 2], b: [f32; 2]| [a[0] + b[0], a[1] + b[1]];
        let mut before = None;
        let mut after = None;
        if let Some((neighbour, entered)) = previous {
            let d = outward(neighbour, entered, true);
            if direction == 0 {
                before = Some(add(route.ends[0], d));
            } else {
                after = Some(add(route.ends[1], d));
            }
        }
        if let Some((neighbour, entered)) = next {
            let d = outward(neighbour, entered, false);
            if direction == 0 {
                after = Some(add(route.ends[1], d));
            } else {
                before = Some(add(route.ends[0], d));
            }
        }
        let (first, last) = (route.first, route.end);
        if last < first + 2 || last > paths.points.len() {
            return None;
        }
        // `0x5D5090`: the controls, the ends straight on when no
        // neighbour gives them.
        let before = before.unwrap_or_else(|| {
            let d = delta(p(first + 1), p(first));
            [route.ends[0][0] - d[0], route.ends[0][1] - d[1]]
        });
        let after = after.unwrap_or_else(|| {
            let d = delta(p(last - 2), p(last - 1));
            [route.ends[1][0] - d[0], route.ends[1][1] - d[1]]
        });
        let mut controls = Vec::with_capacity(last - first + 2);
        controls.push([f64::from(before[0]), f64::from(before[1]), 0.0, 0.0]);
        for index in first..last {
            controls.push([f64::from(p(index)[0]), f64::from(p(index)[1]), 0.0, 0.0]);
        }
        controls.push([f64::from(after[0]), f64::from(after[1]), 0.0, 0.0]);
        let mut curve = Curve { controls };
        curve.measure();
        let n = (last - first) as f64;
        let origin = curve.eval(1.0, false)[3] as f32;
        let span = (curve.eval(n, false)[3] as f32) - origin;
        // `0x5DED90`: where its entry projects onto the routes laid, its own
        // curve freed first.
        let at = route.ends[usize::from(direction != 0)];
        let entry = if self.sections.is_empty() {
            0.0
        } else {
            let mut place = Place::default();
            self.project_except(&mut place, at, Some(route_index));
            place.coordinate
        };
        // `0x5D52C0`: `+0x74`, `+0x7C` from the end the race enters by.
        let end = entry + scale * span;
        let (start, signed) = if direction == 0 {
            (entry, scale)
        } else {
            (end, -scale)
        };
        Some(Section {
            route: route_index,
            direction,
            curve,
            origin,
            span,
            start,
            scale: signed,
            entry,
        })
    }

    /// `0x5D52C0`: each of a section's points' coordinate (`+0x14`).
    fn stamp(&mut self, section: &Section) {
        let route = &self.paths.routes[section.route];
        let (first, last) = (route.first, route.end);
        for index in first..last {
            let w = section.curve.eval((index - first + 1) as f64, false)[3] as f32;
            self.paths.points[index].coordinate =
                (w - section.origin) * section.scale + section.start;
        }
    }

    /// Each route with a curve (`+0xA8`): the way the race drives it and its
    /// coordinate where the race enters it.
    fn laid(&self) -> Vec<Option<(u8, f32)>> {
        let mut laid = vec![None; self.paths.routes.len()];
        for section in self.all_sections() {
            if let Some(slot) = laid.get_mut(section.route) {
                *slot = Some((section.direction, section.entry));
            }
        }
        laid
    }

    /// Every group's sections, the first group's first (`0x5D57A0` mode 1's
    /// order).
    pub fn all_sections(&self) -> impl Iterator<Item = &Section> {
        self.sections.iter().chain(
            self.branches
                .iter()
                .flat_map(|branch| branch.sections.iter()),
        )
    }

    /// `0x5E5BB0`'s groups past the first (the module's notes); `modulo`
    /// the first group's count.
    fn lay_branches(&mut self, closed: &[bool], id: u16, modulo: usize) {
        let mut group = 0;
        while group < 1 + self.branches.len() {
            let list: Vec<(usize, u8)> = if group == 0 {
                self.sections
                    .iter()
                    .map(|s| (s.route, s.direction))
                    .collect()
            } else {
                self.branches[group - 1]
                    .sections
                    .iter()
                    .map(|s| (s.route, s.direction))
                    .collect()
            };
            for (route, direction) in list {
                // On from the end it leaves by, as the search goes.
                let side = usize::from(direction == 0);
                let adjacent = self.paths.routes[route].sides[side].clone();
                for next in adjacent {
                    if 1 + self.branches.len() >= GROUPS {
                        break;
                    }
                    let laid = self.laid();
                    if laid.get(next.route).is_none_or(|slot| slot.is_some()) {
                        continue;
                    }
                    let Some(neighbour) = self.paths.routes.get(next.route) else {
                        continue;
                    };
                    let at = neighbour.ends[usize::from(next.direction != 0)];
                    let mut place = Place::default();
                    self.project(&mut place, at);
                    let goal = Goal {
                        laid,
                        entry: place.coordinate,
                        looped: self.looped,
                        total: self.total,
                    };
                    let mut search = Search {
                        cost: 0.0,
                        bound: 9_999_999.0,
                        target: None,
                        limit: BRANCH_DEPTH,
                        exit: 0.0,
                        path: Vec::new(),
                    };
                    if !search.run(
                        &self.paths,
                        closed,
                        id,
                        next.route,
                        next.direction,
                        0,
                        Some(&goal),
                    ) {
                        continue;
                    }
                    let grouped = self.all_sections().count();
                    let room = GROUPED_ROUTES.saturating_sub(grouped);
                    let list: Vec<(usize, u8)> = search.path.into_iter().take(room).collect();
                    if list.is_empty() {
                        continue;
                    }
                    self.branches.push(Branch {
                        sections: Vec::new(),
                        length: 0.0,
                        entry: goal.entry,
                        exit: search.exit,
                        scale: 1.0,
                    });
                    let b = self.branches.len() - 1;
                    let Some(end) = self.lay_branch(b, &list, modulo, 1.0) else {
                        self.branches.pop();
                        continue;
                    };
                    // `+0x08`: the group laid at scale 1, from the entry to
                    // its last route's end (I: `0x5E48B0` returns what the
                    // x87 stack holds after its last `0x5D52C0`; read as
                    // that route's end, as the first group's total is).
                    let length = end - goal.entry;
                    let scale = (search.exit - goal.entry) / length;
                    self.branches[b].length = length;
                    self.branches[b].scale = scale;
                    if self.lay_branch(b, &list, modulo, scale).is_none() {
                        self.branches.pop();
                    }
                }
            }
            group += 1;
        }
    }

    /// `0x5E48B0` for branch `b` at `scale`, not wrapped: each route laid
    /// in turn over its earlier lay (or added), its own curve left out of
    /// its entry's projection; the last route's end.
    fn lay_branch(
        &mut self,
        b: usize,
        list: &[(usize, u8)],
        modulo: usize,
        scale: f32,
    ) -> Option<f32> {
        let mut end = 0.0;
        for k in 0..list.len() {
            let section = self.lay_one(list, k, modulo, false, scale)?;
            end = section.entry + scale * section.span;
            self.stamp(&section);
            let sections = &mut self.branches[b].sections;
            if k < sections.len() {
                sections[k] = section;
            } else {
                sections.push(section);
            }
        }
        Some(end)
    }

    /// The section that drives `route`, if the race takes it in any group
    /// (`+0xA8`), `except` treated as not laid.
    fn section_of(&self, route: usize, except: Option<usize>) -> Option<&Section> {
        if except == Some(route) {
            return None;
        }
        self.all_sections().find(|section| section.route == route)
    }

    /// `0x5D57A0` over the race's routes (mode 1, every group): the nearest
    /// point of a route whose box `radius` reaches; the first found, then
    /// only nearer.
    fn nearest(&self, q: [f32; 2], radius: f32, except: Option<usize>) -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for section in self.all_sections() {
            if except == Some(section.route) {
                continue;
            }
            let route = &self.paths.routes[section.route];
            let [low, high] = route.bounds;
            if !(low[0] - radius <= q[0]
                && q[0] <= high[0] + radius
                && low[1] - radius <= q[1]
                && q[1] <= high[1] + radius)
            {
                continue;
            }
            for index in route.first..route.end {
                let d = distance(self.paths.points[index].position, q);
                if best.is_none_or(|(_, b)| d < b) {
                    best = Some((index, d));
                }
            }
        }
        best.map(|(index, _)| index)
    }

    /// `0x5D4E30`: `q` from the segment `a` to `b`, and which end is nearer
    /// along it (1 for `b`).
    fn segment(a: [f32; 2], b: [f32; 2], q: [f32; 2]) -> (f32, usize) {
        let ab = [b[0] - a[0], b[1] - a[1]];
        let aq = [q[0] - a[0], q[1] - a[1]];
        let bq = [q[0] - b[0], q[1] - b[1]];
        let from_a = ab[0] * aq[0] + ab[1] * aq[1];
        let from_b = -(bq[1] * ab[1] + bq[0] * ab[0]);
        if from_a <= 0.0 {
            return (aq[0].hypot(aq[1]), 0);
        }
        if from_b <= 0.0 {
            return (bq[0].hypot(bq[1]), 1);
        }
        (
            (ab[1] * aq[0] - ab[0] * aq[1]).abs() / ab[0].hypot(ab[1]),
            usize::from(from_b < from_a),
        )
    }

    /// `0x5D5A00`: from point `seed`, the nearer of the segments before and
    /// after it, and that segment's nearer end.
    fn seed_segment(&self, q: [f32; 2], seed: usize) -> (f32, Option<usize>) {
        let points = &self.paths.points;
        let route = &self.paths.routes[points[seed].route];
        let mut best = (9_999_999.0f32, None);
        if seed != route.first {
            let (d, which) = Self::segment(points[seed - 1].position, points[seed].position, q);
            if d < 9_999_999.0 {
                best = (d, Some(seed - 1 + which));
            }
        }
        if seed + 1 >= route.end {
            return best;
        }
        let (d, which) = Self::segment(points[seed].position, points[seed + 1].position, q);
        if best.0 <= d {
            return best;
        }
        (d, Some(seed + which))
    }

    /// `0x5D5CD0`: a coordinate's difference, wrapped by the total on a
    /// loop.
    pub fn coordinate_delta(&self, a: f32, b: f32) -> f32 {
        let d = a - b;
        if self.looped {
            if d < -0.5 * self.total {
                return d + self.total;
            }
            if 0.5 * self.total < d {
                return d - self.total;
            }
        }
        d
    }

    /// `0x5D5D10`: a percentage's difference, wrapped at 50 on a loop.
    pub fn percent_delta(&self, a: f32, b: f32) -> f32 {
        let d = a - b;
        if self.looped {
            if d < -WRAP {
                return d + 100.0;
            }
            if WRAP < d {
                return d - 100.0;
            }
        }
        d
    }

    /// `0x5D9E30`: `place` at `q`.
    pub fn project(&self, place: &mut Place, q: [f32; 2]) {
        self.project_except(place, q, None);
    }

    /// `0x5D9E30` with route `except`'s curve freed (`0x5E48B0` frees a
    /// route's curve before it projects the route's entry).
    fn project_except(&self, place: &mut Place, q: [f32; 2], except: Option<usize>) {
        let mut seed = match place.seed {
            Some(seed) if distance(q, place.query) <= RESEEK => Some(seed),
            _ => self.nearest(q, 1.0e8, except),
        };
        let Some(start) = seed else {
            *place = Place {
                query: q,
                point: q,
                tangent: [1.0, 0.0],
                ..Place::default()
            };
            return;
        };
        let (mut d, found) = self.seed_segment(q, start);
        seed = found;
        let Some(mut seed) = seed else {
            *place = Place {
                query: q,
                point: q,
                tangent: [1.0, 0.0],
                ..Place::default()
            };
            return;
        };
        let points = &self.paths.points;
        let near = points[seed].near;
        if near != 0xFF {
            let far = f32::from(points[seed].far);
            let try_seed = |candidate: usize, d: &mut f32, seed: &mut usize| {
                if self.section_of(points[candidate].route, except).is_none() {
                    return;
                }
                let (d2, found) = self.seed_segment(q, candidate);
                let Some(found) = found else {
                    return;
                };
                if points[found].near == 0xFF {
                    return;
                }
                let gap = self
                    .coordinate_delta(points[*seed].coordinate, points[found].coordinate)
                    .abs();
                let cost = d2 + 1.0 + ((gap - ALTERNATE_FREE) * ALTERNATE_RATE).max(0.0);
                if cost < *d {
                    *d = cost;
                    *seed = found;
                }
            };
            if 2.0 * d < far {
                if f32::from(near) <= 2.0 * d {
                    for neighbour in points[seed].neighbours {
                        if let Ok(neighbour) = usize::try_from(neighbour) {
                            if neighbour < points.len() {
                                try_seed(neighbour, &mut d, &mut seed);
                            }
                        }
                    }
                }
            } else if let Some(candidate) = self.nearest(q, RESEEK, except) {
                try_seed(candidate, &mut d, &mut seed);
            }
        }
        let route_index = points[seed].route;
        let Some(section) = self.section_of(route_index, except) else {
            *place = Place {
                query: q,
                point: q,
                tangent: [1.0, 0.0],
                ..Place::default()
            };
            return;
        };
        let route = &self.paths.routes[route_index];
        let t0 = if place.seed != Some(seed) || place.t == 0.0 {
            (seed - route.first + 1) as f64
        } else {
            place.t
        };
        let t = section.curve.project(q, t0);
        let point = section.curve.eval(t, false);
        let slope = section.curve.eval(t, true);
        let mut tangent = normalise([slope[0] as f32, slope[1] as f32]);
        if section.scale < 0.0 {
            tangent = [-tangent[0], -tangent[1]];
        }
        let coordinate = (point[3] as f32 - section.origin) * section.scale + section.start;
        *place = Place {
            seed: Some(seed),
            t,
            query: q,
            point: [point[0] as f32, point[1] as f32],
            coordinate,
            share: coordinate / self.total,
            tangent,
        };
    }

    /// `0x5EE4F0`: a marker's checkpoint, the percentage of its projection,
    /// or `fallback` without one.
    pub fn checkpoint(&self, marker: Option<[f32; 2]>, fallback: f32) -> f32 {
        match marker {
            Some(at) => {
                let mut place = Place::default();
                self.project(&mut place, at);
                place.percent()
            }
            None if fallback > 100.0 => fallback - 100.0,
            None => fallback,
        }
    }
}

/// `0x5D53D0`'s search state: the cost so far, the best found's, the route
/// sought (none for a branch, which ends at any laid route), the depth
/// allowed, a branch's exit coordinate and the routes taken with the way
/// each was entered.
#[derive(Clone, Debug, PartialEq)]
struct Search {
    cost: f32,
    bound: f32,
    target: Option<usize>,
    limit: i32,
    exit: f32,
    path: Vec<(usize, u8)>,
}

impl Search {
    #[allow(clippy::too_many_arguments)]
    fn run(
        &mut self,
        paths: &Paths,
        closed: &[bool],
        id: u16,
        route: usize,
        direction: u8,
        depth: i32,
        goal: Option<&Goal>,
    ) -> bool {
        if self.path.len() == SEARCH_ROUTES {
            return false;
        }
        let Some(record) = paths.routes.get(route) else {
            return false;
        };
        if !record.admits(id) {
            return false;
        }
        if self.path.iter().any(|&(seen, _)| seen == route) && Some(route) != self.target {
            return false;
        }
        if record
            .links
            .iter()
            .any(|&link| closed.get(link).copied().unwrap_or(false))
        {
            return false;
        }
        // A branch's end: a laid route entered the way the race drives it,
        // at or past the entry, the coordinate gained at least half the
        // cost; never through one.
        if self.target.is_none() {
            if let Some(&(way, entered)) = goal.and_then(|goal| goal.laid.get(route)?.as_ref()) {
                let goal = goal.expect("laid read from the goal");
                if direction != way {
                    return false;
                }
                let mut exit = entered;
                if exit == 0.0 {
                    if !goal.looped {
                        return false;
                    }
                    exit = goal.total;
                }
                if goal.entry <= exit && BRANCH_GAIN <= (exit - goal.entry) / self.cost {
                    self.exit = exit;
                    return true;
                }
                return false;
            }
        }
        self.path.push((route, direction));
        self.cost += record.cost;
        if Some(route) == self.target {
            return true;
        }
        if depth + 1 > self.limit || self.cost > self.bound {
            return false;
        }
        // On from the end it leaves by: after its last point going its own
        // way, before its first going against it.
        let side = usize::from(direction == 0);
        let mut best: Option<Search> = None;
        for next in &record.sides[side] {
            let mut trial = self.clone();
            if trial.run(
                paths,
                closed,
                id,
                next.route,
                next.direction,
                depth + 1,
                goal,
            ) && best.as_ref().is_none_or(|best| trial.cost < best.cost)
            {
                trial.bound = trial.cost;
                self.bound = trial.cost;
                best = Some(trial);
            }
        }
        match best {
            Some(best) => {
                *self = best;
                true
            }
            None => false,
        }
    }
}

/// A racer's laps and progress (`0x5F7C30`'s `+0x08`, `+0x09`, `+0x14`,
/// `+0x1C`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    pub lap: i32,
    pub most: i32,
    previous: Option<f32>,
    /// The lap and the share since the start.
    pub value: f32,
}

/// What a frame's move did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crossing {
    Forward,
    Backward,
}

/// The race's checkpoints, percentages: the start's and the finish's, the
/// same on a circuit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Checkpoints {
    pub start: f32,
    pub finish: f32,
}

impl Checkpoints {
    /// `0x5EE620`, forward: the start line's projection or 5; on a sprint
    /// the finish line's or 95 on from the start.
    pub fn of(route: &RaceRoute, start: Option<[f32; 2]>, finish: Option<[f32; 2]>) -> Self {
        let start = route.checkpoint(start, START_FALLBACK);
        let finish = match finish {
            Some(_) => route.checkpoint(finish, start + FINISH_FALLBACK),
            None => start,
        };
        Checkpoints { start, finish }
    }
}

impl Progress {
    /// `0x5EE150`: whether moving to `now` from `previous` crosses
    /// `checkpoint`, percentages.
    pub fn crossing(
        route: &RaceRoute,
        previous: f32,
        now: f32,
        checkpoint: f32,
    ) -> Option<Crossing> {
        let d = route.percent_delta(now, checkpoint);
        let edge = route.percent_delta(previous, checkpoint);
        if d.abs() > CROSSING_REACH {
            return None;
        }
        if edge < 0.0 && d >= 0.0 {
            Some(Crossing::Forward)
        } else if edge >= 0.0 && d < 0.0 {
            Some(Crossing::Backward)
        } else {
            None
        }
    }

    /// `0x5EE9B0`: the share since the start at `percent`.
    pub fn fraction(route: &RaceRoute, checkpoints: &Checkpoints, percent: f32) -> f32 {
        if checkpoints.finish == checkpoints.start {
            let mut f = route.percent_delta(percent, checkpoints.finish);
            if f < 0.0 {
                f += 100.0;
            }
            f * 0.01
        } else {
            let f = (percent - checkpoints.start) / (checkpoints.finish - checkpoints.start);
            if f > 1.0 {
                f - 1.0
            } else {
                f
            }
        }
    }

    /// One frame at `place`: a lap on crossing the finish's checkpoint
    /// forward, one back backward but never under the most less one; then
    /// the progress.
    pub fn update(
        &mut self,
        route: &RaceRoute,
        checkpoints: &Checkpoints,
        place: &Place,
    ) -> Option<Crossing> {
        let percent = place.percent();
        let previous = self.previous.unwrap_or(percent);
        let crossed = Self::crossing(route, previous, percent, checkpoints.finish);
        match crossed {
            Some(Crossing::Forward) => {
                self.lap += 1;
                self.most = self.most.max(self.lap);
            }
            Some(Crossing::Backward) => {
                self.lap = (self.lap - 1).max(self.most - 1);
            }
            None => {}
        }
        self.value = self.lap as f32 + Self::fraction(route, checkpoints, percent);
        self.previous = Some(percent);
        crossed
    }
}

/// An angle in the original's 65,536ths of a turn.
pub fn angle16(x: f32, y: f32) -> u16 {
    let turn = y.atan2(x).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
    ((turn * 65_536.0).round() as u32 & 0xFFFF) as u16
}

/// Two angles' shortest difference, 0 to half a turn.
fn apart(a: u16, b: u16) -> u16 {
    let d = a.wrapping_sub(b);
    if d > 0x8000 {
        d.wrapping_neg()
    } else {
        d
    }
}

/// The car as the wrong way's test reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Car {
    /// Radians (`+0x40C`).
    pub heading: f32,
    /// `+0x70`, `+0x74`.
    pub velocity: [f32; 2],
    /// `+0x42C`, along the car.
    pub forward: f32,
    /// `+0x424`: its wheels down (inferred).
    pub wheels_down: usize,
}

/// `0x43DB50("PCDEMO")`: the name of Bayview's 61 type 3 zones, which
/// `0x5FBE00` refuses (N84).
pub const PCDEMO: u32 = 0x7285_58D7;

/// `0x5FBE00`'s speed for the car it places (`0x8021CC`, N38's 8 m/s).
pub const RECOVERY_SPEED: f32 = 8.0;

/// Where `0x5FBE00` puts a car that a type 3 zone holds (N84): the zone's
/// centre, on the zone's direction, at [`RECOVERY_SPEED`], a ghost
/// (`0x5FBD60`). The install's only four not named PCDEMO are Region D's,
/// one place in 4401's, 4402's, 4404's and its free roam's paths: a
/// polygon from (827, -1212) to (860, -1193) that turns a car entering it
/// round, put at (835.05, -1214.87) just south of it, heading south.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recovery {
    pub position: [f32; 2],
    /// Radians, as the car's heading (forward `cos`, `sin`).
    pub heading: f32,
}

/// The zone `0x600710` reads at a place: of kinds 0 to 3 in turn, the first
/// kind with a zone holding it.
fn route_zone<'a>(place: &Place, zones: &'a [Zone]) -> Option<&'a Zone> {
    (0..4u32).find_map(|kind| {
        zones
            .iter()
            .find(|zone| zone.kind == kind && zone.contains(place.query))
    })
}

/// `0x5FBE00` on a type 3 zone: a placement when the zone is not PCDEMO's
/// and has no height (`+0x14`); a zone with one asks of the car
/// (`+0x5CC`, `+0x68`) what is not read, and none is authored.
fn recovers(zone: &Zone) -> bool {
    zone.kind == 3 && zone.name_hash != PCDEMO && zone.height == 0.0
}

/// `0x600710`'s call of `0x5FBE00`: the placement a type 3 zone makes of the
/// car at `place`, on the route.
pub fn recovery(place: &Place, zones: &[Zone]) -> Option<Recovery> {
    if !place.on_route() {
        return None;
    }
    route_zone(place, zones)
        .filter(|zone| recovers(zone))
        .map(|zone| Recovery {
            position: zone.centre,
            heading: zone.direction[1].atan2(zone.direction[0]),
        })
}

/// `0x600710`: whether the car at `place` is going the wrong way, it having
/// been (`previous`) or not; `zones` the network's.
pub fn wrong_way(previous: bool, place: &Place, zones: &[Zone], car: &Car) -> bool {
    if !place.on_route() {
        return false;
    }
    let mut way = angle16(place.tangent[0], place.tangent[1]);
    if let Some(zone) = route_zone(place, zones) {
        match zone.kind {
            0 => return false,
            1 => way = angle16(zone.direction[0], zone.direction[1]),
            // `0x5FBE00` (N84): a placement answers the warning
            // ([`recovery`], Region D's four); Bayview's PCDEMO zones place
            // nothing and the test goes on. No type 2 is authored.
            3 if recovers(zone) => return false,
            _ => {}
        }
    }
    let heading = angle16(car.heading.cos(), car.heading.sin());
    let allowance = if previous { STILL_WRONG } else { 0 };
    if apart(way, heading).saturating_add(allowance) < WRONG {
        return false;
    }
    if (car.forward * MPH).abs() <= WRONG_SPEED_MPH {
        return previous;
    }
    let travel = angle16(car.velocity[0], car.velocity[1]);
    if apart(way, travel).saturating_add(allowance) < WRONG {
        return false;
    }
    previous || car.wheels_down >= 4
}

/// `0x602650`'s start check: metres behind the start (`0x7A5568`) and the
/// speed backing along the route (`0x7A556C`) past which it asks the reset.
pub const BEHIND_START: f32 = 30.0;
pub const BACKING: f32 = 1.0;
/// `0x784258` and `0x78425C`: a share to a percentage and back.
const HUNDRED: f32 = 100.0;
const HUNDREDTH: f32 = 0.01;

/// `0x602650` (`0x60267E..0x602722`), the player's update while racing
/// (`race+0` 4): on a route that does not loop (`0x88F2BC` clear, a
/// sprint's or a drag's), the car behind the start's checkpoint (`race+0xBF8`
/// at `race+0xBF6`, `start`) by more than [`BEHIND_START`] metres along the
/// route (its total `0x88F2B0` times the percentages' gap, `+0x8F8` times
/// 100, kept as an `f32`, over 100) and backing along the route's way
/// (`+0x900`) faster than [`BACKING`] (its velocity `+0x70`, `velocity`)
/// asks its reset (`+0x96C`), as `0x604740` does. Each test strict.
pub fn behind_start(route: &RaceRoute, start: f32, place: &Place, velocity: [f32; 2]) -> bool {
    if route.looped {
        return false;
    }
    let gap = start - place.share * HUNDRED;
    if gap <= 0.0 {
        return false;
    }
    let metres = f64::from(route.total) * f64::from(gap) * f64::from(HUNDREDTH);
    let backing = -(f64::from(place.tangent[0]) * f64::from(velocity[0])
        + f64::from(place.tangent[1]) * f64::from(velocity[1]));
    metres > f64::from(BEHIND_START) && backing > f64::from(BACKING)
}

/// `0x7A5570`: metres between the car and its point on the route past which
/// a drag on [`DRAG_STRIPS`] asks the reset (`0x5EAEC0`).
pub const OFF_DRAG_STRIP: f32 = 30.0;

/// `0x5EAEC0`'s tracks (`0x89E7A0`, `0x5EAED7..0x5EAEE5`): 4400 to 4404,
/// Region D's drags, and 4709, the drag strip.
pub const DRAG_STRIPS: [std::ops::RangeInclusive<u32>; 2] = [0x1130..=0x1134, 0x1265..=0x1265];

/// `0x5EAEC0`, beside [`behind_start`] in `0x602650`'s racing branch: in a
/// drag (`0x89E7D8`, `0x890108`) on one of [`DRAG_STRIPS`], the car where it
/// was last projected (the place's query, `+0x8E0`) over
/// [`OFF_DRAG_STRIP`] from its point on the route (`+0x8E8`) asks its reset
/// (`+0x96C`). Strict, as the executable's `fcomp`.
pub fn off_drag_strip(track: u32, place: &Place) -> bool {
    if !DRAG_STRIPS.iter().any(|strips| strips.contains(&track)) {
        return false;
    }
    let dx = f64::from(place.query[0]) - f64::from(place.point[0]);
    let dy = f64::from(place.query[1]) - f64::from(place.point[1]);
    dx.hypot(dy) > f64::from(OFF_DRAG_STRIP)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROUTES: &str = "../nfsu2/TRACKS/ROUTESL4RG";

    fn paths(track: u16) -> Option<Paths> {
        Paths::parse(&std::fs::read(format!("{ROUTES}/Paths{track}.bin")).ok()?)
    }

    fn markers() -> Option<Vec<crate::test_track::Marker>> {
        let bytes = std::fs::read(format!("{ROUTES}/TrackPosMarkersAll.bin")).ok()?;
        Some(crate::test_track::parse_markers(&bytes))
    }

    /// `0x5EAEC0` on the drag strip, 4709: the pole on the route asks
    /// nothing; 40 m to its side asks the reset, 20 m does not; the same
    /// 40 m on a drag track not in the list asks nothing.
    #[test]
    fn a_car_off_the_drag_strip_is_reset() {
        let (Some(strip), Some(markers)) = (paths(4709), markers()) else {
            return;
        };
        let route = RaceRoute::build(strip, 4709, &[]).expect("the route");
        let track = crate::test_track::Track::from_markers(&markers, 4709).unwrap();
        let (pole, _) = track.pole();
        let mut place = Place::default();
        route.project(&mut place, [pole[0], pole[1]]);
        assert!(!off_drag_strip(4709, &place));
        let side = |metres: f32| {
            let mut at = place;
            let normal = [-place.tangent[1], place.tangent[0]];
            at.query = [
                place.point[0] + normal[0] * metres,
                place.point[1] + normal[1] * metres,
            ];
            at
        };
        assert!(off_drag_strip(4709, &side(40.0)));
        assert!(!off_drag_strip(4709, &side(20.0)));
        assert!(off_drag_strip(4402, &side(40.0)));
        assert!(!off_drag_strip(4201, &side(40.0)));
        assert!(!off_drag_strip(4405, &side(40.0)));
    }

    /// `0x602650`'s start check on the drag strip, 4709, which does not
    /// loop: the pole, just behind the start, asks nothing; 40 m further
    /// back, backing down the strip at 2 m/s asks the reset, driving up it
    /// or standing does not, nor 20 m back; the circuit, 4705, a loop,
    /// never asks.
    #[test]
    fn a_car_backing_away_from_a_sprints_start_is_reset() {
        let (Some(strip), Some(markers)) = (paths(4709), markers()) else {
            return;
        };
        let route = RaceRoute::build(strip, 4709, &[]).expect("the route");
        let track = crate::test_track::Track::from_markers(&markers, 4709).unwrap();
        let checkpoints = Checkpoints::of(
            &route,
            Some(track.start.point),
            track.finish.as_ref().map(|line| line.point),
        );
        let (pole, _) = track.pole();
        let mut at_pole = Place::default();
        route.project(&mut at_pole, [pole[0], pole[1]]);
        let way = at_pole.tangent;
        let back = |speed: f32| [-way[0] * speed, -way[1] * speed];
        assert!(!behind_start(
            &route,
            checkpoints.start,
            &at_pole,
            back(20.0)
        ));
        // From the start's checkpoint back along the route's way.
        let start_metres = checkpoints.start * 0.01 * route.total;
        let behind = |metres: f32| {
            let mut place = Place::default();
            route.project(&mut place, [pole[0], pole[1]]);
            for _ in 0..4 {
                let off = place.coordinate - (start_metres - metres);
                let to = [
                    place.point[0] - place.tangent[0] * off,
                    place.point[1] - place.tangent[1] * off,
                ];
                route.project(&mut place, to);
            }
            place
        };
        let far = behind(40.0);
        assert!(behind_start(&route, checkpoints.start, &far, back(2.0)));
        assert!(!behind_start(&route, checkpoints.start, &far, back(0.9)));
        assert!(!behind_start(&route, checkpoints.start, &far, [0.0, 0.0]));
        assert!(!behind_start(
            &route,
            checkpoints.start,
            &far,
            [way[0] * 2.0, way[1] * 2.0]
        ));
        let near = behind(20.0);
        assert!(!behind_start(&route, checkpoints.start, &near, back(20.0)));
        let Some(circuit) = paths(4705) else {
            return;
        };
        let circuit = RaceRoute::build(circuit, 4705, &[]).expect("the circuit");
        assert!(circuit.looped);
        assert!(!behind_start(&circuit, 50.0, &far, back(20.0)));
    }

    /// The drift track, 4708: its loop through routes A1i and A1l, each as
    /// the runtime last laid it in the file (origin, span, start), the
    /// total 640.3 m.
    #[test]
    fn the_drift_track_lays_out_as_the_original() {
        let Some(paths) = paths(4708) else {
            return;
        };
        let route = RaceRoute::build(paths, 4708, &[]).expect("the route");
        let names: Vec<(&str, u8)> = route
            .sections
            .iter()
            .map(|s| (route.paths.routes[s.route].name.as_str(), s.direction))
            .collect();
        assert_eq!(names, [("A1i", 1), ("A1l", 1)]);
        let a = &route.sections[0];
        let b = &route.sections[1];
        println!(
            "A1i origin {} span {} start {}; A1l origin {} span {} start {}; total {}",
            a.origin, a.span, a.start, b.origin, b.span, b.start, route.total
        );
        assert!((a.origin - 30.816_685).abs() < 0.01, "{}", a.origin);
        assert!((a.span - 569.489_4).abs() < 0.01, "{}", a.span);
        assert!((b.origin - 23.101_597).abs() < 0.01, "{}", b.origin);
        assert!((b.span - 67.809_2).abs() < 0.01, "{}", b.span);
        // Driven against both routes' points, A1l's coordinate runs down from
        // its end: it starts where its last point projects past A1i's first,
        // 2.45 m on.
        assert!(
            (b.start - b.span - (a.span + 2.45)).abs() < 0.05,
            "{}",
            b.start
        );
        assert!((route.total - 639.75).abs() < 0.05, "{}", route.total);
    }

    /// The drag strip, 4709, driven west to east: five routes, the pole
    /// just behind the start line and the finish line 402 m on; the share
    /// grows along the strip.
    #[test]
    fn the_drag_strip_runs_from_the_pole_to_the_finish() {
        let (Some(paths), Some(markers)) = (paths(4709), markers()) else {
            return;
        };
        let route = RaceRoute::build(paths, 4709, &[]).expect("the route");
        assert_eq!(
            route.sections.len(),
            5,
            "{:?}",
            route.sections.iter().map(|s| s.route).collect::<Vec<_>>()
        );
        assert!(!route.looped);
        let track = crate::test_track::Track::from_markers(&markers, 4709).unwrap();
        let line = |line: &crate::test_track::Line| Some(line.point);
        let checkpoints = Checkpoints::of(
            &route,
            line(&track.start),
            track.finish.as_ref().and_then(line),
        );
        let (pole, _) = track.pole();
        let mut place = Place::default();
        route.project(&mut place, [pole[0], pole[1]]);
        assert!(place.on_route());
        assert!(place.percent() < checkpoints.start);
        let metres = (checkpoints.finish - checkpoints.start) * 0.01 * route.total;
        assert!((560.0..580.0).contains(&metres), "{metres}");
        // Research note N84 (`n84_drag_vectors_spec.json`, the settled cubic over
        // the original Paths4709.bin): the total, the lines' coordinates
        // and the gap between them.
        let close = |have: f32, want: f32| (have - want).abs() < 0.02;
        assert!(close(route.total, 1083.414777), "{}", route.total);
        assert!(close(checkpoints.start * 0.01 * route.total, 105.134416));
        assert!(close(checkpoints.finish * 0.01 * route.total, 676.715322));
        assert!(close(metres, 571.580906), "{metres}");
        // Along the strip's points in the race's order the coordinate grows,
        // from about 0 to the total; a junction's two points, one each
        // side, may give back a little (the next route starts where its
        // entry projects past the last route's end).
        let order: Vec<[f32; 2]> = route
            .sections
            .iter()
            .flat_map(|s| {
                let r = &route.paths.routes[s.route];
                let mut points: Vec<usize> = (r.first..r.end).collect();
                if s.direction == 1 {
                    points.reverse();
                }
                points
            })
            .map(|index| route.paths.points[index].position)
            .collect();
        let mut last = -1.0f32;
        for (step, at) in order.iter().enumerate() {
            let mut place = Place::default();
            route.project(&mut place, *at);
            assert!(
                place.coordinate > last - 1.0,
                "{step}: {} after {last}",
                place.coordinate
            );
            last = place.coordinate;
        }
        assert!(
            last > route.total - 1.0 && last <= route.total + 0.01,
            "{last} of {}",
            route.total
        );
    }

    /// The circuit, 4705, and the drift track: each a loop the pole stands
    /// on, 2.7 m behind its start line's checkpoint.
    #[test]
    fn each_loop_closes_with_its_pole_behind_the_line() {
        let Some(markers) = markers() else {
            return;
        };
        for track in [4705u16, 4708] {
            let Some(paths) = paths(track) else {
                return;
            };
            let route = RaceRoute::build(paths, track, &[]).expect("the route");
            assert!(route.looped, "{track}");
            let names: Vec<&str> = route
                .sections
                .iter()
                .map(|s| route.paths.routes[s.route].name.as_str())
                .collect();
            println!("{track}: {names:?} total {:.1}", route.total);
            let line = crate::test_track::Track::from_markers(&markers, u32::from(track)).unwrap();
            let checkpoints = Checkpoints::of(&route, Some(line.start.point), None);
            let (pole, _) = line.pole();
            let mut place = Place::default();
            route.project(&mut place, [pole[0], pole[1]]);
            let behind =
                route.percent_delta(checkpoints.start, place.percent()) * 0.01 * route.total;
            assert!((2.0..3.5).contains(&behind), "{track}: {behind}");
        }
    }

    /// The minimap's line: the circuit's sections end to end, each piece
    /// joining the next within a few metres, the whole about the route's
    /// length.
    #[test]
    fn the_route_line_runs_the_route() {
        let Some(paths) = paths(4705) else {
            return;
        };
        let route = RaceRoute::build(paths, 4705, &[]).expect("the route");
        let lines = route.lines();
        assert_eq!(lines.len(), route.sections.len());
        let mut length = 0.0f32;
        for line in &lines {
            for pair in line.windows(2) {
                length += (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
            }
        }
        for pair in lines.windows(2) {
            let (end, start) = (pair[0][pair[0].len() - 1], pair[1][0]);
            let gap = (end[0] - start[0]).hypot(end[1] - start[1]);
            assert!(gap < 15.0, "{gap}");
        }
        assert!(
            (length - route.total).abs() < route.total * 0.1,
            "{length} of {}",
            route.total
        );
    }

    /// Two laps of the drift track along its own points, a metre a step:
    /// the progress climbs through both laps, never wrong way; turned round,
    /// warned at once, and the progress falls.
    #[test]
    fn two_laps_of_the_drift_track_and_one_turned_round() {
        let (Some(paths), Some(markers)) = (paths(4708), markers()) else {
            return;
        };
        let route = RaceRoute::build(paths, 4708, &[]).expect("the route");
        let track = crate::test_track::Track::from_markers(&markers, 4708).unwrap();
        let checkpoints = Checkpoints::of(&route, Some(track.start.point), None);
        // The loop's points in the race's order, from the pole's.
        let mut order: Vec<[f32; 2]> = route
            .sections
            .iter()
            .flat_map(|s| {
                let r = &route.paths.routes[s.route];
                let mut points: Vec<usize> = (r.first..r.end).collect();
                if s.direction == 1 {
                    points.reverse();
                }
                points
            })
            .map(|index| route.paths.points[index].position)
            .collect();
        let (pole, _) = track.pole();
        let start = order
            .iter()
            .enumerate()
            .min_by(|a, b| {
                distance(*a.1, [pole[0], pole[1]]).total_cmp(&distance(*b.1, [pole[0], pole[1]]))
            })
            .unwrap()
            .0;
        order.rotate_left(start);
        let lap = order.clone();
        order.extend(lap);
        let mut path = Vec::new();
        for pair in order.windows(2) {
            let steps = distance(pair[0], pair[1]).ceil().max(1.0) as usize;
            for k in 0..steps {
                let t = k as f32 / steps as f32;
                path.push([
                    pair[0][0] + (pair[1][0] - pair[0][0]) * t,
                    pair[0][1] + (pair[1][1] - pair[0][1]) * t,
                ]);
            }
        }
        let mut place = Place::default();
        let mut progress = Progress::default();
        let mut most = f32::MIN;
        let mut wrong = false;
        for pair in path.windows(2) {
            route.project(&mut place, pair[1]);
            progress.update(&route, &checkpoints, &place);
            assert!(
                progress.value > most - 0.01,
                "{} after {most}",
                progress.value
            );
            most = most.max(progress.value);
            let way = [pair[1][0] - pair[0][0], pair[1][1] - pair[0][1]];
            let car = Car {
                heading: way[1].atan2(way[0]),
                velocity: [way[0] * 20.0, way[1] * 20.0],
                forward: 20.0,
                wheels_down: 4,
            };
            wrong = wrong_way(wrong, &place, &route.paths.zones, &car);
            assert!(!wrong, "at {:?}", pair[1]);
        }
        assert_eq!(progress.lap, 2, "{}", progress.value);
        // Turned round and driven back: warned, and going backward.
        let back = Car {
            heading: (-place.tangent[1]).atan2(-place.tangent[0]),
            velocity: [-place.tangent[0] * 20.0, -place.tangent[1] * 20.0],
            forward: 20.0,
            wheels_down: 4,
        };
        assert!(wrong_way(false, &place, &route.paths.zones, &back));
        let before = progress.value;
        for at in path.iter().rev().take(100) {
            route.project(&mut place, *at);
            progress.update(&route, &checkpoints, &place);
        }
        assert!(
            progress.value < before - 0.1,
            "{} from {before}",
            progress.value
        );
    }

    /// Laps on a loop: the finish's checkpoint forward counts one, backward
    /// takes it back but not under the most less one, and the progress is
    /// the lap and the share since the start, wrapped.
    #[test]
    fn a_loop_counts_laps_at_its_checkpoint() {
        let Some(paths) = paths(4708) else {
            return;
        };
        let route = RaceRoute::build(paths, 4708, &[]).expect("the route");
        let checkpoints = Checkpoints {
            start: 10.0,
            finish: 10.0,
        };
        let at = |percent: f32| Place {
            seed: Some(0),
            share: percent / 100.0,
            ..Place::default()
        };
        let mut progress = Progress::default();
        progress.update(&route, &checkpoints, &at(8.0));
        assert_eq!(
            progress.update(&route, &checkpoints, &at(11.0)),
            Some(Crossing::Forward)
        );
        assert_eq!(progress.lap, 1);
        assert!((progress.value - 1.01).abs() < 1e-4);
        assert_eq!(
            progress.update(&route, &checkpoints, &at(9.0)),
            Some(Crossing::Backward)
        );
        assert_eq!(progress.lap, 0);
        assert!((progress.value - 0.99).abs() < 1e-4);
        // Through the wrap at 100: no crossing at 10's far side.
        progress.update(&route, &checkpoints, &at(99.0));
        progress.update(&route, &checkpoints, &at(2.0));
        assert_eq!(progress.lap, 0);
        assert_eq!(
            progress.update(&route, &checkpoints, &at(10.5)),
            Some(Crossing::Forward)
        );
        assert_eq!(progress.lap, 1);
        // Too far to be a crossing: 26 on.
        assert_eq!(Progress::crossing(&route, 9.0, 36.0, 10.0), None);
    }

    /// `r2_wrong_way.py`'s vectors: a car facing and moving against the
    /// route at 10 m/s with four wheels down is warned, three down is not;
    /// slow it keeps what it had; 105 degrees off keeps a warning by the
    /// 10 allowed; a type-0 zone clears it.
    /// `0x5FBE00`'s placement (N84): Region D's type 3 zone, one place in
    /// each of its three drags' paths, puts the car there on the zone's way
    /// and quiets the warning; none of Bayview's (PCDEMO's) places a car.
    #[test]
    fn region_ds_recovery_zone_places_the_car() {
        assert_eq!(crate::career::bstring_hash("PCDEMO"), PCDEMO);
        let root = "../nfsu2/TRACKS";
        let back = Car {
            heading: std::f32::consts::PI,
            velocity: [-10.0, 0.0],
            forward: 10.0,
            wheels_down: 4,
        };
        for track in [4401, 4402, 4404] {
            let Ok(bytes) = std::fs::read(format!("{root}/ROUTESL4RD/Paths{track}.bin")) else {
                return;
            };
            let paths = Paths::parse(&bytes).unwrap();
            let zones: Vec<&Zone> = paths.zones.iter().filter(|zone| recovers(zone)).collect();
            assert_eq!(zones.len(), 1, "{track}");
            let zone = zones[0];
            assert!(
                (zone.centre[0] - 835.0473).abs() < 1.0e-3
                    && (zone.centre[1] + 1214.8699).abs() < 1.0e-3,
                "{track} {:?}",
                zone.centre
            );
            // The car is put at the centre, south of the polygon that
            // takes it, and turned to the zone's way, south (0.26, -0.96).
            let inside = [843.0, -1203.0];
            assert!(
                zone.contains(inside) && !zone.contains(zone.centre),
                "{track}"
            );
            let place = Place {
                seed: Some(0),
                query: inside,
                tangent: [1.0, 0.0],
                ..Place::default()
            };
            let placed = recovery(&place, &paths.zones).unwrap();
            assert_eq!(placed.position, zone.centre);
            assert!(!wrong_way(true, &place, &paths.zones, &back), "{track}");
            assert!(
                (placed.heading - (-1.3045f32)).abs() < 1.0e-3,
                "{}",
                placed.heading
            );
            let off = Place {
                query: inside,
                ..Place::default()
            };
            assert_eq!(recovery(&off, &paths.zones), None);
        }
        let Ok(files) = std::fs::read_dir(format!("{root}/ROUTESL4RA")) else {
            return;
        };
        let mut type3 = 0;
        for file in files.flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            if !name.starts_with("Paths") {
                continue;
            }
            let Some(paths) = std::fs::read(file.path())
                .ok()
                .and_then(|b| Paths::parse(&b))
            else {
                continue;
            };
            type3 += paths.zones.iter().filter(|zone| zone.kind == 3).count();
            assert!(paths.zones.iter().all(|zone| !recovers(zone)), "{name}");
        }
        assert!(type3 > 0);
    }

    #[test]
    fn the_wrong_way_is_the_originals() {
        let place = Place {
            seed: Some(0),
            tangent: [1.0, 0.0],
            ..Place::default()
        };
        let back = Car {
            heading: std::f32::consts::PI,
            velocity: [-10.0, 0.0],
            forward: 10.0,
            wheels_down: 4,
        };
        assert!(wrong_way(false, &place, &[], &back));
        assert!(!wrong_way(
            false,
            &place,
            &[],
            &Car {
                wheels_down: 3,
                ..back
            }
        ));
        assert!(wrong_way(
            true,
            &place,
            &[],
            &Car {
                wheels_down: 3,
                ..back
            }
        ));
        let ahead = Car {
            heading: 0.0,
            velocity: [10.0, 0.0],
            ..back
        };
        assert!(!wrong_way(false, &place, &[], &ahead));
        let slow = Car {
            velocity: [-0.5, 0.0],
            forward: 0.5,
            ..back
        };
        assert!(!wrong_way(false, &place, &[], &slow));
        assert!(wrong_way(true, &place, &[], &slow));
        let angle = 105f32.to_radians();
        let off = Car {
            heading: angle,
            velocity: [10.0 * angle.cos(), 10.0 * angle.sin()],
            ..back
        };
        assert!(!wrong_way(false, &place, &[], &off));
        assert!(wrong_way(true, &place, &[], &off));
        let zone = Zone {
            kind: 0,
            centre: [0.0, 0.0],
            direction: [1.0, 0.0],
            height: 0.0,
            box_min: [-5.0, -5.0],
            box_max: [5.0, 5.0],
            name_hash: 0,
            words: [0; 3],
            polygon: vec![[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]],
        };
        assert!(!wrong_way(false, &place, &[zone], &back));
        assert!(
            !wrong_way(false, &Place::default(), &[], &back),
            "off the route"
        );
    }

    const BAYVIEW: &str = "../nfsu2/TRACKS/ROUTESL4RA";

    /// A Bayview race's route as main.rs builds it, its branch groups laid
    /// or not.
    fn bayview(track: u16, backward: bool, branches: bool) -> Option<RaceRoute> {
        let mut paths = Paths::parse(&std::fs::read(format!("{BAYVIEW}/Paths{track}.bin")).ok()?)?;
        for layout in &mut paths.layouts {
            layout.branches &= branches;
        }
        let active = [
            format!("BARRIERS_{track}"),
            format!("PLAYER_BARRIERS_{track}"),
        ]
        .map(|name| crate::car_materials::bstring_hash(&name));
        RaceRoute::build_way(paths, track, &active, backward)
    }

    /// 4001 (`+4` set, width 50) lays ten branch groups past the first;
    /// `StadiumL02`'s, round the stadium's far side, runs from F1's end to
    /// E17's start through `Violence`, `E15d` and `Kronkel` (931 m of race
    /// over 1,183 m of road): scale 0.7874, the file's coordinates along
    /// `StadiumL02` rising 0.788 to 0.792 a metre. The first group, its
    /// total, line and checkpoints are as without them.
    #[test]
    fn bayviews_first_circuit_lays_its_branches() {
        let (Some(route), Some(plain)) = (bayview(4001, false, true), bayview(4001, false, false))
        else {
            return;
        };
        assert_eq!(route.width, 50.0);
        for branch in &route.branches {
            let names: Vec<&str> = branch
                .sections
                .iter()
                .map(|s| route.paths.routes[s.route].name.as_str())
                .collect();
            println!(
                "{names:?}: entry {:.2} exit {:.2} length {:.2} scale {:.4}",
                branch.entry, branch.exit, branch.length, branch.scale
            );
        }
        assert_eq!(route.branches.len(), 10, "4001's branch groups");
        let stadium = route
            .branches
            .iter()
            .find(|branch| {
                branch
                    .sections
                    .iter()
                    .any(|s| route.paths.routes[s.route].name == "StadiumL02")
            })
            .expect("StadiumL02's group");
        let names: Vec<&str> = stadium
            .sections
            .iter()
            .map(|s| route.paths.routes[s.route].name.as_str())
            .collect();
        assert_eq!(names, ["StadiumL02", "Violence", "E15d", "Kronkel"]);
        assert!((stadium.scale - 0.7874).abs() < 0.001, "{}", stadium.scale);
        assert!((stadium.exit - 2_592.60).abs() < 0.05, "{}", stadium.exit);
        assert_eq!(route.total, plain.total);
        assert_eq!(route.sections, plain.sections);
        assert_eq!(route.lines(), plain.lines());
        let start = route
            .paths
            .layouts
            .iter()
            .find(|l| l.id == 4001)
            .unwrap()
            .waypoints[0];
        let (a, b) = (
            Checkpoints::of(&route, Some(start), None),
            Checkpoints::of(&plain, Some(start), None),
        );
        assert_eq!((a.start, a.finish), (b.start, b.finish));
    }

    /// Route 413 of `Routes4001F.bin` drives `StadiumL02`: its points there
    /// (3 to 20) project to the file's coordinate within 2 m on the
    /// branch, and hundreds of metres off without it.
    #[test]
    fn a_point_on_a_branch_takes_the_branchs_coordinate() {
        let (Some(route), Some(plain)) = (bayview(4001, false, true), bayview(4001, false, false))
        else {
            return;
        };
        let Ok(bytes) = std::fs::read(format!("{BAYVIEW}/Routes4001F.bin")) else {
            return;
        };
        let net = crate::traffic_lanes::Network::parse(&bytes).unwrap();
        let index = net.route_index(413).unwrap();
        let (mut place, mut without) = (Place::default(), Place::default());
        let mut worst_plain = 0.0f32;
        for k in 0..net.routes[index].count {
            let p = net.point(index, k).unwrap();
            let q = [p.position[0], p.position[1]];
            route.project(&mut place, q);
            plain.project(&mut without, q);
            if (3..=20).contains(&k) {
                let gap = route.coordinate_delta(place.coordinate, p.coord);
                assert!(gap.abs() < 2.0, "413 point {k}: {gap} m");
                worst_plain =
                    worst_plain.max(plain.coordinate_delta(without.coordinate, p.coord).abs());
            }
        }
        assert!(worst_plain > 100.0, "{worst_plain}");
    }

    /// 4102 and 4174 (`+4` clear) lay none.
    #[test]
    fn the_sprints_without_the_byte_lay_no_branches() {
        for (track, width) in [(4102, 30.0), (4174, 20.0)] {
            let Some(route) = bayview(track, false, true) else {
                return;
            };
            assert!(route.branches.is_empty(), "{track}");
            assert_eq!(route.width, width);
        }
    }
}

#[cfg(test)]
mod ledge_136 {
    use super::*;

    /// Whether segments `a`-`b` and `c`-`d` cross in plan.
    fn cross(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) -> bool {
        let side = |p: [f32; 2], q: [f32; 2], r: [f32; 2]| {
            (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
        };
        (side(a, b, c) > 0.0) != (side(a, b, d) > 0.0)
            && (side(c, d, a) > 0.0) != (side(c, d, b) > 0.0)
    }

    /// Record 136's ledge (run 0380, the Author: "there is at least one race
    /// that goes through that area"): race 4042's waypoints and its path
    /// route `H3c` cross the original's solid wall along the bank's edge
    /// (`0x1214`, (-1141.62, -1395.00) to (-1149.12, -1384.12)), so the
    /// original's car drives off it (`player_physics::ledge_tests`).
    #[test]
    fn race_4042_crosses_record_136s_ledge() {
        let Ok(bytes) = std::fs::read("../nfsu2/TRACKS/ROUTESL4RA/Paths4042.bin") else {
            return;
        };
        let paths = Paths::parse(&bytes).expect("Paths4042");
        let wall = ([-1141.62, -1395.00], [-1149.12, -1384.12]);
        let layout = paths.layouts.iter().find(|l| l.id == 4042).expect("4042");
        assert!(layout
            .waypoints
            .windows(2)
            .any(|w| cross(w[0], w[1], wall.0, wall.1)));
        let h3c = paths.routes.iter().find(|r| r.name == "H3c").expect("H3c");
        assert!(paths.points[h3c.first..h3c.end].windows(2).any(|w| cross(
            w[0].position,
            w[1].position,
            wall.0,
            wall.1
        )));
    }
}
