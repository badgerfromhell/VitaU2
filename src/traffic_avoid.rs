//! Traffic's following and lane changes (N59a): the original's "Avoid Cars
//! as a traffic car" (action type 2, `0x424CB0`) and its gates, as the research
//! read them out of the executable (`tools/research-next/n59_spec.json`,
//! `n59_obstruction_spec.json`, `n59_admission_spec.json`,
//! `n59_lane_spec.json`), on the port's lane walk.
//!
//! **The original's**:
//! - The context rows (`0x614CD1`, R4): each other car on the car's roads,
//!   its coordinate along them, its sideways place against each lane
//!   (`0x60BFA0`), its velocity against the car's in the road's frame, and
//!   its half extents blended by the squared cosine between the two headings.
//! - The obstruction scan (`0x402ED0`): the rows ahead, nearest first; the
//!   first whose place in the lane is within both half-widths and 0.5 m of
//!   the offset asked; its road gap and time to contact against the
//!   physical ones (`0x402CC0`: the other's box in the car's movement basis,
//!   its width blended by the squared cosine, the time from the relative
//!   velocity projected on the car's own), the smaller of each. A gap within
//!   the reach, or within 20 m with the car under 0.1 m/s, is time 0.
//! - The candidate (`0x4145B0`): any obstruction within 99999 m and 5 s
//!   starts the action, its target the hit, its kept distance 30 m, its last
//!   time the hit's.
//! - The action on each think (`0x424CB0`): where the target is the human
//!   player (`0x614880`) closing at under 40 m/s, the lanes are tried in
//!   order: the request's own, then one and two away, first away from the
//!   player's sideways drift. A lane is admitted (`0x4146C0`) when it is 2
//!   to 5, carried by the road, and its own scan at its line holds no
//!   obstruction within 5 s, unless that one's time is later than the last
//!   and it is not the target. The first admitted lane becomes the request
//!   `[lane, 0, 0.151, 0]` (`0x405410`). Then the request's lane is scanned
//!   at the car's own offset in it and the kept distance: a hit retargets
//!   (kept distance back to 30 m) and stores its time; with the car under
//!   0.5 m/s the kept distance grows to the gap and the request goes to the
//!   lane nearest the car. Slow when the time is under 1.5 s or the gap to
//!   the target is at most the kept distance, and with no hit only when
//!   every lane was refused: 0 within 15 m, else 6 m/s; otherwise the
//!   controller's top speed.
//! - Completion (`0x41CD10`, before the action): the target lost; or not
//!   ahead or pulling away (relative speed over 5 m/s) with nothing left in
//!   the lane within 5 s; a new obstruction there retargets.
//! - The lane change's path (`0x420D40`): the car's offset from the new
//!   lane closing at 0.151 m a route metre.
//!
//! A correction to the packets, from the executable: with the car under
//! 0.5 m/s the kept distance becomes the larger of itself (at least 30 m)
//! and the gap (`0x424EEC`..`0x424F1E`), where `n59_lane.py` takes the
//! smaller.
//!
//! **Ours**: the rows are the cars whose place projects onto the car's walk
//! within the road's half-width and 3 m ([`ROW_MARGIN`]), the walk standing
//! for the original's route collection; the relevance test (`0x4140E0`) is
//! taken as passed for them; the nearest lane (`0x40F4A0`) is the carried
//! lane whose line is nearest the car.

use crate::traffic_lanes::Ahead;

