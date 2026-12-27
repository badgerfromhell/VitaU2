//! An opponent's route (item 160, S3 of
//! `tools/research-opponents/OPPONENTS.md`): the planning tick that ties the
//! planner's stages together, as the race run reads it
//! (`tools/research-races/RACES.md` R4).
//!
//! - The network: the route file's routes (`0x34121`), connections
//!   (`0x34122`, 0x20 bytes) and intersections (`0x34123`).
//! - The road goal's connection policy (goal 1: `0x40DDE0`'s override, the
//!   cache `0x41CFA0` and the goal `0x413CC0` on a miss).
//! - The collection's refresh (`0x428030`): the car located and the
//!   collection pruned to it, then extended to its reach and its speeds,
//!   bridges, corners, lanes' summary and envelope rebuilt.
//! - The planned path (`0x420D40`): kept, trimmed to what lies ahead, or
//!   cleared when the request's lane has moved (`0x41BFE0`), then extended
//!   element by element (`0x41D530`): each element's lane fallback
//!   (`0x415B70`), lateral step (`0x40FC80`) and point (`0x415D50`).
//! - The target point (`0x415F80`): the look-ahead along the path, or along
//!   the body's heading or the velocity while it is empty.
//!
//! The route context's own reacquisition of a node (the controller's
//! `virtual30`, `0x42CDC0` and its search `0x413590`) is not read; the
//! caller hands the node.

use crate::ai_collection::{
    bridge_with, cached, cleanup, envelope, extend, goal, i8_of, lane_progress, process_corners,
    prune, seed_speeds, turn, Collection, Connection, ConnectionPolicy, Element, ExtendInput,
    GoalInput, LaneProgress, Network, ProgressFacts, Segment, Thresholds, LANES,
};
use crate::ai_planner::{
    extent, heading16, lane_fallback, lane_step, locate_by, lookahead, mapped, path_append,
    path_total, sample, segment, Bounds, Curve, Found, Node, PathCar, Sample, PATH_CAPACITY,
};
use crate::ai_planner_tables as t;
use crate::ai_steering::f32w;
use std::collections::BTreeMap;

fn c(value: f32) -> f64 {
    f64::from(value)
}

/// The route file's chunks: routes, connections, intersections.
const ROUTES: u32 = 0x0003_4121;
const CONNECTIONS: u32 = 0x0003_4122;
const INTERSECTIONS: u32 = 0x0003_4123;

/// A route file decoded: the network and its intersections' route pairs.
#[derive(Clone, Debug, Default)]
pub struct RouteFile {
    pub network: Network,
    /// Each intersection's two crossing routes (`+0x04`, `+0x06`).
    pub intersections: Vec<[i16; 2]>,
    /// Each connection's raw second end by id, its route (`+0x0A`) and
    /// node (`+0x06`): the node `0x5D3F80` returns whatever the type, which
    /// the cache's cleanup looks for in the collection (`0x41D0E0`).
    pub endpoints: Vec<[i16; 2]>,
    /// The connections' race coordinates and stacked ends, in their order,
    /// which the human's controller reads for a section stacked over another
    /// (`0x418620`): those with both ends on a node, and none in a file with
    /// no race coordinates.
    pub stacks: Vec<Stack>,
    /// Each connection by id: its flags (`+0x0C`) and its two ends, the
    /// nodes (`+0x04`, `+0x06`) and the routes (`+0x08`, `+0x0A`), which the
    /// speeds' build links across (`route_speeds`).
    pub links: Vec<(u32, [i16; 4])>,
    /// The chase's search's tables over the network, made once: it searches
    /// at every full planning.
    pub roads: crate::ai_chase::Roads,
    /// Each route's extents in the network's order, kept together: a racer
    /// that lost its route asks every one of them ([`acquire_near`]).
    pub extents: Vec<Extent>,
}

/// A connection record's race coordinate (`+0x00`, 0 in free roam's file)
/// and its two stacked ends, a route and a node each (`+0x18` with `+0x1C`,
/// `0x5D3FB0`; `+0x1A` with `+0x1E`, `0x5D3FF0`), `-1` for none.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stack {
    pub coord: f32,
    pub first: [i16; 2],
    pub second: [i16; 2],
}

impl Stack {
    /// `0x5D3FB0` and `0x5D3FF0`: an end's node, when both its words are
    /// set and its route is loaded.
    pub fn end(network: &Network, end: [i16; 2]) -> Option<(i32, usize)> {
        let [route, node] = end;
        if route < 0 || node == -1 {
            return None;
        }
        let segment = network.get(&i32::from(route))?;
        let index = usize::try_from(node).ok()?;
        segment.nodes.get(index)?;
        Some((i32::from(route), index))
    }
}

fn read_u16(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn read_u32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

/// The routes, their nodes and the connections out of each node, keyed by
/// route id (a node's flags' low 11 bits).
pub fn parse_route_file(data: &[u8]) -> Result<RouteFile, String> {
    let mut chunks = BTreeMap::new();
    let mut at = 0;
    while at + 8 <= data.len() {
        let id = read_u32(data, at).unwrap();
        let size = read_u32(data, at + 4).unwrap() as usize;
        let body = at + 8;
        let end = body
            .checked_add(size)
            .filter(|end| *end <= data.len())
            .ok_or_else(|| format!("chunk 0x{id:X} at 0x{at:X} runs past the file"))?;
        chunks.entry(id).or_insert(&data[body..end]);
        at = end;
    }
    let routes = chunks.get(&ROUTES).ok_or("no routes chunk")?;
    let raw_connections: Vec<(u32, [i16; 4])> = chunks
        .get(&CONNECTIONS)
        .map(|payload| {
            payload
                .get(4..)
                .unwrap_or(&[])
                .chunks_exact(0x20)
                .map(|r| {
                    let s = |at: usize| read_u16(r, at).unwrap() as i16;
                    (read_u32(r, 0x0C).unwrap(), [s(4), s(6), s(8), s(0x0A)])
                })
                .collect()
        })
        .unwrap_or_default();
    let intersections = chunks
        .get(&INTERSECTIONS)
        .map(|payload| {
            payload
                .chunks_exact(0x114)
                .map(|r| {
                    [
                        read_u16(r, 4).unwrap() as i16,
                        read_u16(r, 6).unwrap() as i16,
                    ]
                })
                .collect()
        })
        .unwrap_or_default();
    let mut network = Network::new();
    let mut at = 0;
    while at + 0x8C <= routes.len() {
        let header = &routes[at..at + 0x8C];
        let id = i32::from(read_u16(header, 0x0A).unwrap());
        let count = read_u16(header, 0x34).unwrap() as i16 as usize;
        let end = at + 0x8C + count * 0x38;
        if end > routes.len() {
            return Err(format!("route {id} runs past its chunk"));
        }
        let nodes: Vec<Node> = (0..count)
            .map(|k| Node::decode(&routes[at + 0x8C + k * 0x38..at + 0x8C + (k + 1) * 0x38]))
            .collect();
        let mut connections = BTreeMap::new();
        for (k, node) in nodes.iter().enumerate() {
            let list: Vec<Connection> = node
                .connections
                .iter()
                .filter(|id| **id != 0xFFFF && usize::from(**id) < raw_connections.len())
                .map(|id| {
                    let (flags, [point_a, point_b, route_a, route_b]) =
                        raw_connections[usize::from(*id)];
                    // `0x5D86D0`: a type-3 connection leads by its second pair.
                    let (segment, index) = if flags & 15 == 3 {
                        (route_b, point_b)
                    } else {
                        (route_a, point_a)
                    };
                    Connection {
                        id: i32::from(*id),
                        flags,
                        segment: i32::from(segment),
                        index: i32::from(index),
                        allow: false,
                        decision: false,
                    }
                })
                .collect();
            if !list.is_empty() {
                connections.insert(k as i32, list);
            }
        }
        network.insert(
            id,
            Segment {
                nodes,
                connections,
                availability: header.to_vec(),
                flags: read_u32(header, 0x70).unwrap(),
            },
        );
        at = end;
    }
    let endpoints = raw_connections
        .iter()
        .map(|(_, [_, point_b, _, route_b])| [*route_b, *point_b])
        .collect();
    // Only those with both ends on a loaded node can be taken, and only by a
    // race coordinate: free roam's file has none, and its 3,289 were walked
    // every frame by the player's tracker (ours, item 62).
    let mut stacks: Vec<Stack> = chunks
        .get(&CONNECTIONS)
        .map(|payload| {
            payload
                .get(4..)
                .unwrap_or(&[])
                .chunks_exact(0x20)
                .map(|r| {
                    let s = |at: usize| read_u16(r, at).unwrap() as i16;
                    Stack {
                        coord: f32::from_bits(read_u32(r, 0).unwrap()),
                        first: [s(0x18), s(0x1C)],
                        second: [s(0x1A), s(0x1E)],
                    }
                })
                .filter(|stack| {
                    [stack.first, stack.second]
                        .iter()
                        .all(|end| Stack::end(&network, *end).is_some())
                })
                .collect()
        })
        .unwrap_or_default();
    if stacks.iter().all(|stack| stack.coord == 0.0) {
        stacks = Vec::new();
    }
    Ok(RouteFile {
        roads: crate::ai_chase::Roads::new(&network),
        extents: network.iter().map(|(id, s)| Extent::new(*id, s)).collect(),
        network,
        intersections,
        endpoints,
        stacks,
        links: raw_connections,
    })
}

/// What a racer's goal reads of the race (`0x413CC0`).
#[derive(Clone, Debug, PartialEq)]
pub struct GoalContext {
    pub descriptor_type: i32,
    /// The track's start gate (`shortE4`), -1 for none.
    pub track_gate: f32,
    pub race_ticks: i64,
    /// `0x5EEFF0`: still in the race's start.
    pub start_gate: bool,
    /// `0x4018F0` on `0x89E7A0`: the drag flag (`0x413D98`), under which a
    /// type-4 connection is decided by the request's lane (`0x40DA10`).
    pub setup_mode: bool,
    pub lane: i32,
    /// The controller's skill, 0 to 9 (`K.virtual78`).
    pub skill: i32,
}

/// The road goal's connection policy (goal 1, `0x785370`'s callbacks): the
/// override takes type 2 (`0x40DDE0`); the decision is the cache's
/// (`0x41CFA0`), the goal (`0x413CC0`) asked on a miss and cached unless its
/// type is 2, 5, 7, 9 or 10 (`0x41BD20`).
pub struct RoadPolicy<'a> {
    pub network: &'a Network,
    /// A pace's or a chase's goal (types 9 and 5, `0x41BDA0`): only the
    /// through road (type 2) taken, and every type but 2, 5, 7 and 10
    /// cached (`0x41BDD0`; the road goal's `0x41BD20` also skips 9).
    pub through_only: bool,
    pub context: GoalContext,
    /// An outrun's leader (goal 6): the distance across the ground to the
    /// race's second car (`*0x890118 + 0xBD4`), for `0x413F50`'s odds
    /// ([`lead_takes`]).
    pub lead: Option<f32>,
    /// GLOBALB.BUN's AI tuning, by skill (`+0x524`).
    pub thresholds: &'a [Thresholds],
    /// The race's draw state (`race+0xF8`).
    pub seed: &'a mut u32,
    pub words: &'a mut [u32; 16],
    pub overflow: &'a mut u32,
}

