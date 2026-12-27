//! The drag race's lanes (item 89): the strip a drag runs on, the player's
//! car held in its lane with no steering, and a tap of the steering asking
//! for the next lane, as the original runs the player's drag
//! (`tools/research-races/RACES.md` R4's drag driver and R5's human lane
//! request, checked here against `SPEED2.EXE`).
//!
//! **The strip** is the player's own collection (`ai_route::HumanRoute`,
//! the drag controller's route context `0x428720`) on the race's file,
//! `Routes<id>F.bin` or `B.bin` backward, refreshed every frame from the
//! car's node, one node per element ([`Strip::from_collection`]): its lanes
//! run with the race and its fork is the one the request's lane takes
//! (goal 3's `0x414070`). A lane is an offset from the line, its byte over
//! 128 of the point's wider half-width (`0x401C40`), to the right of the
//! line where positive: a car's lateral is `(q - p) x t` with `p` the
//! element's point and `t` its tangent (`0x40D1B0`, `0x40F4A0`). Track
//! 4709's four lanes stand at -5.5, -1.9, 1.8 and 5.4 m; the pole in lane
//! 3.
//!
//! **A lane across a connection.** Where the strip passes from one route
//! onto another (4201F's split onto the two carriageways, routes 101 and
//! 102, and their join onto 103) the two routes' lines stand metres apart
//! (102's 7.0 m left of 100's, 103's 7.7 m right of 102's), but a lane runs
//! on: the collection's bridge (`0x41A180`) lays each lane on a Hermite
//! curve from the one route's lane to the other's over the gap's fillers,
//! and the planner measures and lays everything from a lane's own line, the
//! element's lane point with its bridge (`0x4123C0`, `0x4122C0`, through
//! `0x41D530`). So the strip keeps each node's lane points with their
//! bridge, the car's offset is from the lane's line ([`Strip::offset`]) and
//! the target is on it ([`Strip::lane_line`]); only the nearest lane reads
//! a node's own line and bytes, the road node's (`0x40F4A0` at `D+0xC`, the
//! element nearest the car's coordinate, `0x40AB10`). Each check reads its
//! own element (`0x4198C0`): the lane walk's permission the element at or
//! ahead of the car (flag 1, [`Strip::walk_element`]), so a route's lanes
//! decide from the last metres before it; the wall's and a hit's nearest
//! lane and the hit's permission the car's context row's (`row+0x28`, its
//! lane 0 point nearest, [`Strip::row_element`]); the lanes' ends are the
//! collection's own, whichever element asks. Measured from the
//! route's line the lanes jumped at the join of two routes: the car was
//! aimed a carriageway off and swerved 15 degrees each way (run 0315,
//! STAGE_1_DRAG_1).
//!
//! **Who steers.** A drag's player car has the drag controller (`0x4299C0`)
//! and its driver `0x427F20`, whose update (`0x4220A0`) runs the race's
//! shared driver (`0x421030`) and then copies the player's own pedals over
//! its outputs: the shared driver's steering stands, and the player's
//! steering never reaches the wheels (`0x427F64` turns the embedded
//! driver's steering off, so `0x41E2C0` skips `0x41DFC0`). The shared driver
//! steers along a path its planner lays toward the requested lane
//! (`0x420D40`, `0x41D530`, `0x40FC80`).
//!
//! **The lane asked for.** The steering's events (`0xB8` and `0xBA` toward
//! the lower lanes, `0xB9` and `0xBB` toward the higher) reach `0x4102B0`,
//! which turns a press into a direction (`D+0x7B4` 0 or 1, the exclusion
//! `+0x7B8..+0x7BC` and its latch `+0x7C0` cleared) and any release into 2,
//! none. Each frame the drag controller's update (`0x42DF10`): ends an
//! exclusion once the car's nearest lane is outside it and the car within
//! 0.5 m of that lane's middle (`0x783824`, through `0x419BC0`); then, with
//! a direction held, walks up to four permitted lanes that way from the
//! nearest (`0x41D720`, `0x412500`) and, the first time, excludes every lane
//! from the far edge to the nearest (`[2, n]` going up, `[n, 5]` going
//! down); with none, asks for the nearest lane outside the exclusion
//! (`0x40FDE0`). So a tap asks for the next lane, and a longer hold carries
//! the car further until it is let go. The request's offset is the lane's
//! middle, its slope `0x576790` over `0x81E370`, made at start (`0x77A730`)
//! from `0x7E9C68`'s (0, 0.75) and (100, 0.25) and read in mph
//! (`0x78426C`); RACES.md R5 has km/h, but the instruction multiplies by
//! 2.237.
//!
//! **Walls and other cars** (the human goal `0x426A70`, its actions'
//! execution `0x4249C0` and `0x4246B0`). Against a wall (a world contact
//! whose normal is within 0.1 of level, `0x403450`) the request is the
//! nearest lane's middle at the planner's own slope 0.151 (`0x405410`) and
//! the player's exclusion is dropped. A hit of 8.33 or more from another
//! car (`0x402AE0`) drops the exclusion too and puts the request back in
//! the car's own lane when the two stand in different lanes; in the same
//! lane it picks its own lane or the far side by the cars' places
//! ([`Lanes::contact`]). The speed each loses is the collision's. A test
//! run has no other cars, so the contact rule waits for them.
//!
//! **The steering** (ours, in the original's shape). The planner's lateral
//! step is ported: from the car's own offset toward the lane's middle at
//! the request's slope a metre (`0x40FC80`), sampled at the shared driver's
//! look-ahead (`0x415F80`: `0x7E9D94` by speed times `0x7E9DF8` by the
//! car's level, mover 1). The heading errors to that point (`0x4054D0`),
//! their filters (`0x576BB0`) and the linear law with mode 1's gains
//! (`0x78395C`, `0x783994`, `0x783978`), then the final range by speed
//! (`0x7E9E0C`) and slew (`0x421C27`). The original's mode 1 runs its
//! adaptive branch (`0x421423`) in place of the linear law, and its path is
//! a series of route elements refreshed by its own rules; both are ours
//! here: the path is laid again every frame from where the car is.

/// The lanes a drag's strip carries, its route's own (`0x40F4A0` searches
/// 2 to 5 going forward).
pub const LANES: std::ops::RangeInclusive<i32> = 2..=5;
/// `D+0x7B8`, `+0x7BC`: no exclusion.
pub const NO_EXCLUSION: i32 = 255;
/// `0x41D720`'s count: the most lanes a held direction asks to cross.
pub const WALK: i32 = 4;
/// `0x783824`: within this of the nearest lane's middle an exclusion ends.
pub const SETTLED: f32 = 0.5;
/// `0x7837D8`: the planner's own slope (`0x405410`).
pub const PLANNER_SLOPE: f32 = 0.151;
/// `0x7E9C68`: the request's slope by speed, mph (`0x77A730`, `0x576790`).
pub const SLOPE_BY_MPH: [(f32, f32); 2] = [(0.0, 0.75), (100.0, 0.25)];
/// `0x78426C`: m/s to mph.
pub const MPH: f32 = 2.237;
/// `0x402AE0`'s least contact for a car to count (`0x78373C`, 8.3333),
/// equality passing (goal 3's hit, `0x403410`).
pub const CONTACT_LEAST: f32 = f32::from_bits(0x4105_5532);
/// `0x403450`'s wall: a contact whose normal's height is under this
/// (`0x5A0160`, `0x784358`); the runtime's chassis meets walls only.
#[allow(dead_code)]
pub const WALL_NORMAL_Z: f32 = 0.1;
/// The stick's travel past which the steering counts as pressed one way
/// (ours: the original's lane events are a key's or the pad's, `0x4102B0`).
pub const PRESS: f32 = 0.5;

/// One point of the strip: a route point of the driving line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    pub position: [f32; 3],
    /// The point's stored tangent (`0x40D160`).
    pub tangent: [f32; 2],
    pub half_width: f32,
    pub lane_offset: [i8; 10],
    /// The lanes its route carries (`+0x82 + lane`, `0x40AE90`).
    pub lanes: [bool; 10],
    /// Its distance along the strip from the first node, metres (ours: the
    /// straight segments' lengths).
    pub along: f32,
    /// Lanes 0 and 2 to 5's middles (`ai_collection::LANES`' order), the
    /// element's own lane points (`0x4122C0` at the lane,
    /// `Element::lane_point`): the line's point, the lane's byte and its
    /// bridge across a connection (`0x41A180`).
    pub lane_points: [[f32; 2]; 5],
}

/// A lane's slot in [`Node::lane_points`]: 0 and 2 to 5 have one.
fn lane_slot(lane: i32) -> Option<usize> {
    crate::ai_collection::LANES
        .iter()
        .position(|&each| each == lane)
}

impl Node {
    /// Lanes 0 and 2 to 5's middles from the line and the bytes alone, as
    /// a node with no bridge has them.
    #[cfg(test)]
    pub fn unbridged(&self) -> [[f32; 2]; 5] {
        crate::ai_collection::LANES.map(|lane| self.line_point(self.lane_base(lane)))
    }

    /// The point `lateral` to the right of this node's line.
    fn line_point(&self, lateral: f32) -> [f32; 2] {
        [
            self.position[0] + self.tangent[1] * lateral,
            self.position[1] - self.tangent[0] * lateral,
        ]
    }

    /// Lane `lane`'s middle here: lanes 0 and 2 to 5 their lane points,
    /// any other its byte from the line.
    pub fn lane_point(&self, lane: i32) -> [f32; 2] {
        match lane_slot(lane) {
            Some(slot) => self.lane_points[slot],
            None => self.line_point(self.lane_base(lane)),
        }
    }

    /// `0x401C40`: lane `lane`'s middle from the line.
    pub fn lane_base(&self, lane: i32) -> f32 {
        usize::try_from(lane)
            .ok()
            .and_then(|lane| self.lane_offset.get(lane))
            .map_or(0.0, |&byte| f32::from(byte) * self.half_width / 128.0)
    }

    /// `0x40AE90`: whether its route carries lane `lane` (2 to 9; the
    /// racing lines 0 and 1 are taken as carried, inferred, since no walk
    /// reaches them from 2 to 5).
    pub fn carries(&self, lane: i32) -> bool {
        match lane {
            0 | 1 => true,
            2..=9 => self.lanes[lane as usize],
            _ => false,
        }
    }

    /// `0x40D1B0`: `q`'s lateral from this point's line, positive to its
    /// right.
    pub fn lateral(&self, q: [f32; 2]) -> f32 {
        (q[0] - self.position[0]) * self.tangent[1] - (q[1] - self.position[1]) * self.tangent[0]
    }
}

/// Where a car stands on the strip.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Located {
    /// The node behind it, its segment's.
    pub node: usize,
    /// How far along the segment from that node, 0 to 1 (beyond at the
    /// ends).
    pub fraction: f32,
    /// Metres along the strip.
    pub along: f32,
    /// Its lateral from the node's line (`0x40D1B0`).
    pub lateral: f32,
    /// Where it stands.
    pub position: [f32; 2],
    /// The controller's road node (`D+0xC`): the node whose along is
    /// nearest the car's, the first of two as near (the element nearest
    /// the car's coordinate, `0x40AB10(x, 0, 0, 0)`, set by `0x428720`'s
    /// `virtual18`).
    pub road: usize,
}