/// "None" for a time or distance (`0x47C34F80`).
pub const NONE: f32 = 99_999.0;
/// `0x784358`: the car counts as moving over this, m/s.
const MOVING: f32 = 0.1;
/// `0x78435C`: the least closing speed the physical time divides by.
const CLOSING_LEAST: f32 = 0.001;
/// `0x784364`: the road's closing test.
const ROAD_CLOSING: f32 = -0.01;
/// `0x783678`: the lateral test's margin, metres.
const LATERAL_MARGIN: f32 = 0.5;
/// `0x783674`: a standing car's reach, metres.
const STANDING_REACH: f32 = 20.0;
/// `0x783740`: the time an obstruction counts within, seconds.
pub const TTC_GATE: f32 = 5.0;
/// `0x783744`: under this time the car slows.
const SLOW_TTC: f32 = 1.5;
/// `0x783748`: the kept distance, metres.
pub const KEEP: f32 = 30.0;
/// `0x78374C`: within this the slowed car stops.
const STOP: f32 = 15.0;
/// `0x40C00000`: the slowed speed, m/s.
const CREEP: f32 = 6.0;
/// `0x783750`: a target closing faster than this is not passed.
const CLOSING_MOST: f32 = 40.0;
/// `0x7837D8`: the lane change's sideways slope, metres a route metre.
pub const SLOPE: f32 = f32::from_bits(0x3E1A_9FBE);
/// `0x784260`: under this the car counts as stopped.
const STOPPED: f32 = 0.5;
/// Completion's passing speed.
const PULLING_AWAY: f32 = 5.0;
/// [`NONE`] as the candidate's reach.
const CANDIDATE_REACH: f32 = 99_999.0;
/// A row's place past the road's half-width (ours).
pub const ROW_MARGIN: f32 = 3.0;
/// The first lane of the four a direction carries.
pub const FIRST_LANE: usize = 2;

/// `0x402CC0`'s answer: the gap and time to the other's box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Physical {
    pub distance: f32,
    pub time: f32,
    pub corridor: bool,
}

#[cfg(test)]
impl Physical {
    pub const NONE: Physical = Physical {
        distance: NONE,
        time: NONE,
        corridor: false,
    };
}

/// `0x402CC0`: the other's box against the car's own. `own_half` and
/// `other_half` are (half length, half width); `local` the other's place in
/// the car's movement basis (sideways, ahead); `cosine` that of the angle
/// between the headings; `speed` the car's own.
pub fn physical(
    own_half: [f32; 2],
    other_half: [f32; 2],
    cosine: f32,
    local: [f32; 2],
    own_velocity: [f32; 2],
    other_velocity: [f32; 2],
    speed: f32,
) -> Physical {
    let w = |x: f32| f64::from(x);
    let c2 = cosine * cosine;
    let width = (1.0 - w(c2)) * w(other_half[0]) + w(c2) * w(other_half[1]) + w(own_half[1]);
    let corridor = local[1] >= 0.0 && w(local[0].abs()) <= width;
    let gap = if corridor {
        (w(local[1]) - w(other_half[0]) - w(own_half[0])).max(0.0)
    } else {
        f64::from(NONE)
    };
    let mut time = NONE;
    if speed > MOVING {
        let (vx, vy) = (w(own_velocity[0]), w(own_velocity[1]));
        let (ox, oy) = (w(other_velocity[0]), w(other_velocity[1]));
        let denominator = vy * vy + vx * vx;
        if denominator > 0.0 {
            let k = (vy * (oy - vy) + (ox - vx) * vx) / denominator;
            let (px, py) = (vx * k, vy * k);
            let magnitude = (px * px + py * py).sqrt() as f32;
            let closing = vy * py + px * vx < 0.0;
            if closing && magnitude > CLOSING_LEAST {
                time = (gap / f64::from(magnitude)) as f32;
            }
        }
    }
    Physical {
        distance: gap as f32,
        time,
        corridor,
    }
}

/// A context row: another car against this one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub id: usize,
    /// Along the car's roads, metres.
    pub coordinate: f32,
    /// Its velocity less the car's, along the road and sideways
    /// (`row.float4`, `row.float0`).
    pub relative_velocity: f32,
    pub lateral_velocity: f32,
    /// Blended by the headings' squared cosine (`row.float8`, `row.floatC`).
    pub half_width: f32,
    pub half_length: f32,
    /// Its sideways place against lanes 2 to 5 (`0x60BFA0`); NaN where the
    /// road does not carry the lane.
    pub lanes: [f32; 4],
    pub physical: Physical,
    /// The human player (`0x614880`).
    pub human: bool,
}

impl Row {
    fn lane(&self, lane: usize) -> f32 {
        lane.checked_sub(FIRST_LANE)
            .and_then(|at| self.lanes.get(at))
            .copied()
            .unwrap_or(0.0)
    }
}