impl ConnectionPolicy for RoadPolicy<'_> {
    fn allows(&mut self, connection: &Connection) -> bool {
        connection.flags & 15 == 2
    }

    fn decides(&mut self, connection: &Connection, direction: u8, mode: u8) -> bool {
        let typ = connection.flags & 15;
        let segment_flags = self
            .network
            .get(&connection.segment)
            .map_or(0, |segment| segment.flags);
        let input = GoalInput {
            flags: connection.flags,
            descriptor_type: self.context.descriptor_type,
            segment_flags,
            track_gate: self.context.track_gate,
            race_ticks: self.context.race_ticks,
            start_gate: self.context.start_gate,
            setup_mode: self.context.setup_mode,
            lane: self.context.lane,
        };
        let through_only = self.through_only;
        let lead = self.lead;
        let destination_flags = segment_flags;
        let skill = self.context.skill.clamp(0, 9) as usize;
        let row = self.thresholds[skill.min(self.thresholds.len() - 1)];
        let availability = self
            .network
            .get(&connection.segment)
            .map(|segment| segment.availability.clone())
            .unwrap_or_default();
        let seed = &mut *self.seed;
        let result = cached(
            connection.flags,
            connection.id as u32,
            direction,
            mode,
            self.words,
            || {
                if through_only {
                    return u8::from(typ == 2);
                }
                if let Some(distance) = lead {
                    let (next, draw) = crate::native_math::scaled(*seed, 1.0);
                    *seed = next;
                    return u8::from(lead_takes(
                        connection.flags,
                        destination_flags,
                        distance,
                        draw as f32,
                    ));
                }
                let mut padded = availability;
                padded.resize(0x90, 0);
                let (value, _, state) = goal(&input, &row, &padded, *seed, None);
                if let Some(state) = state {
                    *seed = state;
                }
                u8::from(value)
            },
            if through_only {
                !matches!(typ, 2 | 5 | 7 | 10)
            } else {
                !matches!(typ, 2 | 5 | 7 | 9 | 10)
            },
            0,
            *self.overflow,
            false,
            -1,
        );
        *self.overflow = result.overflow_counter;
        result.value != 0
    }
}

/// Goal 3's connection policy (the player's drag, vtable `0x784830`): the
/// override takes types 2 and 8 (`+0x2C` `0x40CAE0`, `0x5DCBE0(2)`); the
/// decision is the cache's (`0x41CFA0`), [`human_takes`] on a miss, and
/// never caches types 2, 4, 5, 7, 9 or 10 (`+0x30` `0x41BCB0`), so a
/// type-4 fork is decided afresh by the request's lane on every refresh.
pub struct HumanPolicy<'a> {
    pub network: &'a Network,
    pub lane: i32,
    pub words: &'a mut [u32; 16],
    pub overflow: &'a mut u32,
}

impl ConnectionPolicy for HumanPolicy<'_> {
    fn allows(&mut self, connection: &Connection) -> bool {
        matches!(connection.flags & 15, 2 | 8)
    }

    fn decides(&mut self, connection: &Connection, direction: u8, mode: u8) -> bool {
        let typ = connection.flags & 15;
        let mut padded = self
            .network
            .get(&connection.segment)
            .map(|segment| segment.availability.clone())
            .unwrap_or_default();
        padded.resize(0x90, 0);
        let (flags, lane) = (connection.flags, self.lane);
        let result = cached(
            flags,
            connection.id as u32,
            direction,
            mode,
            self.words,
            || u8::from(crate::ai_collection::human_takes(flags, lane, &padded)),
            !matches!(typ, 2 | 4 | 5 | 7 | 9 | 10),
            0,
            *self.overflow,
            false,
            -1,
        );
        *self.overflow = result.overflow_counter;
        result.value != 0
    }
}

/// `0x412500`'s permission on `route`'s collection element `element` for
/// a car of controller `kind` (3 a racer, with the AI's lead; 2 the
/// player): the element's lanes (`0x40AE90`), the lanes' ends
/// (`LaneProgress`, the centre line's to lane 0, lanes 2 to 5's to theirs),
/// the collection's end and, in a drag, the raced track's rows at
/// `position` (`0x40B110`).
#[allow(clippy::too_many_arguments)]
pub fn route_permit(
    route: &Route,
    network: &Network,
    element: Option<usize>,
    kind: i32,
    drag: bool,
    track: i32,
    backward: bool,
    position: f64,
) -> crate::ai_actions::LanePermit<'static> {
    use crate::ai_actions as act;
    let elements = &route.collection.elements;
    let allowed = element
        .and_then(|i| elements.get(i))
        .and_then(|e| Some((e, network.get(&e.segment)?)))
        .map_or([false; 10], |(e, segment)| {
            std::array::from_fn(|lane| {
                act::lane_available(lane as i32, e.reverse, &|at| segment.available(at))
            })
        });
    let (ends, end) = lane_ends(route);
    act::LanePermit {
        allowed,
        drag,
        ends,
        end,
        kind,
        rows: if drag { act::drag_rows(track) } else { &[] },
        position,
        direction: i32::from(backward),
        ai: kind == 3,
    }
}

/// The collection's lane ends by lane (`LaneProgress`: the centre line's
/// to lane 0, lanes 2 to 5's to theirs, every other 99999) and its end,
/// the last element's coordinate.
pub fn lane_ends(route: &Route) -> ([f64; 10], f64) {
    let mut ends = [99999.0; 10];
    let progress = &route.progress.ends;
    ends[0] = c(progress[0]);
    for k in 1..=4 {
        ends[k + 1] = c(progress[k]);
    }
    let end = route.collection.elements.last().map_or(0.0, |e| c(e.coord));
    (ends, end)
}

/// What the player's drag controller's route context reads of the world.
pub struct HumanWorld<'a> {
    pub network: &'a Network,
    pub order: &'a [i32],
    pub intersections: &'a [[i16; 2]],
    /// Each connection's raw second end (`RouteFile::endpoints`).
    pub endpoints: &'a [[i16; 2]],
    pub tuning: &'a CollectionTuning,
    pub modes: RaceModes,
    /// An active race route (`0x88F2BE`; a drag builds one, `0x57A6CB`).
    pub race_route: bool,
    pub racing: bool,
}

/// The race as the player's lane permission reads it: the raced track,
/// its direction and the car's race coordinate (car+0x8FC).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HumanRace {
    pub track: i32,
    pub backward: bool,
    pub coordinate: f32,
}

/// The player's drag controller's route context (`0x428720` with K =
/// `0x4299C0`, kind 2, descriptor 1), run every frame (`0x42DF10` into
/// `0x42C0C0`'s full path): its collection on the race's file, goal 3's
/// connection policy and the lane shift. Ours: the draw state is the
/// car's own, where the original's is the race's (race+0xF8).
#[derive(Clone, Debug)]
pub struct HumanRoute {
    pub route: Route,
    words: [u32; 16],
    overflow: u32,
    seed: u32,
}

impl HumanRoute {
    pub fn new(seed: u32) -> HumanRoute {
        HumanRoute {
            route: Route {
                forward: true,
                ..Route::default()
            },
            words: [0; 16],
            overflow: 0,
            seed,
        }
    }

    /// One full planning's route context for the player (`0x42AF45`'s
    /// cleanup, then `0x428720`): kept on its collection or node, else a
    /// human's node search (`0x413590`, mask `0x400`, mode 2 in a drag)
    /// and the race route's direction; the collection refreshed under goal
    /// 3's policy; the lane shift (kind 2, descriptor 1, the nearest at the
    /// node with none permitted). Whether the context stands, and the lane
    /// shifted to.
    pub fn build(
        &mut self,
        world: &HumanWorld,
        car: &PlanCar,
        search: &SearchCar,
        lane: i32,
        race: HumanRace,
    ) -> (bool, Option<i32>) {
        let network = world.network;
        // `0x41D0E0` on the last collection: goal 3 caches nothing on a
        // drag strip, so this keeps only the original's shape.
        let elements = &self.route.collection.elements;
        let present: Vec<u32> = self
            .words
            .iter()
            .filter(|w| *w & 1 != 0 && *w & 4 == 0)
            .map(|w| (w >> 4) & 0x1FFF)
            .filter(|&id| {
                world
                    .endpoints
                    .get(id as usize)
                    .is_some_and(|&[route, node]| {
                        route >= 0
                            && elements.iter().any(|e| {
                                e.segment == i32::from(route) && e.index == i32::from(node)
                            })
                    })
            })
            .collect();
        crate::ai_collection::cache_cleanup(&mut self.words, &present);
        let selected = if self.route.collection.elements.is_empty() {
            None
        } else {
            still_on(&mut self.route, car, lane)
        };
        let kept = selected.is_some()
            || (self.route.collection.elements.is_empty()
                && self.route.node.is_some_and(|node| {
                    on_node(
                        network,
                        node,
                        [car.position[0], car.position[1]],
                        car.half_width,
                    )
                }));
        if !kept {
            let old = self.route.node.map(|node| (node, self.route.forward));
            reset_collection(&mut self.route.collection);
            self.route.path.clear();
            let mode = if world.modes.drag { 2 } else { 1 };
            let found = acquire(
                network,
                world.order,
                search,
                mode,
                true,
                search_mask(true, None),
                self.route.forward,
            );
            self.route.node = found;
            if let Some(node) = found {
                if let Some(forward) =
                    reacquired_direction(network, old, node, search, world.race_route, world.racing)
                {
                    self.route.forward = forward;
                }
            }
        }
        let Some(node) = self.route.node else {
            return (false, None);
        };
        let input = RefreshInput {
            network,
            intersections: world.intersections,
            car: car.position,
            lane,
            selected,
            node,
            reverse: !self.route.forward,
            distance: reach(car.speed),
            modes: world.modes,
            keep_behind: false,
            decay_override: false,
            tuning: world.tuning,
        };
        let mut policy = HumanPolicy {
            network,
            lane,
            words: &mut self.words,
            overflow: &mut self.overflow,
        };
        refresh_collection(&mut self.route, &input, &mut policy);
        let mut shifted = None;
        if let Ok(active) = usize::try_from(self.route.collection.ad) {
            let permit = route_permit(
                &self.route,
                network,
                Some(active),
                2,
                world.modes.drag,
                race.track,
                race.backward,
                f64::from(race.coordinate),
            );
            let nearest =
                crate::ai_racer::drag_lane(network, node, self.route.forward, car.position);
            let seed = &mut self.seed;
            let mut draw = || {
                let (state, value) = crate::ai_collection::random(*seed, 1.0);
                *seed = state;
                value
            };
            shifted = crate::ai_actions::lane_shift(lane, &permit, &mut draw, 1, &|| nearest);
        }
        let stands = self.route.collection.elements.last().is_some_and(|last| {
            own_row(&self.route.collection, car).is_some_and(|row| row.coord <= last.coord)
        });
        (stands, shifted)
    }
}