/// The strip.
#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    pub nodes: Vec<Node>,
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl Strip {
    /// The strip of a route context's collection, one node per element
    /// (`0x4122C0` with no offset): the element's node moved its along on
    /// its tangent (`0x401AA0`), at the node's height; its lane bytes by
    /// the element's direction (`mapped`), lanes 2 to 5 carried as
    /// `0x40AE90` reads them, its along the element's coordinate, and lanes
    /// 2 to 5's points the element's own, its bridge's offsets with them
    /// (`Element::lane_point`). An element not past the last kept is
    /// skipped.
    pub fn from_collection(
        collection: &crate::ai_collection::Collection,
        network: &crate::ai_collection::Network,
    ) -> Option<Strip> {
        let mut nodes: Vec<Node> = Vec::new();
        for e in &collection.elements {
            if nodes.last().is_some_and(|last| e.coord <= last.along) {
                continue;
            }
            let tangent =
                crate::ai_planner::projection_tangent(&e.node, e.previous.as_ref(), e.reverse);
            let along = f64::from(e.along);
            let segment = network.get(&e.segment);
            let mut lanes = [false; 10];
            for lane in LANES {
                lanes[lane as usize] = segment.is_some_and(|segment| {
                    crate::ai_actions::lane_available(lane, e.reverse, &|at| segment.available(at))
                });
            }
            nodes.push(Node {
                position: [
                    (f64::from(e.node.xy[0]) + tangent[0] * along) as f32,
                    (f64::from(e.node.xy[1]) + tangent[1] * along) as f32,
                    f32::from(e.node.height) / 8.0,
                ],
                tangent: [tangent[0] as f32, tangent[1] as f32],
                half_width: f32::from(e.node.widths[0].max(e.node.widths[1])) / 256.0,
                lane_offset: std::array::from_fn(|k| {
                    e.node.lanes[crate::ai_planner::mapped(e.reverse, k as i32) as usize]
                }),
                lanes,
                along: e.coord,
                lane_points: crate::ai_collection::LANES.map(|lane| e.lane_point(lane)),
            });
        }
        (nodes.len() >= 2).then_some(Strip { nodes })
    }

    /// Where `q` stands: its nearest segment's projection, and its road
    /// node.
    pub fn locate(&self, q: [f32; 2]) -> Located {
        let last = self.nodes.len() - 2;
        let mut best = (f32::MAX, 0usize, 0.0f32);
        for index in 0..=last {
            let (a, b) = (self.nodes[index].position, self.nodes[index + 1].position);
            let d = [b[0] - a[0], b[1] - a[1]];
            let length2 = (d[0] * d[0] + d[1] * d[1]).max(1e-6);
            let raw = ((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / length2;
            // The ends run on past their nodes.
            let t = match index {
                0 if last == 0 => raw,
                0 => raw.min(1.0),
                _ if index == last => raw.max(0.0),
                _ => raw.clamp(0.0, 1.0),
            };
            let p = [a[0] + d[0] * t, a[1] + d[1] * t];
            let gap = distance(p, q);
            if gap < best.0 {
                best = (gap, index, t);
            }
        }
        let (_, index, t) = best;
        let node = &self.nodes[index];
        let length = self.nodes[index + 1].along - node.along;
        let along = node.along + t * length;
        let mut road = 0;
        for (k, n) in self.nodes.iter().enumerate() {
            if (n.along - along).abs() < (self.nodes[road].along - along).abs() {
                road = k;
            }
        }
        Located {
            node: index,
            fraction: t,
            along,
            lateral: node.lateral(q),
            position: q,
            road,
        }
    }

    /// Lane `lane`'s line at `along`: its middle, between the two nodes'
    /// lane points (run on past the strip's ends), and its way, the one's
    /// to the other's (ours: the original's path is a point an element,
    /// `0x41D530`, and its driver aims between them).
    pub fn lane_line(&self, along: f32, lane: i32) -> ([f32; 2], [f32; 2]) {
        let last = self.nodes.len() - 1;
        let index = self
            .nodes
            .windows(2)
            .position(|pair| along < pair[1].along)
            .unwrap_or(last - 1);
        let (a, b) = (&self.nodes[index], &self.nodes[index + 1]);
        let t = (along - a.along) / (b.along - a.along).max(1e-3);
        let (p, q) = (a.lane_point(lane), b.lane_point(lane));
        let d = [q[0] - p[0], q[1] - p[1]];
        let length = d[0].hypot(d[1]);
        let way = if length > 1e-4 {
            [d[0] / length, d[1] / length]
        } else {
            a.tangent
        };
        ([p[0] + d[0] * t, p[1] + d[1] * t], way)
    }

    /// `0x4123C0`: the car's offset from lane `lane`'s line at `at`,
    /// positive to its right.
    pub fn offset(&self, at: &Located, lane: i32) -> f32 {
        let (p, way) = self.lane_line(at.along, lane);
        (at.position[0] - p[0]) * way[1] - (at.position[1] - p[1]) * way[0]
    }

    /// Lane `lane`'s middle at `at` from its node's line: its lateral less
    /// its offset from the lane.
    #[cfg(test)]
    pub fn lane_base(&self, at: &Located, lane: i32) -> f32 {
        at.lateral - self.offset(at, lane)
    }

    /// `0x40F4A0` at `at`'s road node: the lane nearest the car's lateral
    /// from that node's line (`0x40D1B0`), each lane's middle its byte
    /// (`0x401C40`, no bridge), among those the node's route carries,
    /// ascending, the strictly nearer winning, none past 9e9; `excluded`
    /// skips its inclusive range unless an end is [`NO_EXCLUSION`].
    pub fn nearest(&self, at: &Located, excluded: (i32, i32)) -> Option<i32> {
        self.nearest_on(at.road, at.position, excluded)
    }

    /// `0x40F4A0` on node `index`'s line and bytes for a car at `q`.
    pub fn nearest_on(&self, index: usize, q: [f32; 2], excluded: (i32, i32)) -> Option<i32> {
        let node = &self.nodes[index];
        let lateral = node.lateral(q);
        let open = excluded.0 == NO_EXCLUSION || excluded.1 == NO_EXCLUSION;
        let mut best: Option<(i32, f32)> = None;
        for lane in LANES {
            if !node.carries(lane) || (!open && lane >= excluded.0 && lane <= excluded.1) {
                continue;
            }
            let gap = (node.lane_base(lane) - lateral).abs();
            if gap < best.map_or(9.0e9, |(_, best)| best) {
                best = Some((lane, gap));
            }
        }
        best.map(|(lane, _)| lane)
    }

    /// `0x4198C0` on the strip, a node standing for its element: the node
    /// whose lane `lane` point (`0x4122C0`) is nearest `q`, the first of
    /// two as near, skipping on where far; with `ahead` (flag 1, tolerance
    /// 0) stepped on while `q` stands past it along its tangent (its
    /// remaining length, the element's coordinate less `q`'s, `0x40AE30`,
    /// under 0); none off the strip's end. Ours: no height in the score,
    /// the car's not being carried; a drag's collection does not pass over
    /// itself.
    pub fn locator(&self, q: [f32; 2], lane: i32, ahead: bool) -> Option<usize> {
        let points: Vec<[f32; 3]> = self
            .nodes
            .iter()
            .map(|n| {
                let p = n.lane_point(lane);
                [p[0], p[1], 0.0]
            })
            .collect();
        let heights = vec![0i16; self.nodes.len()];
        let remaining: Vec<f32> = self
            .nodes
            .iter()
            .map(|n| {
                -((q[0] - n.position[0]) * n.tangent[0] + (q[1] - n.position[1]) * n.tangent[1])
            })
            .collect();
        let found = crate::ai_planner::locate(
            &points,
            &heights,
            &remaining,
            [q[0], q[1], 0.0],
            u8::from(ahead),
            0.0,
            0,
        );
        usize::try_from(found.index).ok()
    }

    /// The element the lane walk's permission reads (`0x41D720`): the
    /// first at or ahead of `q`, from the nearest by lane `lane`'s points
    /// (`0x4198C0(C+0x60, 1, lane, 0, 0)`, the walk's raw nearest lane);
    /// past the strip's end its last (ours: the original reads no
    /// element there).
    pub fn walk_element(&self, q: [f32; 2], lane: i32) -> usize {
        self.locator(q, lane, true).unwrap_or(self.nodes.len() - 1)
    }

    /// A car's context row's element (`row+0x28`, `0x6148E0` through
    /// `0x419C10`: `0x4198C0(position, 0, 0, 0, 0)`): the node whose lane
    /// 0 point is nearest `q`. The wall's and the hit's nearest lanes and
    /// the hit's permission read it (`0x4249C0`, `0x4246B0`).
    pub fn row_element(&self, q: [f32; 2]) -> usize {
        self.locator(q, 0, false).unwrap_or(0)
    }

    /// `0x412500`'s carried checks alone (`0x40AE90`) on node `element`: a
    /// destination of lane 0 or 2 to 5 that its route carries; between two
    /// of 2 to 5
    /// every lane crossed carried too. The lanes' ends (`0x40AF30`, -0.1)
    /// and the track's exclusion rows (`0x40B110`) are
    /// [`Lanes::permitted`]'s.
    pub fn permitted(&self, element: usize, from: i32, to: i32) -> bool {
        if !(to == 0 || LANES.contains(&to)) {
            return false;
        }
        let node = &self.nodes[element];
        let old = node.carries(from);
        if !node.carries(to) {
            return false;
        }
        if LANES.contains(&from) && LANES.contains(&to) && old {
            let step = if to > from { 1 } else { -1 };
            let mut lane = from;
            while lane != to {
                lane += step;
                if !node.carries(lane) {
                    return false;
                }
            }
        }
        true
    }

    /// Each lane's end ahead of `at` within `reach` metres, as the
    /// collection's (`+0xAC + 4 x lane`, `ai_collection::lane_progress`):
    /// where a lane 2 to 5 is not carried, the node before's along; every
    /// other lane, and one carried throughout, 99999. Ours only in that
    /// the strip's nodes stand for the collection's elements.
    pub fn lane_ends(&self, at: &Located, reach: f32) -> [f64; 10] {
        let mut ends = [99999.0f64; 10];
        let mut index = at.node;
        while let Some(node) = self.nodes.get(index) {
            if node.along > at.along + reach {
                break;
            }
            let before = index
                .checked_sub(1)
                .map_or(0.0, |k| f64::from(self.nodes[k].along));
            for lane in LANES {
                if !node.carries(lane) {
                    let end = &mut ends[lane as usize];
                    *end = end.min(before);
                }
            }
            index += 1;
        }
        ends
    }

    /// The strip's point `along` metres on, `lateral` to the right of its
    /// line (ours: the nodes' positions and tangents between them).
    pub fn point(&self, along: f32, lateral: f32) -> [f32; 2] {
        let last = self.nodes.len() - 1;
        let index = self
            .nodes
            .windows(2)
            .position(|pair| along < pair[1].along)
            .unwrap_or(last - 1);
        let (a, b) = (&self.nodes[index], &self.nodes[index + 1]);
        let length = (b.along - a.along).max(1e-3);
        let t = (along - a.along) / length;
        let position = [
            a.position[0] + (b.position[0] - a.position[0]) * t,
            a.position[1] + (b.position[1] - a.position[1]) * t,
        ];
        let w = t.clamp(0.0, 1.0);
        let way = [
            a.tangent[0] + (b.tangent[0] - a.tangent[0]) * w,
            a.tangent[1] + (b.tangent[1] - a.tangent[1]) * w,
        ];
        let norm = way[0].hypot(way[1]).max(1e-6);
        let right = [way[1] / norm, -way[0] / norm];
        [
            position[0] + right[0] * lateral,
            position[1] + right[1] * lateral,
        ]
    }
}

/// `0x576790` over `0x81E370`: the request's slope, metres sideways a metre
/// on, at `speed` m/s.
pub fn slope(speed: f32) -> f32 {
    let x = speed * MPH;
    let [(x0, y0), (x1, y1)] = SLOPE_BY_MPH;
    if x <= x0 {
        y0
    } else if x >= x1 {
        y1
    } else {
        y0 + (y1 - y0) * (x - x0) / (x1 - x0)
    }
}

/// `0x5764D0`: a uniform curve's value at `x`, its values spread evenly
/// over `[min, max]`, held at its ends.
fn uniform(values: &[f32], min: f32, max: f32, x: f32) -> f32 {
    let last = values.len() - 1;
    let t = (x - min) * (last as f32 / (max - min));
    if t <= 0.0 {
        return values[0];
    }
    let index = t as usize;
    if index >= last {
        return values[last];
    }
    let fraction = t - index as f32;
    values[index] * (1.0 - fraction) + values[index + 1] * fraction
}

/// `0x7E9D94` (values at `0x7E8F6C`): the look-ahead by speed, 0 to 160.
pub const LOOK_BY_SPEED: [f32; 10] = [
    22.897_2, 22.897_2, 24.0, 27.9, 33.0, 39.0, 45.8, 49.4, 53.1, 55.9,
];
/// `0x7E9DF8` (values at `0x7E8FC4`): its factor by the car's level, 0 to 3.
pub const LOOK_BY_LEVEL: [f32; 2] = [1.3, 1.1];
/// `0x7E9E0C` (values at `0x7E9074`): the steering's range by speed,
/// degrees, 0 to 160.
pub const RANGE_BY_SPEED: [f32; 10] = [45.0, 30.0, 5.5, 5.0, 3.0, 2.0, 2.0, 2.0, 2.0, 2.0];

/// `0x415F80`, mover 1: how far ahead the shared driver aims, at the car's
/// signed speed along itself and its level (`0x5B5330`).
pub fn look_ahead(forward: f32, level: u8) -> f32 {
    uniform(&LOOK_BY_SPEED, 0.0, 160.0, forward)
        * uniform(&LOOK_BY_LEVEL, 0.0, 3.0, f32::from(level))
}

/// `0x78395C`, `0x783994`, `0x783978`: the linear law's gains by mode, on
/// the blended error, its mean rate and its normalised history.
pub const GAIN_ERROR: [f32; 7] = [0.9, 1.0, 0.8, 0.7, 0.85, 0.5, 0.0];
pub const GAIN_RATE: [f32; 7] = [0.3, 0.08, 0.18, 0.0, 0.12, 0.0, 0.0];
pub const GAIN_HISTORY: [f32; 7] = [0.2, 0.0, 0.1, 1.42, 0.79, 1.0, 0.0];
/// The player's car runs full physics, mover 1, which is mode 1
/// (`0x421030`).
pub const MODE: usize = 1;
/// `0x81E5AC` (made at `0x77A7D0`): the history's limit.
pub const HISTORY_LIMIT: f32 = 0.104_719_76;
/// `0x7845A0`: under this the two errors weigh a half each.
pub const BLEND_FLOOR: f32 = 0.000_01;
/// `0x78449C`: the desired steering's limit, radians.
pub const STEER_LIMIT: f32 = 0.785_398_2;
/// `0x783A20`: the slew, the range's widths a second.
pub const SLEW: f32 = 100.0;

/// A ring of the steering's filters (`0x576970`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Ring {
    samples: [f32; 5],
    count: usize,
    index: usize,
    total: f32,
    mean: f32,
}

impl Ring {
    fn push(&mut self, value: f32) {
        self.count = (self.count + 1).min(self.samples.len());
        self.total = self.total + value - self.samples[self.index];
        self.samples[self.index] = value;
        self.mean = self.total / self.count as f32;
        self.index = (self.index + 1) % self.samples.len();
    }
}

/// One error's filter (`0x4016B0(5, 5, 30)`, updated by `0x576BB0`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct History {
    error: f32,
    dt: Ring,
    area: Ring,
    rate: Ring,
}