/// The car's own row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Own {
    pub coordinate: f32,
    pub half_width: f32,
    pub half_length: f32,
    pub speed: f32,
    /// Its sideways place against lanes 2 to 5, NaN where not carried.
    pub lanes: [f32; 4],
}

impl Own {
    pub fn lane(&self, lane: usize) -> f32 {
        lane.checked_sub(FIRST_LANE)
            .and_then(|at| self.lanes.get(at))
            .copied()
            .unwrap_or(0.0)
    }
}

/// The scan's answer: the row hit, its time and distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub object: Option<usize>,
    pub time: f32,
    pub distance: f32,
}

impl Hit {
    pub const NONE: Hit = Hit {
        object: None,
        time: NONE,
        distance: NONE,
    };
}

/// `0x402ED0`: the first row ahead, nearest first (`rows` in that order),
/// in `lane` at `offset` from its line.
pub fn scan(own: &Own, rows: &[Row], lane: usize, offset: f32, reach: f32) -> Hit {
    let w = |x: f32| f64::from(x);
    for row in rows {
        if row.coordinate < own.coordinate {
            continue;
        }
        let lateral = (w(row.lane(lane)) - w(offset)).abs();
        if lateral > w(row.half_width) + w(LATERAL_MARGIN) + w(own.half_width) {
            continue;
        }
        let gap =
            ((w(row.coordinate) - w(row.half_length)) - w(own.coordinate) - w(own.half_length))
                .max(0.0) as f32;
        let road_time = if row.relative_velocity >= ROAD_CLOSING {
            NONE
        } else {
            (w(gap) / w(row.relative_velocity.abs())) as f32
        };
        let time = road_time.min(row.physical.time);
        let distance = gap.min(row.physical.distance);
        let near = gap <= reach || row.physical.distance <= reach;
        let standing = (gap <= STANDING_REACH || row.physical.distance <= STANDING_REACH)
            && own.speed < MOVING;
        if near || standing {
            return Hit {
                object: Some(row.id),
                time: 0.0,
                distance,
            };
        }
        if time < NONE {
            return Hit {
                object: Some(row.id),
                time,
                distance,
            };
        }
    }
    Hit::NONE
}

/// `0x4146C0`: whether lane `lane` may be the request, from `old`; `hit`
/// the lane's own scan at its line, `prior` the action's last time and
/// `target` its target.
pub fn admits(
    lane: usize,
    old: usize,
    connected: bool,
    hit: &Hit,
    relevant: bool,
    prior: f32,
    target: Option<usize>,
) -> bool {
    if !(2..=5).contains(&lane) {
        return false;
    }
    if lane != old && !connected {
        return false;
    }
    if hit.object.is_none() || !relevant || hit.time > TTC_GATE {
        return true;
    }
    hit.time > prior && hit.object != target
}

/// `0x424CB0`'s order: the request's lane, then one and two away, first
/// away from the target's sideways drift.
pub fn order(old: usize, lateral_velocity: f32) -> [isize; 5] {
    let old = old as isize;
    if lateral_velocity <= 0.0 {
        [old, old + 1, old - 1, old + 2, old - 2]
    } else {
        [old, old - 1, old + 1, old - 2, old + 2]
    }
}

/// The action's own state (`+0x218` target, `+0x21C` last time, `+0x220`
/// kept distance).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Avoid {
    pub target: Option<usize>,
    pub prior: f32,
    pub reach: f32,
}

/// What the car is told on a think.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Decision {
    /// The action's wanted speed (`+0x1F0`).
    pub speed: f32,
    /// The request's lane, 2 to 5.
    pub lane: usize,
    /// Whether the avoid action runs.
    pub avoiding: bool,
}

/// What a think knows of the road: the car, the rows nearest first, the
/// lanes carried, the request's lane and the top speed.
pub struct Scene<'a> {
    pub own: Own,
    pub rows: &'a [Row],
    pub carried: [bool; 4],
    pub lane: usize,
    pub top: f32,
}