/// `0x413F50`, an outrun's leader's choice at a connection (goal 6's
/// slot 10): the through road (type 2) taken; types 5, 7 and 10, a
/// destination flagged `+0x70` bit 10 and a connection's bit 20 refused;
/// any other taken when the draw (`0x5EA500(1)`) is under 0.75 while the
/// race's second car is within 150 m across the ground (`0x78354C`,
/// `0x783554`), else 0.1 (`0x783550`), a type 4 with bit 26 at 0.5, or
/// 0.333 with bit 27 too. So the leader turns off to shake its chaser.
pub fn lead_takes(flags: u32, destination_flags: u32, distance: f32, draw: f32) -> bool {
    let typ = flags & 15;
    if typ == 2 {
        return true;
    }
    if typ == 5 || typ == 10 || destination_flags >> 10 & 1 != 0 || typ == 7 || flags >> 20 & 1 != 0
    {
        return false;
    }
    let mut odds = if distance >= 150.0 { 0.1f32 } else { 0.75 };
    if flags >> 26 & 1 != 0 && typ == 4 {
        odds = if flags >> 27 & 1 == 0 { 0.5 } else { 0.333 };
    }
    draw < odds
}

/// The planned path's point: where it is and the element it came from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathMeta {
    pub segment: i32,
    pub index: i32,
    pub lane: i32,
}

/// The driver's planned path (`D+0x10`): up to 20 points, the first point's
/// flag (`+1`), whether it is valid (`+0x1C9`) and the segment the target
/// sampler last chose (`+0x1B4`).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Path {
    pub nodes: Vec<[f32; 3]>,
    pub meta: Vec<PathMeta>,
    pub first_flag: bool,
    pub valid: bool,
    pub cached_index: i32,
}

impl Path {
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.meta.clear();
        self.valid = false;
        self.cached_index = 0;
    }

    /// The first `prefix` points dropped (`0x40F7A0`); none when that is all.
    pub fn discard(&mut self, prefix: usize) {
        if prefix >= self.nodes.len() {
            return;
        }
        self.nodes.drain(..prefix);
        self.meta.drain(..prefix);
        self.cached_index = (self.cached_index - prefix as i32).max(0);
    }

    pub fn total(&self) -> f32 {
        path_total(&self.nodes)
    }
}

/// The car as the planner reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanCar {
    /// `+0x60`.
    pub position: [f32; 3],
    /// `+0x70`.
    pub velocity: [f32; 3],
    /// `+0x90`: the body's forward axis.
    pub body: [f32; 2],
    /// `+0x40C`: the body's heading word.
    pub heading: u16,
    /// `+0x42C`: signed forward speed.
    pub signed_speed: f32,
    /// `+0x430`.
    pub speed: f32,
    /// Half the car's bounds across and along (`0x60C1A0`, the bounds' Y
    /// and X).
    pub half_width: f32,
    pub half_length: f32,
    /// `+0x1C`, the car's race entry (`0x60BEA0`): a race's car, never
    /// traffic. With it a drift's or the alternate mode's planner takes 5 m
    /// of tolerance and meets its lane bounds (`0x420D40`, `0x40FC80`), a
    /// drag's keeps its lane (`0x41D530`).
    pub child: bool,
}

impl PlanCar {
    fn path_car(&self) -> PathCar {
        PathCar {
            position: self.position,
            velocity: [self.velocity[0], self.velocity[1]],
            body: self.body,
            speed: self.speed,
        }
    }
}

/// The race's modes as the planner reads them.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct RaceModes {
    /// `0x89E7D8` / `0x890108`.
    pub drag: bool,
    /// `0x89E7D9` / `0x890104`.
    pub drift: bool,
    /// `0x890114`.
    pub alternate: bool,
    /// The descriptor's type (`+0x14`, `+4`).
    pub descriptor_type: i32,
    /// `0x89E7B0`: the race's type.
    pub race_type: i32,
}

/// A lane request (`0x420D40`'s ECX): the lane, its target offset and the
/// offset's change a metre (999 asks a fresh plan).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Request {
    pub lane: i32,
    pub offset: f32,
    pub slope: f32,
}

impl Request {
    /// The road goal's ordinary request (`0x42B340`): the lane's line, the
    /// target lateral 0, reached at 0.05 m a metre (`0x7E8E64`; the port
    /// asked 0.05 m off the line at no slope until 2026-11-14, so a racer
    /// held whatever lateral it had and ran wide, `tools/research-ai-
    /// behaviour/REPORT.md` fix 1).
    pub fn road() -> Request {
        Request {
            lane: 0,
            offset: 0.0,
            slope: t::DEFAULT_OFFSET,
        }
    }
}

/// The car's own row in the context (`Q+8+48*Q.byte308`): the element it is
/// projected on, its coordinate, half width, and its offset from each
/// lane's line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OwnRow {
    pub index: i32,
    pub coord: f32,
    pub half_width: f32,
    pub lat0: f32,
    pub lanes: [f32; 4],
}

impl OwnRow {
    /// `0x60BFA0`: the row's offset for a lane.
    pub fn offset(&self, lane: i32) -> f32 {
        match lane {
            0 => self.lat0,
            2..=5 => self.lanes[lane as usize - 2],
            _ => 0.0,
        }
    }
}

/// How the refresh is tuned for the car (`0x5D4650`, `0x5D4600`, the car's
/// acceleration curve `0x5B5380`).
#[derive(Clone, Debug, PartialEq)]
pub struct CollectionTuning {
    pub braking: f32,
    pub grip: f32,
    pub acceleration: Curve,
}

/// One racer's route: its collection and the collection's flags, its lanes'
/// summary, its planned path, and the controller's node and direction
/// (`K+0xC`, `K+0x10`).
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub collection: Collection,
    /// `L.AC`: the collection's mode, handed to the node step.
    pub ac: u8,
    /// `L.AF`: a clear asked for.
    pub af: bool,
    pub progress: LaneProgress,
    pub path: Path,
    pub node: Option<(i32, i32)>,
    pub forward: bool,
}

impl Default for Route {
    fn default() -> Route {
        Route {
            collection: Collection {
                elements: Vec::new(),
                ad: -1,
                ae: -1,
                special_coord: 0.0,
                records: Vec::new(),
            },
            ac: 0,
            af: false,
            progress: LaneProgress {
                ends: [99999.0; 5],
                intersection: -1,
                connection9: -1,
                flag21: false,
            },
            path: Path::default(),
            node: None,
            forward: true,
        }
    }
}

/// The locator (`0x4198C0`, `ai_planner::locate`) over the collection's
/// elements on a lane from `start`: each element's point on the lane, its
/// node's height and what remains of it past `query`, worked out only for
/// the elements the walk reads (ours, item 62: no lists built).
pub(crate) fn locate_elements(
    elements: &[Element],
    lane: i32,
    query: [f32; 3],
    flags: u8,
    tolerance: f32,
    start: i32,
) -> Found {
    locate_by(
        elements.len(),
        |i| elements[i].point(elements[i].coord, 0.0, lane),
        |i| elements[i].node.height,
        |k| (c(elements[k].coord) - elements[k].projection([query[0], query[1]])) as f32,
        query,
        flags,
        tolerance,
        start,
        |_| {},
        |_| {},
    )
}

/// `0x411BE0`: the collection reset, its elements and records gone.
pub(crate) fn reset_collection(collection: &mut Collection) {
    clear_collection(collection);
}

fn clear_collection(collection: &mut Collection) {
    collection.elements.clear();
    collection.records.clear();
    collection.ad = -1;
    collection.ae = -1;
}

/// What the collection's refresh reads (`0x428030`'s arguments and the
/// controller's state).
pub struct RefreshInput<'a> {
    pub network: &'a Network,
    pub intersections: &'a [[i16; 2]],
    pub car: [f32; 3],
    /// The current lane (`0x5EC0D0`).
    pub lane: i32,
    /// An element already chosen, or `None` to locate the car.
    pub selected: Option<usize>,
    /// The controller's node and direction.
    pub node: (i32, i32),
    pub reverse: bool,
    /// How far ahead to extend (`max(125, horizon * speed)`).
    pub distance: f32,
    pub modes: RaceModes,
    /// `K.virtual28`: keep elements behind the car.
    pub keep_behind: bool,
    pub decay_override: bool,
    pub tuning: &'a CollectionTuning,
}

/// The collection refreshed (`0x428030`).
pub fn refresh_collection(
    route: &mut Route,
    input: &RefreshInput,
    policy: &mut dyn ConnectionPolicy,
) {
    let lane = input.lane.max(0);
    let collection = &mut route.collection;
    let mut base = 0.0f32;
    if route.af || input.modes.drag {
        clear_collection(collection);
        route.af = false;
    } else {
        let selected = match input.selected {
            Some(index) => Some(index),
            None => {
                let found = locate_elements(
                    &collection.elements,
                    lane,
                    input.car,
                    0,
                    0.0,
                    i8_of(collection.ad) as i32,
                );
                (found.index >= 0).then_some(found.index as usize)
            }
        };
        match selected {
            None => clear_collection(collection),
            Some(index) => {
                collection.ad = index as i64;
                let remove = if input.keep_behind {
                    let n = if matches!(input.modes.race_type, 0 | 7) {
                        10
                    } else {
                        20
                    };
                    index.saturating_sub(n)
                } else {
                    index
                };
                let reverse = collection.elements[index].reverse;
                prune(collection, remove);
                base = collection.elements[index - remove].coord;
                if route.ac == 0 && reverse != input.reverse {
                    clear_collection(collection);
                }
            }
        }
    }
    cleanup(collection);
    let old_count = collection.elements.len();
    let target;
    if old_count == 0 {
        // `0x426810`: one element seeded at the node.
        let (segment, index) = input.node;
        let nodes = &input.network[&segment].nodes;
        let mut e = Element::new(
            nodes[index as usize],
            0.0,
            0.0,
            input.reverse,
            segment,
            index,
            [0.0; 5],
            0,
        );
        e.previous = Some(nodes[(index as usize).saturating_sub(1)]);
        collection.elements.push(e);
        collection.ad = 0;
        target = input.distance;
    } else {
        target = (c(base) + c(input.distance)) as f32;
    }
    let stamp = collection.special_coord;
    let extended = extend(
        collection,
        &ExtendInput {
            network: input.network,
            target,
            drag: input.modes.drag,
            lane,
            mode: route.ac,
            decay_override: input.decay_override,
        },
        stamp,
        policy,
    );
    collection.special_coord = extended.stamp;
    seed_speeds(&mut collection.elements, &input.tuning.acceleration);
    bridge_with(&mut collection.elements, old_count as i64 - 1, |_| {});
    process_corners(
        &mut collection.elements,
        &mut collection.records,
        input.tuning.grip,
        input.tuning.braking,
        &input.tuning.acceleration,
    );
    let facts = RoadFacts {
        network: input.network,
        intersections: input.intersections,
        last: None,
    };
    route.progress = lane_progress(&collection.elements, facts, collection.ad);
    apply_envelope(collection, input.car);
    let count = collection.elements.len() as i64;
    if count == 0 {
        collection.ad = -1;
        collection.ae = -1;
    } else {
        if collection.ad == -1 {
            collection.ad =
                i64::from(locate_elements(&collection.elements, lane, input.car, 0, 0.0, 0).index);
        }
        let ad = (count - 1).min(i8_of(collection.ad).max(0));
        collection.ad = ad;
        collection.ae = ad;
    }
}

/// What `0x418AE0` reads of an element: its segment's centre-line bytes, an
/// active intersection at its node (`0x5D8920`, `0x410BF0`: both crossing
/// routes loaded) and its node's connections' flags. The segment last looked
/// up is kept: a collection has one or two.
struct RoadFacts<'a> {
    network: &'a Network,
    intersections: &'a [[i16; 2]],
    last: Option<(i32, Option<&'a Segment>)>,
}