/// `0x4016B0`'s scale.
const HISTORY_SCALE: f32 = 30.0;

impl History {
    fn update(&mut self, error: f32, dt: f32) {
        let old = self.error;
        self.error = error;
        let delta = error - old;
        self.dt.push(dt);
        self.area.push((0.5 * delta + old) * dt);
        self.rate.push(if dt > 0.0 { delta / dt } else { 0.0 });
    }

    fn normalised(&self) -> f32 {
        if self.area.count == 0 || self.dt.total == 0.0 {
            return 0.0;
        }
        self.area.total * self.area.count as f32 / (self.dt.total * HISTORY_SCALE)
    }
}

fn wrap(angle: f32) -> f32 {
    (angle + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

/// The shared driver's steering state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Steering {
    heading: History,
    velocity: History,
    /// `D+0x1E0` as degrees, positive to the left.
    pub degrees: f32,
}

/// The car as the driver reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Car {
    pub position: [f32; 2],
    /// Radians from +x toward +y (`+0x40C`).
    pub heading: f32,
    /// `+0x70`, `+0x74`.
    pub velocity: [f32; 2],
    /// `+0x42C`: along the car, negative backing up.
    pub forward: f32,
    /// `0x5B5330`: its level, 0 to 3.
    pub level: u8,
}

impl Steering {
    /// One frame toward `target` (`0x4054D0`, `0x421212`, `0x421C27`):
    /// the wheels' angle, radians, positive to the left.
    pub fn step(&mut self, car: &Car, target: [f32; 2], dt: f32) -> f32 {
        let aim = (target[1] - car.position[1]).atan2(target[0] - car.position[0]);
        let heading = wrap(car.heading - aim);
        let speed = car.velocity[0].hypot(car.velocity[1]);
        // `0x7E9D34`: the travel's way counts from 5 m/s, wholly from 10.
        let alpha = ((speed - 5.0) / 5.0).clamp(0.0, 1.0);
        let velocity = if alpha <= 0.0 {
            heading
        } else {
            let travel = car.velocity[1].atan2(car.velocity[0]);
            alpha * wrap(travel - aim) + (1.0 - alpha) * heading
        };
        self.heading.update(heading, dt);
        self.velocity.update(velocity, dt);
        let (p, r) = (self.heading.error, self.velocity.error);
        let (wp, wr) = if p * r < 0.0 {
            (1.0, 0.0)
        } else {
            let squared = p * p + r * r;
            if squared < BLEND_FLOOR {
                (0.5, 0.5)
            } else {
                (p * p / squared, r * r / squared)
            }
        };
        let error = wp * p + wr * r;
        let rate = (wp * self.heading.rate.mean + wr * self.velocity.rate.mean).clamp(-1.0, 1.0);
        let history = (wp * self.heading.normalised() + wr * self.velocity.normalised())
            .clamp(-HISTORY_LIMIT, HISTORY_LIMIT);
        let mut desired =
            -(GAIN_ERROR[MODE] * error + GAIN_RATE[MODE] * rate + GAIN_HISTORY[MODE] * history);
        desired = desired.clamp(-STEER_LIMIT, STEER_LIMIT);
        // Backing up the wheels turn the other way (inferred: the
        // longitudinal branch's negation before `0x421C27`).
        if car.forward < 0.0 {
            desired = -desired;
        }
        let signed_speed = if car.forward < 0.0 { -speed } else { speed };
        let range = uniform(&RANGE_BY_SPEED, 0.0, 160.0, signed_speed).clamp(0.0, 45.0);
        if range <= 0.0 {
            return self.degrees.to_radians();
        }
        let wanted = (desired.to_degrees() / range).clamp(-1.0, 1.0);
        let current = self.degrees / range;
        let most = SLEW * dt.max(0.000_1);
        self.degrees = (current + (wanted - current).clamp(-most, most)) * range;
        self.degrees.to_radians()
    }
}

/// The lane command (`D+0x7B4`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// 0: toward the lower lanes, the left.
    Lower,
    /// 1: toward the higher, the right.
    Higher,
    /// 2: none held.
    Neutral,
}

/// The planner's request (`D+0x6E0`, `0x4053B0`): a lane, an offset from
/// its middle and the slope a metre to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Request {
    pub lane: i32,
    pub offset: f32,
    pub slope: f32,
}

/// A car's row for the contact rule (`Q+8+48 x i`): its lateral on the
/// strip, half its width (`+0x8`) and its place along the route (`+0x10`).
/// It waits for a race's other cars, which a test run has none of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub at: Located,
    pub half_width: f32,
}

impl Row {
    /// `0x60BFA0`: its offset from lane `lane`'s middle.
    fn offset(&self, strip: &Strip, lane: i32) -> f32 {
        strip.offset(&self.at, lane)
    }
}

/// `0x4246B0`'s rule, a drag's hit: in different lanes the car keeps its
/// own; in the same lane, with the other's lateral less the car's `c`
/// (`0x60C010`), the side toward the other is tried: permitted, the car
/// keeps its lane unless it should give way, which it should when both
/// stand within their half widths of the lane's middle (`u`, `v`, their
/// offsets' sizes) and the other is level or ahead (`gap`, `0x60BFF0`), or
/// else when the car is no nearer the middle than the other or the other
/// is a human's (`0x614880`); otherwise the far side if permitted, else its
/// own lane. The racers' hit (`ai_controller`) and the player's
/// ([`Lanes::contact`]) both run it.
#[allow(clippy::too_many_arguments)]
pub fn contact_lane(
    own_lane: i32,
    other_lane: i32,
    c: f64,
    u: f32,
    v: f32,
    own_half: f32,
    other_half: f32,
    gap: f64,
    other_human: bool,
    permitted: &dyn Fn(i32, i32) -> bool,
) -> i32 {
    if own_lane != other_lane {
        return own_lane;
    }
    let give_way = if own_half > u && v < other_half {
        gap >= 0.0
    } else {
        u >= v || other_human
    };
    let (toward, away) = if c >= 0.0 {
        (own_lane + 1, own_lane - 1)
    } else {
        (own_lane - 1, own_lane + 1)
    };
    if permitted(own_lane, toward) && !give_way {
        own_lane
    } else if permitted(own_lane, away) {
        away
    } else {
        own_lane
    }
}

/// A drag's lanes for the player's car.
#[derive(Clone, Debug, PartialEq)]
pub struct Lanes {
    pub strip: Strip,
    pub command: Command,
    /// `D+0x7B8`, `+0x7BC`.
    pub excluded: (i32, i32),
    /// `D+0x7C0`.
    pub latched: bool,
    /// `K+0x791`, `+0x790`: the lower and the higher's last state.
    held: [bool; 2],
    pub request: Request,
    pub steering: Steering,
    /// Where the car stood last frame.
    pub at: Option<Located>,
    /// A hit running (goal 3's `0xC`, `0x426A70`): re-run every frame
    /// while a car touches (`0x41CC90` at -1).
    pub hitting: bool,
    /// The severity (`+0x60`) of the contact that started the running hit,
    /// for the runlog: the threshold's units are inferred (S13's
    /// `0x402AE0`), to be checked on the device.
    pub hit_severity: f32,
    /// The raced track (`*0x883DAC + 0x8A`) and its direction
    /// (`0x89E7A4`), for its exclusion rows (`0x40B110`).
    pub track: i32,
    pub backward: bool,
    /// The car's race route coordinate (car+0x8FC) the caller gave this
    /// frame, 0 with none; the lanes' ends' reach by the car's speed
    /// (`ai_route::reach`, the drag controller's `virtual60` `0x408240`).
    pub coordinate: f32,
    reach: f32,
    /// This frame's walk refused a step its carried lanes allow: from, to
    /// and whether by the track's exclusion (else by a lane's end), for the
    /// caller's log.
    pub refused: Option<(i32, i32, bool)>,
    /// The route context's lane ends and end (`LaneProgress`, the last
    /// element's coordinate), from [`Lanes::follow`]; none on a fixed
    /// strip, whose ends [`Strip::lane_ends`] reads (ours).
    pub progress: Option<([f64; 10], f64)>,
}

/// A car of the race touching the player's in a drag: where it stands,
/// both cars' half widths (their hulls' boxes, the rows' `+0x8`) and the
/// record's severity (`+0x60`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub position: [f32; 2],
    pub half_width: f32,
    pub own_half_width: f32,
    pub severity: f32,
}

impl Lanes {
    /// The strip, the car in no lane yet: the first frame asks for the
    /// nearest (the default action's fallback `0x420ED0`), with no
    /// direction held (inferred: the constructor does not set `+0x7B4`).
    pub fn new(strip: Strip) -> Lanes {
        Lanes {
            strip,
            command: Command::Neutral,
            excluded: (NO_EXCLUSION, NO_EXCLUSION),
            latched: false,
            held: [false; 2],
            request: Request {
                lane: -1,
                offset: 0.0,
                slope: PLANNER_SLOPE,
            },
            steering: Steering::default(),
            at: None,
            hitting: false,
            hit_severity: 0.0,
            track: 0,
            backward: false,
            coordinate: 0.0,
            reach: 0.0,
            refused: None,
            progress: None,
        }
    }

    /// This frame's strip from the player's route context and its lanes'
    /// ends: `ends` lane 0's and 2 to 5's, the rest 99999; `end` the last
    /// element's coordinate.
    pub fn follow(&mut self, strip: Strip, ends: [f64; 10], end: f64) {
        self.strip = strip;
        self.progress = Some((ends, end));
    }

    /// The raced track and its direction, for the exclusion rows.
    pub fn with_race(mut self, track: i32, backward: bool) -> Lanes {
        self.track = track;
        self.backward = backward;
        self
    }