impl Scene<'_> {
    fn row(&self, id: Option<usize>) -> Option<&Row> {
        id.and_then(|id| self.rows.iter().find(|row| row.id == id))
    }

    fn carried(&self, lane: usize) -> bool {
        lane.checked_sub(FIRST_LANE)
            .and_then(|at| self.carried.get(at))
            .copied()
            .unwrap_or(false)
    }

    /// `0x40F4A0` (ours): the carried lane whose line is nearest the car.
    fn nearest(&self) -> Option<usize> {
        nearest_lane(&self.own.lanes, self.carried)
    }
}

/// `0x40F4A0` (ours): of lanes 2 to 5, the carried one whose line is
/// nearest, `lanes` the car's offsets against them (NaN where not
/// carried).
pub fn nearest_lane(lanes: &[f32; 4], carried: [bool; 4]) -> Option<usize> {
    let offset = |lane: usize| lanes[lane - FIRST_LANE];
    (2..=5)
        .filter(|&lane| carried[lane - FIRST_LANE] && offset(lane).is_finite())
        .min_by(|&a, &b| offset(a).abs().total_cmp(&offset(b).abs()))
}

/// The walk's lane ends in the collection's shape (`0x418AE0`, ours on
/// the walk's points): at the first point and wherever the route changes,
/// a lane 2 to 5 the point does not carry ends at the point before's
/// coordinate (0 at the first); lanes 0, 1 and 6 to 9 at 99999. With the
/// walk's end, the last point's coordinate.
pub fn lane_ends(walk: &[Ahead]) -> ([f64; 10], f64) {
    let mut ends = [99999.0f64; 10];
    for (i, point) in walk.iter().enumerate() {
        if i > 0 && point.route == walk[i - 1].route {
            continue;
        }
        let before = if i > 0 {
            f64::from(walk[i - 1].coord)
        } else {
            0.0
        };
        for (k, offset) in point.lanes.iter().enumerate() {
            if !offset.is_finite() {
                let end = &mut ends[k + FIRST_LANE];
                *end = end.min(before);
            }
        }
    }
    (ends, walk.last().map_or(0.0, |p| f64::from(p.coord)))
}

/// `0x41CD10`: whether the action is done; `target` the target's gap and
/// relative speed where its row stands, `rescan` the lane's scan and its
/// relevance.
fn completion(
    avoid: &mut Avoid,
    target: Option<(f32, f32)>,
    rescan: impl FnOnce(&Avoid) -> (Hit, bool),
) -> bool {
    let Some((gap, relative_velocity)) = target else {
        return true;
    };
    if gap >= 0.0 && relative_velocity <= PULLING_AWAY {
        return false;
    }
    let (hit, relevant) = rescan(avoid);
    match hit.object {
        Some(object) if relevant && hit.time <= TTC_GATE => {
            if Some(object) != avoid.target {
                avoid.target = Some(object);
                avoid.reach = KEEP;
                avoid.prior = hit.time;
            }
            false
        }
        _ => true,
    }
}

/// [`completion`] on the scene's rows.
fn completes(avoid: &mut Avoid, scene: &Scene) -> bool {
    let target = scene.row(avoid.target).map(|row| {
        let gap = (f64::from(row.coordinate) - f64::from(scene.own.coordinate))
            - f64::from(row.half_length)
            - f64::from(scene.own.half_length);
        (gap as f32, row.relative_velocity)
    });
    completion(avoid, target, |avoid| {
        let hit = scan(
            &scene.own,
            scene.rows,
            scene.lane,
            scene.own.lane(scene.lane),
            avoid.reach,
        );
        (hit, true)
    })
}

/// One think of a traffic car's following and lane changes: completion,
/// the candidate, then the action, or the lane's own drive at the top speed.
pub fn think(avoid: &mut Option<Avoid>, scene: &Scene) -> Decision {
    if let Some(action) = avoid.as_mut() {
        if completes(action, scene) {
            *avoid = None;
        }
    }
    if avoid.is_none() {
        let hit = scan(
            &scene.own,
            scene.rows,
            scene.lane,
            scene.own.lane(scene.lane),
            CANDIDATE_REACH,
        );
        if hit.object.is_some() && hit.time <= TTC_GATE {
            *avoid = Some(Avoid {
                target: hit.object,
                prior: hit.time,
                reach: KEEP,
            });
        }
    }
    let Some(action) = avoid.as_mut() else {
        return Decision {
            speed: scene.top,
            lane: scene.lane,
            avoiding: false,
        };
    };
    act(action, scene)
}