impl<'a> RoadFacts<'a> {
    fn segment(&mut self, id: i32) -> Option<&'a Segment> {
        match self.last {
            Some((last, segment)) if last == id => segment,
            _ => {
                let segment = self.network.get(&id);
                self.last = Some((id, segment));
                segment
            }
        }
    }
}

impl ProgressFacts for RoadFacts<'_> {
    fn lanes(&mut self, _: usize, e: &Element) -> ([bool; 2], [bool; 10]) {
        let segment = self.segment(e.segment);
        let side = |r: usize| {
            segment.is_some_and(|s| s.available(0x74 + 8 * r) || s.available(0x75 + 8 * r))
        };
        // `0x411CE0`: lanes 2 to 5 by the segment's bytes (`+0x82`), not the
        // node's lane offsets.
        let lanes = std::array::from_fn(|k| segment.is_some_and(|s| s.available(0x82 + k)));
        ([side(0), side(1)], lanes)
    }

    fn intersection(&mut self, _: usize, e: &Element) -> bool {
        let at = ((e.node.flags >> 19) & 63) as usize;
        at != 63
            && self.intersections.get(at).is_some_and(|routes| {
                routes.iter().all(|route| {
                    *route >= 0
                        && self
                            .network
                            .get(&i32::from(*route))
                            .is_some_and(|s| s.flags & (1 << 6) != 0)
                })
            })
    }

    fn connections(&mut self, _: usize, e: &Element, each: &mut dyn FnMut(u32)) {
        if let Some(list) = self
            .segment(e.segment)
            .and_then(|s| s.connections.get(&e.index))
        {
            list.iter().for_each(|c| each(c.flags));
        }
    }
}

/// The envelope written into the elements (`0x41FD50`): the car located on
/// the centre line, the collection's turn from there (`0x419E10`).
fn apply_envelope(collection: &mut Collection, car: [f32; 3]) {
    let elements = &mut collection.elements;
    if elements.is_empty() {
        return;
    }
    let found = locate_elements(elements, 0, car, 0, 0.0, 0);
    let start = found.index.max(0) as usize;
    let (value, _) = turn(
        elements.len(),
        |i| c(elements[i].coord),
        |i| elements[i].lane_point(0),
        start,
        -1.0,
    );
    envelope(elements, value);
}

/// An element's lateral step length (`virtual18`, `0x40B050`): back to its
/// predecessor, or for the first its node's length past its own along.
pub(crate) fn step_length(elements: &[Element], k: usize) -> f64 {
    if k > 0 {
        c(elements[k].coord) - c(elements[k - 1].coord)
    } else {
        elements[k].length() + c(elements[k].along)
    }
}

/// The element a path point came from (`0x411C80`).
fn element_of(elements: &[Element], meta: &PathMeta) -> Option<usize> {
    elements
        .iter()
        .position(|e| e.segment == meta.segment && e.index == meta.index)
}

/// The path's planned offset and route coordinate at its cached segment
/// (`0x419C60`, `0x419CC0`).
pub fn planned(path: &Path, elements: &[Element], lane: i32) -> (f64, f64) {
    let index = path.cached_index;
    if !(0..path.nodes.len() as i32).contains(&index) {
        return (0.0, 0.0);
    }
    let point = path.nodes[index as usize];
    match element_of(elements, &path.meta[index as usize]) {
        Some(k) => {
            let e = &elements[k];
            (
                e.offset([c(point[0]), c(point[1])], lane),
                e.projection([point[0], point[1]]),
            )
        }
        None => (0.0, 0.0),
    }
}

/// Whether the path is planned afresh (`0x41BFE0`).
#[allow(clippy::too_many_arguments)]
pub fn needs_refresh(
    path: &Path,
    elements: &[Element],
    row: &OwnRow,
    request: &Request,
    modes: &RaceModes,
    forced: bool,
) -> bool {
    let (offset, coord) = planned(path, elements, request.lane);
    let difference = (c(row.offset(request.lane)) - offset).abs();
    let available = coord - c(row.coord);
    let threshold = c(if modes.descriptor_type == 3 {
        t::REFRESH_TYPE3
    } else if modes.drift {
        t::REFRESH_DRIFT
    } else if modes.drag {
        t::REFRESH_DRAG
    } else {
        t::REFRESH_NORMAL
    });
    (difference > threshold && available < difference)
        || (c(request.slope) - c(t::UNSET_999)).abs() <= c(t::EPSILON)
        || path.nodes.is_empty()
        || forced
}

/// The path kept to what lies ahead (`0x41D160`): the points behind the
/// car's velocity dropped, then those past `distance` from its segment on.
pub fn retain(path: &mut Path, car: &PlanCar, distance: f32) {
    if path.nodes.is_empty() || c(distance).abs() <= c(t::EPSILON) || distance <= 0.0 || !path.valid
    {
        path.nodes.clear();
        path.meta.clear();
        path.valid = false;
        path.first_flag = false;
        return;
    }
    let behind = |node: &[f32; 3]| {
        (c(node[0]) - c(car.position[0])) * c(car.velocity[0])
            + (c(node[1]) - c(car.position[1])) * c(car.velocity[1])
            <= 0.0
    };
    let prefix = path.nodes.iter().take_while(|node| behind(node)).count();
    if prefix == path.nodes.len() {
        path.nodes.clear();
        path.meta.clear();
        path.first_flag = false;
        return;
    }
    path.discard(prefix);
    let velocity = [car.velocity[0], car.velocity[1]];
    let mut index = segment(&path.nodes, car.position, velocity, car.signed_speed);
    let n = path.nodes.len();
    let mut accumulated = (c(path.nodes[index][0]) - c(car.position[0]))
        .hypot(c(path.nodes[index][1]) - c(car.position[1]));
    while accumulated < c(distance) && index < n {
        index += 1;
        if index == n {
            break;
        }
        accumulated += (c(path.nodes[index][0]) - c(path.nodes[index - 1][0]))
            .hypot(c(path.nodes[index][1]) - c(path.nodes[index - 1][1]));
    }
    let keep = (index + 1).min(n);
    path.nodes.truncate(keep);
    path.meta.truncate(keep);
    path.first_flag = false;
}

/// The path extended from the collection for a request (`0x41D530`).
#[allow(clippy::too_many_arguments)]
pub fn extend_path(
    path: &mut Path,
    collection: &Collection,
    network: &Network,
    row: &OwnRow,
    request: &Request,
    tolerance: f32,
    car: &PlanCar,
    modes: &RaceModes,
) {
    if let Some(from) = extension_start(path, &collection.elements, row, request.lane) {
        let margin = (c(row.half_width) + c(tolerance)) as f32;
        extend_on(path, collection, network, from, request, margin, car, modes);
    }
}

/// Where a path goes on from: the next element and the last point's offset
/// from the lane's line there; `None` where it cannot.
fn extension_start(
    path: &Path,
    elements: &[Element],
    row: &OwnRow,
    lane: i32,
) -> Option<(usize, f32)> {
    if elements.is_empty() || path.nodes.len() >= PATH_CAPACITY {
        return None;
    }
    let Some(&last) = path.nodes.last() else {
        let next = ((row.index + 1) as usize).min(elements.len() - 1);
        return Some((next, row.offset(lane)));
    };
    let found = locate_elements(elements, lane, last, 1, t::NEXT_TOLERANCE, 0);
    if found.index < 0 {
        return None;
    }
    let previous = locate_elements(elements, lane, last, 0, 0.0, (found.index - 1).max(0));
    let previous = &elements[previous.index.max(0) as usize];
    let old = previous.offset([c(last[0]), c(last[1])], lane) as f32;
    Some((found.index as usize, old))
}

/// [`extend_path`] from its start on.
#[allow(clippy::too_many_arguments)]
fn extend_on(
    path: &mut Path,
    collection: &Collection,
    network: &Network,
    (next, mut old): (usize, f32),
    request: &Request,
    margin: f32,
    car: &PlanCar,
    modes: &RaceModes,
) {
    let elements = &collection.elements;
    let mut lane = request.lane;
    let drag_child = modes.drag && car.child;
    let special = !modes.drag && (modes.alternate || modes.drift) && car.child;
    let mut slope = request.slope;
    let path_car = car.path_car();
    for k in next..elements.len() {
        // A full path takes no more (ours, item 62: the original steps the
        // lane on to the collection's end for nothing).
        if path.nodes.len() >= PATH_CAPACITY {
            break;
        }
        let e = &elements[k];
        // Lanes 2 to 5 alone fall back.
        if !drag_child && (2..=5).contains(&lane) {
            if let Some(segment) = network.get(&e.segment) {
                let mut availability = [false; 10];
                for (m, open) in availability.iter_mut().enumerate() {
                    *open = segment.available(0x82 + m);
                }
                let (chosen, _) = lane_fallback(lane, &availability, e.reverse, false, old, 0.0);
                if chosen != lane {
                    // The last point's offset from the new lane's line keeps
                    // the path continuous across the change.
                    if let Some(last) = path.nodes.last() {
                        old = (c(old) + e.offset([c(last[0]), c(last[1])], chosen)) as f32;
                    }
                    lane = chosen;
                }
            }
        }
        let slot = |lane: i32| match lane {
            0 => Some(0),
            2..=5 => Some(lane as usize - 1),
            _ => None,
        };
        let (lower, upper) = slot(lane).map_or((0.0, 0.0), |s| (e.bounds[s][0], e.bounds[s][1]));
        let step = lane_step(
            old,
            request.offset,
            slope,
            step_length(elements, k),
            lower,
            upper,
            margin,
            special,
        );
        let new = step.offset;
        slope = step.slope;
        old = new;
        let point = e.point(e.coord, new, lane);
        if path_append(
            &mut path.nodes,
            point,
            Some(&path_car),
            true,
            &mut path.first_flag,
        ) {
            path.meta.push(PathMeta {
                segment: e.segment,
                index: e.index,
                lane,
            });
        }
    }
}

/// [`plan`]'s path kept and trimmed, or cleared, before it is extended; the
/// tolerance it is extended with.
#[allow(clippy::too_many_arguments)]
fn trim(
    path: &mut Path,
    elements: &[Element],
    row: &OwnRow,
    request: &Request,
    car: &PlanCar,
    modes: &RaceModes,
    driver_active: bool,
    forced: bool,
) -> f32 {
    let mut tolerance = if (c(request.slope) - c(t::UNSET_999)).abs() <= c(t::EPSILON) {
        0.0
    } else {
        t::PLAN_TOLERANCE
    };
    if !modes.drag && (modes.alternate || modes.drift) && car.child {
        tolerance = 5.0;
    }
    if needs_refresh(path, elements, row, request, modes, forced) {
        path.clear();
    } else if driver_active {
        let velocity = [car.velocity[0], car.velocity[1]];
        let index = if path.nodes.is_empty() {
            0
        } else {
            segment(&path.nodes, car.position, velocity, car.signed_speed)
        };
        path.cached_index = index as i32;
        path.discard(index);
        let distance = if modes.drag {
            (c(t::RETAIN_DRAG) * c(car.speed)) as f32
        } else {
            let scaled = c(t::RETAIN_SCALE) * c(car.speed);
            if scaled <= c(t::RETAIN_MIN) {
                t::RETAIN_MIN
            } else {
                scaled as f32
            }
        };
        retain(path, car, distance);
    } else {
        path.clear();
    }
    tolerance
}