    /// `0x412500` for the player's car (kind 2, no AI lead) on the strip's
    /// node `element`, the element its caller hands it as `this`: that
    /// element's carried lanes (`0x40AE90`), and the collection's own,
    /// whichever element reads them (`element+0x64`'s lane ends, `+0xAC +
    /// 4 x lane`, `0x40AF30`, -0.1, each step), and the track's rows at the
    /// race coordinate (`0x40B110`).
    fn permit(&self, element: usize, at: &Located) -> crate::ai_actions::LanePermit<'static> {
        let node = &self.strip.nodes[element];
        let (ends, end) = self
            .progress
            .unwrap_or_else(|| (self.strip.lane_ends(at, self.reach), 0.0));
        crate::ai_actions::LanePermit {
            allowed: std::array::from_fn(|lane| node.carries(lane as i32)),
            drag: true,
            ends,
            end,
            kind: 2,
            rows: crate::ai_actions::drag_rows(self.track),
            position: f64::from(self.coordinate),
            direction: i32::from(self.backward),
            ai: false,
        }
    }

    /// Whether the player's car at `at` may change from lane `from` to `to`,
    /// as the lane walk asks it (on [`Strip::walk_element`]).
    pub fn permitted(&self, at: &Located, from: i32, to: i32) -> bool {
        let element = self.strip.walk_element(at.position, from);
        self.permit(element, at).permits(from, to)
    }

    /// `0x4102B0`: the steering toward the `higher` lanes, or the lower,
    /// `pressed` or let go.
    pub fn input(&mut self, higher: bool, pressed: bool) {
        let held = &mut self.held[usize::from(higher)];
        if *held == pressed {
            return;
        }
        *held = pressed;
        if pressed {
            let wanted = if higher {
                Command::Higher
            } else {
                Command::Lower
            };
            if self.command == wanted {
                return;
            }
            self.command = wanted;
            self.excluded = (NO_EXCLUSION, NO_EXCLUSION);
        } else {
            self.command = Command::Neutral;
        }
        self.latched = false;
    }

    /// `0x41D720`: up to `count` permitted lanes on from the nearest, the
    /// request's lane the last reached; whether that moved. The nearest is
    /// the road node's (`0x40F4A0` at `D+0xC`), each step's permission the
    /// element at or ahead of the car by that lane's points
    /// ([`Strip::walk_element`], `0x4198C0` flag 1 at `0x41D7E4`, the
    /// `this` of `0x412500` at `0x41D812` and `0x41D8A2`).
    fn walk(&mut self, at: &Located, count: i32, slope: f32) -> bool {
        let raw = self
            .strip
            .nearest(at, (NO_EXCLUSION, NO_EXCLUSION))
            .unwrap_or(-1);
        let mut lane = raw;
        let element = self.strip.walk_element(at.position, raw);
        let permit = self.permit(element, at);
        for _ in 0..count.unsigned_abs() {
            let next = lane + count.signum();
            if !permit.permits(lane, next) {
                if self.strip.permitted(element, lane, next) {
                    self.refused = Some((lane, next, permit.excluded(lane, next)));
                }
                break;
            }
            lane = next;
        }
        self.request = Request {
            lane,
            offset: 0.0,
            slope,
        };
        lane != raw
    }

    /// `0x40FDE0`: the nearest lane outside the exclusion, or with none
    /// left the nearest of all, the exclusion dropped.
    fn neutral(&mut self, at: &Located, slope: f32) {
        let lane = self.strip.nearest(at, self.excluded).unwrap_or_else(|| {
            self.excluded = (NO_EXCLUSION, NO_EXCLUSION);
            self.latched = false;
            self.strip
                .nearest(at, (NO_EXCLUSION, NO_EXCLUSION))
                .unwrap_or(-1)
        });
        self.request = Request {
            lane,
            offset: 0.0,
            slope,
        };
    }

    /// `0x42DF10`'s lanes, once a frame, the car at `at` going `speed` m/s.
    pub fn command_step(&mut self, at: &Located, speed: f32) {
        if self.excluded != (NO_EXCLUSION, NO_EXCLUSION) {
            if let Some(nearest) = self.strip.nearest(at, (NO_EXCLUSION, NO_EXCLUSION)) {
                if (nearest < self.excluded.0 || nearest > self.excluded.1)
                    && self.strip.offset(at, nearest).abs() < SETTLED
                {
                    self.excluded = (NO_EXCLUSION, NO_EXCLUSION);
                    self.latched = false;
                }
            }
        }
        let slope = slope(speed);
        match self.command {
            Command::Lower | Command::Higher => {
                let higher = self.command == Command::Higher;
                let moved = self.walk(at, if higher { WALK } else { -WALK }, slope);
                if !self.latched && moved {
                    let nearest = self
                        .strip
                        .nearest(at, (NO_EXCLUSION, NO_EXCLUSION))
                        .unwrap_or(-1);
                    self.excluded = if higher {
                        (*LANES.start(), nearest)
                    } else {
                        (nearest, *LANES.end())
                    };
                    self.latched = true;
                }
            }
            Command::Neutral => self.neutral(at, slope),
        }
    }

    /// `0x4249C0`: against a wall, the nearest lane's middle at the
    /// planner's slope, and the player's exclusion dropped. The nearest is
    /// on the car's context row's element (`row+0x28`,
    /// [`Strip::row_element`]), not the road node.
    pub fn wall(&mut self, at: &Located) {
        let element = self.strip.row_element(at.position);
        let nearest = self
            .strip
            .nearest_on(element, at.position, (NO_EXCLUSION, NO_EXCLUSION));
        if let Some(lane) = nearest {
            self.request = Request {
                lane,
                offset: 0.0,
                slope: PLANNER_SLOPE,
            };
        }
        self.excluded = (NO_EXCLUSION, NO_EXCLUSION);
        self.latched = false;
    }

    /// `0x4246B0`: struck by another car of the race (`other`, a player's
    /// when `other_player`, `0x614880`) at 8.33 or more (`0x402AE0`). Each
    /// car's lane is its nearest; in different lanes the request goes back
    /// to the car's own; in the same lane, with the other's lateral less
    /// the car's as `c` (`0x60C010`), the side toward the other is tried:
    /// permitted, the car keeps its lane unless it should give way, which
    /// it should when both stand within their widths of the lane's middle
    /// and the other is level or ahead (`0x60BFF0`), or else when the car
    /// is no nearer the middle than the other or the other is a player's;
    /// otherwise the far side if permitted, else its own lane. The request
    /// is that lane's middle at the planner's slope (`0x405410`).
    pub fn contact(&mut self, own: &Row, other: &Row, other_player: bool) {
        self.excluded = (NO_EXCLUSION, NO_EXCLUSION);
        self.latched = false;
        let strip = &self.strip;
        // Each car's context row's element (`row+0x28`): its nearest lane
        // on that element's node and the permission on the car's own
        // (`0x424733`, `0x42473E`, `0x4247A6`, `0x424813`, `0x4248ED`).
        let own_element = strip.row_element(own.at.position);
        let other_element = strip.row_element(other.at.position);
        let open = (NO_EXCLUSION, NO_EXCLUSION);
        let (Some(own_lane), Some(other_lane)) = (
            strip.nearest_on(own_element, own.at.position, open),
            strip.nearest_on(other_element, other.at.position, open),
        ) else {
            return;
        };
        let permit = self.permit(own_element, &own.at);
        let lane = contact_lane(
            own_lane,
            other_lane,
            f64::from(other.offset(strip, own_lane) - own.offset(strip, own_lane)),
            own.offset(strip, own_lane).abs(),
            other.offset(strip, own_lane).abs(),
            own.half_width,
            other.half_width,
            f64::from(other.at.along - own.at.along),
            other_player,
            &|a, b| permit.permits(a, b),
        );
        self.request = Request {
            lane,
            offset: 0.0,
            slope: PLANNER_SLOPE,
        };
    }

    /// The planner's point `along` metres on the strip for the car at `at`
    /// (`0x41D530`): the car's offset from the lane asked for (`0x60BFA0`)
    /// stepped toward the request's offset at its slope a metre over the
    /// way there (`0x40FC80`), laid from that lane's line there
    /// (`0x4122C0`), so the point follows the lane's own line, bridge and
    /// all, wherever the routes' lines stand. With no lane asked for, the
    /// car's lateral from the strip's line held (ours).
    fn aim(&self, at: &Located, along: f32) -> [f32; 2] {
        let lane = self.request.lane;
        if lane < 0 {
            return self.strip.point(along, at.lateral);
        }
        let own = self.strip.offset(at, lane);
        let reach = (self.request.slope * (along - at.along)).max(0.0);
        let offset = own + (self.request.offset - own).clamp(-reach, reach);
        let (p, way) = self.strip.lane_line(along, lane);
        [p[0] + way[1] * offset, p[1] - way[0] * offset]
    }

    /// The point the driver aims at: the planner's point at the look-ahead
    /// (`0x415F80`).
    pub fn target(&self, at: &Located, look: f32) -> [f32; 2] {
        self.aim(at, at.along + look)
    }

    /// The player's planned path as the racers read it (`D+0x10`,
    /// `0x60BE10`; item 160, N87 c): the drag driver's (`0x420D40`), one
    /// point at each strip node ahead of the car, its offset from the lane
    /// asked for stepped toward the request's at that node at the
    /// request's slope a metre (`0x40FC80`, as [`Lanes::target`]) and laid
    /// from the lane's line there, the node's height; at most
    /// the path's 20 (`ai_planner::PATH_CAPACITY`). Ours in the original's
    /// shape, as the steering's path (see the module's header).
    pub fn path(&self, position: [f32; 2]) -> Vec<[f32; 3]> {
        let at = self.strip.locate(position);
        self.strip
            .nodes
            .iter()
            .filter(|n| n.along > at.along)
            .take(crate::ai_planner::PATH_CAPACITY)
            .map(|n| {
                let [x, y] = self.aim(&at, n.along);
                [x, y, n.position[2]]
            })
            .collect()
    }

    /// One frame: the lane command, a wall's action, then the steering.
    /// The wheels' angle, radians, positive to the left.
    pub fn frame(&mut self, car: &Car, wall: bool, dt: f32) -> f32 {
        self.update(car, wall, &[], None);
        self.steer(car, dt)
    }

    /// `0x402AE0(Q, least, 1)` for the player's car at `at`: of the race's
    /// cars touching it (`touching`, in the pairs' order), those whose
    /// record's severity is `least` or more (the second argument's `<= +0x60`, a gate
    /// that never orders), a human's before any other's (the player's
    /// others are racers and traffic, none human); between two, the later when the one
    /// held is behind and it ahead, or when its gap (`0x60BFF0`, its place
    /// along the strip less the car's) is the smaller. Its index.
    pub fn pick(&self, at: &Located, touching: &[Contact], least: f32) -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for (index, contact) in touching.iter().enumerate() {
            if contact.severity < least {
                continue;
            }
            let gap = self.strip.locate(contact.position).along - at.along;
            let take = match best {
                None => true,
                Some((_, was)) => (was < 0.0 && gap > 0.0) || gap < was,
            };
            if take {
                best = Some((index, gap));
            }
        }
        best.map(|(index, _)| index)
    }

    /// One frame: the commands (`0x4102B0`, `0x42DF10`), then goal 3's plan.
    /// A running hit first meets its completion (`0x41CC90`, `0x402AE0(Q,
    /// -1, 1)`): over when no car touches, else retargeted to the pick of
    /// all that do. Then the candidates (`0x426A70`), in their order: the
    /// wall (`0x403450`, 300) whenever one is touched, without a look at
    /// the cars; else the hit (`0x403410`, 400) on the pick at 8.3333 or
    /// more; else the default. A candidate replaces the running action only
    /// over its score, so a running hit holds against the wall (300 under
    /// 400) and against another hit (400), and a wall touched runs the wall
    /// while no hit runs (`0x4249C0`). The hit's execution, every frame it
    /// runs (a kind-2 human plans every frame), is [`Lanes::contact`]
    /// (`0x4246B0`), which clears the exclusion.
    /// `coordinate` is the car's race route coordinate (car+0x8FC), which
    /// the exclusion rows are placed in; none counts as 0. The commands,
    /// then goal 3's plan, as [`Lanes::command`] and [`Lanes::plan`].
    pub fn update(&mut self, car: &Car, wall: bool, touching: &[Contact], coordinate: Option<f32>) {
        self.command(car, coordinate);
        self.plan(car, wall, touching);
    }

    /// The drag controller's commands (`0x42DF10`) on the last frame's
    /// strip, before the route context's refresh.
    pub fn command(&mut self, car: &Car, coordinate: Option<f32>) {
        let at = self.strip.locate(car.position);
        let speed = car.velocity[0].hypot(car.velocity[1]);
        self.coordinate = coordinate.unwrap_or(0.0);
        self.reach = crate::ai_route::reach(speed);
        self.refused = None;
        self.command_step(&at, speed);
    }

    /// Goal 3's stack and its executions (`0x426A70`), after the route
    /// context's refresh.
    pub fn plan(&mut self, car: &Car, wall: bool, touching: &[Contact]) {
        let at = self.strip.locate(car.position);
        let mut hit = None;
        if self.hitting {
            hit = self.pick(&at, touching, -1.0);
            self.hitting = hit.is_some();
        }
        if !self.hitting {
            if wall {
                self.wall(&at);
            } else if let Some(index) = self.pick(&at, touching, CONTACT_LEAST) {
                hit = Some(index);
                self.hitting = true;
                self.hit_severity = touching[index].severity;
            }
        }
        if let Some(contact) = hit.map(|index| touching[index]) {
            let own = Row {
                at,
                half_width: contact.own_half_width,
            };
            let other = Row {
                at: self.strip.locate(contact.position),
                half_width: contact.half_width,
            };
            self.contact(&own, &other, false);
        }
        self.at = Some(at);
    }

    /// The wheels' angle toward the lane asked for, from where the car is
    /// now. The runtime calls it every physics step (ours, item 89): once a
    /// frame at the device's 30 frames a second the law held its angle 33
    /// ms and the car wove at speed, 12.5 degrees a second of yaw at 60 m/s
    /// against 3.0 every step.
    pub fn steer(&mut self, car: &Car, dt: f32) -> f32 {
        let at = self.strip.locate(car.position);
        let look = look_ahead(car.forward, car.level);
        let target = self.target(&at, look);
        self.steering.step(car, target, dt)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::traffic_lanes::Network;

    const POLE: [f32; 2] = [-1923.57, -2108.28];

    /// A straight strip along +x, four lanes as the drag's, 20 m wide
    /// (`player_tracker`'s tests take it too).
    pub(crate) fn straight() -> Strip {
        let mut lanes = [false; 10];
        for lane in 2..=5 {
            lanes[lane] = true;
        }
        let mut offsets = [0i8; 10];
        offsets[2..6].copy_from_slice(&[-71, -24, 23, 69]);
        let nodes = (0..60)
            .map(|index| {
                let mut node = Node {
                    position: [15.0 * index as f32, 0.0, 0.0],
                    tangent: [1.0, 0.0],
                    half_width: 10.0,
                    lane_offset: offsets,
                    lanes,
                    along: 15.0 * index as f32,
                    lane_points: [[0.0; 2]; 5],
                };
                node.lane_points = node.unbridged();
                node
            })
            .collect();
        Strip { nodes }
    }

    /// `0x40F4A0`: the nearest lane, the exclusion's range skipped, ties to
    /// the lower; `0x412500`: lanes 2 to 5 and 0 only.
    #[test]
    fn the_nearest_lane_and_the_lanes_permitted() {
        let strip = straight();
        let at = |lateral: f32| strip.locate([100.0, -lateral]);
        assert_eq!(
            strip.nearest(&at(-1.8), (NO_EXCLUSION, NO_EXCLUSION)),
            Some(3)
        );
        assert_eq!(strip.nearest(&at(-1.8), (2, 3)), Some(4));
        assert_eq!(strip.nearest(&at(-1.8), (3, 5)), Some(2));
        assert_eq!(strip.nearest(&at(-1.8), (3, NO_EXCLUSION)), Some(3));
        assert_eq!(
            strip.nearest(&at(9.0), (NO_EXCLUSION, NO_EXCLUSION)),
            Some(5)
        );
        let here = at(0.0).node;
        assert!(strip.permitted(here, 3, 4) && strip.permitted(here, 2, 5));
        assert!(!strip.permitted(here, 5, 6), "6 runs the other way");
        assert!(!strip.permitted(here, 2, 1), "1 is no destination");
        assert!(strip.permitted(here, 2, 0), "the racing line is");
    }

    /// The slope by speed, read in mph: 0.75 standing, 0.5 at 50 mph, 0.25
    /// from 100 mph.
    #[test]
    fn the_slope_falls_with_speed_in_mph() {
        assert_eq!(slope(0.0), 0.75);
        assert!((slope(50.0 / MPH) - 0.5).abs() < 1e-5);
        assert_eq!(slope(100.0 / MPH), 0.25);
        assert_eq!(slope(80.0), 0.25);
    }

    /// A tap to the right from lane 3 asks for the far lane while held,
    /// excludes 2 and 3, and on its release asks for lane 4; the exclusion
    /// ends once the car stands within 0.5 m of lane 4's middle.
    #[test]
    fn a_tap_asks_for_the_next_lane() {
        let strip = straight();
        let mut lanes = Lanes::new(strip);
        let lateral = |lanes: &Lanes, lane: i32| {
            let at = lanes.strip.locate([300.0, 0.0]);
            lanes.strip.lane_base(&at, lane)
        };
        let lane3 = lateral(&lanes, 3);
        let at = lanes.strip.locate([300.0, -lane3]);
        lanes.command_step(&at, 40.0);
        assert_eq!(lanes.request.lane, 3, "the nearest at first");
        lanes.input(true, true);
        lanes.command_step(&at, 40.0);
        assert_eq!(lanes.request.lane, 5, "held: up to four on, the edge");
        assert_eq!(lanes.excluded, (2, 3));
        assert!(lanes.latched);
        assert_eq!(lanes.request.slope, slope(40.0));
        lanes.input(true, false);
        assert_eq!(lanes.command, Command::Neutral);
        lanes.command_step(&at, 40.0);
        assert_eq!(
            lanes.request.lane, 4,
            "let go: the nearest past the exclusion"
        );
        // Half way: still excluded.
        let between = (lane3 + lateral(&lanes, 4)) / 2.0;
        lanes.command_step(&lanes.strip.locate([310.0, -(between + 0.2)]), 40.0);
        assert_eq!(lanes.excluded, (2, 3));
        assert_eq!(lanes.request.lane, 4);
        // In lane 4: the exclusion ends, and lane 4 is the nearest.
        let lane4 = lateral(&lanes, 4);
        lanes.command_step(&lanes.strip.locate([320.0, -(lane4 + 0.3)]), 40.0);
        assert_eq!(lanes.excluded, (NO_EXCLUSION, NO_EXCLUSION));
        assert!(!lanes.latched);
        assert_eq!(lanes.request.lane, 4);
    }

    /// The player's path for the racers (item 160, N87 c): one point a strip
    /// node ahead, at most 20, closing from the car's lateral on the lane
    /// asked for at the request's slope a metre and then on it; with no lane
    /// asked for, on the car's own lateral.
    #[test]
    fn the_drag_path_closes_on_the_lane_asked_for() {
        let strip = straight();
        let mut lanes = Lanes::new(strip);
        // In lane 3, at 302 m, before any lane is asked for.
        let lane3 = lanes.strip.nodes[0].lane_base(3);
        let lane4 = lanes.strip.nodes[0].lane_base(4);
        let car = [302.0, -lane3];
        let path = lanes.path(car);
        assert_eq!(path.len(), 20);
        assert!((path[0][0] - 315.0).abs() < 1e-3, "{path:?}");
        assert!(path.iter().all(|p| (p[1] + lane3).abs() < 1e-4), "{path:?}");
        // Lane 4 asked for at 0.151 a metre: 13 m on, 1.96 m across of its
        // 3.67 m; from 28 m on, in it.
        lanes.request = Request {
            lane: 4,
            offset: 0.0,
            slope: PLANNER_SLOPE,
        };
        let path = lanes.path(car);
        let across = |p: &[f32; 3]| -p[1] - lane3;
        assert!((across(&path[0]) - 13.0 * PLANNER_SLOPE).abs() < 1e-3);
        assert!(path[1..].iter().all(|p| (-p[1] - lane4).abs() < 1e-4));
        // Past the strip's last node: no path.
        assert!(lanes.path([900.0, 0.0]).is_empty());
    }

    /// The elements the checks read (`0x4198C0` on the strip): the lane
    /// walk's permission the first at or ahead of the car (flag 1, from
    /// `0x41D720`), a context row's the nearest by its lane 0 point (flag 0,
    /// `0x6148E0` through `0x419C10`), the road node the nearest by along.
    #[test]
    fn each_check_reads_its_own_element() {
        let strip = straight();
        let lane3 = -strip.nodes[0].lane_base(3);
        // Nodes every 15 m: 2 m past node 20, 7 and 13 short of 21.
        for (x, walk, row, road) in [
            (302.0, 21, 20, 20),
            (308.0, 21, 21, 21),
            (315.0, 21, 21, 21),
            (315.5, 22, 21, 21),
        ] {
            let at = strip.locate([x, lane3]);
            assert_eq!(strip.walk_element([x, lane3], 3), walk, "{x}");
            assert_eq!(strip.row_element([x, lane3]), row, "{x}");
            assert_eq!(at.road, road, "{x}");
        }
        // Past the strip's last node no element is ahead: its last.
        assert_eq!(strip.walk_element([900.0, lane3], 3), 59);
    }

    /// [`straight`] with its line moved 2.5 m to the left from node 21 on
    /// and its lane bytes moved with it, so its lanes run on where they
    /// were: two routes' lines at a connection, the lanes bridged across
    /// (`0x41A180`), as 4201F's split and join.
    fn joined() -> Strip {
        let mut strip = straight();
        for node in &mut strip.nodes[21..] {
            node.position[1] += 2.5;
            node.lane_offset[0] = 32;
            node.lane_offset[2..6].copy_from_slice(&[-39, 8, 55, 101]);
        }
        strip
    }

    /// Where the route's line jumps and the lane runs on, the car in lane
    /// 3 is in lane 3 all the way (`0x40F4A0` at its road node), on its
    /// line (`0x4123C0`), and its target and path stay on it (`0x41D530`).
    /// Measured from the line, the lane's middle slid 2.5 m across the
    /// segment, the target with it, and the nearest lane turned to 2 (run
    /// 0315's jerk at STAGE_1_DRAG_1's split).
    #[test]
    fn a_lane_runs_on_where_the_routes_line_jumps() {
        let mut lanes = Lanes::new(joined());
        for node in &lanes.strip.nodes {
            let unbridged = node.unbridged();
            for slot in 0..5 {
                assert!(distance(unbridged[slot], node.lane_points[slot]) < 1e-3);
            }
        }
        lanes.request = Request {
            lane: 3,
            offset: 0.0,
            slope: PLANNER_SLOPE,
        };
        let lane3 = -lanes.strip.nodes[0].lane_base(3);
        for x in (270..=345).map(|x| x as f32) {
            let at = lanes.strip.locate([x, lane3]);
            assert!(lanes.strip.offset(&at, 3).abs() < 1e-3, "{x}: {at:?}");
            let nearest = lanes.strip.nearest(&at, (NO_EXCLUSION, NO_EXCLUSION));
            assert_eq!(nearest, Some(3), "{x}: {at:?}");
            for look in [5.0, 20.0, 40.0] {
                let target = lanes.target(&at, look);
                assert!((target[1] - lane3).abs() < 1e-3, "{x} {look}: {target:?}");
            }
            let path = lanes.path([x, lane3]);
            assert!(
                path.iter().all(|p| (p[1] - lane3).abs() < 1e-3),
                "{x}: {path:?}"
            );
        }
        // Lane 4 asked for across the jump: 0.151 a metre to the right of
        // lane 3's line, whichever route's line it is.
        lanes.request.lane = 4;
        let at = lanes.strip.locate([305.0, lane3]);
        let target = lanes.target(&at, 10.0);
        assert!(
            (lane3 - target[1] - 10.0 * PLANNER_SLOPE).abs() < 1e-3,
            "{target:?}"
        );
    }

    /// Held long enough to near lane 5, the release keeps lane 5; to the
    /// left from lane 2 nothing moves; a press the other way while one is
    /// held turns the command round, and either's release ends it.
    #[test]
    fn a_hold_carries_on_and_the_edges_stop_it() {
        let strip = straight();
        let mut lanes = Lanes::new(strip);
        let base = |lanes: &Lanes, lane: i32| {
            let at = lanes.strip.locate([300.0, 0.0]);
            lanes.strip.lane_base(&at, lane)
        };
        let lane3 = base(&lanes, 3);
        lanes.command_step(&lanes.strip.locate([300.0, -lane3]), 30.0);
        lanes.input(true, true);
        lanes.command_step(&lanes.strip.locate([300.0, -lane3]), 30.0);
        let near5 = base(&lanes, 5) - 0.8;
        lanes.command_step(&lanes.strip.locate([340.0, -near5]), 30.0);
        assert_eq!(lanes.request.lane, 5);
        lanes.input(true, false);
        lanes.command_step(&lanes.strip.locate([345.0, -near5]), 30.0);
        assert_eq!(lanes.request.lane, 5);
        // From lane 2 to the left: the walk moves nothing and excludes none.
        let mut lanes = Lanes::new(straight());
        let lane2 = base(&lanes, 2);
        let at = lanes.strip.locate([300.0, -lane2]);
        lanes.input(false, true);
        lanes.command_step(&at, 30.0);
        assert_eq!(lanes.request.lane, 2);
        assert_eq!(lanes.excluded, (NO_EXCLUSION, NO_EXCLUSION));
        assert!(!lanes.latched);
        // Both ways: the second press turns it; the first's release ends it.
        lanes.input(true, true);
        assert_eq!(lanes.command, Command::Higher);
        lanes.input(false, false);
        assert_eq!(lanes.command, Command::Neutral);
        lanes.input(true, true);
        assert_eq!(lanes.command, Command::Neutral, "still held: no new edge");
    }

    /// A wall: the nearest lane's middle at the planner's slope, the
    /// exclusion gone.
    #[test]
    fn a_wall_puts_the_car_back_in_its_nearest_lane() {
        let mut lanes = Lanes::new(straight());
        let at = lanes.strip.locate([300.0, 1.0]);
        lanes.input(true, true);
        lanes.command_step(&at, 30.0);
        assert_eq!(lanes.excluded, (2, 3));
        lanes.wall(&at);
        assert_eq!(
            lanes.request,
            Request {
                lane: 3,
                offset: 0.0,
                slope: PLANNER_SLOPE
            }
        );
        assert_eq!(lanes.excluded, (NO_EXCLUSION, NO_EXCLUSION));
    }

    /// `0x426A70`: the player's hit starts at 8.3333 (equality passing, not
    /// one ulp below), runs against a wall while a car touches (400 over
    /// 300), and ends when none does, the wall then taking the frame.
    #[test]
    fn the_players_hit_runs_until_no_car_touches() {
        let strip = straight();
        let base = |lane: i32| strip.lane_base(&strip.locate([300.0, 0.0]), lane);
        let car = Car {
            position: [300.0, -(base(3) - 0.3)],
            heading: 0.0,
            velocity: [30.0, 0.0],
            forward: 30.0,
            level: 3,
        };
        let ahead = |severity: f32| Contact {
            position: [303.0, -(base(3) + 0.4)],
            half_width: 0.9,
            own_half_width: 0.9,
            severity,
        };
        let mut lanes = Lanes::new(strip.clone());
        lanes.update(&car, false, &[], None);
        let before = lanes.request;
        let below = f32::from_bits(CONTACT_LEAST.to_bits() - 1);
        lanes.update(&car, false, &[ahead(below)], None);
        assert!(!lanes.hitting);
        assert_eq!(lanes.request, before);
        lanes.update(&car, false, &[ahead(CONTACT_LEAST)], None);
        assert!(lanes.hitting);
        assert_eq!(lanes.hit_severity, CONTACT_LEAST);
        assert_eq!(lanes.request.lane, 2, "gives way to the far side");
        // A wall while the hit runs on a light touch: the hit holds.
        lanes.update(&car, true, &[ahead(0.1)], None);
        assert!(lanes.hitting);
        assert_eq!(lanes.request.lane, 2);
        // No car touching: the hit ends and the wall puts it back in lane 3.
        lanes.update(&car, true, &[], None);
        assert!(!lanes.hitting);
        assert_eq!(lanes.request.lane, 3);
    }

    /// `0x426A70`: the wall is goal 3's first candidate and is returned
    /// without a look at the cars, so a wall and a hit together run the
    /// wall, from the default and from a running wall (300 not over 300);
    /// the same hit alone gives way to the far side.
    #[test]
    fn a_wall_and_a_hit_together_run_the_wall() {
        let strip = straight();
        let base = |lane: i32| strip.lane_base(&strip.locate([300.0, 0.0]), lane);
        let car = Car {
            position: [300.0, -(base(3) - 0.3)],
            heading: 0.0,
            velocity: [30.0, 0.0],
            forward: 30.0,
            level: 3,
        };
        let hard = Contact {
            position: [303.0, -(base(3) + 0.4)],
            half_width: 0.9,
            own_half_width: 0.9,
            severity: 20.0,
        };
        let mut lanes = Lanes::new(strip.clone());
        lanes.update(&car, false, &[], None);
        for _ in 0..2 {
            lanes.update(&car, true, &[hard], None);
            assert!(!lanes.hitting);
            assert_eq!(lanes.request.lane, 3, "the wall's nearest lane");
        }
        lanes.update(&car, false, &[hard], None);
        assert!(lanes.hitting);
        assert_eq!(lanes.request.lane, 2);
    }

    /// `0x4246B0` with the player's controller (`car+0x24 == 2`): the hit
    /// clears a lane change's exclusion and latch.
    #[test]
    fn the_players_hit_clears_the_exclusion() {
        let strip = straight();
        let base = |lane: i32| strip.lane_base(&strip.locate([300.0, 0.0]), lane);
        let car = Car {
            position: [300.0, -(base(3) - 0.3)],
            heading: 0.0,
            velocity: [30.0, 0.0],
            forward: 30.0,
            level: 3,
        };
        let mut lanes = Lanes::new(strip.clone());
        lanes.update(&car, false, &[], None);
        lanes.input(true, true);
        lanes.update(&car, false, &[], None);
        assert_eq!(lanes.excluded, (2, 3));
        assert!(lanes.latched);
        // Still held: the walk has latched, so only the hit clears them.
        lanes.update(
            &car,
            false,
            &[Contact {
                position: [303.0, -(base(3) + 0.4)],
                half_width: 0.9,
                own_half_width: 0.9,
                severity: 20.0,
            }],
            None,
        );
        assert!(lanes.hitting);
        assert_eq!(lanes.excluded, (NO_EXCLUSION, NO_EXCLUSION));
        assert!(!lanes.latched);
    }

    /// `0x402AE0`'s pick: the severity only gates; in the pairs' order the
    /// later is taken when the one held is behind and it ahead, or when its
    /// gap is the smaller, so a hard knock from behind loses to a light one
    /// ahead, and of two ahead the nearer wins.
    #[test]
    fn the_hitter_is_picked_by_its_place_not_its_severity() {
        let strip = straight();
        let lanes = Lanes::new(strip.clone());
        let at = strip.locate([300.0, 0.0]);
        let touch = |along: f32, severity: f32| Contact {
            position: [300.0 + along, 0.0],
            half_width: 0.9,
            own_half_width: 0.9,
            severity,
        };
        let behind_hard = touch(-5.0, 30.0);
        let ahead_light = touch(3.0, 9.0);
        assert_eq!(
            lanes.pick(&at, &[behind_hard, ahead_light], CONTACT_LEAST),
            Some(1)
        );
        assert_eq!(
            lanes.pick(&at, &[touch(8.0, 30.0), ahead_light], CONTACT_LEAST),
            Some(1)
        );
        assert_eq!(
            lanes.pick(&at, &[ahead_light, touch(8.0, 30.0)], CONTACT_LEAST),
            Some(0)
        );
        // Under the threshold a car is not a candidate; at -1 (the running
        // hit's retarget, `0x41CC90`) every one is.
        let ahead_soft = touch(3.0, 2.0);
        assert_eq!(
            lanes.pick(&at, &[behind_hard, ahead_soft], CONTACT_LEAST),
            Some(0)
        );
        assert_eq!(lanes.pick(&at, &[behind_hard, ahead_soft], -1.0), Some(1));
        assert_eq!(lanes.pick(&at, &[], -1.0), None);
    }

    /// `0x4246B0`: a car changing into another's lane is sent back to its
    /// own; two in one lane sort themselves by place and width.
    #[test]
    fn a_car_in_the_way_sends_the_changer_back() {
        let strip = straight();
        let base = |lane: i32| strip.lane_base(&strip.locate([300.0, 0.0]), lane);
        let row = |x: f32, lateral: f32| Row {
            at: strip.locate([x, -lateral]),
            half_width: 0.9,
        };
        let mut lanes = Lanes::new(strip.clone());
        // Half way from 3 to 4 but still nearer 3, into a car in lane 4.
        lanes.input(true, true);
        let own = row(300.0, base(3) + 1.5);
        lanes.command_step(&own.at, 40.0);
        assert_eq!(lanes.request.lane, 5);
        lanes.contact(&own, &row(302.0, base(4)), false);
        assert_eq!(lanes.request.lane, 3, "back to its own lane");
        assert_eq!(lanes.excluded, (NO_EXCLUSION, NO_EXCLUSION));
        // The same lane, both within their widths, the other ahead: the car
        // gives way to the far side of the other.
        let mut lanes = Lanes::new(strip.clone());
        lanes.contact(
            &row(300.0, base(3) - 0.3),
            &row(303.0, base(3) + 0.4),
            false,
        );
        assert_eq!(lanes.request.lane, 2);
        // The other behind: it keeps its lane.
        lanes.contact(
            &row(300.0, base(3) - 0.3),
            &row(297.0, base(3) + 0.4),
            false,
        );
        assert_eq!(lanes.request.lane, 3);
        // At the edge lane, the side toward the other refused: the far one.
        lanes.contact(
            &row(300.0, base(2) + 0.3),
            &row(303.0, base(2) - 0.4),
            false,
        );
        assert_eq!(lanes.request.lane, 3);
    }

    /// A lane held and changed on the original's tyre from `speed` m/s at
    /// half throttle: from 1.5 m off lane 3's middle for four seconds, then
    /// a tap of 0.15 s to the right; returns the lateral after the four
    /// seconds, the seconds from the tap to within 0.5 m of lane 4 for good,
    /// and the body's worst angle off the strip, degrees.
    fn lane_change(speed: f32) -> (f32, Option<f32>, f32, Lanes) {
        let (held, settled, worst, lanes, _) = lane_change_at(speed, 1.0 / 60.0, 2);
        (held, settled, worst, lanes)
    }

    /// [`lane_change`] with the law run every `dt` and the car stepped
    /// `steps` times between; also the worst yaw rate while the lane is
    /// held, degrees a second, the weave.
    fn lane_change_at(speed: f32, dt: f32, steps: usize) -> (f32, Option<f32>, f32, Lanes, f32) {
        use crate::vita_vehicle::{self, DriveInput};
        let config = crate::vita_vehicle::tests::canon_config();
        let mut lanes = Lanes::new(straight());
        let base =
            |lanes: &Lanes, lane: i32| lanes.strip.lane_base(&lanes.strip.locate([0.0, 0.0]), lane);
        let (base3, base4) = (base(&lanes, 3), base(&lanes, 4));
        let mut state = crate::vita_vehicle::tests::rolling(&config, speed);
        let ground = [Some(-0.30f32); 4];
        let mut position = [20.0f32, -(base3 + 1.5)];
        let mut worst_yaw = 0.0f32;
        let mut weave = 0.0f32;
        let mut held_at = 0.0f32;
        let mut settled: Option<f32> = None;
        for frame in 0..(10.0 / dt) as usize {
            let seconds = frame as f32 * dt;
            if seconds >= 4.0 && seconds < 4.0 + dt {
                held_at = -position[1];
                lanes.input(true, true);
            }
            if seconds >= 4.15 && seconds < 4.15 + dt {
                lanes.input(true, false);
            }
            let (sin, cos) = state.heading.sin_cos();
            let velocity = [
                cos * state.longitudinal_speed - sin * state.lateral_speed,
                sin * state.longitudinal_speed + cos * state.lateral_speed,
            ];
            let car = Car {
                position,
                heading: state.heading,
                velocity,
                forward: state.longitudinal_speed,
                level: 3,
            };
            let angle = lanes.frame(&car, false, dt);
            let input = DriveInput {
                throttle: 0.5,
                steer_angle: Some(angle),
                ..DriveInput::default()
            };
            let h = dt / steps as f32;
            for _ in 0..steps {
                vita_vehicle::step(&mut state, &config, input, ground, h);
                let (sin, cos) = state.heading.sin_cos();
                position[0] += (cos * state.longitudinal_speed - sin * state.lateral_speed) * h;
                position[1] += (sin * state.longitudinal_speed + cos * state.lateral_speed) * h;
            }
            worst_yaw = worst_yaw.max(state.heading.abs().to_degrees());
            if (2.0..4.0).contains(&seconds) {
                weave = weave.max(state.yaw_rate.abs().to_degrees());
            }
            let lateral = -position[1];
            if seconds >= 4.0 {
                if (lateral - base4).abs() < 0.5 {
                    settled.get_or_insert(seconds - 4.0);
                } else {
                    settled = None;
                }
            }
        }
        (held_at, settled, worst_yaw, lanes, weave)
    }

    /// Item 89, run 0111's "The car wiggles while dri ijg in the lane": the
    /// law holds the lane at 60 m/s with the yaw under 4 degrees a second,
    /// run once a frame at 30 frames a second or every physics step. Once a
    /// frame it wove at 12.5 while the front wheels never turned by less
    /// than 2.86 degrees (`vita_vehicle::ackermann_angles`).
    #[test]
    fn the_law_holds_the_lane_without_a_weave() {
        let (_, _, _, _, frame_weave) = lane_change_at(60.0, 1.0 / 30.0, 4);
        let (held, settled, _, _, step_weave) = lane_change_at(60.0, 1.0 / 120.0, 1);
        assert!(frame_weave < 4.0, "{frame_weave}");
        assert!(step_weave < 4.0, "{step_weave}");
        assert!(settled.is_some_and(|seconds| seconds < 2.0), "{settled:?}");
        assert!(held.is_finite());
    }

    /// The car held in its lane and a tap taking it to the next, at a
    /// drag's speeds: it settles in its lane, changes within 2.9 s at 15
    /// m/s and 1.1 s at 60, the body at most 8 degrees off the strip.
    #[test]
    fn the_car_holds_its_lane_and_changes_on_a_tap() {
        let straight_lanes = straight();
        let base3 = straight_lanes.lane_base(&straight_lanes.locate([0.0, 0.0]), 3);
        for speed in [15.0, 30.0, 45.0, 60.0] {
            let (held, settled, worst_yaw, lanes) = lane_change(speed);
            println!(
                "{speed} m/s: held at {held:.2} for {base3:.2}, lane 4 after {settled:?} s, worst yaw {worst_yaw:.1}"
            );
            assert!((held - base3).abs() < 0.3, "{speed}: held at {held}");
            assert_eq!(lanes.request.lane, 4, "{speed}");
            assert_eq!(lanes.excluded, (NO_EXCLUSION, NO_EXCLUSION), "{speed}");
            assert!(
                settled.is_some_and(|seconds| seconds < 4.0),
                "{speed}: {settled:?}"
            );
            assert!(worst_yaw < 12.0, "{speed}: {worst_yaw}");
        }
    }

    /// `0x4246B0`'s rule as `contact_lane`: a permitted closure refusing
    /// the side toward the other sends the car away; refusing both keeps
    /// its own lane; different lanes keep the own.
    #[test]
    fn the_hits_rule_takes_the_permission_it_is_given() {
        let all = |_: i32, _: i32| true;
        // Same lane 3, the other to the right (c > 0), the car not giving
        // way (nearer the middle, the other behind): toward permitted keeps.
        let keep = contact_lane(3, 3, 1.0, 0.2, 0.6, 0.9, 0.9, -1.0, false, &all);
        assert_eq!(keep, 3);
        let no_toward = |a: i32, b: i32| !(a == 3 && b == 4);
        assert_eq!(
            contact_lane(3, 3, 1.0, 0.2, 0.6, 0.9, 0.9, -1.0, false, &no_toward),
            2
        );
        let none = |_: i32, _: i32| false;
        assert_eq!(
            contact_lane(3, 3, 1.0, 0.2, 0.6, 0.9, 0.9, -1.0, false, &none),
            3
        );
        assert_eq!(
            contact_lane(3, 4, 1.0, 0.2, 0.6, 0.9, 0.9, -1.0, false, &none),
            3
        );
        // A human's car makes the car give way to the far side.
        assert_eq!(
            contact_lane(3, 3, 1.0, 1.2, 1.0, 0.9, 0.9, -1.0, true, &all),
            2
        );
    }

    /// `Strip::lane_ends`: a lane not carried from a node on ends at the
    /// node before's along, within the reach only; and the walk refuses a
    /// step into it by its end.
    #[test]
    fn a_lane_that_stops_ahead_refuses_the_walk() {
        let mut strip = straight();
        for node in strip.nodes.iter_mut().skip(22) {
            node.lanes[2] = false;
        }
        let at = strip.locate([300.0, 0.0]);
        let ends = strip.lane_ends(&at, 125.0);
        assert_eq!(ends[2], 315.0, "{ends:?}");
        assert_eq!(ends[3], 99999.0);
        assert_eq!(strip.lane_ends(&at, 10.0)[2], 99999.0, "beyond the reach");
        let base = |lane: i32| strip.nodes[0].lane_base(lane);
        let car = Car {
            position: [300.0, -base(3)],
            heading: 0.0,
            velocity: [30.0, 0.0],
            forward: 30.0,
            level: 3,
        };
        let mut lanes = Lanes::new(strip.clone());
        lanes.update(&car, false, &[], None);
        lanes.input(false, true);
        lanes.update(&car, false, &[], None);
        assert_eq!(lanes.request.lane, 3, "lane 2 ends ahead");
        assert_eq!(lanes.refused, Some((3, 2, false)));
        lanes.input(false, false);
        lanes.input(true, true);
        lanes.update(&car, false, &[], None);
        assert_eq!(lanes.request.lane, 5, "the other way is open");
        assert_eq!(lanes.refused, None);
    }

    const ROUTES_4211: &str = "../nfsu2/TRACKS/ROUTESL4RB/Routes4211F.bin";
    const PATHS_4211: &str = "../nfsu2/TRACKS/ROUTESL4RB/Paths4211.bin";

    fn route_start(network: &Network, id: u16) -> [f32; 2] {
        let route = &network.routes[network.route_index(id).expect("the route")];
        let p = network.points[route.first].position;
        [p[0], p[1]]
    }

    /// 4211's strip from route 200 drops lanes 3 and 4 along its way; the
    /// player's walk from lane 2 toward 3 about 300 m in is refused by the
    /// track's row at the race coordinate 860 and allowed at 600; route
    /// 205's start projects into the forward rows' span (847..874) and the
    /// backward ones' (1409..1434), which pins their coordinate frame.
    #[test]
    fn strip_4211s_rows_sit_in_the_race_routes_frame() {
        let Ok(bytes) = std::fs::read(ROUTES_4211) else {
            return;
        };
        let network = Network::parse(&bytes).expect("the routes");
        let Some(file) = route_file("ROUTESL4RB", "Routes4211F.bin") else {
            return;
        };
        let strip_at = |route: i32| {
            // Past the route's first point, which a join shares with the
            // route before.
            let node = file.network[&route].nodes[1];
            let mut human = crate::ai_route::HumanRoute::new(7);
            let (stands, _) = human_build(&mut human, &file, node.xy, node_way(&node), 0.0, 2);
            assert!(stands, "{route}");
            Strip::from_collection(&human.route.collection, &file.network).expect("the strip")
        };
        // Route 205 drops lane 3 (forward).
        let at_205 = strip_at(205);
        assert!(!at_205.nodes[0].carries(3), "{:?}", at_205.nodes[0]);
        let strip = strip_at(200);
        let at_node = strip.nodes[1];
        assert!(at_node.carries(2) && at_node.carries(3), "{at_node:?}");
        let place = strip.locate([at_node.position[0], at_node.position[1]]);
        let lateral = strip.lane_base(&place, 2);
        let [x, y] = strip.point(place.along, lateral);
        let car = Car {
            position: [x, y],
            heading: at_node.tangent[1].atan2(at_node.tangent[0]),
            velocity: [0.0, 0.0],
            forward: 0.0,
            level: 3,
        };
        for (coordinate, moved) in [(860.0, false), (600.0, true)] {
            let mut lanes = Lanes::new(strip.clone()).with_race(4211, false);
            lanes.update(&car, false, &[], Some(coordinate));
            lanes.input(true, true);
            lanes.update(&car, false, &[], Some(coordinate));
            // A held press walks on past 3 (`0x41D720`'s four).
            assert_eq!(lanes.request.lane > 2, moved, "{coordinate}");
            if !moved {
                assert_eq!(lanes.refused, Some((2, 3, true)));
            }
        }
        let Ok(paths) = std::fs::read(PATHS_4211) else {
            return;
        };
        let start = route_start(&network, 205);
        for (backward, span) in [(false, 800.0..900.0), (true, 1380.0..1460.0)] {
            let paths = crate::race_route::Paths::parse(&paths).expect("the paths");
            let route = crate::race_route::RaceRoute::build_way(paths, 4211, &[], backward)
                .expect("the race route");
            let mut place = crate::race_route::Place::default();
            route.project(&mut place, start);
            assert!(
                span.contains(&place.coordinate),
                "{backward}: {}",
                place.coordinate
            );
        }
    }

    const RACE_FILES: &str = "../nfsu2/TRACKS";

    fn route_file(region: &str, name: &str) -> Option<crate::ai_route::RouteFile> {
        let bytes = std::fs::read(format!("{RACE_FILES}/{region}/{name}")).ok()?;
        crate::ai_route::parse_route_file(&bytes).ok()
    }

    /// One build of the player's route context on `file` at `xy`, heading
    /// `way`, `speed` m/s, request lane `lane`.
    fn human_build(
        human: &mut crate::ai_route::HumanRoute,
        file: &crate::ai_route::RouteFile,
        xy: [f32; 2],
        way: [f32; 2],
        speed: f32,
        lane: i32,
    ) -> (bool, Option<i32>) {
        let norm = way[0].hypot(way[1]).max(1e-6);
        let way = [way[0] / norm, way[1] / norm];
        // The car at the nearest node's height.
        let z = file
            .network
            .values()
            .flat_map(|segment| segment.nodes.iter())
            .min_by(|a, b| {
                let d = |n: &crate::ai_planner::Node| (n.xy[0] - xy[0]).hypot(n.xy[1] - xy[1]);
                d(a).total_cmp(&d(b))
            })
            .map_or(0.0, |n| f32::from(n.height) / 8.0);
        let position = [xy[0], xy[1], z];
        let velocity = [way[0] * speed, way[1] * speed, 0.0];
        let car = crate::ai_route::PlanCar {
            position,
            velocity,
            body: way,
            heading: crate::ai_planner::heading16(way[0], way[1]),
            signed_speed: speed,
            speed,
            half_width: 0.9,
            half_length: 2.2,
            child: false,
        };
        let search = crate::ai_route::SearchCar {
            position,
            coord: 0.0,
            velocity: [velocity[0], velocity[1]],
            heading: way,
            speed,
        };
        let tuning = crate::ai_racer::collection_tuning(
            0,
            false,
            crate::ai_planner::Curve {
                min: 0.0,
                reciprocal: 0.01,
                values: vec![3.0, 3.0],
            },
        );
        let order: Vec<i32> = file.network.keys().copied().collect();
        let world = crate::ai_route::HumanWorld {
            network: &file.network,
            order: &order,
            intersections: &file.intersections,
            endpoints: &file.endpoints,
            tuning: &tuning,
            modes: crate::ai_route::RaceModes {
                drag: true,
                descriptor_type: 1,
                ..crate::ai_route::RaceModes::default()
            },
            race_route: true,
            racing: true,
        };
        human.build(
            &world,
            &car,
            &search,
            lane,
            crate::ai_route::HumanRace::default(),
        )
    }

    fn node_way(node: &crate::ai_planner::Node) -> [f32; 2] {
        [f32::from(node.direction[0]), f32::from(node.direction[1])]
    }

    /// Goal 3's decision (`0x414070`): types 2, 8 and 0 taken; 5, 7, 10, 1,
    /// 3 and 9 refused; a type 4 by the destination's lane byte, `+0x86`
    /// when bit 23 xor bit 18.
    #[test]
    fn goal_3_decides_by_type_and_lane() {
        let none = vec![0u8; 0x90];
        for typ in [2, 8, 0] {
            assert!(crate::ai_collection::human_takes(typ, 3, &none), "{typ}");
        }
        for typ in [5, 7, 10, 1, 3, 9] {
            assert!(!crate::ai_collection::human_takes(typ, 3, &none), "{typ}");
        }
        let mut lane3 = none.clone();
        lane3[0x82 + 3] = 1;
        assert!(crate::ai_collection::human_takes(4, 3, &lane3));
        assert!(!crate::ai_collection::human_takes(4, 2, &lane3));
        assert!(!crate::ai_collection::human_takes(4 | 1 << 23, 3, &lane3));
        let mut other = none.clone();
        other[0x86 + 3] = 1;
        assert!(crate::ai_collection::human_takes(4 | 1 << 23, 3, &other));
        assert!(!crate::ai_collection::human_takes(
            4 | 1 << 23 | 1 << 18,
            3,
            &other
        ));
    }

    /// 4201F's fork (100:27 a type 4 onto 101, lanes 4 and 5; 100:28 onto
    /// 102, lanes 2 and 3): the player's node on route 100, never on
    /// traffic's copy 1..4; its lane takes the branch, afresh on every
    /// build (goal 3 caches no type 4); on the lane-4 branch 4->3 refused
    /// by lane 3's end and 4->5 allowed.
    #[test]
    fn the_players_lane_takes_4201s_fork() {
        let Some(file) = route_file("ROUTESL4RB", "Routes4201F.bin") else {
            return;
        };
        let node = file.network[&100].nodes[25];
        assert!((node.xy[0] - 281.4).abs() < 0.5 && (node.xy[1] - 561.5).abs() < 0.5);
        let has = |human: &crate::ai_route::HumanRoute, segment: i32| {
            human
                .route
                .collection
                .elements
                .iter()
                .any(|e| e.segment == segment)
        };
        let mut four = crate::ai_route::HumanRoute::new(7);
        let (stands, _) = human_build(&mut four, &file, node.xy, node_way(&node), 20.0, 4);
        assert!(stands);
        assert_eq!(four.route.node.map(|n| n.0), Some(100));
        assert!(has(&four, 101) && !has(&four, 102));
        let active = usize::try_from(four.route.collection.ad).ok();
        let permit = crate::ai_route::route_permit(
            &four.route,
            &file.network,
            active,
            2,
            true,
            4201,
            false,
            0.0,
        );
        assert!(!permit.permits(4, 3), "lane 3 ends at the fork");
        assert!(permit.permits(4, 5));
        human_build(&mut four, &file, node.xy, node_way(&node), 20.0, 2);
        assert!(has(&four, 102) && !has(&four, 101), "decided afresh");
        let mut two = crate::ai_route::HumanRoute::new(7);
        human_build(&mut two, &file, node.xy, node_way(&node), 20.0, 2);
        assert!(has(&two, 102) && !has(&two, 101));
        assert!(!(1..=4).contains(&two.route.node.map_or(0, |n| n.0)));
    }

    /// 4211B: from route 217's last point, heading against its stored way,
    /// the player's route context runs reversed (the B file's bit) and its
    /// strip's along increases with the race.
    #[test]
    fn a_backward_drag_runs_the_b_files_routes_reversed() {
        let Some(file) = route_file("ROUTESL4RB", "Routes4211B.bin") else {
            return;
        };
        let nodes = &file.network[&217].nodes;
        let node = nodes[nodes.len() - 1];
        let way = node_way(&node);
        let mut human = crate::ai_route::HumanRoute::new(7);
        let (stands, _) = human_build(&mut human, &file, node.xy, [-way[0], -way[1]], 20.0, 3);
        assert!(stands);
        assert!(!human.route.forward);
        assert!(human.route.collection.elements.iter().all(|e| e.reverse));
        let strip = Strip::from_collection(&human.route.collection, &file.network).expect("strip");
        assert!(strip
            .nodes
            .windows(2)
            .all(|pair| pair[1].along > pair[0].along));
    }

    /// 4709 from the pole through the player's route context: its four
    /// lanes at their offsets, the pole in lane 3, along increasing.
    #[test]
    fn the_test_strip_from_the_players_collection() {
        let Some(file) = route_file("ROUTESL4RG", "Routes4709F.bin") else {
            return;
        };
        let nearest = file
            .network
            .values()
            .flat_map(|segment| segment.nodes.iter())
            .min_by(|a, b| {
                let d = |n: &crate::ai_planner::Node| (n.xy[0] - POLE[0]).hypot(n.xy[1] - POLE[1]);
                d(a).total_cmp(&d(b))
            })
            .copied()
            .expect("a node");
        let mut human = crate::ai_route::HumanRoute::new(7);
        let (stands, _) = human_build(&mut human, &file, POLE, node_way(&nearest), 0.0, 3);
        assert!(stands);
        let strip = Strip::from_collection(&human.route.collection, &file.network).expect("strip");
        let at = strip.locate(POLE);
        let bases: Vec<f32> = LANES.map(|lane| strip.lane_base(&at, lane)).collect();
        for (base, wanted) in bases.iter().zip([-5.547, -1.875, 1.797, 5.391]) {
            assert!((base - wanted).abs() < 0.01, "{bases:?}");
        }
        assert_eq!(strip.nearest(&at, (NO_EXCLUSION, NO_EXCLUSION)), Some(3));
        assert!(strip
            .nodes
            .windows(2)
            .all(|pair| pair[1].along > pair[0].along));
    }

    /// One frame of [`fork_drive`].
    #[derive(Clone, Copy, Debug)]
    struct ForkFrame {
        pub seconds: f32,
        pub position: [f32; 2],
        pub speed: f32,
        pub lane: i32,
        pub node: (i32, i32),
        /// The car's offset from the collection's own lane line (each
        /// element's lane point with its bridge, `Element::lane_point`).
        pub off_line: f32,
        pub steer_degrees: f32,
        pub yaw_rate: f32,
        /// The strip's nodes this frame: the segment's, the road node, the
        /// walk's permission element (its lane the raw nearest) and the
        /// context row's, with the lanes 2 to 5 each carries.
        pub elements: [(usize, [bool; 4]); 4],
        /// Lanes 2 to 5 permitted a step either way by the walk, and as the
        /// node behind the car would permit them.
        pub steps: [[bool; 2]; 4],
        pub behind: [[bool; 2]; 4],
    }

    /// The nearest point's signed offset of `q` from the polyline `line`,
    /// positive to its right.
    fn polyline_offset(line: &[[f32; 2]], q: [f32; 2]) -> f32 {
        let mut best = (f32::MAX, 0.0f32);
        for pair in line.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let length2 = (d[0] * d[0] + d[1] * d[1]).max(1e-6);
            let t = (((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / length2).clamp(0.0, 1.0);
            let p = [a[0] + d[0] * t, a[1] + d[1] * t];
            let gap = distance(p, q);
            if gap < best.0 {
                let length = length2.sqrt();
                let side = ((q[0] - a[0]) * d[1] - (q[1] - a[1]) * d[0]) / length;
                best = (gap, side);
            }
        }
        best.1
    }

    /// STAGE_1_DRAG_1 (4201 forward) driven in lane `lane` from route 100's
    /// node `from` at `speed` m/s held by the throttle, the lanes and their
    /// route context run as the runtime runs them (`main.rs`: the commands,
    /// the build, the strip, the plan once a frame at 30, the steering every
    /// step of 1/120), until the car passes `until` on the x axis going
    /// west. The line it is measured against is the collection's own lane,
    /// bridged (`0x41A180`).
    fn fork_drive(lane: i32, from: usize, speed: f32, until: f32) -> Vec<ForkFrame> {
        use crate::vita_vehicle::{self, DriveInput};
        let Some(file) = route_file("ROUTESL4RB", "Routes4201F.bin") else {
            return Vec::new();
        };
        let config = crate::vita_vehicle::tests::canon_config();
        let start = file.network[&100].nodes[from];
        let way = node_way(&start);
        let heading = way[1].atan2(way[0]);
        let mut human = crate::ai_route::HumanRoute::new(7);
        let (stands, _) = human_build(&mut human, &file, start.xy, way, speed, lane);
        assert!(stands);
        let strip = Strip::from_collection(&human.route.collection, &file.network).unwrap();
        let mut lanes = Lanes::new(strip).with_race(4201, false);
        // Placed on its lane's middle.
        let at = lanes.strip.locate(start.xy);
        let base = lanes.strip.lane_base(&at, lane);
        let mut position = lanes.strip.point(at.along, base);
        let mut state = crate::vita_vehicle::tests::rolling(&config, speed);
        state.heading = heading;
        let ground = [Some(-0.30f32); 4];
        let (frame_dt, steps) = (1.0 / 30.0f32, 4usize);
        let h = frame_dt / steps as f32;
        let mut frames = Vec::new();
        let mut canon: Vec<[f32; 2]> = Vec::new();
        let velocity = |state: &crate::vita_vehicle::VehicleState| {
            let (sin, cos) = state.heading.sin_cos();
            [
                cos * state.longitudinal_speed - sin * state.lateral_speed,
                sin * state.longitudinal_speed + cos * state.lateral_speed,
            ]
        };
        for frame in 0..(60.0 / frame_dt) as usize {
            let car = Car {
                position,
                heading: state.heading,
                velocity: velocity(&state),
                forward: state.longitudinal_speed,
                level: 3,
            };
            lanes.command(&car, None);
            let way = [state.heading.cos(), state.heading.sin()];
            let (stands, shifted) = human_build(
                &mut human,
                &file,
                position,
                way,
                state.longitudinal_speed,
                lanes.request.lane,
            );
            if let Some(lane) = shifted {
                lanes.request.lane = lane;
            }
            if stands {
                if let Some(strip) = Strip::from_collection(&human.route.collection, &file.network)
                {
                    let (ends, end) = crate::ai_route::lane_ends(&human.route);
                    lanes.follow(strip, ends, end);
                }
                // The bridged line: every element's own lane point, kept as
                // the collection runs on.
                for e in &human.route.collection.elements {
                    let p = e.lane_point(lane);
                    let ahead = canon.last().is_none_or(|last| {
                        (p[0] - last[0]) * way[0] + (p[1] - last[1]) * way[1] > 0.5
                    });
                    if ahead {
                        canon.push(p);
                    }
                }
            }
            lanes.plan(&car, false, &[]);
            let node = human.route.node.unwrap_or((-1, -1));
            let mut steer = 0.0;
            for _ in 0..steps {
                let car = Car {
                    position,
                    heading: state.heading,
                    velocity: velocity(&state),
                    forward: state.longitudinal_speed,
                    level: 3,
                };
                steer = lanes.steer(&car, h);
                let throttle = if state.longitudinal_speed < speed {
                    1.0
                } else {
                    0.0
                };
                let input = DriveInput {
                    throttle,
                    steer_angle: Some(steer),
                    ..DriveInput::default()
                };
                vita_vehicle::step(&mut state, &config, input, ground, h);
                let v = velocity(&state);
                position[0] += v[0] * h;
                position[1] += v[1] * h;
            }
            frames.push(ForkFrame {
                seconds: frame as f32 * frame_dt,
                position,
                speed: state.longitudinal_speed,
                lane: lanes.request.lane,
                node,
                off_line: polyline_offset(&canon, position),
                steer_degrees: steer.to_degrees(),
                yaw_rate: state.yaw_rate.to_degrees(),
                elements: {
                    let strip = &lanes.strip;
                    let at = strip.locate(position);
                    let raw = strip
                        .nearest(&at, (NO_EXCLUSION, NO_EXCLUSION))
                        .unwrap_or(-1);
                    [
                        at.node,
                        at.road,
                        strip.walk_element(position, raw),
                        strip.row_element(position),
                    ]
                    .map(|k| (k, [2, 3, 4, 5].map(|lane| strip.nodes[k].carries(lane))))
                },
                steps: {
                    let at = lanes.strip.locate(position);
                    [2, 3, 4, 5].map(|lane| {
                        [
                            lanes.permitted(&at, lane, lane - 1),
                            lanes.permitted(&at, lane, lane + 1),
                        ]
                    })
                },
                behind: {
                    let at = lanes.strip.locate(position);
                    let permit = lanes.permit(at.node, &at);
                    [2, 3, 4, 5].map(|lane| {
                        [
                            permit.permits(lane, lane - 1),
                            permit.permits(lane, lane + 1),
                        ]
                    })
                },
            });
            if position[0] < until {
                break;
            }
        }
        frames
    }

    /// The census behind the fork's fix: each lane through 4201F's split
    /// and join at a drag's speed, frame by frame.
    /// STAGE_1_DRAG_1's split and join (4201F: route 100 onto the
    /// carriageways at about 1,260 m on the race, 102 onto 103 at about
    /// 1,830 m) driven at 180 km/h in each lane: the lane held is the only
    /// one asked for, the car within 1.5 m of its lane's bridged line and
    /// the body turning under 25 degrees a second. Measured from the
    /// routes' lines, the car in lane 3 was asked into lane 2 at the split,
    /// 5 m off its lane and turning 37 degrees a second each way.
    #[test]
    fn the_drag_forks_lanes_run_on_through_the_split_and_the_join() {
        for lane in LANES {
            let frames = fork_drive(lane, 20, 50.0, -300.0);
            let Some(last) = frames.last() else {
                return;
            };
            assert!(last.position[0] < -300.0, "{lane}: {last:?}");
            for f in &frames {
                assert_eq!(f.lane, lane, "{f:?}");
                assert!(f.off_line.abs() < 1.5, "{lane}: {f:?}");
                assert!(f.yaw_rate.abs() < 25.0, "{lane}: {f:?}");
            }
        }
    }

    /// The lane walk's permission on 4201F reads the element at or ahead
    /// of the car (`0x4198C0` flag 1 at `0x41D7E4`, the `this` of
    /// `0x412500` at `0x41D812` and `0x41D8A2`), not the node behind it.
    /// Route 100 carries lanes 2 to 5, the carriageways 102 only 2 and 3
    /// and 101 only 4 and 5, and 103 all four again. In the last metres
    /// before each connection the element ahead is already the next
    /// route's, so its lanes decide: on lane 3's collection short of the
    /// split, 4 to 5 is refused (102 carries neither), which route 100's
    /// node behind allowed; on lane 4's short of the join, 3 to 2 is
    /// allowed (103 carries both), which 101's refused. Every answer that
    /// changed is there and nowhere else, and none for the lane held.
    #[test]
    fn the_walk_reads_the_element_ahead_at_the_split_and_the_join() {
        let mut seen = [false; 2];
        for lane in [3, 4] {
            let frames = fork_drive(lane, 20, 50.0, -300.0);
            if frames.is_empty() {
                return;
            }
            // The held lane's own steps come out the same: the
            // collection's lane ends refuse them first.
            let own = (lane - 2) as usize;
            assert!(frames.iter().all(|f| f.steps[own] == f.behind[own]));
            for f in frames.iter().filter(|f| f.steps != f.behind) {
                let x = f.position[0];
                let split = (190.0..260.0).contains(&x) && f.node.0 == 100;
                let route = if lane == 3 { 102 } else { 101 };
                let join = (-300.0..-220.0).contains(&x) && f.node.0 == route;
                assert!(split || join, "{lane}: {f:?}");
                assert_ne!(f.elements[2].1, f.elements[0].1, "{lane}: {f:?}");
                seen[usize::from(join)] = true;
                if lane == 3 && split {
                    assert!(!f.steps[2][1] && f.behind[2][1], "{f:?}");
                }
                if lane == 4 && join {
                    assert!(f.steps[1][0] && !f.behind[1][0], "{f:?}");
                }
            }
        }
        assert_eq!(seen, [true, true]);
    }

    /// The same drive frame by frame, by part of the route
    /// (`FORK_DETAIL=1` for every frame).
    #[test]
    #[ignore]
    fn census_the_drag_fork() {
        let detail = std::env::var("FORK_DETAIL").is_ok();
        for lane in [3, 2, 4, 5] {
            let frames = fork_drive(lane, 20, 50.0, -300.0);
            let summary = |name: &str, range: std::ops::Range<f32>| {
                let part: Vec<&ForkFrame> = frames
                    .iter()
                    .filter(|f| range.contains(&f.position[0]))
                    .collect();
                let worst = |value: &dyn Fn(&ForkFrame) -> f32| {
                    part.iter().map(|f| value(f).abs()).fold(0.0f32, f32::max)
                };
                let lanes: std::collections::BTreeSet<i32> = part.iter().map(|f| f.lane).collect();
                println!(
                    "lane {lane} {name}: {} frames, lanes asked {lanes:?}, worst off {:.2} m, steer {:.2} deg, yaw {:.2} deg/s",
                    part.len(),
                    worst(&|f| f.off_line),
                    worst(&|f| f.steer_degrees),
                    worst(&|f| f.yaw_rate),
                );
            };
            summary("straight", 320.0..500.0);
            summary("split", 100.0..320.0);
            summary("carriageway", -150.0..100.0);
            summary("join", -320.0..-150.0);
            if detail {
                for f in &frames {
                    println!(
                        "{:6.2} ({:8.2},{:8.2}) {:5.1} m/s lane {} node {:?} off {:6.2} steer {:6.2} yaw {:6.2} elements {:?} steps {:?}",
                        f.seconds,
                        f.position[0],
                        f.position[1],
                        f.speed,
                        f.lane,
                        f.node,
                        f.off_line,
                        f.steer_degrees,
                        f.yaw_rate,
                        f.elements,
                        f.steps,
                    );
                }
            }
        }
    }
}
