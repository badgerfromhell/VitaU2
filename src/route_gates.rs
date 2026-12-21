//! Free roam's roads closed at the career's gates, as the original closes
//! them at every track load (`tools/research-gps-barriers/REPORT.md`).
//!
//! World setup (`0x578060`) switches on the path links its names carry
//! (`PathsFreeRoam.bin`'s `0x3414D`: `0x5D4FE0` clears every link's `+0x10`,
//! `0x5D5010` sets `+0x10` and `+0x12` on those whose hashes hold a name),
//! and `0x57A650` then runs `0x5E9E80`, whose free-roam half rewrites the
//! roads the cars read:
//! - `0x5D98C0`: each connection's two kinds from their backup nibbles;
//! - `0x5E41A0`: every route in use (bit 6) unless its `+0x44` names 4000;
//! - `0x5DE990`: a point's two slots, joins and ends last;
//! - `0x5D9710`: bit 12 on a route whose bounds overlap an active link's;
//! - `0x5E2130` until nothing changes: each connection, each of the three
//!   policies, the way through it and the way past it walked 200 m
//!   (`0x5E1CA0`, `0x7A464C`) against the active links (`0x5D2E60`,
//!   `0x5D4D50`); a crossing closes it (7) or makes it a forced turn (2),
//!   and a road closed both ways carries its dead end back to the junction
//!   before it (`0x5E15F0`, `0x5E14B0`, `0x5E1210`);
//! - `0x5D95F0`, `0x5DE5C0`, `0x5DE240`: each point's policy bits derived
//!   again through the rewritten connections;
//! - `0x5DE8D0`: a route no policy reaches is out of use.
//!
//! The three policies are `0x5DCBE0`'s modes: 0 the racers' road goal
//! (`0x413CC0`, the low nibble, point bits 11 and 18), 1 traffic's
//! (`0x413BB0`, the upper nibble, bits 25 and 26), 2 the GPS's
//! (`0x40C580`, the low nibble, bits 27 and 28). A link world setup
//! switched on carries `+0x12`, which `0x5E1CA0` passes for mode 1: traffic
//! drives through the career's gates as if they were not there, while the
//! racers and the GPS turn away from them.
//!
//! Ours: the pass is run on the file's bytes before they are parsed, so
//! every reader of free roam's roads sees what the original's one network
//! holds; a route out of use keeps its connections in place where
//! `0x5D8860` and `0x5E2BD0` move them past the list's count (none of its
//! points carries a policy's bit, and every connection into it is closed).
//! Transliterated from `tools/research-gps-barriers/gate_pass.py`, its
//! result pinned by the bytes' CRC-32 (`gate_bytes.py`).

use std::collections::HashMap;

/// Free roam's track, the number `+0x44` lists for a route left out.
const FREE_ROAM_TRACK: i16 = 4000;
/// `0x7A464C`: how far `0x5E1CA0` walks on past a connection.
const WALK: f64 = 200.0;
/// `0x5E1210`'s walk, metres.
const NEAR_WALK: f64 = 30.0;
const CHUNK_ROUTES: u32 = 0x34121;
const CHUNK_CONNECTIONS: u32 = 0x34122;
const CHUNK_LINKS: u32 = 0x3414D;
const NO_SLOT: u16 = 0xFFFF;

/// A path link (`0x24` bytes): its segment, whether it is on (`+0x10`),
/// `+0x12` and the name hashes it answers to (`+0x14`, `+0x11` of them).
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub active: bool,
    pub byte12: u8,
    hashes: Vec<u32>,
}