/// The path planned for a request (`0x420D40`): kept and trimmed to
/// `max(0.5 v, 30)` m (a drag's `0.25 v`), or cleared when the lane has
/// moved, then extended. `driver_active` is the driver's `+0x1D9`.
#[allow(clippy::too_many_arguments)]
pub fn plan(
    route: &mut Route,
    network: &Network,
    row: &OwnRow,
    request: &Request,
    car: &PlanCar,
    modes: &RaceModes,
    driver_active: bool,
    forced: bool,
) {
    let Route {
        collection, path, ..
    } = route;
    let tolerance = trim(
        path,
        &collection.elements,
        row,
        request,
        car,
        modes,
        driver_active,
        forced,
    );
    extend_path(
        path, collection, network, row, request, tolerance, car, modes,
    );
    path.valid = true;
}

/// `0x43C390`: the paired sine and cosine of an angle word, their higher
/// powers stored as `f32`s.
pub fn sine_cosine(angle: u16) -> (f32, f32) {
    use crate::ai_driver_tables as d;
    let mut x = f64::from(angle) * c(d::WORD_TO_RADIANS);
    let mut sign = 1.0;
    if x >= c(d::SINE_WRAP) {
        x -= c(d::SINE_WRAP_STEP);
    } else if x >= c(d::HALF_PI) {
        x -= c(d::SINE_HALF_STEP);
        sign = -1.0;
    }
    let x2 = x * x;
    let x3 = x2 * x;
    let q4 = f32w(x2 * x2);
    let x5 = x3 * x2;
    let q6 = f32w(q4 * x2);
    let x7 = x5 * x2;
    let q8 = f32w(q6 * x2);
    let sine = (((x - x3 * c(d::SINE_C3)) + x5 * c(d::SINE_C5)) - x7 * c(d::SINE_C7)
        + x7 * x2 * c(d::SINE_C9))
        * sign;
    let cosine = ((((1.0 - c(t::COS_C2) * x2) + q4 * c(t::COS_C4)) - q6 * c(t::COS_C6))
        + q8 * c(t::COS_C8)
        - q8 * x2 * c(t::COS_C10))
        * sign;
    (sine as f32, cosine as f32)
}

/// The driver's target point (`0x415F80`): the look-ahead by mover, along
/// the path; an empty path's at least 5 m along the body's heading under
/// 5 m/s (`0x403AF0`), else along the velocity (`0x403BA0`).
pub fn target(
    path: &mut Path,
    car: &PlanCar,
    mover: u8,
    controller: u8,
    level: f32,
    race_elapsed: f32,
) -> Sample {
    let length = lookahead(mover, controller, car.signed_speed, level);
    if path.nodes.is_empty() {
        let reach = c(if t::TARGET_MIN > length {
            t::TARGET_MIN
        } else {
            length
        });
        let p = car.position;
        let point = if car.signed_speed < t::TARGET_MIN {
            let (sine, cosine) = sine_cosine(car.heading);
            [
                (c(p[0]) + c(cosine) * reach) as f32,
                (c(p[1]) + c(sine) * reach) as f32,
                p[2],
            ]
        } else {
            let v = [c(car.velocity[0]), c(car.velocity[1]), c(car.velocity[2])];
            let d = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            let scaled = if d != 0.0 {
                [
                    f32w(v[0] * reach / d),
                    f32w(v[1] * reach / d),
                    f32w(v[2] * reach / d),
                ]
            } else {
                [reach, 0.0, 0.0]
            };
            [
                (c(p[0]) + scaled[0]) as f32,
                (c(p[1]) + scaled[1]) as f32,
                (c(p[2]) + scaled[2]) as f32,
            ]
        };
        return Sample {
            point,
            index: -1,
            lengths: Vec::new(),
            fraction: None,
        };
    }
    let velocity = [car.velocity[0], car.velocity[1]];
    if path.nodes.len() >= 2 {
        path.cached_index = segment(&path.nodes, car.position, velocity, car.signed_speed) as i32;
    }
    sample(
        &path.nodes,
        car.position,
        velocity,
        car.signed_speed,
        length,
        race_elapsed,
    )
}

/// The car's own row: its projection on the collection (`0x419BC0`,
/// `0x419C10`) as `0x6148E0` stores it for the active car.
pub fn own_row(collection: &Collection, car: &PlanCar) -> Option<OwnRow> {
    let elements = &collection.elements;
    if elements.is_empty() {
        return None;
    }
    let found = locate_elements(elements, 0, car.position, 0, 0.0, 0);
    if found.index < 0 {
        return None;
    }
    let e = &elements[found.index as usize];
    let xy = [c(car.position[0]), c(car.position[1])];
    let mut lanes = [0.0f32; 4];
    for (slot, lane) in (2..=5).enumerate() {
        lanes[slot] = e.offset(xy, lane) as f32;
    }
    // `0x6148E0`'s extent: the bounds' halves blended by the squared cosine
    // of the heading against the body's word, the car's own here.
    let bounds = Bounds::Box {
        center: [0.0; 3],
        extent: [car.half_length, car.half_width, 0.0],
    };
    let width = extent(
        Some(&bounds),
        i64::from(heading16(car.body[0], car.body[1])),
        i64::from(car.heading),
    )[0];
    Some(OwnRow {
        index: found.index,
        coord: e.projection([car.position[0], car.position[1]]) as f32,
        half_width: width,
        lat0: e.offset(xy, 0) as f32,
        lanes,
    })
}

/// A point projected on the collection (`0x419B20`, `0x419BC0` for the car,
/// `0x419C10` for another object): the locator's element (`0x4198C0` on the
/// lane's points), the coordinate along it (`0x40AE30`) and the lateral
/// from the lane's line (`0x4123C0`), each stored `f32`. `None` on an empty
/// collection or no element (the original's `-1` and zeros).
pub fn project(collection: &Collection, p: [f32; 3], lane: i32) -> Option<(usize, f32, f32)> {
    let elements = &collection.elements;
    if elements.is_empty() {
        return None;
    }
    let found = locate_elements(elements, lane, p, 0, 0.0, 0);
    let index = usize::try_from(found.index).ok()?;
    let e = &elements[index];
    Some((
        index,
        e.projection([p[0], p[1]]) as f32,
        e.offset([c(p[0]), c(p[1])], lane) as f32,
    ))
}

/// `0x420D40` into a path of the action's own (`action+0x20`): the
/// planner starts from the driver's path (`D+0x10`, `0x401D40`) and the
/// result is the action's, which the controller binds to the driver after
/// (`0x420810`, `0x405910`). Returns the planned path; the driver's is left
/// as it was.
#[allow(clippy::too_many_arguments)]
pub fn plan_copy(
    route: &mut Route,
    network: &Network,
    row: &OwnRow,
    request: &Request,
    car: &PlanCar,
    modes: &RaceModes,
    driver_active: bool,
    forced: bool,
) -> Path {
    let driver = route.path.clone();
    plan(
        route,
        network,
        row,
        request,
        car,
        modes,
        driver_active,
        forced,
    );
    std::mem::replace(&mut route.path, driver)
}

/// Requests of one lane planned one after another from the same car and
/// route, by their offsets and slopes alone (the avoid search's trials,
/// `0x428FD0`, up to some fifty in a step). The original plans each whole
/// ([`plan_copy`]); what they share, the path kept and where it goes on
/// from, is found once here (ours, item 62).
pub struct Trials<'a> {
    collection: &'a Collection,
    network: &'a Network,
    car: &'a PlanCar,
    modes: &'a RaceModes,
    kept: Path,
    from: Option<(usize, f32)>,
    margin: f32,
}

impl<'a> Trials<'a> {
    pub fn new(
        route: &'a Route,
        network: &'a Network,
        row: &OwnRow,
        lane: i32,
        car: &'a PlanCar,
        modes: &'a RaceModes,
    ) -> Self {
        let elements = &route.collection.elements;
        let mut kept = route.path.clone();
        let request = Request {
            lane,
            offset: 0.0,
            slope: 0.0,
        };
        let tolerance = trim(&mut kept, elements, row, &request, car, modes, true, false);
        let from = extension_start(&kept, elements, row, lane);
        Self {
            collection: &route.collection,
            network,
            car,
            modes,
            kept,
            from,
            margin: (c(row.half_width) + c(tolerance)) as f32,
        }
    }

    /// `request`, of the trials' lane and any slope but the unset one,
    /// planned into `path`.
    pub fn plan(&self, request: &Request, path: &mut Path) {
        path.nodes.clone_from(&self.kept.nodes);
        path.meta.clone_from(&self.kept.meta);
        path.first_flag = self.kept.first_flag;
        path.cached_index = self.kept.cached_index;
        if let Some(from) = self.from {
            extend_on(
                path,
                self.collection,
                self.network,
                from,
                request,
                self.margin,
                self.car,
                self.modes,
            );
        }
        path.valid = true;
    }
}

/// The lateral the car lies outside a lane's raw bounds (`0x40ADA0`).
pub fn clearance(e: &Element, lateral: f32, lane: i32) -> f64 {
    let [lower, upper] = e.raw_bounds(lane);
    if lateral > 0.0 {
        c(lateral) - upper
    } else {
        lower - c(lateral)
    }
}

/// The reach the collection is extended to (`0x428A04`): the racer's
/// horizon times its speed, at least the context's radius.
pub fn reach(speed: f32) -> f32 {
    let horizon = c(t::RACER_HORIZON)
        .max(c(t::HORIZON_MIN))
        .max(c(t::HORIZON_FLOOR));
    let scaled = horizon * c(speed);
    if scaled <= c(t::CONTEXT_RADIUS) {
        t::CONTEXT_RADIUS
    } else {
        scaled as f32
    }
}

/// Whether the car still lies on its collection (`0x428720`): its
/// coordinate on the element found by `0x40AB10` from 50 m behind the first
/// element to the last, and its lateral outside the lane's bounds by at
/// most twice its half width. The element's node and direction become the
/// controller's.
pub fn still_on(route: &mut Route, car: &PlanCar, lane: i32) -> Option<usize> {
    still_on_by(route, car, lane, false)
}

/// [`still_on`] for a controller whose `virtual8C` answers (`0x428836`):
/// a car outside the lane's bounds by more than twice its half width is
/// kept when `aside` is true. The racer and drag controllers answer with
/// `0x404800` (false), traffic (`0x785428+0x8C`) with `0x570A60` (true): a
/// traffic car leaves its collection only by its coordinate.
pub fn still_on_by(route: &mut Route, car: &PlanCar, lane: i32, aside: bool) -> Option<usize> {
    let elements = &route.collection.elements;
    if elements.is_empty() {
        return None;
    }
    let geometry_lane = if lane == -1 { 0 } else { lane };
    let found = locate_elements(elements, geometry_lane, car.position, 0, 0.0, 0);
    if found.index < 0 {
        return None;
    }
    let e = &elements[found.index as usize];
    let coord = e.projection([car.position[0], car.position[1]]);
    let lateral = e.offset([c(car.position[0]), c(car.position[1])], geometry_lane) as f32;
    // `0x40AB10`: the element nearest by coordinate.
    let mut best: Option<(usize, f32)> = None;
    for (k, e) in elements.iter().enumerate() {
        let d = f32w((c(e.coord) - coord).abs()) as f32;
        if best.is_none_or(|(_, b)| d < b) {
            best = Some((k, d));
        }
    }
    let (k, _) = best?;
    let first = c(elements[0].coord) - c(t::BEHIND_MARGIN);
    let last = c(elements[elements.len() - 1].coord);
    if coord < first || coord > last {
        return None;
    }
    let width = f32w(c(car.half_width) + c(car.half_width));
    if !aside && clearance(&elements[k], lateral, geometry_lane) > width {
        return None;
    }
    let e = &elements[k];
    route.node = Some((e.segment, e.index));
    route.forward = !e.reverse;
    Some(k)
}