/// `0x424CB0`: the action's think.
fn act(action: &mut Avoid, scene: &Scene) -> Decision {
    let own = &scene.own;
    let mut lane = scene.lane;
    let mut all_failed = false;
    let mut human_gap = 0.0f32;
    if let Some(target) = scene
        .row(action.target)
        .filter(|row| row.human && -CLOSING_MOST < row.relative_velocity)
    {
        let gap = (f64::from(target.coordinate) - f64::from(own.coordinate))
            - f64::from(target.half_length)
            - f64::from(own.half_length);
        human_gap = gap.max(0.0) as f32;
        let old = lane;
        let chosen = order(old, target.lateral_velocity)
            .into_iter()
            .filter(|&candidate| candidate >= 0)
            .map(|candidate| candidate as usize)
            .find(|&candidate| {
                let hit = scan(own, scene.rows, candidate, 0.0, action.reach);
                admits(
                    candidate,
                    old,
                    scene.carried(candidate),
                    &hit,
                    true,
                    action.prior,
                    action.target,
                )
            });
        match chosen {
            Some(candidate) => lane = candidate,
            None => all_failed = true,
        }
    }
    let hit = scan(own, scene.rows, lane, own.lane(lane), action.reach);
    let (speed, lane) = follow(
        action,
        &hit,
        own.speed,
        human_gap,
        all_failed,
        scene.top,
        scene.nearest(),
        lane,
    );
    Decision {
        speed,
        lane,
        avoiding: true,
    }
}

/// `0x424CB0` after its lane trial: the request lane's `hit`, the car's
/// speed, the cached gap to the human target, whether every lane was
/// refused; the wanted speed and the request's lane.
#[allow(clippy::too_many_arguments)]
fn follow(
    action: &mut Avoid,
    hit: &Hit,
    speed: f32,
    human_gap: f32,
    all_failed: bool,
    top: f32,
    nearest: Option<usize>,
    mut lane: usize,
) -> (f32, usize) {
    let slow = match hit.object {
        None => all_failed,
        Some(object) => {
            if Some(object) != action.target {
                action.target = Some(object);
                action.reach = KEEP;
            }
            action.prior = hit.time;
            if speed < STOPPED {
                action.reach = action.reach.max(KEEP).max(hit.distance);
                if let Some(nearest) = nearest {
                    lane = nearest;
                }
            }
            hit.time < SLOW_TTC || human_gap <= action.reach
        }
    };
    let wanted = if !slow {
        top
    } else if hit.distance <= STOP {
        0.0
    } else {
        CREEP
    };
    (wanted, lane)
}

/// Another car as the rows see it: its place, velocity, heading (radians
/// from +x toward +y) and half (length, width).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Other {
    pub id: usize,
    pub position: [f32; 2],
    pub velocity: [f32; 2],
    pub heading: f32,
    pub half: [f32; 2],
    pub human: bool,
}

/// A place projected on the walk: its coordinate, its offset from the
/// walked lane's line, the walk's way and right there, the lanes' offsets
/// (2 to 5, NaN where not carried) and the road's half-width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnWalk {
    pub coordinate: f32,
    pub lateral: f32,
    pub tangent: [f32; 2],
    pub right: [f32; 2],
    /// From the route's line, on the way's right.
    pub from_line: f32,
    pub lanes: [f32; 4],
    pub half_width: f32,
}

impl OnWalk {
    /// Its offset from lane `lane`'s line (`0x60BFA0`).
    pub(crate) fn against(&self) -> [f32; 4] {
        self.lanes.map(|offset| self.from_line - offset)
    }
}