/// `0x43DB50`: -1, then each byte times 33 on.
pub fn bin_hash(name: &str) -> u32 {
    name.bytes().fold(u32::MAX, |hash, byte| {
        hash.wrapping_mul(33).wrapping_add(u32::from(byte))
    })
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn i16_at(data: &[u8], at: usize) -> Option<i16> {
    Some(i16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn f32_at(data: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn put_u32(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_u16(data: &mut [u8], at: usize, value: u16) {
    data[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

/// A chunk's payload, at the top level or one container down.
fn find_chunk(data: &[u8], id: u32) -> Option<(usize, usize)> {
    let walk = |start: usize, end: usize| {
        let mut out = Vec::new();
        let mut at = start;
        while at + 8 <= end {
            let (Some(chunk), Some(size)) = (u32_at(data, at), u32_at(data, at + 4)) else {
                break;
            };
            out.push((chunk, at + 8, size as usize));
            at += 8 + size as usize;
        }
        out
    };
    for (chunk, at, size) in walk(0, data.len()) {
        if chunk == id {
            return Some((at, size));
        }
        if chunk & 0x8000_0000 != 0 {
            let end = (at + size).min(data.len());
            if let Some(&(_, inner, inner_size)) =
                walk(at, end).iter().find(|(inner, _, _)| *inner == id)
            {
                return Some((inner, inner_size));
            }
        }
    }
    None
}

/// The path links as `PathsFreeRoam.bin` stores them.
pub fn links(paths: &[u8]) -> Vec<Link> {
    let Some((at, size)) = find_chunk(paths, CHUNK_LINKS) else {
        return Vec::new();
    };
    (0..size / 0x24)
        .filter_map(|index| {
            let q = at + 0x24 * index;
            let count = *paths.get(q + 0x11)?;
            let count = if count < 128 { usize::from(count) } else { 0 };
            Some(Link {
                a: [f32_at(paths, q)?, f32_at(paths, q + 4)?],
                b: [f32_at(paths, q + 8)?, f32_at(paths, q + 12)?],
                active: *paths.get(q + 0x10)? != 0,
                byte12: *paths.get(q + 0x12)?,
                hashes: (0..count.min(4))
                    .filter_map(|k| u32_at(paths, q + 0x14 + 4 * k))
                    .collect(),
            })
        })
        .collect()
}

/// World setup's links (`0x578060`): every one off (`0x5D4FE0`), then each
/// whose hashes hold one of `names` on with its `+0x12` (`0x5D5010`).
pub fn activate(links: &mut [Link], names: &[String]) {
    for link in links.iter_mut() {
        link.active = false;
    }
    for name in names {
        let hash = bin_hash(name);
        for link in links.iter_mut() {
            if link.hashes.contains(&hash) {
                link.active = true;
                link.byte12 = 1;
            }
        }
    }
}

/// What the pass did, for the log.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    /// The links switched on, by index.
    pub links: Vec<usize>,
    /// Routes in a link's reach (bit 12).
    pub near: usize,
    /// `0x5E2130`'s passes, the last changing nothing.
    pub passes: usize,
    /// Connections whose flags changed from the file's.
    pub connections: usize,
    /// Points whose flags changed from the file's.
    pub points: usize,
    /// Routes out of use, by id.
    pub disabled: Vec<u16>,
}

impl Summary {
    pub fn line(&self) -> String {
        format!(
            "links {:?} near {} passes {} connections {} points {} out of use {:?}",
            self.links, self.near, self.passes, self.connections, self.points, self.disabled
        )
    }
}

struct Route {
    offset: usize,
    id: i32,
    kind: u32,
    tracks: [i16; 4],
    bounds: [f32; 4],
    flags: u32,
    points: Vec<Point>,
}

struct Point {
    x: f32,
    y: f32,
    coord: f32,
    flags: u32,
    slots: [u16; 2],
}

struct Conn {
    pa: i32,
    pb: i32,
    ra: i32,
    rb: i32,
    flags: u32,
}

/// A point: its route's place in the list and its index.
type P = (usize, usize);

struct Model<'a> {
    routes: Vec<Route>,
    by_id: HashMap<i32, usize>,
    conns: Vec<Conn>,
    conn_at: usize,
    links: Vec<&'a Link>,
}

fn kind(c: &Conn, sel: usize) -> u32 {
    if sel == 1 {
        c.flags >> 4 & 15
    } else {
        c.flags & 15
    }
}

fn closed(c: &Conn, sel: usize) -> bool {
    let k = kind(c, sel);
    k == 7 || (sel == 0 && k == 8)
}

/// `0x5DCBE0`: a connection taken without a choice.
fn automatic(c: &Conn, sel: usize) -> bool {
    let k = kind(c, sel);
    k == 2 || (sel == 2 && k == 8)
}

/// `0x5D8720`.
fn set_kind(c: &mut Conn, sel: usize, k: u32) {
    if sel == 1 {
        c.flags = (c.flags & !0xF0) | (k << 4);
    } else {
        c.flags = (c.flags & !0xF) | k;
    }
}

fn bit18(flags: u32) -> u32 {
    flags >> 18 & 1
}

/// `0x5D4D50`: whether segment `a`-`b` crosses `p`-`q`, ends included,
/// parallel lines never.
fn crosses(a: [f64; 2], b: [f64; 2], p: [f64; 2], q: [f64; 2]) -> bool {
    let d = (b[0] - a[0]) * (q[1] - p[1]) - (q[0] - p[0]) * (b[1] - a[1]);
    if d == 0.0 {
        return false;
    }
    let inv = 1.0 / d;
    let t = ((a[1] - p[1]) * (q[0] - p[0]) - (a[0] - p[0]) * (q[1] - p[1])) * inv;
    if !(0.0..=1.0).contains(&t) {
        return false;
    }
    let u = ((a[1] - p[1]) * (b[0] - a[0]) - (a[0] - p[0]) * (b[1] - a[1])) * inv;
    (0.0..=1.0).contains(&u)
}

impl<'a> Model<'a> {
    fn parse(data: &[u8], links: &'a [Link]) -> Option<Self> {
        let (at, size) = find_chunk(data, CHUNK_ROUTES)?;
        let end = (at + size).min(data.len());
        let mut routes = Vec::new();
        let mut offset = at;
        while offset + 0x8C <= end {
            let count = i16_at(data, offset + 0x34)?.max(0) as usize;
            let mut points = Vec::with_capacity(count);
            for index in 0..count {
                let q = offset + 0x8C + 0x38 * index;
                points.push(Point {
                    x: f32_at(data, q)?,
                    y: f32_at(data, q + 4)?,
                    coord: f32_at(data, q + 8)?,
                    flags: u32_at(data, q + 0x0C)?,
                    slots: [u16_at(data, q + 0x1C)?, u16_at(data, q + 0x1E)?],
                });
            }
            routes.push(Route {
                offset,
                id: i32::from(u16_at(data, offset + 0x0A)?),
                kind: u32_at(data, offset + 0x0C)?,
                tracks: [
                    i16_at(data, offset + 0x44)?,
                    i16_at(data, offset + 0x46)?,
                    i16_at(data, offset + 0x48)?,
                    i16_at(data, offset + 0x4A)?,
                ],
                bounds: [
                    f32_at(data, offset + 0x60)?,
                    f32_at(data, offset + 0x64)?,
                    f32_at(data, offset + 0x68)?,
                    f32_at(data, offset + 0x6C)?,
                ],
                flags: u32_at(data, offset + 0x70)?,
                points,
            });
            offset += 0x8C + 0x38 * count;
        }
        let by_id = routes
            .iter()
            .enumerate()
            .map(|(index, route)| (route.id, index))
            .collect();
        let (conn_at, conn_size) = find_chunk(data, CHUNK_CONNECTIONS)?;
        let conns = (0..conn_size.saturating_sub(4) / 0x20)
            .map(|index| {
                let q = conn_at + 4 + 0x20 * index;
                Some(Conn {
                    pa: i32::from(i16_at(data, q + 4)?),
                    pb: i32::from(i16_at(data, q + 6)?),
                    ra: i32::from(i16_at(data, q + 8)?),
                    rb: i32::from(i16_at(data, q + 10)?),
                    flags: u32_at(data, q + 0x0C)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            routes,
            by_id,
            conns,
            conn_at,
            links: links.iter().filter(|link| link.active).collect(),
        })
    }

    fn point(&self, p: P) -> &Point {
        &self.routes[p.0].points[p.1]
    }

    fn route(&self, id: i32) -> Option<&Route> {
        self.by_id.get(&id).map(|&index| &self.routes[index])
    }

    fn pt(&self, route: i32, index: i32) -> Option<P> {
        let r = *self.by_id.get(&route)?;
        (index >= 0 && (index as usize) < self.routes[r].points.len())
            .then_some((r, index as usize))
    }

    fn route_of(&self, p: P) -> Option<&Route> {
        self.route((self.point(p).flags & 0x7FF) as i32)
    }

    fn step(&self, p: P, d: u32) -> Option<P> {
        let index = p.1 as i64 + if d != 0 { 1 } else { -1 };
        (index >= 0 && (index as usize) < self.routes[p.0].points.len())
            .then_some((p.0, index as usize))
    }

    fn slots(&self, p: P) -> Vec<usize> {
        self.point(p)
            .slots
            .iter()
            .filter(|&&slot| slot != NO_SLOT && usize::from(slot) < self.conns.len())
            .map(|&slot| usize::from(slot))
            .collect()
    }

    fn dest(&self, c: usize) -> Option<P> {
        let c = &self.conns[c];
        if c.flags & 15 == 3 {
            self.pt(c.rb, c.pb)
        } else {
            self.pt(c.ra, c.pa)
        }
    }

    fn at(&self, c: usize) -> Option<P> {
        let c = &self.conns[c];
        self.pt(c.rb, c.pb)
    }

    fn xy(&self, p: P) -> [f64; 2] {
        let point = self.point(p);
        [f64::from(point.x), f64::from(point.y)]
    }

    /// `0x5D2E60`: the first active link the segment crosses, by whether it
    /// blocks the policy (`+0x12` passes mode 1).
    fn blocks(&self, p: P, q: P, sel: usize) -> bool {
        let (from, to) = (self.xy(p), self.xy(q));
        self.links
            .iter()
            .find(|link| {
                crosses(
                    [f64::from(link.a[0]), f64::from(link.a[1])],
                    [f64::from(link.b[0]), f64::from(link.b[1])],
                    from,
                    to,
                )
            })
            .is_some_and(|link| sel != 1 || link.byte12 == 0)
    }

    /// `0x5DD550` with its fifth argument 1 and sixth 0: the next point on,
    /// through a connection taken without a choice.
    fn next(&self, p: P, mut d: u32, sel: usize) -> (Option<P>, u32) {
        for ci in self.slots(p) {
            let c = &self.conns[ci];
            if bit18(c.flags) != d && automatic(c, sel) {
                let t = self.dest(ci);
                if c.flags >> 23 & 1 != 0 {
                    d ^= 1;
                }
                if t != Some(p) {
                    return (t, d);
                }
                return (t.and_then(|t| self.step(t, d)), d);
            }
        }
        (self.step(p, d), d)
    }

    /// `0x5E1CA0`: whether the way from `prev` to `this`, then on from
    /// `this` for 200 m, crosses an active link before it reaches a way off.
    fn blocked(
        &self,
        this: Option<P>,
        sel: usize,
        mut d: u32,
        conn: usize,
        prev: Option<P>,
    ) -> bool {
        if let (Some(prev), Some(this)) = (prev, this) {
            if self.blocks(prev, this, sel) {
                return true;
            }
        }
        let Some(this) = this else {
            return false;
        };
        if !self
            .route_of(this)
            .is_some_and(|route| route.flags >> 12 & 1 != 0)
        {
            return false;
        }
        let mut dist = 0.0f64;
        let mut done = false;
        let mut p = Some(this);
        loop {
            let Some(at) = p.filter(|_| !done) else {
                return false;
            };
            for ci in self.slots(at) {
                let c = &self.conns[ci];
                if ci == conn || closed(c, sel) {
                    continue;
                }
                if bit18(c.flags) != d {
                    let source = if c.flags & 15 == 3 { c.rb } else { c.ra };
                    if c.rb != source {
                        return false;
                    }
                }
            }
            let (q, turned) = self.next(at, d, sel);
            d = turned;
            if let Some(q) = q {
                if self.blocks(at, q, sel) {
                    return true;
                }
                let (a, b) = (self.xy(at), self.xy(q));
                dist += (a[0] - b[0]).hypot(a[1] - b[1]);
            }
            done = WALK <= dist;
            p = q;
        }
    }

    /// `0x5D98C0`, `0x5E41A0`'s free-roam branch and `0x5D9650(1)`.
    fn reset(&mut self) {
        for c in &mut self.conns {
            let mut f = c.flags;
            f = (f & !0xF) | (f >> 8 & 0xF);
            f = (f & !0xF0) | ((f >> 12 & 0xF) << 4);
            c.flags = f;
        }
        for route in &mut self.routes {
            route.flags &= !0x2;
            route.flags = (route.flags & 0xFFFF_F53F) | 0x40;
            route.flags &= !0x40;
            if !route.tracks.contains(&FREE_ROAM_TRACK) {
                route.flags |= 0x40;
            }
        }
    }

    /// `0x5DE990`.
    fn order_slots(&mut self) {
        for r in 0..self.routes.len() {
            if self.routes[r].flags >> 6 & 1 == 0 || self.routes[r].kind != 0 {
                continue;
            }
            for i in 0..self.routes[r].points.len() {
                let valid = self.slots((r, i));
                let n = valid.len();
                if n == 0 {
                    continue;
                }
                let (mut l18, mut l1c) = (None, None);
                for (k, &ci) in valid.iter().enumerate() {
                    let f = self.conns[ci].flags;
                    if f & 15 == 2 || f >> 4 & 15 == 2 || f & 15 == 3 {
                        if bit18(f) == 0 {
                            l18.get_or_insert(k);
                        } else {
                            l1c.get_or_insert(k);
                        }
                    }
                }
                let (i10, i9) = match (l18, l1c) {
                    (None, None) => continue,
                    (None, Some(l1c)) => (l1c, None),
                    (Some(l18), l1c) => (l18, l1c),
                };
                let slots = &mut self.routes[r].points[i].slots;
                slots.swap(n - 1, i10);
                if let Some(i9) = i9 {
                    if n >= 2 {
                        slots.swap(n - 2, i9);
                    }
                }
            }
        }
    }

    /// `0x5D9710`.
    fn mark_near(&mut self) {
        for route in &mut self.routes {
            route.flags &= !0x1000;
        }
        for link in &self.links {
            let lo = [link.a[0].min(link.b[0]), link.a[1].min(link.b[1])];
            let hi = [link.a[0].max(link.b[0]), link.a[1].max(link.b[1])];
            for route in &mut self.routes {
                if route.flags >> 6 & 1 != 0 && route.flags >> 12 & 1 == 0 {
                    let b = route.bounds;
                    if b[0] < hi[0] && lo[0] < b[2] && b[1] < hi[1] && lo[1] < b[3] {
                        route.flags |= 0x1000;
                    }
                }
            }
        }
    }

    /// `0x5E2130`: one pass; whether anything changed.
    fn rewrite_once(&mut self) -> bool {
        let mut changed = false;
        for ci in 0..self.conns.len() {
            for sel in 0..3 {
                let c = &self.conns[ci];
                if closed(c, sel) {
                    continue;
                }
                let k = kind(c, sel);
                let f = c.flags;
                let at = self.at(ci);
                let dst = self.dest(ci);
                let dir_a = !(f >> 18) & 1;
                let dir_b = ((f >> 23) & 1) ^ dir_a;
                let (mut both, mut past, mut through) = (false, false, false);
                if matches!(k, 0 | 1 | 4 | 6 | 9) {
                    let before = self.blocked(at, sel, dir_a, ci, None);
                    let after = self.blocked(dst, sel, dir_b, ci, at);
                    if before && after {
                        both = true;
                    } else if before {
                        past = true;
                    } else if after {
                        through = true;
                    }
                } else if k == 2 {
                    both = self.blocked(dst, sel, dir_b, ci, at);
                } else {
                    continue;
                }
                let c = &mut self.conns[ci];
                if past {
                    c.flags = if sel == 1 {
                        (c.flags & 0xFFFF_FF2F) | 0x20
                    } else {
                        (c.flags & 0xFFFF_FFF2) | 0x2
                    };
                    changed = true;
                }
                if both || through {
                    c.flags = if sel == 1 {
                        (c.flags & 0xFFFF_FF7F) | 0x70
                    } else {
                        (c.flags & 0xFFFF_FFF7) | 0x7
                    };
                    changed = true;
                    if both {
                        self.dead_end(ci, sel, 1);
                    }
                }
            }
        }
        changed
    }

    fn allowed(&self, p: P, sel: usize) -> bool {
        self.point(p).flags >> [11, 25, 27][sel] & 1 != 0
    }

    /// `0x5E1210`: on through joins over the policy's points, at most 30 m.
    fn walk_near(&self, mut p: P, mut d: u32, sel: usize) -> P {
        let mut dist = 0.0f64;
        while dist < NEAR_WALK {
            if !self.allowed(p, sel) {
                return p;
            }
            let mut q = None;
            let mut followed = false;
            for ci in self.slots(p) {
                let c = &self.conns[ci];
                if bit18(c.flags) != d && automatic(c, sel) {
                    q = self.dest(ci);
                    if c.flags >> 23 & 1 != 0 {
                        d ^= 1;
                    }
                    followed = true;
                    break;
                }
            }
            if !followed || q == Some(p) {
                let base = if followed { q } else { Some(p) };
                q = base.and_then(|base| self.step(base, d));
                if !q.is_some_and(|q| self.allowed(q, sel)) {
                    return p;
                }
            }
            let Some(next) = q else {
                return p;
            };
            let (a, b) = (self.xy(p), self.xy(next));
            dist += (a[0] - b[0]).hypot(a[1] - b[1]);
            p = next;
        }
        p
    }

    /// `0x5E14B0`: of a point's two ways off, the one whose 30 m on ends
    /// further along.
    fn pick_way(&self, p: P, d: u32, sel: usize) -> Option<usize> {
        let live: Vec<usize> = self
            .slots(p)
            .into_iter()
            .take(2)
            .filter(|&ci| {
                let c = &self.conns[ci];
                let source = if c.flags & 15 == 3 { c.rb } else { c.ra };
                !closed(c, sel) && c.rb != source && bit18(c.flags) != d
            })
            .collect();
        match live.as_slice() {
            [] => None,
            [one] => Some(*one),
            [a, b, ..] => {
                let end = |ci: usize| {
                    let f = self.conns[ci].flags;
                    let dir = (!(f >> 23) ^ (f >> 18)) & 1;
                    self.dest(ci)
                        .map(|dest| self.point(self.walk_near(dest, dir, sel)).coord)
                };
                match (end(*a), end(*b)) {
                    (Some(fa), Some(fb)) if fb > fa => Some(*b),
                    _ => Some(*a),
                }
            }
        }
    }

    /// `0x5D8760`: the connection at `c`'s destination leading back.
    fn twin(&self, c: usize) -> Option<usize> {
        let at = self.at(c);
        let dst = self.dest(c);
        if dst == at {
            return Some(c);
        }
        let dst = dst?;
        let f = self.conns[c].flags;
        let want = ((f >> 23) ^ (f >> 18)) & 1;
        self.slots(dst).into_iter().find(|&wi| {
            let w = &self.conns[wi];
            bit18(w.flags) != want && {
                let source = if w.flags & 15 == 3 {
                    self.pt(w.rb, w.pb)
                } else {
                    self.pt(w.ra, w.pa)
                };
                source == at
            }
        })
    }

    fn in_use(&self, id: i32) -> bool {
        self.route(id)
            .is_some_and(|route| route.flags >> 6 & 1 != 0)
    }

    /// `0x5E15F0`: a road closed both ways carries its dead end back.
    fn dead_end(&mut self, c: usize, sel: usize, depth: usize) {
        if depth > 100 || !self.in_use(self.conns[c].rb) {
            return;
        }
        let (rb, pb, flags) = (self.conns[c].rb, self.conns[c].pb, self.conns[c].flags);
        let d = !(flags >> 18) & 1;
        let forward = d == 0;
        let mut p = self.pt(rb, pb);
        while let Some(at) = p {
            if self.point(at).flags >> 29 & 1 == 0 && self.routes[at.0].flags >> 7 & 1 != 0 {
                return;
            }
            for xi in self.slots(at) {
                let x = &self.conns[xi];
                if xi == c || bit18(x.flags) == d {
                    continue;
                }
                let k = kind(x, sel);
                if k == 7 || (sel == 0 && k == 8) || k == 10 {
                    continue;
                }
                let source = if x.flags & 15 == 3 { x.rb } else { x.ra };
                if source == rb {
                    continue;
                }
                if !self.in_use(source) {
                    set_kind(&mut self.conns[xi], sel, 7);
                    continue;
                }
                if automatic(x, sel) {
                    return;
                }
                let target = if x.flags >> 26 & 1 != 0 {
                    self.pick_way(at, d, sel)
                } else {
                    Some(xi)
                };
                if let Some(target) = target {
                    set_kind(&mut self.conns[target], sel, 2);
                }
                return;
            }
            for yi in self.slots(at) {
                let y = &self.conns[yi];
                if yi == c || bit18(y.flags) != d {
                    continue;
                }
                let y_end = y.flags & 15 == 3;
                let Some(z) = self.twin(yi) else {
                    continue;
                };
                let kz = kind(&self.conns[z], sel);
                if kz == 7 || (sel == 0 && kz == 8) || kz == 10 || y_end {
                    continue;
                }
                if !self.in_use(self.conns[z].rb) {
                    continue;
                }
                let recurse = automatic(&self.conns[z], sel);
                set_kind(&mut self.conns[z], sel, 7);
                if recurse {
                    self.dead_end(z, sel, depth + 1);
                }
            }
            p = self.step(at, u32::from(forward));
        }
    }

    /// `0x5D95F0`.
    fn clear_points(&mut self) {
        for route in &mut self.routes {
            route.flags &= !0x100;
            for point in &mut route.points {
                point.flags &= 0xE1FB_F7FF;
            }
        }
    }

    fn marked(&self, p: P, sel: usize, b5: u32) -> bool {
        let shift = match (sel, b5) {
            (0, 0) => 18,
            (0, _) => 11,
            (1, 0) => 26,
            (1, _) => 25,
            (_, 0) => 28,
            _ => 27,
        };
        self.point(p).flags >> shift & 1 != 0
    }

    fn bit(sel: usize, b5: u32) -> u32 {
        1 << match (sel, b5) {
            (0, 0) => 18,
            (0, _) => 11,
            (1, 0) => 26,
            (1, _) => 25,
            (_, 0) => 28,
            _ => 27,
        }
    }

    /// `0x5DE240`: the policy's bit along a route from `start` until a
    /// marked point or a way off ends it.
    fn derive_from(&mut self, start: P, d: u32, sel: usize) {
        let b5 = ((self.routes[start.0].flags >> 1) & 1) ^ d;
        let mut lc = Some(start);
        let mut p = Some(start);
        let mut done = false;
        let mut flush = false;
        loop {
            let q = p.and_then(|p| self.step(p, d));
            let go_flush;
            match q {
                None => {
                    done = true;
                    p = None;
                    go_flush = flush;
                }
                Some(q) => {
                    p = Some(q);
                    if self.marked(q, sel, b5) {
                        done = true;
                        go_flush = true;
                    } else {
                        for ci in self.slots(q) {
                            let c = &self.conns[ci];
                            if closed(c, sel) {
                                continue;
                            }
                            let f = c.flags;
                            let k3 = f & 15 == 3;
                            let auto = automatic(c, sel);
                            done = !(bit18(f) == d || (!k3 && !auto));
                            let b1 = if (f >> 8) & 15 == 3 || sel == 1 {
                                true
                            } else {
                                self.route(c.rb).is_some_and(|r| r.flags >> 7 & 1 != 0)
                            };
                            flush = if k3 { b1 } else { true };
                        }
                        go_flush = flush;
                    }
                }
            }
            if go_flush {
                flush = false;
                if let Some(from) = lc {
                    self.routes[from.0].flags |= 0x100;
                    if let Some(to) = p.filter(|to| to.0 == from.0) {
                        let (i0, i1) = (from.1.min(to.1), from.1.max(to.1));
                        let bit = Self::bit(sel, b5);
                        for point in &mut self.routes[from.0].points[i0..=i1] {
                            point.flags |= bit;
                        }
                    }
                }
                lc = p;
            }
            if done {
                return;
            }
        }
    }

    /// `0x5DE5C0`, then `0x5DE8D0`.
    fn derive_points(&mut self) {
        for sel in 0..3 {
            for ci in 0..self.conns.len() {
                let c = &self.conns[ci];
                if closed(c, sel) {
                    continue;
                }
                let f = c.flags;
                let start = if f & 15 == 3 {
                    self.at(ci)
                } else {
                    self.pt(c.ra, c.pa)
                };
                let d = match kind(c, sel) {
                    0 | 1 | 2 | 4 | 5 | 8 | 9 | 10 => (!(f >> 23) ^ (f >> 18)) & 1,
                    3 => {
                        if (f >> 8) & 15 != 3
                            && sel != 1
                            && !self.route(c.rb).is_some_and(|r| r.flags >> 7 & 1 != 0)
                        {
                            continue;
                        }
                        bit18(f)
                    }
                    _ => continue,
                };
                if let Some(start) = start {
                    self.derive_from(start, d, sel);
                }
            }
        }
        for route in &mut self.routes {
            if route.flags >> 8 & 1 == 0 {
                route.flags &= 0xFFFF_FD3F;
            }
        }
    }

    fn run(&mut self) -> usize {
        self.reset();
        self.order_slots();
        self.mark_near();
        let mut passes = 1;
        while self.rewrite_once() && passes <= 50 {
            passes += 1;
        }
        self.clear_points();
        self.derive_points();
        passes
    }

    fn write(&self, data: &mut [u8]) {
        for route in &self.routes {
            put_u32(data, route.offset + 0x70, route.flags);
            for (index, point) in route.points.iter().enumerate() {
                let q = route.offset + 0x8C + 0x38 * index;
                put_u32(data, q + 0x0C, point.flags);
                put_u16(data, q + 0x1C, point.slots[0]);
                put_u16(data, q + 0x1E, point.slots[1]);
            }
        }
        for (index, c) in self.conns.iter().enumerate() {
            put_u32(data, self.conn_at + 4 + 0x20 * index + 0x0C, c.flags);
        }
    }
}

/// `0x5E9E80`'s free-roam half over `routes` (a `RoutesFreeRoam.bin`), the
/// links as world setup left them; the bytes rewritten in place. None, and
/// the bytes as they were, when the file does not parse.
pub fn apply(routes: &mut [u8], links: &[Link]) -> Option<Summary> {
    let before = routes.to_vec();
    let mut model = Model::parse(routes, links)?;
    let passes = model.run();
    model.write(routes);
    let file = Model::parse(&before, links)?;
    Some(Summary {
        links: links
            .iter()
            .enumerate()
            .filter(|(_, link)| link.active)
            .map(|(index, _)| index)
            .collect(),
        near: model
            .routes
            .iter()
            .filter(|r| r.flags >> 12 & 1 != 0)
            .count(),
        passes,
        connections: model
            .conns
            .iter()
            .zip(&file.conns)
            .filter(|(a, b)| a.flags != b.flags)
            .count(),
        points: model
            .routes
            .iter()
            .zip(&file.routes)
            .flat_map(|(a, b)| a.points.iter().zip(&b.points))
            .filter(|(a, b)| a.flags != b.flags)
            .count(),
        disabled: model
            .routes
            .iter()
            .filter(|r| r.flags >> 6 & 1 == 0)
            .map(|r| r.id as u16)
            .collect(),
    })
}

/// Free roam's roads as a track load leaves them: `routes` and `paths`
/// (`RoutesFreeRoam.bin`, `PathsFreeRoam.bin`), world setup's `names`.
pub fn closed_roads(routes: &[u8], paths: &[u8], names: &[String]) -> Option<(Vec<u8>, Summary)> {
    let mut links = links(paths);
    activate(&mut links, names);
    let mut out = routes.to_vec();
    let summary = apply(&mut out, &links)?;
    Some((out, summary))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../nfsu2/TRACKS/ROUTESL4RA/");

    fn files() -> Option<(Vec<u8>, Vec<u8>)> {
        Some((
            std::fs::read(format!("{ROOT}RoutesFreeRoam.bin")).ok()?,
            std::fs::read(format!("{ROOT}PathsFreeRoam.bin")).ok()?,
        ))
    }

    fn stage(stage: i32) -> Vec<String> {
        vec![
            "BARRIERS_4000".to_string(),
            "PLAYER_BARRIERS_4000".to_string(),
            format!("BARRIERS_CAREER{stage}"),
        ]
    }

    #[test]
    fn a_hash_is_the_original_s() {
        assert_eq!(bin_hash(""), u32::MAX);
        assert_eq!(bin_hash("A"), u32::MAX.wrapping_mul(33).wrapping_add(65));
    }

    #[test]
    fn crossings_count_their_ends_and_never_parallels() {
        assert!(crosses([0.0, -1.0], [0.0, 1.0], [-1.0, 0.0], [1.0, 0.0]));
        assert!(crosses([0.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [1.0, 0.0]));
        assert!(!crosses([0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]));
        assert!(!crosses([0.0, 0.5], [0.0, 1.0], [-1.0, 0.0], [1.0, 0.0]));
    }

    /// The file's bytes after the pass, as `gate_bytes.py` writes them:
    /// with no link the point bits are the file's own (the file was cooked
    /// by the same derivation), and at stages 0, 2 and 4 every byte the
    /// reference writes.
    #[test]
    fn the_pass_writes_the_reference_s_bytes() {
        let Some((routes, paths)) = files() else {
            return;
        };
        let mut links = links(&paths);
        assert_eq!(links.len(), 1788);
        activate(&mut links, &[]);
        let mut none = routes.clone();
        let summary = apply(&mut none, &links).unwrap();
        assert_eq!(summary.points, 0, "{summary:?}");
        assert_eq!(summary.connections, 0, "{summary:?}");
        assert!(summary.disabled.is_empty());
        assert_eq!(crate::crc32::checksum(&none), 0xCB59_4603);
        for (at, crc) in [(0, 0xF983_380Au32), (2, 0x9F93_8F11), (4, 0x536C_50FB)] {
            let (out, summary) = closed_roads(&routes, &paths, &stage(at)).unwrap();
            assert_eq!(crate::crc32::checksum(&out), crc, "stage {at}: {summary:?}");
        }
    }

    /// D-Day's request from VitaU2's first boot (76.5 s, the car lot): on
    /// the file as stored the search goes south through links 124 and 342
    /// at the device's 3199 and 23 words; on the roads the pass leaves it
    /// goes north, 3245.5, through no gate (`gps_check.py`).
    #[test]
    fn d_day_s_route_goes_round_the_gates() {
        use crate::gps::{Outcome, Search, HUMAN};
        let Some((routes, paths)) = files() else {
            return;
        };
        let heading = 90.91f32.to_radians();
        let axis = [heading.cos(), heading.sin()];
        let (start, target) = ([1739.903, -704.312, 23.618], [-723.0, -913.0, 17.0]);
        let found = |bytes: &[u8]| {
            let net = crate::traffic_lanes::Network::parse(bytes).unwrap();
            let mut search = Search::new(&net, start, axis, target, HUMAN);
            match search.run(&net, || false).cloned() {
                Some(Outcome::Found(path)) => (path.cost, path.words.len()),
                other => panic!("{other:?}"),
            }
        };
        let (cost, words) = found(&routes);
        assert!((cost - 3199.4).abs() < 0.5 && words == 23, "{cost} {words}");
        let (roads, _) = closed_roads(&routes, &paths, &stage(0)).unwrap();
        let (cost, words) = found(&roads);
        assert!((cost - 3245.5).abs() < 0.5 && words == 23, "{cost} {words}");
    }

    /// Stage 0's gates: the links N21 names, the routes in their reach,
    /// the stubs through them out of use, the D-Day crossing's two writes
    /// (`REPORT.md` Q2) and traffic's nibble and bits untouched.
    #[test]
    fn stage_0_closes_the_gates_to_the_racers_and_the_gps_alone() {
        let Some((routes, paths)) = files() else {
            return;
        };
        let (out, summary) = closed_roads(&routes, &paths, &stage(0)).unwrap();
        assert_eq!(
            summary.links,
            [0, 59, 106, 124, 342, 1195, 1196, 1204, 1281, 1297, 1336]
        );
        assert_eq!(summary.near, 52);
        assert_eq!(summary.passes, 2);
        assert_eq!(summary.connections, 114);
        assert_eq!(summary.points, 427);
        assert_eq!(
            summary.disabled,
            [804, 813, 814, 817, 820, 822, 833, 834, 858, 861, 862]
        );
        let links = links(&paths);
        let before = Model::parse(&routes, &links).unwrap();
        let after = Model::parse(&out, &links).unwrap();
        assert_eq!(after.conns[718].flags, 0x0080_7472);
        assert_eq!(after.conns[744].flags, 0x0080_7477);
        for (a, b) in after.conns.iter().zip(&before.conns) {
            assert_eq!(a.flags & 0xF0, b.flags & 0xF0, "traffic's kind");
        }
        for (a, b) in after.routes.iter().zip(&before.routes) {
            for (p, q) in a.points.iter().zip(&b.points) {
                assert_eq!(p.flags & (3 << 25), q.flags & (3 << 25), "traffic's bits");
            }
        }
    }
}