/// The road's lanes, by the network's availability at an element's
/// segment: which logical lanes run its way.
pub fn lanes_open(network: &Network, e: &Element) -> Vec<i32> {
    let Some(segment) = network.get(&e.segment) else {
        return Vec::new();
    };
    LANES
        .iter()
        .copied()
        .filter(|lane| *lane != 0 && segment.available(0x82 + mapped(e.reverse, *lane) as usize))
        .collect()
}

/// The node search's admissions (`0x5E2E40`'s mask): a node more than 0.1 m
/// ahead of the point along its direction, one less, and a node whose flags
/// (`+0x0C`) carry `0x800`, `0x2000000` or `0x8000000`.
pub const NODE_AHEAD: u32 = 0x001;
pub const NODE_BEHIND: u32 = 0x002;
pub const NODE_FLAG_800: u32 = 0x004;
pub const NODE_FLAG_2000000: u32 = 0x200;
pub const NODE_FLAG_8000000: u32 = 0x400;

/// The search's own distance cap (`0x783498`).
const SEARCH_DISTANCE: f32 = 999_999.0;
/// Forward point construction's direction scale (`0x88EA70`, 1/32768: R4,
/// `RACES.md` 1110), beside the projections' 1/32767.
const POINT_SCALE: f64 = 1.0 / 32768.0;

fn header_f32(segment: &Segment, at: usize) -> f32 {
    segment
        .availability
        .get(at..at + 4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .unwrap_or(0.0)
}

/// A road's race coordinates (`+0x38`, `+0x3C`) and whether it is driven
/// backwards (`+0x70` bit 1), as the replay's cameras find their own
/// (`0x4429C0`, `0x5D4540`).
pub fn camera_road(segment: &Segment) -> ([f32; 2], bool) {
    (
        [header_f32(segment, 0x38), header_f32(segment, 0x3C)],
        segment.flags >> 1 & 1 == 1,
    )
}

/// A node's position as the searches take it: its height `+0x12` shifted
/// up 13 bits over 65,536, an eighth of a metre (`0x5E2F39`).
pub fn node_position(node: &Node) -> [f32; 3] {
    [node.xy[0], node.xy[1], f32::from(node.height) * 0.125]
}

/// `0x43CE10`: the distance between two points, wide.
fn distance3(a: [f32; 3], b: [f32; 3]) -> f64 {
    let d = |k: usize| c(a[k]) - c(b[k]);
    (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt()
}

/// `0x5D44C0`: whether a route's coordinate range (`+0x38` to `+0x3C`,
/// wrapping when its end is not past its start) holds a race coordinate,
/// both ends in.
pub fn holds_coordinate(segment: &Segment, coord: f32) -> bool {
    let (low, high) = (header_f32(segment, 0x38), header_f32(segment, 0x3C));
    let below = coord < low;
    if high <= low {
        if !below {
            return true;
        }
    } else if below {
        return false;
    }
    (coord < high) != (coord == high)
}

/// `0x5D4480`: whether the route has a lane its way (`+0x84` forward,
/// `+0x88` the other).
pub fn has_lanes(segment: &Segment, forward: bool) -> bool {
    let base = if forward { 0x84 } else { 0x88 };
    (0..4).any(|k| segment.available(base + k))
}

/// `0x43D410` on the route's bounds (`+0x60` to `+0x68`) widened by a margin.
fn within_bounds(segment: &Segment, p: [f32; 3], margin: f32) -> bool {
    in_bounds(&bounds(segment), p, margin)
}

/// The route's bounds: the least `x` and `y`, then the most.
pub fn bounds(segment: &Segment) -> [f32; 4] {
    [0x60, 0x64, 0x68, 0x6C].map(|at| header_f32(segment, at))
}

pub fn in_bounds(&[x0, y0, x1, y1]: &[f32; 4], p: [f32; 3], margin: f32) -> bool {
    x0 - margin <= p[0] && p[0] <= margin + x1 && y0 - margin <= p[1] && p[1] <= margin + y1
}

/// `0x40CD00`: how far a point lies outside a node's road across it, past
/// the right width (`+0x16`) on its side or the left (`+0x14`) on the
/// other, wide; negative inside.
pub fn outside_across(node: &Node, p: [f32; 2]) -> f64 {
    let scale = crate::ai_planner::scale();
    let (dx, dy) = (
        f64::from(node.direction[0]) * scale,
        f64::from(node.direction[1]) * scale,
    );
    let lateral = (c(p[0]) - c(node.xy[0])) * dy - (c(p[1]) - c(node.xy[1])) * dx;
    let width = |w: u16| f64::from(u32::from(w) << 8) / 65536.0;
    if lateral > 0.0 {
        lateral - width(node.widths[1])
    } else {
        -(width(node.widths[0]) + lateral)
    }
}

/// `0x40CE90` and `0x40CE10`: how far a point lies outside a node's road
/// along it, past its own length ahead or the previous node's behind (the
/// node's own at a route's first), wide; negative inside.
pub fn outside_along(node: &Node, previous: Option<&Node>, p: [f32; 2]) -> f64 {
    let scale = crate::ai_planner::scale();
    let (dx, dy) = (
        f64::from(node.direction[0]) * scale,
        f64::from(node.direction[1]) * scale,
    );
    let along = ((c(p[1]) - c(node.xy[1])) * dy + (c(p[0]) - c(node.xy[0])) * dx) as f32;
    let length = |n: &Node| f64::from(u32::from(n.length) << 8) / 65536.0;
    if along > 0.0 {
        c(along) - length(node)
    } else {
        -(length(previous.unwrap_or(node)) + c(along))
    }
}

/// `0x5E2E40`, its ordinary branch (the race route's, mask `0x20`, is
/// never asked by the racers' search): the route's node nearest a point
/// within a distance, among those the mask admits. Past each node it skips
/// `trunc(0.02 d) - 2` more (`0x7852AC`), the original's own stride.
pub fn nearest_node(segment: &Segment, p: [f32; 3], distance: f32, mask: u32) -> Option<usize> {
    nearest_node_on(segment, p, distance, mask, None)
}

/// The search's race-route branch (`0x5E2E40` with mask `0x20` while a race
/// route is active, `0x88F2BE`), which the human's controller asks.
pub const NODE_RACE: u32 = 0x020;
/// `0x785B80`: the race coordinate's allowance in the race metric.
pub const RACE_SLACK: f32 = 50.0;

/// A car's race coordinate (`+0x8FC`) as the node search reads it on an
/// active race route, and the race route's length when it loops
/// (`0x88F2BC`, `0x88F2B0`; a difference wrapped past half, `0x88F2B4`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RaceCoord {
    pub coord: f32,
    pub looped: Option<f32>,
}

impl RaceCoord {
    /// `0x5D5CD0`'s wrap of a difference of coordinates on a loop, wide.
    pub fn wrap(&self, delta: f64) -> f64 {
        let Some(length) = self.looped else {
            return delta;
        };
        // `0x88F2B4`, the half length stored as an `f32`.
        let half = c((c(length) * 0.5) as f32);
        if delta < -half {
            delta + c(length)
        } else if half < delta {
            delta - c(length)
        } else {
            delta
        }
    }
}

/// `0x5D8B00`: a node's metric against a car on an active race route: its
/// distance (stored `f32`), or how far the node's race coordinate (`+0x08`)
/// lies from the car's past 50 m, the larger; wide.
pub fn race_metric(node: &Node, p: [f32; 3], race: &RaceCoord) -> f64 {
    let d = distance3(node_position(node), p) as f32;
    let delta = race.wrap(c(node.coord) - c(race.coord));
    let past = delta.abs() - c(RACE_SLACK);
    if past < c(d) {
        c(d)
    } else {
        past
    }
}

/// `0x5E2E40` whole: with `race` (an active race route) and the mask's
/// `0x20`, each node is measured by [`race_metric`] and lies ahead by its
/// race coordinate past the car's, wrapped; otherwise the ordinary branch.
pub fn nearest_node_on(
    segment: &Segment,
    p: [f32; 3],
    distance: f32,
    mask: u32,
    race: Option<&RaceCoord>,
) -> Option<usize> {
    if !within_bounds(segment, p, distance) {
        return None;
    }
    let race = race.filter(|_| mask & NODE_RACE != 0);
    let mut best = distance;
    let mut found = None;
    let count = segment.nodes.len() as i64;
    let mut i = 0i64;
    while i < count {
        let node = &segment.nodes[i as usize];
        let (d, ahead) = match race {
            Some(race) => (
                race_metric(node, p, race),
                race.wrap(c(node.coord) - c(race.coord)),
            ),
            None => (
                distance3(node_position(node), p),
                -((c(p[0]) - c(node.xy[0])) * (f64::from(node.direction[0]) * POINT_SCALE)
                    + (c(p[1]) - c(node.xy[1])) * (f64::from(node.direction[1]) * POINT_SCALE)),
            ),
        };
        let near = 0.1f32 as f64;
        let admitted = (mask & NODE_AHEAD == 0 || ahead > near)
            && (mask & NODE_BEHIND == 0 || ahead < near)
            && d < c(best)
            && (mask & NODE_FLAG_800 == 0 || node.flags & 0x800 != 0)
            && (mask & NODE_FLAG_2000000 == 0 || node.flags & 0x0200_0000 != 0)
            && (mask & NODE_FLAG_8000000 == 0 || node.flags & 0x0800_0000 != 0);
        if admitted {
            best = d as f32;
            found = Some(i as usize);
        }
        let skip = -2 - (d * c(-0.02f32)).trunc() as i64;
        if skip > 0 {
            i += skip;
        }
        i += 1;
    }
    found
}

/// Who searches (`0x413590`'s mask): a human's car (descriptor type 1)
/// takes the nodes flagged `0x8000000`; a racer with no action, or one
/// whose action answers its `virtual1C` or `virtual18`, those flagged
/// `0x800`; one whose action answers `virtual14`, `0x2000000`; any other,
/// every node.
pub fn search_mask(human: bool, action: Option<(bool, bool, bool)>) -> u32 {
    if human {
        return NODE_FLAG_8000000;
    }
    match action {
        None | Some((true, _, _)) | Some((_, true, _)) => NODE_FLAG_800,
        Some((false, false, true)) => NODE_FLAG_2000000,
        _ => 0,
    }
}

/// A car as the node's reacquisition reads it: its position (`+0x60`),
/// race coordinate (`+0x8FC`), velocity (`+0x70`), heading's vector
/// (`+0x90`) and speed (`+0x430`).
#[derive(Clone, Copy, Debug)]
pub struct SearchCar {
    pub position: [f32; 3],
    pub coord: f32,
    pub velocity: [f32; 2],
    pub heading: [f32; 2],
    pub speed: f32,
}

/// `0x413590`: the node a racer reacquires. Each loaded route in order
/// gives its nearest node (`0x5E2E40`, no distance cap); the first pass
/// takes only routes whose range holds the car's race coordinate and nodes
/// whose road holds the car (`0x40CD00`, `0x40CE90`), the second any route,
/// and an off-road node when `off_road` (the controller's `virtual30`
/// argument). A drag's search (mode 2) keeps to routes with a lane the
/// racer's way. The nearest wins; ties keep the first.
pub fn acquire(
    network: &Network,
    order: &[i32],
    car: &SearchCar,
    mode: u8,
    off_road: bool,
    mask: u32,
    forward: bool,
) -> Option<(i32, i32)> {
    let search = Search {
        network,
        car,
        mode,
        off_road,
        mask,
        forward,
    };
    for pass in 0..2 {
        let mut best = SEARCH_DISTANCE;
        let mut found = None;
        for id in order {
            if let Some((d, k)) = search.on(*id, pass).filter(|(d, _)| *d < best) {
                best = d;
                found = Some((*id, k));
            }
        }
        if found.is_some() {
            return found;
        }
    }
    None
}

/// [`acquire`]'s arguments.
struct Search<'a> {
    network: &'a Network,
    car: &'a SearchCar,
    mode: u8,
    off_road: bool,
    mask: u32,
    forward: bool,
}