/// `position` on the walk's polyline, the walked lane `lane` (2 to 5):
/// the nearest segment's point. Its coordinate is the segment's start's
/// plus its place along the segment's way, not held to the segment
/// (`0x40AE30`: the element's base plus the delta on its tangent), so a car
/// behind the walk's first point stands behind it, at a coordinate under
/// the first's, and never ahead of a car the walk starts in front of.
pub fn project(walk: &[Ahead], lane: usize, position: [f32; 2]) -> Option<OnWalk> {
    let mut best: Option<(f32, OnWalk)> = None;
    for pair in walk.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let segment = [b.position[0] - a.position[0], b.position[1] - a.position[1]];
        let length2 = segment[0] * segment[0] + segment[1] * segment[1];
        if length2 <= 1e-6 {
            continue;
        }
        let d = [position[0] - a.position[0], position[1] - a.position[1]];
        let along = (d[0] * segment[0] + d[1] * segment[1]) / length2;
        let t = along.clamp(0.0, 1.0);
        let at = [
            a.position[0] + segment[0] * t,
            a.position[1] + segment[1] * t,
        ];
        let off = [position[0] - at[0], position[1] - at[1]];
        let distance = off[0].hypot(off[1]);
        if best
            .as_ref()
            .is_some_and(|(nearest, _)| *nearest <= distance)
        {
            continue;
        }
        let length = length2.sqrt();
        let tangent = [segment[0] / length, segment[1] / length];
        let right = [tangent[1], -tangent[0]];
        let lateral = off[0] * right[0] + off[1] * right[1];
        let lanes: [f32; 4] = std::array::from_fn(|k| a.lanes[k] + (b.lanes[k] - a.lanes[k]) * t);
        let walked = lanes
            .get(lane.wrapping_sub(FIRST_LANE))
            .copied()
            .filter(|offset| offset.is_finite())
            .unwrap_or(0.0);
        best = Some((
            distance,
            OnWalk {
                coordinate: a.coord + (b.coord - a.coord) * along,
                lateral,
                tangent,
                right,
                from_line: walked + lateral,
                lanes,
                half_width: a.half_width.max(b.half_width),
            },
        ));
    }
    best.map(|(_, on)| on)
}

/// The heading word of a heading (`0x43E6D0` on its unit vector).
fn word(heading: f32) -> i64 {
    i64::from(crate::ai_planner::heading16(heading.cos(), heading.sin()))
}

/// The cosine of the angle between two headings by the original's table
/// (`0x43C370`: the sine a quarter turn on).
fn cosine(heading: f32, of: f32) -> f64 {
    crate::ai_driver::sine16(word(heading) - word(of) + 0x4000)
}

/// The rows of `others` on `me`'s walk in lane `lane` (2 to 5), nearest
/// ahead first, and `me`'s own row (`0x614CD1`'s construction).
pub fn rows(walk: &[Ahead], lane: usize, me: &Other, others: &[Other]) -> Option<(Own, Vec<Row>)> {
    let mine = project(walk, lane, me.position)?;
    let speed = me.velocity[0].hypot(me.velocity[1]);
    let own = Own {
        coordinate: mine.coordinate,
        half_width: me.half[1],
        half_length: me.half[0],
        speed,
        lanes: mine.against(),
    };
    // The car's movement basis: its velocity's way, its heading's at rest.
    let forward = if speed > 1e-3 {
        [me.velocity[0] / speed, me.velocity[1] / speed]
    } else {
        [me.heading.cos(), me.heading.sin()]
    };
    let side = [forward[1], -forward[0]];
    let mut rows = Vec::new();
    for other in others {
        if other.id == me.id {
            continue;
        }
        let Some(on) = project(walk, lane, other.position) else {
            continue;
        };
        if on.from_line.abs() > on.half_width + ROW_MARGIN {
            continue;
        }
        let relative = [
            other.velocity[0] - me.velocity[0],
            other.velocity[1] - me.velocity[1],
        ];
        let c = cosine(other.heading, me.heading);
        let weight = c * c;
        let (half_x, half_y) = (f64::from(other.half[0]), f64::from(other.half[1]));
        let d = [
            other.position[0] - me.position[0],
            other.position[1] - me.position[1],
        ];
        rows.push(Row {
            id: other.id,
            coordinate: on.coordinate,
            relative_velocity: relative[0] * on.tangent[0] + relative[1] * on.tangent[1],
            lateral_velocity: relative[0] * on.right[0] + relative[1] * on.right[1],
            half_width: (weight * half_y + (1.0 - weight) * half_x) as f32,
            half_length: ((1.0 - weight) * half_y + weight * half_x) as f32,
            lanes: on.against(),
            physical: physical(
                me.half,
                other.half,
                c as f32,
                [
                    d[0] * side[0] + d[1] * side[1],
                    d[0] * forward[0] + d[1] * forward[1],
                ],
                me.velocity,
                other.velocity,
                speed,
            ),
            human: other.human,
        });
    }
    rows.sort_by(|a, b| a.coordinate.total_cmp(&b.coordinate));
    Some((own, rows))
}