impl Search<'_> {
    /// One route's node in a pass, and how far it is.
    fn on(&self, id: i32, pass: usize) -> Option<(f32, i32)> {
        let car = self.car;
        let segment = self.network.get(&id)?;
        if pass == 0 && !holds_coordinate(segment, car.coord) {
            return None;
        }
        if self.mode == 2 && !has_lanes(segment, self.forward) {
            return None;
        }
        let k = nearest_node(segment, car.position, SEARCH_DISTANCE, self.mask)?;
        let node = &segment.nodes[k];
        // Stored `f32` before the comparison (`0x413719`).
        let d = distance3(node_position(node), car.position) as f32;
        let p = [car.position[0], car.position[1]];
        let previous = k.checked_sub(1).map(|j| &segment.nodes[j]);
        let outside = || outside_across(node, p) > 0.0 || outside_along(node, previous, p) > 0.0;
        (self.off_road && pass > 0 || !outside()).then_some((d, k as i32))
    }
}

/// Where a route lies (ours, item 62).
#[derive(Clone, Copy, Debug)]
pub struct Extent {
    id: i32,
    /// About its nodes.
    nodes: [f32; 4],
    /// About every place one of its nodes' roads holds ([`outside_across`],
    /// [`outside_along`]).
    roads: [f32; 4],
}

impl Extent {
    fn new(id: i32, segment: &Segment) -> Self {
        let mut extent = Self {
            id,
            nodes: [f32::MAX, f32::MAX, f32::MIN, f32::MIN],
            roads: [f32::MAX, f32::MAX, f32::MIN, f32::MIN],
        };
        let grow = |b: &mut [f32; 4], [x, y]: [f32; 2], by: f32| {
            *b = [
                b[0].min(x - by),
                b[1].min(y - by),
                b[2].max(x + by),
                b[3].max(y + by),
            ];
        };
        let mut before = 0;
        for (k, node) in segment.nodes.iter().enumerate() {
            // The road's far corner from the node, over the length of its
            // direction as filed, and a metre for the sums' rounding.
            let along = node.length.max(if k == 0 { node.length } else { before });
            let across = node.widths[0].max(node.widths[1]);
            let unit = f32::from(node.direction[0]).hypot(f32::from(node.direction[1])) / 32767.0;
            let corner = (f32::from(along) / 256.0).hypot(f32::from(across) / 256.0);
            grow(&mut extent.nodes, node.xy, 0.0);
            let corner = if unit > 0.5 {
                corner / unit + 1.0
            } else {
                f32::INFINITY
            };
            grow(&mut extent.roads, node.xy, corner);
            before = node.length;
        }
        extent
    }

    /// How far a point lies from the box about the nodes, none of them
    /// nearer.
    fn away(&self, p: [f32; 3]) -> f32 {
        let [x0, y0, x1, y1] = self.nodes;
        let dx = (x0 - p[0]).max(p[0] - x1).max(0.0);
        let dy = (y0 - p[1]).max(p[1] - y1).max(0.0);
        dx.hypot(dy)
    }
}

/// How far out [`acquire_near`] asks the routes, one ring after another, and
/// the share of a ring a node must lie within to be the answer (the boxes
/// are measured in `f32`).
const RINGS: [f32; 4] = [0.0, 50.0, 200.0, f32::INFINITY];
const RING_SHARE: f32 = 0.999;

/// [`acquire`] over a file's routes ([`RouteFile::extents`]), the same
/// answer: a pass that takes only a node whose road holds the car asks the
/// routes whose roads can, the other the nearest first, until none left out
/// could be nearer (of equals the first in order, as there). The whole one
/// asks all of free roam's 855 routes twice when the car is on none.
pub fn acquire_near(
    network: &Network,
    routes: &[Extent],
    car: &SearchCar,
    mode: u8,
    off_road: bool,
    mask: u32,
    forward: bool,
) -> Option<(i32, i32)> {
    let search = Search {
        network,
        car,
        mode,
        off_road,
        mask,
        forward,
    };
    let p = car.position;
    for pass in 0..2 {
        let mut best = SEARCH_DISTANCE;
        let mut found: Option<(usize, i32)> = None;
        let mut ask = |at: usize| {
            if let Some((d, k)) = search.on(routes[at].id, pass) {
                if d < best || d == best && found.is_some_and(|(first, _)| at < first) {
                    best = d;
                    found = Some((at, k));
                }
            }
            best
        };
        if off_road && pass > 0 {
            for ring in RINGS.windows(2) {
                let mut nearest = SEARCH_DISTANCE;
                for (at, route) in routes.iter().enumerate() {
                    let away = route.away(p);
                    if ring[0] <= away && away < ring[1] {
                        nearest = ask(at);
                    }
                }
                if nearest < ring[1] * RING_SHARE {
                    break;
                }
            }
        } else {
            for (at, route) in routes.iter().enumerate() {
                if in_bounds(&route.roads, p, 0.0) {
                    ask(at);
                }
            }
        }
        if let Some((at, k)) = found {
            return Some((routes[at].id, k));
        }
    }
    None
}

/// A node's direction as a vector, the projections' scale (`0x81E7FC`),
/// stored `f32`; its reverse (`0x401AA0`) negates the previous node's (the
/// node's own at a route's first).
pub fn travel(network: &Network, node: (i32, i32), forward: bool) -> Option<[f32; 2]> {
    let segment = network.get(&node.0)?;
    let k = usize::try_from(node.1).ok()?;
    let scale = crate::ai_planner::scale();
    let of = |n: &Node| {
        [
            (f64::from(n.direction[0]) * scale) as f32,
            (f64::from(n.direction[1]) * scale) as f32,
        ]
    };
    if forward {
        return segment.nodes.get(k).map(of);
    }
    let source = k
        .checked_sub(1)
        .and_then(|j| segment.nodes.get(j))
        .or_else(|| segment.nodes.get(k))?;
    let v = of(source);
    Some([-v[0], -v[1]])
}

/// The direction a racer takes on a reacquired node (`0x42CDC0`, for a
/// human's or a racer's car). On an active race route (`0x88F2BE`) it is
/// the route's (`0x40F750`: forward unless the segment's flag `+0x70` bit
/// 1). Otherwise, from an old node: along the old node's travel nudged a
/// tenth toward the car's motion (its velocity from 1 m/s, its heading
/// below), forward where the new node's direction agrees; with no old node,
/// and only while racing or with no race (stage 4 or none): forward where
/// the node's direction agrees with the velocity above 1 m/s, the heading
/// at or below. `None` keeps the controller's own.
pub fn reacquired_direction(
    network: &Network,
    old: Option<((i32, i32), bool)>,
    new: (i32, i32),
    car: &SearchCar,
    race_route: bool,
    racing: bool,
) -> Option<bool> {
    let segment = network.get(&new.0)?;
    let node = segment.nodes.get(usize::try_from(new.1).ok()?)?;
    if race_route {
        return Some((!(segment.flags >> 1)) & 1 == 1);
    }
    let scale = crate::ai_planner::scale();
    let (nx, ny) = (
        f64::from(node.direction[0]) * scale,
        f64::from(node.direction[1]) * scale,
    );
    if let Some((old_node, old_forward)) = old {
        let mut reference = travel(network, old_node, old_forward)?;
        let v = if !(car.speed < 1.0) {
            car.velocity
        } else {
            car.heading
        };
        let length = (c(v[0]) * c(v[0]) + c(v[1]) * c(v[1])).sqrt();
        if length > c(0.1f32) {
            let factor = (c(0.1f32) / length) as f32;
            reference = [
                (c(factor) * c(v[0]) + c(reference[0])) as f32,
                (c(factor) * c(v[1]) + c(reference[1])) as f32,
            ];
        }
        return Some(c(reference[1]) * ny + c(reference[0]) * nx > 0.0);
    }
    if !racing {
        return None;
    }
    let v = if car.speed > 1.0 {
        car.velocity
    } else {
        car.heading
    };
    Some(nx * c(v[0]) + ny * c(v[1]) > 0.0)
}