/// The lane change's offset `along` route metres on from one of `offset`
/// (`0x420D40`'s elements, each closing at [`SLOPE`] a metre).
pub fn shifted(offset: f32, along: f32) -> f32 {
    let left = (offset.abs() - along.max(0.0) * SLOPE).max(0.0);
    left.copysign(offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: usize, coordinate: f32, relative_velocity: f32, human: bool) -> Row {
        Row {
            id,
            coordinate,
            relative_velocity,
            lateral_velocity: 0.0,
            half_width: 1.0,
            half_length: 2.0,
            lanes: [-3.5, 0.0, 3.5, f32::NAN],
            physical: Physical::NONE,
            human,
        }
    }

    fn own(speed: f32) -> Own {
        Own {
            coordinate: 0.0,
            half_width: 1.0,
            half_length: 2.0,
            speed,
            lanes: [-3.5, 0.0, 3.5, f32::NAN],
        }
    }

    /// The human player closing behind the car in its lane: the car tries
    /// the lane away from the player's drift and takes it when clear.
    #[test]
    fn a_car_moves_over_for_the_player_closing_behind_it_ahead() {
        // The player ahead in lane 3, the car closing on it.
        let mut player = row(9, 20.0, -10.0, true);
        player.lanes = [-3.5, 0.0, 3.5, f32::NAN];
        player.lateral_velocity = 0.5;
        let rows = [player];
        let scene = Scene {
            own: own(10.0),
            rows: &rows,
            carried: [true, true, true, false],
            lane: 3,
            top: 24.5865,
        };
        let mut avoid = None;
        let decision = think(&mut avoid, &scene);
        assert!(decision.avoiding);
        // Drifting toward higher lanes: lane 2 first, clear of the player.
        assert_eq!(decision.lane, 2);
    }

    /// Another traffic car ahead is never passed: the car follows it.
    #[test]
    fn a_car_follows_traffic_without_changing_lanes() {
        let rows = [row(4, 20.0, -2.0, false)];
        let scene = Scene {
            own: own(10.0),
            rows: &rows,
            carried: [true, true, true, false],
            lane: 3,
            top: 24.5865,
        };
        let mut avoid = None;
        let decision = think(&mut avoid, &scene);
        assert!(decision.avoiding);
        assert_eq!(decision.lane, 3);
        // Within the kept 30 m, at time 0: slowed, past 15 m to 6 m/s.
        assert_eq!(decision.speed, 6.0);
    }

    #[test]
    fn the_shift_closes_at_the_slope() {
        assert_eq!(shifted(3.0, 0.0), 3.0);
        assert!((shifted(3.0, 10.0) - (3.0 - 10.0 * SLOPE)).abs() < 1e-6);
        assert_eq!(shifted(-3.0, 30.0), -0.0);
        assert!(shifted(-3.0, 1.0) < 0.0);
    }

    /// The walk's lane ends (`0x418AE0`'s shape): two routes, the second
    /// lacking lane 3, end lane 3 at the first route's last point and
    /// every other lane at 99999; a traffic car in lane 3 there shifts to
    /// 2 (the permit the think builds, descriptor 3), and one on a walk
    /// carrying its lane throughout keeps it.
    #[test]
    fn a_lane_ending_on_the_walk_shifts_traffic() {
        let point = |route: usize, coord: f32, lanes: [f32; 4]| Ahead {
            position: [coord, 0.0, 0.0],
            coord,
            turn: 0.0,
            speed: 20.0,
            route,
            point: 0,
            lanes,
            half_width: 8.0,
        };
        let all = [-5.0, -2.0, 2.0, 5.0];
        let no3 = [-5.0, f32::NAN, 2.0, 5.0];
        let walk = [
            point(1, 0.0, all),
            point(1, 40.0, all),
            point(2, 60.0, no3),
            point(2, 120.0, no3),
        ];
        let (ends, end) = lane_ends(&walk);
        assert_eq!(ends[3], 40.0);
        for lane in [0, 1, 2, 4, 5, 6, 9] {
            assert_eq!(ends[lane], 99999.0, "{lane}");
        }
        assert_eq!(end, 120.0);
        let permit = |ends: [f64; 10], end: f64| crate::ai_actions::LanePermit {
            allowed: [
                false, false, true, true, true, true, false, false, false, false,
            ],
            drag: false,
            ends,
            end,
            kind: 4,
            rows: &[],
            position: 0.0,
            direction: 0,
            ai: false,
        };
        let mut low = || 0.4;
        assert_eq!(
            crate::ai_actions::lane_shift(3, &permit(ends, end), &mut low, 3, &|| None),
            Some(2)
        );
        let (ends, end) = lane_ends(&walk[..2]);
        assert_eq!(
            crate::ai_actions::lane_shift(3, &permit(ends, end), &mut low, 3, &|| None),
            None
        );
        assert_eq!(nearest_lane(&[-3.0, 0.4, 3.0, 6.0], [true; 4]), Some(3));
        assert_eq!(
            nearest_lane(&[-3.0, f32::NAN, 3.0, 6.0], [true; 4]),
            Some(2)
        );
    }

    /// A car behind the walk's first point stands behind it (`0x40AE30`'s
    /// coordinate is the element's base plus the delta on its tangent, not
    /// held to the element). The traffic sweep's P34 spawn, route 765 at
    /// (783, -318): a car's place ran 3.6 m ahead of the car out of a
    /// junction, so its walk began in front of it; held to the first
    /// segment, the car and a car 44 m behind it both stood at 0, the one
    /// behind was the obstruction at gap 0 and the car stopped for good, the
    /// queue behind it with it.
    #[test]
    fn a_car_behind_the_walks_start_is_behind_it() {
        let point = |x: f32, coord: f32| Ahead {
            position: [x, 0.0, 0.0],
            coord,
            turn: 0.0,
            speed: 15.0,
            route: 0,
            point: 0,
            lanes: [0.0, 3.5, f32::NAN, f32::NAN],
            half_width: 6.0,
        };
        let walk = [point(0.0, 0.0), point(10.0, 10.0), point(20.0, 20.0)];
        let car = |id: usize, x: f32, speed: f32| Other {
            id,
            position: [x, 0.0],
            velocity: [speed, 0.0],
            heading: 0.0,
            half: [2.3, 0.95],
            human: false,
        };
        let me = car(0, -3.6, 7.0);
        let behind = car(1, -44.0, 15.8);
        let (own, rows) = rows(&walk, 2, &me, &[behind]).expect("on the walk");
        assert!((own.coordinate + 3.6).abs() < 1e-4, "{}", own.coordinate);
        assert_eq!(rows.len(), 1);
        assert!(
            (rows[0].coordinate + 44.0).abs() < 1e-3,
            "{}",
            rows[0].coordinate
        );
        assert_eq!(scan(&own, &rows, 2, 0.0, KEEP), Hit::NONE);
        // One ahead is still met.
        let ahead = car(2, 12.0, 0.0);
        let (own, rows) = rows_of(&walk, &me, &[behind, ahead]);
        assert_eq!(scan(&own, &rows, 2, 0.0, KEEP).object, Some(2));
    }

    fn rows_of(walk: &[Ahead], me: &Other, others: &[Other]) -> (Own, Vec<Row>) {
        rows(walk, 2, me, others).expect("on the walk")
    }
}