/// The test `0x428720` makes with no collection (`0x42889E`): whether the
/// car still stands on its node, its outside across (`0x401B70`) no more
/// than twice its half width and its along coordinate inside the node's
/// span, the previous node's length behind (`0x40CCC0`) to its own ahead.
pub fn on_node(network: &Network, node: (i32, i32), p: [f32; 2], half_width: f32) -> bool {
    let Some(segment) = network.get(&node.0) else {
        return false;
    };
    let Some(k) = usize::try_from(node.1).ok() else {
        return false;
    };
    let Some(n) = segment.nodes.get(k) else {
        return false;
    };
    let scale = crate::ai_planner::scale();
    let dx = (f64::from(n.direction[0]) * scale) as f32;
    let dy = f64::from(n.direction[1]) * scale;
    let ry = (c(p[1]) - c(n.xy[1])) as f32;
    let rx = (c(p[0]) - c(n.xy[0])) as f32;
    let along = (c(ry) * dy + c(dx) * c(rx)) as f32;
    let lateral = (dy * c(rx) - c(ry) * c(dx)) as f32;
    let width = |w: u16| f64::from(u32::from(w) << 8) / 65536.0;
    let outside = if lateral > 0.0 {
        c(lateral) - width(n.widths[1])
    } else {
        -(width(n.widths[0]) + c(lateral))
    };
    let limit = f32w(c(half_width) + c(half_width));
    if outside > limit {
        return false;
    }
    let previous = k
        .checked_sub(1)
        .and_then(|j| segment.nodes.get(j))
        .unwrap_or(n);
    let behind = -(f64::from(u32::from(previous.length) << 8) / 65536.0) as f32;
    let ahead = (f64::from(u32::from(n.length) << 8) / 65536.0) as f32;
    along.max(behind).min(ahead) == along
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_planner::projection_tangent;

    /// `0x413F50`'s rule, derived from its instructions: the through road
    /// always; 5, 7, 10, a flagged destination and bit 20 never; else the
    /// draw under 0.75 within 150 m of the second car, 0.1 from it, a type 4
    /// with bit 26 0.5 or with bit 27 too 0.333.
    #[test]
    fn an_outrun_leader_turns_off_as_the_original() {
        assert!(lead_takes(0x2, 0, 500.0, 0.99));
        for flags in [0x5, 0x7, 0xA, 0x4 | 1 << 20] {
            assert!(!lead_takes(flags, 0, 10.0, 0.0), "{flags:#x}");
        }
        assert!(!lead_takes(0x4, 1 << 10, 10.0, 0.0));
        assert!(lead_takes(0x4, 0, 149.9, 0.74));
        assert!(!lead_takes(0x4, 0, 149.9, 0.75));
        assert!(!lead_takes(0x4, 0, 150.0, 0.1));
        assert!(lead_takes(0x4, 0, 150.0, 0.099));
        assert!(lead_takes(0x4 | 1 << 26, 0, 500.0, 0.49));
        assert!(!lead_takes(0x4 | 1 << 26, 0, 10.0, 0.5));
        assert!(lead_takes(0x4 | 3 << 26, 0, 10.0, 0.332));
        assert!(!lead_takes(0x4 | 3 << 26, 0, 10.0, 0.333));
        // Bit 26 reads only on a type 4.
        assert!(lead_takes(0x3 | 1 << 26, 0, 10.0, 0.74));
    }

    fn route_file(region: &str, name: &str) -> Option<RouteFile> {
        let path = format!("nfsu2/TRACKS/ROUTESL4R{region}/{name}");
        let data = std::fs::read(format!("../{path}")).ok()?;
        Some(parse_route_file(&data).unwrap())
    }

    /// The free roam's route file decodes as TRAFFIC.md counts it: 855
    /// routes, 10,603 points, 38 intersections; every connection a node
    /// names leads to a loaded route's node.
    #[test]
    fn the_free_roam_network_decodes() {
        let Some(file) = route_file("A", "RoutesFreeRoam.bin") else {
            return;
        };
        let network = &file.network;
        assert_eq!(network.len(), 855);
        let points: usize = network.values().map(|s| s.nodes.len()).sum();
        assert_eq!(points, 10_603);
        assert_eq!(file.intersections.len(), 38);
        let mut connections = 0;
        for segment in network.values() {
            for list in segment.connections.values() {
                for connection in list {
                    connections += 1;
                    if connection.flags & 15 == 3 {
                        continue;
                    }
                    let target = &network[&connection.segment];
                    assert!((connection.index as usize) < target.nodes.len());
                }
            }
            for (k, node) in segment.nodes.iter().enumerate() {
                assert_eq!(network[&((node.flags & 0x7FF) as i32)].nodes[k], *node);
            }
        }
        // 3,521 references, each record once; 232 name ids past the table,
        // which the original's readers skip (`< 0x883DB4`).
        assert_eq!(connections, 3_289);
        // TRAFFIC.md's test vector: route 101, point 0.
        let node = network[&101].nodes[0];
        assert_eq!(node.lanes[4], 44);
        assert_eq!(node.speeds[4], 20);
    }

    /// The paired trig `0x43C390` against the single sine `0x43C2B0`: the
    /// same curve within the stored powers' rounding.
    #[test]
    fn the_paired_trig_follows_the_sine() {
        use crate::ai_driver::sine16;
        for angle in (0..=0xFFFFu32).step_by(97) {
            let (sine, cosine) = sine_cosine(angle as u16);
            assert!((f64::from(sine) - sine16(i64::from(angle))).abs() < 1e-5);
            assert!((f64::from(cosine) - sine16(i64::from(angle) + 0x4000)).abs() < 1e-5);
        }
    }

    fn search_car(node: &Node, speed: f32, flip: bool) -> SearchCar {
        let scale = crate::ai_planner::scale();
        let sign = if flip { -1.0 } else { 1.0 };
        let heading = [
            (f64::from(node.direction[0]) * scale) as f32 * sign,
            (f64::from(node.direction[1]) * scale) as f32 * sign,
        ];
        SearchCar {
            position: node_position(node),
            coord: 0.0,
            velocity: [heading[0] * speed, heading[1] * speed],
            heading,
            speed,
        }
    }

    /// [`acquire_near`] comes to [`acquire`]'s node wherever the car is: on
    /// a road, beside one, far off them all.
    #[test]
    fn the_nearer_search_finds_the_same_node() {
        for (region, name) in [("G", "Routes4705F.bin"), ("A", "RoutesFreeRoam.bin")] {
            let Some(file) = route_file(region, name) else {
                return;
            };
            let network = &file.network;
            let order: Vec<i32> = network.keys().copied().collect();
            let nodes: Vec<&Node> = network.values().flat_map(|s| &s.nodes).collect();
            let mut seed = 11u64;
            let mut draw = |n: usize| {
                seed = seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                (seed >> 33) as usize % n
            };
            let mut found = [0; 3];
            for _ in 0..2000 {
                let node = nodes[draw(nodes.len())];
                let mut car = search_car(node, 10.0, draw(2) == 0);
                let off = [0, 4, 30, 200, 3000][draw(5)] as f32;
                for k in 0..2 {
                    car.position[k] += off * (draw(201) as f32 / 100.0 - 1.0);
                }
                car.coord = [0.0, node.coord][draw(2)];
                let mode = [1, 1, 2][draw(3)];
                let mask = [NODE_FLAG_800, NODE_FLAG_2000000, 0][draw(3)];
                let (off_road, forward) = (draw(4) > 0, draw(2) == 0);
                let whole = acquire(network, &order, &car, mode, off_road, mask, forward);
                assert_eq!(
                    acquire_near(network, &file.extents, &car, mode, off_road, mask, forward),
                    whole,
                    "{name} {car:?} mode {mode} off road {off_road} mask {mask:x} {forward}"
                );
                let on = whole.is_some()
                    && acquire(network, &order, &car, mode, false, mask, forward) == whole;
                found[usize::from(whole.is_some()) + usize::from(on)] += 1;
            }
            // None at all, one off its road, one on it.
            assert!(found[1] > 200 && found[2] > 200, "{name} {found:?}");
        }
    }

    /// N11 (`0x413590`, `0x5E2E40`, `0x42CDC0`, `0x42889E`) on the
    /// original's files: a racer standing on a node flagged `0x800` takes
    /// that node back, forward along it or against it by its heading; a car
    /// beside the road takes a node only off road; the node test holds on
    /// the node and fails 30 m across it.
    #[test]
    fn a_racer_reacquires_its_node() {
        for (region, name) in [("G", "Routes4705F.bin"), ("A", "RoutesFreeRoam.bin")] {
            let Some(file) = route_file(region, name) else {
                return;
            };
            let network = &file.network;
            let order: Vec<i32> = network.keys().copied().collect();
            let flagged: Vec<(i32, usize)> = network
                .iter()
                .flat_map(|(id, s)| {
                    s.nodes
                        .iter()
                        .enumerate()
                        .filter(|(_, n)| n.flags & 0x800 != 0)
                        .map(move |(k, _)| (*id, k))
                })
                .collect();
            let total: usize = network.values().map(|s| s.nodes.len()).sum();
            println!("{name}: {} of {total} nodes flagged 0x800", flagged.len());
            assert!(!flagged.is_empty());
            let mut checked = 0;
            for &(id, k) in flagged.iter().step_by((flagged.len() / 40).max(1)) {
                let node = &network[&id].nodes[k];
                for flip in [false, true] {
                    let car = search_car(node, 10.0, flip);
                    let found = acquire(network, &order, &car, 1, false, NODE_FLAG_800, true)
                        .expect("a node");
                    let at = &network[&found.0].nodes[found.1 as usize];
                    // The nearest flagged node: this one, or one standing
                    // where it stands (a route's twin at a junction).
                    assert!(
                        distance3(node_position(at), car.position) < 1e-3,
                        "{name} {id}/{k} took {found:?}"
                    );
                    assert!(on_node(
                        network,
                        found,
                        [car.position[0], car.position[1]],
                        0.9
                    ));
                    let ahead =
                        reacquired_direction(network, None, found, &car, false, true).unwrap();
                    let dot = f64::from(at.direction[0]) * f64::from(node.direction[0])
                        + f64::from(at.direction[1]) * f64::from(node.direction[1]);
                    if dot > 0.0 {
                        assert_eq!(ahead, !flip, "{name} {id}/{k}");
                    }
                    // Not racing: the controller keeps its own.
                    assert_eq!(
                        reacquired_direction(network, None, found, &car, false, false),
                        None
                    );
                    // From an old node along the same road, the new one
                    // takes the old travel whatever the car does.
                    let kept = reacquired_direction(
                        network,
                        Some((found, !flip)),
                        found,
                        &car,
                        false,
                        false,
                    )
                    .unwrap();
                    assert_eq!(kept, !flip);
                    checked += 1;
                }
                // 30 m across the road: on no node's road.
                let scale = crate::ai_planner::scale();
                let across = [
                    node.xy[0] + (f64::from(node.direction[1]) * scale * 30.0) as f32,
                    node.xy[1] - (f64::from(node.direction[0]) * scale * 30.0) as f32,
                ];
                assert!(!on_node(network, (id, k as i32), across, 0.9));
            }
            assert!(checked >= 20, "{checked}");
        }
    }

    /// The route file's routes come in ascending id order, so the network's
    /// keys are the order the original loads and searches them.
    #[test]
    fn the_routes_load_in_id_order() {
        for (region, name) in [("G", "Routes4705F.bin"), ("A", "RoutesFreeRoam.bin")] {
            let path = format!("nfsu2/TRACKS/ROUTESL4R{region}/{name}");
            let Ok(data) = std::fs::read(format!("../{path}")) else {
                return;
            };
            let mut at = 0;
            let mut ids = Vec::new();
            while at + 8 <= data.len() {
                let id = read_u32(&data, at).unwrap();
                let size = read_u32(&data, at + 4).unwrap() as usize;
                if id == ROUTES {
                    let routes = &data[at + 8..at + 8 + size];
                    let mut p = 0;
                    while p + 0x8C <= routes.len() {
                        ids.push(read_u16(routes, p + 0x0A).unwrap());
                        let count = read_u16(routes, p + 0x34).unwrap() as usize;
                        p += 0x8C + count * 0x38;
                    }
                }
                at += 8 + size;
            }
            assert!(ids.len() > 1);
            assert!(ids.windows(2).all(|w| w[0] < w[1]), "{name}: {ids:?}");
        }
    }

    /// An empty path's target: the body's heading under 5 m/s, the
    /// velocity's from it, at least 5 m.
    #[test]
    fn an_empty_paths_target_follows_the_car() {
        let mut path = Path::default();
        let mut car = PlanCar {
            position: [10.0, 20.0, 1.0],
            velocity: [0.0, 3.0, 0.0],
            body: [1.0, 0.0],
            heading: 0,
            signed_speed: 3.0,
            speed: 3.0,
            half_width: 0.9,
            half_length: 2.2,
            child: false,
        };
        let slow = target(&mut path, &car, 5, 3, 0.0, 10.0);
        assert_eq!(slow.point, [15.0, 20.0, 1.0]);
        car.signed_speed = 6.0;
        car.speed = 6.0;
        let fast = target(&mut path, &car, 5, 3, 0.0, 10.0);
        assert_eq!(fast.point, [10.0, 25.0, 1.0]);
    }
}
