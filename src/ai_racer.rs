//! An opponent racer's frame (item 160, S9's core in
//! `tools/research-opponents/OPPONENTS.md`): the racer controller's update
//! (`0x42ABD0`, R4 in `tools/research-races/RACES.md`) joined over the
//! pieces S1 to S5 and N11 built, for one car.
//!
//! - **The cadence** (`ai_actions::schedule`): the expensive planning runs
//!   in the racer's slot of 8 frames (4 in a drag) once 0.2 s have passed,
//!   and on a racer's first frame.
//! - **The route context** (`0x428720`): the car still on its collection
//!   (`ai_route::still_on`), or with none still on its node
//!   (`ai_route::on_node`), keeps its node; otherwise the controller's
//!   `virtual30(1)` (`0x42CDC0`) clears the collection and reacquires a node
//!   and direction (`ai_route::acquire_near`, `reacquired_direction`). The
//!   collection is then refreshed (`0x428030`) to the racer's reach, and the
//!   road goal's ordinary request planned into the path (`0x420D40`).
//! - **Every frame**: the road goal's controls (`0x41C5E0`, the route's lane
//!   speed at the car times its skill's scale) and the shared driver's frame
//!   (`0x421030`) on the target point at the look-ahead (`0x415F80`), its
//!   lateral error from the path (`0x404AF0`).
//!
//! - **A drag** (S12): the racer's start delay (`0x42C0C0`, `K+0x75C`, the
//!   skill row's range drawn), which revs the car through the countdown's
//!   last seconds, and the drag goal's default action (`0x4242D0`): a
//!   request off lanes 2 to 9 takes the nearest lane 2 to 5 at the car
//!   (`0x420ED0`, `0x40F4A0`). The route's speed is the cap (flat out).
//! - **A drift** (S12): the alternative driver (`ai_alternative`,
//!   `0x416120`) on the same plan and controls, [`Racer::frame_alternative`].
//!
//! Joined since, each its own module: the other actions (`ai_actions`,
//! `ai_controller`), the catch-up (`ai_pace::gap_pace`), nitrous
//! (`ai_nitrous`), the contact between cars (N10 c) and the belt mover
//! (N10 b). A drag's wall and contact actions are the drag goal's
//! (`0x42D470`). The route's triggers (`0x4105B0`, `0x410580`) are dead in
//! the data: every connection's `(flags >> 16) & 3` is 0.
//!
//! [`drive_input`] hands the driver's stored fields to the port's vehicle:
//! the steering word as the front wheels' angle, the gas and brake, the
//! handbrake, and the gear request as the gearbox's (reverse its own gear).

use crate::ai_collection::{Network, Thresholds};

use crate::ai_driver::{Driven, Driver, DriverInput};
use crate::ai_pace::{dispatch, route_speed, AiTuning, SpeedElement, SpeedInput, SpeedRow};
use crate::ai_planner::heading16;
use crate::ai_route::{
    acquire_near, on_node, own_row, reach, reacquired_direction, refresh_collection, search_mask,
    still_on, target, CollectionTuning, GoalContext, PlanCar, RaceModes, RefreshInput, Request,
    RoadPolicy, Route, SearchCar,
};
use crate::ai_steering::{f32w, Frame};

fn c(value: f32) -> f64 {
    f64::from(value)
}

/// The race clock's ticks a second (`0x86518C`, `0x784268` = 1/4000).
pub const TICKS_PER_SECOND: f64 = 4000.0;
/// The lateral error's reach along the path (`0x783938`).
const LATERAL_REACH: f32 = 5.0;

/// The car as its racer reads it each frame.
#[derive(Clone, Copy, Debug)]
pub struct RacerCar {
    /// `+0x60`.
    pub position: [f32; 3],
    /// `+0x70`.
    pub velocity: [f32; 3],
    /// The body's heading, radians from +x toward +y.
    pub heading: f32,
    /// `+0x42C`: the signed forward speed.
    pub forward_speed: f32,
    /// Half the car's bounds across and along (`0x60C1A0`).
    pub half_width: f32,
    pub half_length: f32,
    /// Either front wheel on the ground (`+0x390`, `+0x391`).
    pub front_contact: bool,
    /// Any wheel on the ground (`0x592870` over `+0x390..+0x393`).
    pub wheel_contact: bool,
    /// Each wheel's longitudinal and lateral slip, m/s.
    pub slips: [(f32, f32); 4],
    /// The body's slip angle, radians.
    pub slip_angle: f32,
    /// `+0x8FC`: the race coordinate, 0 with none.
    pub coord: f32,
    /// The model's `+0x88A` (an SUV's), the steering's parameter family.
    pub model_flag: bool,
    /// The car's mover: 1 full physics, 3 the mellow mover (`ai_mellow`),
    /// the steering's control mode and family (`0x421030`).
    pub mover: u8,
    /// `+0x1C`: the car's race entry, set for a race's cars and never for
    /// traffic (`0x60BEA0` reads it first). The path planner's drift and
    /// drag rules read it (`0x420D40`, `0x41D530`, `0x40FC80`).
    pub participant: bool,
}

/// The racer's collection's element as the route speed reads it
/// (`0x411DD0`): its coordinate, along, node and lane speeds.
impl SpeedRow for crate::ai_collection::Element {
    fn speed_element(&self) -> SpeedElement {
        SpeedElement {
            coord: self.coord,
            along: self.along,
            node: (self.segment, self.index),
            speeds: self.speeds,
        }
    }
}

impl RacerCar {
    pub fn speed(&self) -> f32 {
        f32w(
            (c(self.velocity[0]) * c(self.velocity[0])
                + c(self.velocity[1]) * c(self.velocity[1])
                + c(self.velocity[2]) * c(self.velocity[2]))
            .sqrt(),
        ) as f32
    }

    fn body(&self) -> [f32; 2] {
        let (sin, cos) = self.heading.sin_cos();
        [cos, sin]
    }

    pub(crate) fn plan_car(&self) -> PlanCar {
        let body = self.body();
        PlanCar {
            position: self.position,
            velocity: self.velocity,
            body,
            heading: heading16(body[0], body[1]),
            signed_speed: self.forward_speed,
            speed: self.speed(),
            half_width: self.half_width,
            half_length: self.half_length,
            child: self.participant,
        }
    }

    fn search_car(&self) -> SearchCar {
        SearchCar {
            position: self.position,
            coord: self.coord,
            velocity: [self.velocity[0], self.velocity[1]],
            heading: self.body(),
            speed: self.speed(),
        }
    }
}

/// The race as a racer reads it.
#[derive(Clone, Copy, Debug)]
pub struct RaceView {
    /// The race clock, ticks.
    pub tick: u32,
    pub dt: f32,
    /// The frame counter (`0x7FB724`).
    pub frame: i64,
    /// The racer's index among the race's cars, and how many.
    pub slot: i64,
    pub cars: i64,
    /// The race's stage (`*0x890118`): 3 the countdown, 4 racing.
    pub stage: u8,
    /// An active race route (`0x88F2BE`): a racer takes its direction from
    /// the route's segments.
    pub race_route: bool,
    pub modes: RaceModes,
    /// Street X (`0x401930`).
    pub street: bool,
    /// `0x5EF2E0`: in the countdown (stage 3) the seconds it has left;
    /// racing, the seconds since the go, negated.
    pub countdown: f32,
    /// The raced track (`*0x883DAC + 0x8A`) and its direction
    /// (`0x89E7A4`): a drag's exclusion rows (`0x40B110`) in the lane
    /// shift's permission.
    pub track: i32,
    pub backward: bool,
    /// `0x5EEFF0` for this racer: still in the race's start; and the
    /// raced track's own hold (`+0xE4`, -1 for none), which the road
    /// goal reads (`0x413CC0`, item 180).
    pub start_gate: bool,
    pub track_gate: f32,
}

impl RaceView {
    pub(crate) fn racing(&self) -> bool {
        self.stage == 4
    }

    /// `0x402000`: the seconds since the go, the race's `+4` stamped as it
    /// turns to stage 4 (R3), or -1 while it is absent (0 or `0x7FFFFFFF`,
    /// before the go). What the path sampler's bend reads (`0x41572B`,
    /// N76 T03), apart from the race clock's ticks, which count the
    /// countdown too and stay the scheduler's.
    pub fn since_go(&self) -> f32 {
        if self.racing() {
            -self.countdown
        } else {
            -1.0
        }
    }
}

/// What a racer shares with the race: the route network in its load order,
/// where its routes lie in that order (`RouteFile::extents`), its
/// intersections, the AI tuning and its car's collection tuning.
pub struct RacerWorld<'a> {
    pub network: &'a Network,
    pub extents: &'a [crate::ai_route::Extent],
    pub intersections: &'a [[i16; 2]],
    pub tuning: &'a AiTuning,
    pub thresholds: &'a [Thresholds],
    pub collection: &'a CollectionTuning,
    /// The car's performance level (`0x5B5330`), the look-ahead's.
    pub level: f32,
    /// Each connection's raw second end (`RouteFile::endpoints`), the
    /// cache's cleanup's (`0x41D0E0`).
    pub endpoints: &'a [[i16; 2]],
    /// The network's tables (`RouteFile::roads`), the chase's.
    pub roads: &'a crate::ai_chase::Roads,
}

/// How much a planning did, for a slow step's line in the runlog (ours, item
/// 62): the paths tried and the states its road search took back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlanWork {
    pub paths: u32,
    pub states: u32,
}

/// One racer: its route and planned path, its driver, its request and the
/// controller's planning state.
#[derive(Clone, Debug)]
pub struct Racer {
    pub route: Route,
    pub driver: Driver,
    /// `Q+0x30C`: the request, and its timestamp (`+0x318`).
    pub request: Request,
    pub stamp: i64,
    /// The skill, 0 to 9 (`K.virtual78`).
    pub skill: i32,
    /// `K+0x778`: the last full planning's tick; `K+0x6F0` its countdown.
    last_plan: i64,
    countdown: f32,
    planned: bool,
    pub(crate) seed: u32,
    words: [u32; 16],
    overflow: u32,
    /// The goal's last controls (`0x4054A0`): the target speed (`D+0x230`),
    /// the third (`D+0x238`) and whether driving (`D+0x23C`); the second is
    /// the driver's brake-lock (`D+0x234`).
    pub target_speed: f32,
    pub third: f32,
    pub enabled: bool,
    /// The last frame's stored outputs.
    pub driven: Option<Driven>,
    /// `K+0x75C`: a drag's start delay, 0 until drawn.
    pub delay: f32,
    /// The path was planned this frame: the action's path bound to the
    /// driver (`0x422150`), when a belt car's route refreshes (`0x5918A0`).
    pub replanned: bool,
    /// This frame was a full planning (`0x42ABD0`'s planning path, not
    /// Block's fast frame), whose end chooses between the belt and the
    /// race's own mover (`0x42B259..0x42B2B5`, `ai_belt::far_belt`).
    pub full_plan: bool,
    /// What this frame's planning did.
    pub work: PlanWork,
    /// The element of its collection the car lies on (the own row's
    /// `+0x28`), when it has one: where nitrous's lane speeds are read from
    /// (`ai_nitrous`, `0x412220`).
    pub row_index: Option<i32>,
    /// The car's nitrous stage (`0x59FA30`): 0 off, 1 to 3. A nonzero stage
    /// latches the shared driver's gas at the pace with the brake off
    /// (`0x421F4E`, `ai_driver::late`); the caller sets it from the bottle.
    pub nitrous_band: u8,
    /// `K+0x6F8`: the current action (`ai_controller`).
    pub action: Option<crate::ai_controller::Action>,
    /// `Q+4`, `Q+0x308`: the context rows of the last planning.
    pub context: crate::ai_controller::Context,
    /// `K+0x708`: Get Unstuck's last choice.
    pub unstuck_at: i64,
    /// `K+0x798`, `K+0x79C`: the target `K.virtual9C` last refused, and
    /// when.
    pub refused: Option<(i32, i64)>,
    /// `K+0x704`, `K+0x700`: an ordinary racer's coordinate jitter and its
    /// draw's tick (`0x41C6E0`).
    pub jitter: f32,
    pub jitter_at: i64,
    /// `C+0x9C0`: the car's last reset, 0 none.
    pub last_reset: u32,
    /// The recovery's request and windows (`C+0x96C`, `K+0x738` ..
    /// `K+0x7A4`).
    pub recovery: crate::ai_controller::Recovery,
    /// `D+0x250` for the driver's next frame: 1 the filters reset to the
    /// present errors.
    pub driver_reset: u8,
    /// `D+0x224`: the driver's target point (`0x415F80`, `0x405BC0`).
    pub target_point: [f32; 3],
    /// `K+0x72C`, `K+0x770` and the car's `+0x468`: the speed request's
    /// last tick, its pace on the route's speed and its scale on the
    /// car's mover (`0x4172D0`).
    pub catchup_at: i64,
    pub pace: f32,
    pub car468: f32,
    /// `K+0x734`: the controller's full-physics timer, ticks (`0x42C0C0`,
    /// a contact with the player's `0x402450`).
    pub contact_timer: i64,
    /// `K+0x730`: the belt's crest timer, ticks: 1 s when the belt's
    /// predictor sees a rise over 1 m (`0x591540` from `0x59ED79`), 2 s on
    /// a belt car's contact (`0x402450`); while it runs a resident belt
    /// car takes the race's own mover (`0x42ABF8..0x42AC42`) and the far
    /// belt refuses it (`0x402180`; item 199).
    pub crest_timer: i64,
    /// `K+0x6FC`: a scripted goal over the road goal (S13), none for the
    /// road goal's own.
    pub goal: Option<crate::ai_controller::Goal>,
    /// An outrun leader's distance across the ground to its chaser, the
    /// race's second car, at the frame's start (goal 6's `0x413F50`).
    pub lead_distance: Option<f32>,
    /// The planned path's copy the cars about the others hold (ours, item
    /// 62): made by [`Racer::share_path`] at the frame's end.
    shared_path: std::sync::Arc<[[f32; 3]]>,
}

/// Whether two paths hold the same points bit for bit.
fn same_bits(a: &[[f32; 3]], b: &[[f32; 3]]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(p, q)| (0..3).all(|k| p[k].to_bits() == q[k].to_bits()))
}

impl Racer {
    pub fn new(skill: i32, pace: f32, seed: u32) -> Racer {
        Racer {
            shared_path: Default::default(),
            route: Route::default(),
            driver: Driver::new(pace),
            request: Request::road(),
            stamp: 0,
            skill,
            last_plan: 0,
            countdown: 0.0,
            planned: false,
            seed,
            words: [0; 16],
            overflow: 0,
            target_speed: 0.0,
            third: 0.0,
            enabled: true,
            driven: None,
            delay: 0.0,
            replanned: false,
            full_plan: false,
            work: PlanWork::default(),
            row_index: None,
            nitrous_band: 0,
            action: None,
            context: crate::ai_controller::Context::default(),
            unstuck_at: 0,
            refused: None,
            jitter: 0.0,
            jitter_at: 0,
            last_reset: 0,
            recovery: crate::ai_controller::Recovery::default(),
            driver_reset: 0,
            target_point: [0.0; 3],
            catchup_at: 0,
            pace: 1.0,
            car468: 1.0,
            contact_timer: 0,
            crest_timer: 0,
            goal: None,
            lead_distance: None,
        }
    }

    /// The planned path as a car about the others holds it: the copy
    /// [`Racer::share_path`] made while the path is still bit for bit that,
    /// else a new one (ours, item 62: one copy a frame, not one for each
    /// racer's list).
    pub fn shared_path(&self) -> std::sync::Arc<[[f32; 3]]> {
        let nodes = &self.route.path.nodes;
        if same_bits(&self.shared_path, nodes) {
            std::sync::Arc::clone(&self.shared_path)
        } else {
            nodes.as_slice().into()
        }
    }

    /// The planned path's shared copy brought up to date (at a frame's end).
    pub fn share_path(&mut self) {
        if !same_bits(&self.shared_path, &self.route.path.nodes) {
            self.shared_path = self.route.path.nodes.as_slice().into();
        }
    }

    /// Forget the route (a restart on the grid): the next frame plans
    /// afresh.
    pub fn reset(&mut self) {
        let skill = self.skill;
        let pace = self.driver.longitudinal.pace;
        let seed = self.seed;
        *self = Racer::new(skill, pace, seed);
    }

    /// The route context (`0x428720`): the car kept on its collection or its
    /// node, else a node reacquired (`virtual30(1)`, `0x42CDC0`); a drag's
    /// default lane (`0x4242D0`); the collection refreshed (`0x428030`).
    /// Whether it stands: a node, a collection, and the car not past its
    /// last element.
    pub(crate) fn context_build(
        &mut self,
        world: &RacerWorld,
        car: &RacerCar,
        race: &RaceView,
    ) -> bool {
        let network = world.network;
        let plan_car = car.plan_car();
        let lane = self.request.lane;
        let selected = if self.route.collection.elements.is_empty() {
            None
        } else {
            still_on(&mut self.route, &plan_car, lane)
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
            // The controller's `virtual30(1)` (`0x42CDC0`).
            let old = self.route.node.map(|node| (node, self.route.forward));
            self.route.collection.elements.clear();
            self.route.collection.records.clear();
            self.route.collection.ad = -1;
            self.route.collection.ae = -1;
            self.route.path.clear();
            let search = car.search_car();
            let mode = if race.modes.drag { 2 } else { 1 };
            let found = acquire_near(
                network,
                world.extents,
                &search,
                mode,
                true,
                search_mask(false, None),
                self.route.forward,
            );
            self.route.node = found;
            if let Some(node) = found {
                if let Some(forward) = reacquired_direction(
                    network,
                    old,
                    node,
                    &search,
                    race.race_route,
                    race.racing(),
                ) {
                    self.route.forward = forward;
                }
            }
        }
        let Some(node) = self.route.node else {
            return false;
        };
        let modes = race.modes;
        // A drag's default action (`0x4242D0`): a request off lanes 2 to 9
        // takes the nearest lane 2 to 5 at the car (`0x420ED0`, `0x40F4A0`).
        if modes.drag && !(2..=9).contains(&self.request.lane) {
            if let Some(lane) = drag_lane(network, node, self.route.forward, car.position) {
                self.request = Request {
                    lane,
                    offset: 0.0,
                    slope: crate::ai_planner_tables::AVOID_GAIN_MAX,
                };
            }
        }
        let lane = self.request.lane;
        use crate::ai_controller::Goal;
        let mut policy = RoadPolicy {
            network,
            through_only: matches!(self.goal, Some(Goal::Pace { .. } | Goal::Chase { .. })),
            lead: match self.goal {
                Some(Goal::Lead { .. }) => Some(self.lead_distance.unwrap_or(f32::MAX)),
                _ => None,
            },
            context: GoalContext {
                descriptor_type: 2,
                track_gate: race.track_gate,
                race_ticks: i64::from(race.tick),
                start_gate: race.start_gate,
                // `0x4018F0` on the drag flag (`0x413D98`): a drag's type-4
                // fork by the request's lane, not a draw.
                setup_mode: race.modes.drag,
                lane,
                skill: self.skill,
            },
            thresholds: world.thresholds,
            seed: &mut self.seed,
            words: &mut self.words,
            overflow: &mut self.overflow,
        };
        let input = RefreshInput {
            network,
            intersections: world.intersections,
            car: car.position,
            lane,
            selected,
            node,
            reverse: !self.route.forward,
            distance: reach(plan_car.speed),
            modes,
            // `0x428030`'s keep: the controller's `virtual28`, which the
            // race and drag controllers (vtables `0x785370`, `0x785518`)
            // answer with `0x570A60`, true: twenty elements behind the car
            // kept (ten in free roam or an outrun), as traffic (`0x785428`,
            // `0x404800`, false) does not. Until 2026-12-10 the racers kept
            // none, and a special turn's trim (`0x422220`) within its reach
            // of the car emptied the collection: the route lost, a reset
            // (the racers' sweep, 4141's three at node 1027:32).
            keep_behind: true,
            // `0x40AA20` by `0x89E7E3` and `0x89010C`, as every other rule
            // Street X changes. False until 2026-12-26.
            decay_override: race.street,
            tuning: world.collection,
        };
        refresh_collection(&mut self.route, &input, &mut policy);
        // The lane shift (`0x428A8D`): a racer's request off a lane its
        // active element lacks, or one ending within the collection, to
        // the first permitted within 3; with none it keeps its request.
        if let Ok(active) = usize::try_from(self.route.collection.ad) {
            let permit = self.lane_permit(
                network,
                Some(active),
                3,
                race.modes.drag,
                race.track,
                race.backward,
                f64::from(car.coord),
            );
            let seed = &mut self.seed;
            let mut draw = || {
                let (state, value) = crate::ai_collection::random(*seed, 1.0);
                *seed = state;
                value
            };
            if let Some(lane) =
                crate::ai_actions::lane_shift(self.request.lane, &permit, &mut draw, 2, &|| None)
            {
                self.request.lane = lane;
            }
        }
        let elements = &self.route.collection.elements;
        let Some(last) = elements.last() else {
            return false;
        };
        // The car strictly past the last element stops the racer; equal
        // does not.
        own_row(&self.route.collection, &plan_car).is_some_and(|row| row.coord <= last.coord)
    }

    /// The connection cache's cleanup (`0x41D0E0`, at `0x42AF45` on each
    /// full planning, before the route context; N57b B16): a valid entry
    /// not kept (bit 2) stays only while the collection holds an element on
    /// its connection's raw second end (`0x5D3F80`, `0x411C80`: the
    /// element's route and node); otherwise its valid bit clears.
    /// A new scripted goal (`0x402070`'s teardown first): goal 5's pins
    /// dropped when another kind replaces it (slot 18, `0x404970`); a
    /// retarget of goal 5 keeps them.
    pub fn set_goal(&mut self, goal: Option<crate::ai_controller::Goal>) {
        use crate::ai_controller::Goal;
        let chasing = |g: &Option<Goal>| matches!(g, Some(Goal::Chase { .. }));
        if chasing(&self.goal) && !chasing(&goal) {
            crate::ai_chase::unpin(&mut self.words);
        }
        self.goal = goal;
    }

    /// `0x41E540`: the shortest way to the leader `target` within 400 m of
    /// road, from the car along its velocity (its forward under 1 m/s),
    /// else the reverse; found, the controller on its start node and way,
    /// its collection reset (`0x411BE0`) and the way's choices pinned. The
    /// aim is the leader's controller's node where it has one, else its
    /// car's place (`ai_chase::aim`): the player's is its tracker's (item
    /// 160, N87 c), none when it has no tracker.
    pub(crate) fn chase_hook(
        &mut self,
        network: &crate::ai_collection::Network,
        roads: &crate::ai_chase::Roads,
        car: &RacerCar,
        s: &crate::ai_controller::Surroundings,
        target: i32,
    ) {
        let Some(leader) = s.others.iter().find(|o| o.id == target) else {
            return;
        };
        let forward = [car.heading.cos(), car.heading.sin()];
        let (way, states) = crate::ai_chase::chase(
            network,
            roads,
            car.position,
            [car.velocity[0], car.velocity[1]],
            forward,
            car.speed(),
            crate::ai_chase::aim(network, leader.node, leader.position),
        );
        self.work.states += states;
        let Some(way) = way else {
            return;
        };
        self.route.node = Some(way.start);
        self.route.forward = way.start_forward;
        crate::ai_route::reset_collection(&mut self.route.collection);
        crate::ai_chase::pin(&mut self.words, &way.choices);
    }

    pub(crate) fn cache_cleanup(&mut self, endpoints: &[[i16; 2]]) {
        let elements = &self.route.collection.elements;
        let present: Vec<u32> = self
            .words
            .iter()
            .filter(|w| *w & 1 != 0 && *w & 4 == 0)
            .map(|w| (w >> 4) & 0x1FFF)
            .filter(|&id| {
                endpoints.get(id as usize).is_some_and(|&[route, node]| {
                    route >= 0
                        && elements
                            .iter()
                            .any(|e| e.segment == i32::from(route) && e.index == i32::from(node))
                })
            })
            .collect();
        crate::ai_collection::cache_cleanup(&mut self.words, &present);
    }

    /// The road goal's controls (`0x41C5E0` through `0x4204D0`), the
    /// current action's fields into the driver (`0x4054A0`): the route's
    /// lane speed at the racer's coordinate (an ordinary racer's moved by
    /// its jitter, `0x41C6E0`) by its skill's scale and the catch-up, or the
    /// action's own speed, at most the goal's cap.
    fn controls(
        &mut self,
        world: &RacerWorld,
        car: &RacerCar,
        race: &RaceView,
        s: &crate::ai_controller::Surroundings,
    ) {
        let collection = &self.route.collection;
        let elements = &collection.elements;
        let row = own_row(collection, &car.plan_car());
        self.row_index = row.as_ref().map(|row| row.index);
        // An empty road (`K+0x0C`): the controls 0, 0, 0, 1.
        if self.route.node.is_none() || elements.is_empty() {
            self.target_speed = 0.0;
            self.driver.brake_lock = 0.0;
            self.third = 0.0;
            self.enabled = true;
            return;
        }
        // The racer's coordinate: its row's, else its projection on the
        // request's lane (`0x419BC0`), else 0.
        let coordinate = match self.context.active.and_then(|i| self.context.rows.get(i)) {
            Some(own) => own.coord,
            None => crate::ai_route::project(collection, car.position, self.request.lane)
                .map_or(0.0, |(_, coord, _)| coord),
        };
        // `0x41C6E0`'s jitter, redrawn past the tuning's cadence.
        let now = i64::from(race.tick);
        let (jitter, seed, drawn) = crate::ai_pace::jitter_update(
            world.tuning,
            self.skill,
            crate::ai_actions::age(now, self.jitter_at),
            f64::from(world.tuning.jitter_cadence),
            self.jitter,
            self.seed,
        );
        if drawn {
            self.jitter = jitter;
            self.seed = seed;
            self.jitter_at = now;
        }
        let action = self.action.as_ref();
        let mut input = SpeedInput {
            raw_skill: self.skill,
            street: race.street,
            drag: race.modes.drag,
            coordinate,
            jitter: self.jitter,
            lane: self.request.lane,
            // An outrun's road speed by the career's stage and the racer's
            // place (`0x41C7E4`: the leader's row, `+0x0A` 1).
            outrun: s.race_type == 7,
            career_gate: s.career_stage.is_some(),
            stage: s.career_stage.unwrap_or(0),
            participant_byte_a: s.catchup.place.clamp(0, 255) as u8,
            automatic: action.is_none_or(|a| a.automatic),
            action_speed: action.map_or(0.0, |a| a.speed),
            action_second: action.map_or(0.0, |a| a.second),
            action_third: action.map_or(0.0, |a| a.third),
            action_fourth: u8::from(action.is_none_or(|a| a.enabled)),
            // `K+0x770` (`0x4172D0`, N57b B02).
            catchup: self.pace,
            ..SpeedInput::default()
        };
        // The goal's cap (`virtual4C`): a pace's `0x40DC00` on its target,
        // the road goal's 1e9.
        if let Some(crate::ai_controller::Goal::Pace { target, .. }) = self.goal {
            if let Some(o) = s.others.iter().find(|o| o.id == target) {
                let d = (c(o.position[0]) - c(car.position[0]))
                    .hypot(c(o.position[1]) - c(car.position[1])) as f32;
                input.goal_cap = crate::ai_controller::pace_cap(true, d, o.speed);
            }
        }
        // The route's speed is asked at the coordinate the branch chose.
        let at = dispatch(world.tuning, &input).coordinate;
        input.route = route_speed(elements, c(at), self.request.lane);
        let controls = dispatch(world.tuning, &input);
        self.target_speed = controls.target;
        self.driver.brake_lock = controls.second;
        self.third = controls.third;
        self.enabled = controls.fourth != 0;
    }

    /// A drag's start delay (`0x42C0C0`): drawn once from the skill row's
    /// range; before the go, the countdown's last `-delay` seconds rev the
    /// car (the controls 100, 0, 0, 1). Returns the controls that replace
    /// the goal's this frame, with the action skipped.
    fn drag_prefix(&mut self, world: &RacerWorld, race: &RaceView) -> Option<(f32, bool)> {
        if !race.modes.drag {
            return None;
        }
        if self.delay == 0.0 {
            let row =
                &world.tuning.rows[(self.skill.max(0) as usize).min(world.tuning.rows.len() - 1)];
            let (state, delay) = crate::ai_actions::drag_delay(
                self.seed,
                row.floats[DRAG_DELAY_LOW],
                row.floats[DRAG_DELAY_HIGH],
            );
            self.seed = state;
            self.delay = delay;
        }
        let elapsed = if race.stage == 4 {
            -race.countdown
        } else {
            -1.0
        };
        if self.delay >= 0.0 && elapsed < self.delay {
            return Some((0.0, false));
        }
        if self.delay < 0.0 && race.countdown < -self.delay && race.stage != 4 {
            return Some((100.0, true));
        }
        None
    }

    /// The racer's update before its driver (`0x42C0C0`, then `0x42ABD0`):
    /// a drag's start; before the race is live the controls held (0, 0, 0,
    /// 1) with no action; the recovery's windows; the cadence; on a full
    /// planning the action stack (`ai_controller`), on a fast frame the
    /// goal's controls (a Block's execution every frame).
    fn prepare(
        &mut self,
        world: &RacerWorld,
        car: &RacerCar,
        race: &RaceView,
        s: &crate::ai_controller::Surroundings,
    ) {
        self.replanned = false;
        self.full_plan = false;
        self.work = PlanWork::default();
        if let Some((target, enabled)) = self.drag_prefix(world, race) {
            self.row_index = None;
            self.target_speed = target;
            self.enabled = enabled;
            self.action = None;
            return;
        }
        let now = i64::from(race.tick);
        if !race.racing() && !race.modes.drag {
            // `0x42C1D7`: not live, the controls (0, 0, 0, 1) and no
            // action. Ours: the route context is kept up through the
            // countdown, for the route's ground under the car.
            self.action = None;
            if !self.planned {
                self.context_build(world, car, race);
                self.planned = true;
            }
            self.target_speed = 0.0;
            self.driver.brake_lock = 0.0;
            self.third = 0.0;
            self.enabled = true;
            return;
        }
        if race.racing() {
            self.recovery_windows(race, s);
        }
        let lane_speed = self.lane_speed(world.network);
        let schedule = crate::ai_actions::schedule(
            2,
            race.frame,
            now,
            self.last_plan,
            race.slot,
            race.cars,
            race.modes.drag,
            false,
            i32::from(car.mover),
            3,
            self.countdown,
            race.dt,
            self.action.is_some(),
        );
        self.countdown = schedule.timer;
        self.last_plan = schedule.stored_last;
        if schedule.full {
            self.think(world, car, race, s, lane_speed);
            self.planned = true;
            self.replanned = true;
            self.full_plan = true;
        } else if car.mover != 4
            && self
                .action
                .as_ref()
                .is_some_and(|a| a.kind == crate::ai_controller::BLOCK)
        {
            // Block's `virtual10` (`0x570A60`) runs it every frame.
            self.think_fast(world, car, race, s);
            self.replanned = true;
        }
        self.controls(world, car, race, s);
    }

    /// The speed byte of the request's lane on the racer's node (`0x4024F0`,
    /// `0x5EC070`), m/s; 0 with no node.
    fn lane_speed(&self, network: &Network) -> f32 {
        let Some((segment, index)) = self.route.node else {
            return 0.0;
        };
        let lane = self.request.lane;
        network
            .get(&segment)
            .and_then(|s| s.nodes.get(usize::try_from(index).ok()?))
            .and_then(|node| node.speeds.get(usize::try_from(lane).ok()?))
            .map_or(0.0, |&b| f32::from(b))
    }

    /// One frame (`0x42ABD0`, then `0x421030`).
    pub fn frame(
        &mut self,
        world: &RacerWorld,
        car: &RacerCar,
        race: &RaceView,
        s: &crate::ai_controller::Surroundings,
    ) -> Driven {
        self.plan_frame(world, car, race, s);
        self.drive_frame(world, car, race, s)
    }

    /// The controller's half of a frame (`0x42ABD0`), before the car's
    /// nitrous starts (`0x420810`) and the driver reads its stage.
    pub fn plan_frame(
        &mut self,
        world: &RacerWorld,
        car: &RacerCar,
        race: &RaceView,
        s: &crate::ai_controller::Surroundings,
    ) {
        self.lead_distance = match self.goal {
            Some(crate::ai_controller::Goal::Lead { target }) => {
                s.others.iter().find(|o| o.id == target).map(|o| {
                    (c(o.position[0]) - c(car.position[0]))
                        .hypot(c(o.position[1]) - c(car.position[1])) as f32
                })
            }
            _ => None,
        };
        self.prepare(world, car, race, s);
    }

    /// Whether this frame's action asked the boost (`0x40E390` in its
    /// execution on a full planning, for `0x420810` to fire the bottle).
    pub fn boost_asked(&self) -> bool {
        self.replanned && self.action.as_ref().is_some_and(|action| action.boost)
    }

    /// The shared driver's half of a frame (`0x421030`).
    pub fn drive_frame(
        &mut self,
        world: &RacerWorld,
        car: &RacerCar,
        race: &RaceView,
        s: &crate::ai_controller::Surroundings,
    ) -> Driven {
        let plan_car = car.plan_car();
        let level = world.level;
        // `0x415F80` by the car's own mover (N57b B07): the mellow mover's
        // and the belt's look-ahead by their own level curve; the bend's
        // clock the seconds since the go (`0x402000`, N76 T03).
        let sample = target(
            &mut self.route.path,
            &plan_car,
            car.mover,
            3,
            level,
            race.since_go(),
        );
        let point = sample.point;
        self.target_point = point;
        let target_word = i64::from(heading16(
            (c(point[0]) - c(car.position[0])) as f32,
            (c(point[1]) - c(car.position[1])) as f32,
        ));
        let lateral = path_lateral(&self.route.path.nodes, car.position);
        let reset = std::mem::take(&mut self.driver_reset);
        let frame = Frame {
            tick: race.tick,
            dt: race.dt,
            mover: car.mover,
            controller: 3,
            speed: plan_car.speed,
            forward: car.forward_speed,
            target_word,
            body_word: i64::from(plan_car.heading),
            velocity_word: i64::from(heading16(car.velocity[0], car.velocity[1])),
            lateral_word: i64::from(heading16(LATERAL_REACH, lateral as f32)),
            front: car.front_contact,
            slip: car.slip_angle,
            reset,
            forced: false,
            model_flag: car.model_flag,
            street: race.street,
            drag: race.modes.drag,
            alternate: race.modes.alternate,
            drift: race.modes.drift,
            participant: true,
            vehicle_scale: 1.0,
            negate: false,
            contact_steering: None,
        };
        // The traction gate (`0x410040`, N57b B05): the race's start tick
        // (`0x890118`'s `+4`, the go), the racer's result (its participant's
        // `+0x10`) and the slip angle, apart from the wheels' contact.
        let start_tick = if race.racing() {
            race.tick
                .wrapping_sub((f64::from(-race.countdown) * TICKS_PER_SECOND) as u32)
        } else {
            0x7FFF_FFFF
        };
        let traction = crate::ai_driver::traction_gate(
            false,
            2,
            i32::from(s.finished),
            start_tick,
            race.tick,
            f64::from(car.slip_angle),
        );
        let driven = self.driver.frame(&DriverInput {
            frame,
            target: self.target_speed,
            traction_contact: car.wheel_contact,
            descriptor: 2,
            enabled: self.enabled,
            stage: race.stage,
            timer_band: self.nitrous_band,
            contact: contact_steering(car, s.contacts, race.tick),
            traction,
            pairs: car.slips,
        });
        self.driven = Some(driven);
        driven
    }

    /// One frame on the alternative driver (`0x42ABD0`, then `0x416120`): the
    /// same plan and goal, its target speed held to 70 mph (`0x405B60`), the
    /// countdown's hold its forced flag (`+0x23C`).
    pub fn frame_alternative(
        &mut self,
        world: &RacerWorld,
        car: &RacerCar,
        race: &RaceView,
        s: &crate::ai_controller::Surroundings,
        driver: &mut crate::ai_alternative::Alternative,
    ) -> crate::ai_alternative::Output {
        self.plan_frame(world, car, race, s);
        self.drive_alternative(car, race, driver)
    }

    /// The alternative driver's half of a frame (`0x416120`).
    pub fn drive_alternative(
        &mut self,
        car: &RacerCar,
        race: &RaceView,
        driver: &mut crate::ai_alternative::Alternative,
    ) -> crate::ai_alternative::Output {
        use crate::ai_alternative::{slip, target, Input};
        let plan_car = car.plan_car();
        // The bend's clock the seconds since the go (`0x402000`, N76 T03):
        // a three-second countdown no longer brings the bend's change from
        // GO+5 to GO+2.
        let aim = target(
            &self.route.path.nodes,
            car.position,
            [car.velocity[0], car.velocity[1]],
            plan_car.speed,
            plan_car.heading,
            race.since_go(),
        );
        self.target_point = aim.point;
        let bearing = |x: f32, y: f32| f64::from(heading16(x, y)) * f64::from(WORD);
        let input = Input {
            speed: plan_car.speed,
            target_speed: if self.enabled { self.target_speed } else { 0.0 },
            point_bearing: bearing(
                (c(aim.point[0]) - c(car.position[0])) as f32,
                (c(aim.point[1]) - c(car.position[1])) as f32,
            ),
            body_bearing: f64::from(plan_car.heading) * f64::from(WORD),
            velocity_bearing: bearing(car.velocity[0], car.velocity[1]),
            slip: slip(plan_car.heading, car.velocity[0], car.velocity[1]),
            path_tangent: aim.tangent,
            dt: f64::from(race.dt),
            forced: race.stage == 3,
        };
        driver.frame(&input)
    }
}

/// The contact the shared driver steers by (`0x42175D`, N57b B09):
/// the first of the car's contacts (`0x5A0820`'s order) begun over 0.6 s
/// ago and touched within 0.1 s, against a car under 26.8 m/s (`0x592C60`)
/// or the world's wall (`0x5A0160`), its side in the car's motion frame
/// (`0x591FC0`).
pub fn contact_steering(
    car: &RacerCar,
    contacts: &[crate::ai_controller::Touching],
    tick: u32,
) -> Option<crate::ai_driver::Contact> {
    let word = i64::from(heading16(car.heading.cos(), car.heading.sin()));
    let speed = car.speed();
    contacts.iter().find_map(|touch| {
        let local = crate::ai_driver::contact_local(
            car.velocity,
            car.forward_speed,
            word,
            [touch.point[0], touch.point[1]],
            [car.position[0], car.position[1]],
        );
        let contact = crate::ai_driver::Contact {
            start_age: crate::ai_driver::elapsed(tick, touch.start),
            end_age: crate::ai_driver::elapsed(tick, touch.last),
            car_pair: touch.car.is_some(),
            other_speed: touch.car.map_or(0.0, |(_, speed)| f64::from(speed)),
            type3_slow: touch.wall,
            local_x: f64::from(local[0]),
        };
        crate::ai_driver::contact_override(&contact, speed).map(|_| contact)
    })
}

/// The skill row's drag start delay's range (`+0x548`, `+0x54C`).
const DRAG_DELAY_LOW: usize = 4;
const DRAG_DELAY_HIGH: usize = 5;
/// `0x784240`: an angle word's radians.
const WORD: f32 = 9.587_380_2e-5;

/// A drag's lane at `position` (`0x40F4A0` from `0x420ED0`): the nearest
/// available lane 2 to 5 of the node's (6 to 9 handed back as 2 to 5
/// against the node's direction), or none.
pub(crate) fn drag_lane(
    network: &Network,
    node: (i32, i32),
    forward: bool,
    position: [f32; 3],
) -> Option<i32> {
    let segment = network.get(&node.0)?;
    let index = usize::try_from(node.1).ok()?;
    let here = segment.nodes.get(index)?;
    let previous = index
        .checked_sub(1)
        .and_then(|k| segment.nodes.get(k))
        .map(|n| n.direction);
    // `segment+0x82 + lane`.
    let available: [bool; 10] = std::array::from_fn(|lane| segment.available(0x82 + lane));
    let nearest = crate::ai_actions::nearest_lane(
        [position[0], position[1]],
        here.xy,
        here.direction,
        previous,
        i32::from(!forward),
        here.widths,
        &here.lanes,
        &available,
        (255, 255),
        true,
    );
    (nearest.lane != -1).then_some(nearest.lane)
}

/// `0x404AF0`: the car's lateral offset from its planned path, on the first
/// segment it has not passed the start of (the first when it is behind
/// it): the offset along the segment's right normal, wide. One point gives
/// the distance to it; none, 0.
pub fn path_lateral(points: &[[f32; 3]], p: [f32; 3]) -> f64 {
    match points.len() {
        0 => return 0.0,
        1 => {
            let d = |k: usize| c(p[k]) - c(points[0][k]);
            return (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt();
        }
        _ => {}
    }
    let sub = |a: [f32; 3], b: [f32; 3]| {
        [
            (c(a[0]) - c(b[0])) as f32,
            (c(a[1]) - c(b[1])) as f32,
            (c(a[2]) - c(b[2])) as f32,
        ]
    };
    let dot = |a: [f32; 3], b: [f32; 3]| c(a[0]) * c(b[0]) + c(a[1]) * c(b[1]) + c(a[2]) * c(b[2]);
    let mut relative = sub(p, points[0]);
    let mut segment = sub(points[1], points[0]);
    if dot(segment, relative) > 0.0 {
        let mut k = 2;
        while k < points.len() {
            let next_segment = sub(points[k], points[k - 1]);
            let next_relative = sub(p, points[k - 1]);
            if dot(next_segment, next_relative) <= 0.0 {
                break;
            }
            segment = next_segment;
            relative = next_relative;
            k += 1;
        }
    }
    // `0x43D1E0` against (0, 0, 1), then `0x43CF10`.
    let normal = [segment[1], -segment[0], 0.0f32];
    let length = (c(normal[0]) * c(normal[0]) + c(normal[1]) * c(normal[1])).sqrt();
    let unit = if length != 0.0 {
        let inverse = 1.0 / length;
        [
            (c(normal[0]) * inverse) as f32,
            (c(normal[1]) * inverse) as f32,
        ]
    } else {
        [1.0, 0.0]
    };
    c(unit[0]) * c(relative[0]) + c(unit[1]) * c(relative[1])
}

/// A steering word (`D+0x1E0`) as the front wheels' angle, radians,
/// positive to the left (`0x784248`: 360/65536 degrees a step, past 180
/// negative).
pub fn steering_radians(word: u16) -> f32 {
    let mut degrees = f64::from(word) * (360.0 / 65536.0);
    if degrees > 180.0 {
        degrees -= 360.0;
    }
    degrees.to_radians() as f32
}

/// The driver's outputs as the port's vehicle takes them: the gas and the
/// brake as written, the gear request (`D+0x1E4`) as the gearbox's
/// (`0x5ABBF0` into `ChangeGear`, `0x5AA960`: reverse its own gear), the
/// countdown's neutral (1) as the race's hold too, the handbrake, and the
/// steering word as the wheels' angle.
pub fn drive_input(driven: &Driven, manual: bool) -> crate::vita_vehicle::DriveInput {
    crate::vita_vehicle::DriveInput {
        throttle: driven.gas,
        brake_reverse: driven.brake,
        steer: 0.0,
        handbrake: if driven.handbrake != 0 { 1.0 } else { 0.0 },
        nitrous: 0.0,
        manual,
        shift: 0,
        handbrake_clutch: false,
        // The shared driver writes no clutch flag (`T+0x74`, N76 C01).
        clutch_flag: Some(false),
        held: driven.selector == 1,
        drag: false,
        drag_class: None,
        steer_angle: Some(steering_radians(driven.steering_word)),
        gear_request: Some(driven.selector),
    }
}

/// What a racer reads of a car on the mellow mover (`ai_mellow`): its
/// physics' centre and velocity (`C+0x60`, `+0x70`, the body's, as
/// `0x5A2B60` writes them), the forward speed (`+0x42C`), the wheels'
/// contact (`+0x390`) and slips (`Melov8r+0x90`), and the slip angle
/// (`0x591DE0`) on the heading word (`0x43C570`).
pub fn mellow_car(car: &crate::ai_mellow::Mellow, half_width: f32, half_length: f32) -> RacerCar {
    let body = &car.rigid;
    let word = crate::ai_driver::velocity_heading(body.matrix[0], body.matrix[1]);
    RacerCar {
        position: body.position,
        velocity: body.velocity,
        heading: car.heading(),
        forward_speed: car.forward_speed,
        half_width,
        half_length,
        front_contact: car.wheels.contact[0] || car.wheels.contact[1],
        wheel_contact: car.wheels.contact.iter().any(|&down| down),
        slips: std::array::from_fn(|k| (car.wheels.slip[k][0], car.wheels.slip[k][1])),
        slip_angle: crate::ai_driver::slip_angle(
            car.forward_speed,
            i64::from(word),
            body.velocity[0],
            body.velocity[1],
        ),
        coord: 0.0,
        model_flag: false,
        mover: 3,
        participant: false,
    }
}

/// The driver's stored fields as the mellow mover takes them (`0x5AAD90`):
/// the steering word, the gas, the brake and the handbrake, and the gear's
/// request (`virtual20`).
pub fn mellow_controls(driven: &Driven) -> crate::ai_mellow::Controls {
    crate::ai_mellow::Controls {
        steering_word: driven.steering_word,
        gas: driven.gas,
        brake: driven.brake,
        handbrake: f32::from(driven.handbrake),
        selector: driven.selector,
    }
}

/// The collection's tuning for a car (`0x5D4650`, `0x5D4600`): its braking
/// and grip by its performance level, an SUV's own rows, and its drive
/// acceleration curve (`0x5B5380`, the performance's `+0x55C`).
pub fn collection_tuning(
    level: usize,
    suv: bool,
    acceleration: crate::ai_planner::Curve,
) -> CollectionTuning {
    const BRAKING: [f32; 4] = [12.0, 10.6, 9.3, 8.0];
    const BRAKING_SUV: [f32; 4] = [10.0, 9.0, 8.0, 6.0];
    const GRIP: [f32; 4] = [3.7, 3.4, 3.1, 2.8];
    const GRIP_SUV: [f32; 4] = [3.0, 3.0, 3.0, 2.0];
    let level = level.min(3);
    CollectionTuning {
        braking: if suv { BRAKING_SUV } else { BRAKING }[level],
        grip: if suv { GRIP_SUV } else { GRIP }[level],
        acceleration,
    }
}

/// A route's own surface for the hosts' races (ours, tests only): under a
/// point the nearest piece between two of its nodes, its height
/// interpolated along it and its normal by its grade, so a racer's car
/// stands at its route's heights (the locator weighs a height ten times a
/// metre across, `0x783CC4`) where no world is loaded.
#[cfg(test)]
pub(crate) mod route_surface {
    use crate::ai_route::{node_position, RouteFile};
    use std::collections::HashMap;

    const CELL: f32 = 64.0;

    pub(crate) struct RouteSurface {
        pieces: Vec<([f32; 3], [f32; 3])>,
        cells: HashMap<(i32, i32), Vec<usize>>,
    }

    fn cell(x: f32, y: f32) -> (i32, i32) {
        ((x / CELL).floor() as i32, (y / CELL).floor() as i32)
    }

    impl RouteSurface {
        pub(crate) fn of(file: &RouteFile) -> RouteSurface {
            let mut pieces = Vec::new();
            for segment in file.network.values() {
                for pair in segment.nodes.windows(2) {
                    pieces.push((node_position(&pair[0]), node_position(&pair[1])));
                }
            }
            let mut cells: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
            for (k, (a, b)) in pieces.iter().enumerate() {
                let (x0, y0) = cell(a[0].min(b[0]), a[1].min(b[1]));
                let (x1, y1) = cell(a[0].max(b[0]), a[1].max(b[1]));
                for x in x0..=x1 {
                    for y in y0..=y1 {
                        cells.entry((x, y)).or_default().push(k);
                    }
                }
            }
            RouteSurface { pieces, cells }
        }

        fn nearest(
            &self,
            p: [f32; 3],
            pieces: &mut dyn Iterator<Item = usize>,
        ) -> Option<(f32, f32, [f32; 3])> {
            let mut best: Option<(f32, f32, [f32; 3])> = None;
            for k in pieces {
                let (a, b) = &self.pieces[k];
                let d = [b[0] - a[0], b[1] - a[1]];
                let length2 = d[0] * d[0] + d[1] * d[1];
                if length2 < 1e-6 {
                    continue;
                }
                let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / length2).clamp(0.0, 1.0);
                let q = [a[0] + t * d[0], a[1] + t * d[1]];
                let gap = (p[0] - q[0]).hypot(p[1] - q[1]);
                if best.is_none_or(|(g, _, _)| gap < g) {
                    let length = length2.sqrt();
                    let grade = (b[2] - a[2]) / length;
                    let n = [-grade * d[0] / length, -grade * d[1] / length, 1.0];
                    let k = 1.0 / (n[0] * n[0] + n[1] * n[1] + 1.0).sqrt();
                    best = Some((gap, a[2] + t * (b[2] - a[2]), [n[0] * k, n[1] * k, k]));
                }
            }
            best
        }
    }

    impl crate::ai_mellow::Ground for RouteSurface {
        fn under(&self, p: [f32; 3]) -> Option<(f32, [f32; 3])> {
            let (cx, cy) = cell(p[0], p[1]);
            let mut near = Vec::new();
            for x in cx - 1..=cx + 1 {
                for y in cy - 1..=cy + 1 {
                    if let Some(list) = self.cells.get(&(x, y)) {
                        near.extend_from_slice(list);
                    }
                }
            }
            let found = if near.is_empty() {
                self.nearest(p, &mut (0..self.pieces.len()))
            } else {
                self.nearest(p, &mut near.into_iter())
            };
            found.map(|(_, z, n)| (z, n))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_planner::Curve;
    use crate::ai_route::{outside_across, parse_route_file, RouteFile};
    use crate::vita_vehicle::{self, VehicleState};

    fn game_file(path: &str) -> Option<Vec<u8>> {
        std::fs::read(format!("../{path}")).ok()
    }

    /// The connection cache's cleanup (`0x41D0E0`, N57b B16): a valid entry
    /// stays while the collection holds its connection's raw second end
    /// (route `+0x0A`, node `+0x06`), a kept entry (bit 2) stays whatever,
    /// and the rest lose only their valid bit.
    #[test]
    fn the_cache_keeps_the_connections_the_collection_still_holds() {
        let mut racer = Racer::new(5, 1.0, 1);
        let word =
            |id: u32, value: u32, kept: bool| (id << 4) | (value << 3) | (u32::from(kept) << 2) | 3;
        racer.words[0] = word(1, 1, false);
        racer.words[1] = word(2, 0, false);
        racer.words[2] = word(3, 1, true);
        racer.words[3] = word(4, 1, false) & !1;
        racer.words[4] = word(5, 1, false);
        // Connection 1 ends on route 7's node 3, held; 2 on node 4, not; 5
        // has no route.
        let endpoints = [[0, 0], [7, 3], [7, 4], [8, 0], [7, 3], [-1, 3]];
        let element = |segment: i32, index: i32| {
            crate::ai_collection::Element::new(
                crate::ai_planner::Node::default(),
                0.0,
                0.0,
                false,
                segment,
                index,
                [0.0; 5],
                -1,
            )
        };
        racer.route.collection.elements = vec![element(7, 2), element(7, 3), element(8, 4)];
        let before = racer.words;
        racer.cache_cleanup(&endpoints);
        assert_eq!(racer.words[0], before[0], "held");
        assert_eq!(
            racer.words[1],
            before[1] & !1,
            "not held: invalid, the rest kept"
        );
        assert_eq!(racer.words[2], before[2], "kept");
        assert_eq!(racer.words[3], before[3], "already invalid");
        assert_eq!(racer.words[4], before[4] & !1, "no route");
        // An empty collection holds nothing.
        racer.route.collection.elements.clear();
        racer.cache_cleanup(&endpoints);
        assert_eq!(racer.words[0], before[0] & !1);
        assert_eq!(racer.words[2], before[2]);
    }

    fn route_file(region: &str, name: &str) -> Option<RouteFile> {
        let data = game_file(&format!("nfsu2/TRACKS/ROUTESL4R{region}/{name}"))?;
        Some(parse_route_file(&data).unwrap())
    }

    /// What the racer reads of the port's car on flat ground.
    fn racer_car(
        state: &VehicleState,
        config: &vita_vehicle::VehicleConfig,
        p: [f32; 2],
    ) -> RacerCar {
        let v = state.world_velocity();
        let slips = std::array::from_fn(|k| {
            let w = &state.wheels[k];
            let lateral = w.contact_speed * w.slip_angle.tan().clamp(-10.0, 10.0);
            (w.longitudinal_slip, lateral)
        });
        RacerCar {
            position: [p[0], p[1], state.z],
            velocity: [v[0], v[1], state.vertical_speed],
            heading: state.heading,
            forward_speed: state.longitudinal_speed,
            half_width: config.body[1] * 0.5,
            half_length: config.body[0] * 0.5,
            front_contact: state.wheels[0].in_contact || state.wheels[1].in_contact,
            wheel_contact: state.wheels.iter().any(|w| w.in_contact),
            slips,
            slip_angle: state.slip_angle,
            coord: 0.0,
            model_flag: false,
            mover: 1,
            participant: false,
        }
    }

    /// The centre line's own offset goes back to 0 at 0.2 m a metre in
    /// Street X and 0.04 elsewhere (`0x40AA20`: `0x89E7E3` or `0x89010C`
    /// takes `0x783CC0`, else `0x783CBC`), as the collection is extended.
    #[test]
    fn street_x_gives_the_centre_offset_back_five_times_faster() {
        let Some(file) = route_file("G", "Routes4705F.bin") else {
            return;
        };
        let Some(globalb) = game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let tuning = AiTuning::from_globalb(&globalb).expect("the tuning chunk");
        let network = &file.network;
        let (_, route) = network.iter().max_by_key(|(_, s)| s.nodes.len()).unwrap();
        let curve = Curve {
            min: 0.0,
            reciprocal: 0.01,
            values: vec![3.0, 3.0],
        };
        let collection = collection_tuning(0, false, curve);
        let world = RacerWorld {
            network,
            extents: &file.extents,
            intersections: &file.intersections,
            tuning: &tuning,
            thresholds: &tuning.thresholds,
            collection: &collection,
            level: 0.0,
            endpoints: &file.endpoints,
            roads: &file.roads,
        };
        let config = vita_vehicle::tests::canon_config();
        for (street, rate) in [(false, 0.04f32), (true, 0.2)] {
            let race = RaceView {
                tick: 0,
                dt: 1.0 / 60.0,
                frame: 0,
                slot: 0,
                cars: 1,
                stage: 4,
                race_route: false,
                modes: RaceModes::default(),
                street,
                countdown: -20.0,
                track: 0,
                backward: false,
                start_gate: false,
                track_gate: -1.0,
            };
            let at = |node: usize| {
                let n = &route.nodes[node];
                let heading = f32::from(n.direction[1]).atan2(f32::from(n.direction[0]));
                racer_car(&VehicleState::at(0.0, heading, 800.0), &config, n.xy)
            };
            let mut racer = Racer::new(5, 1.0, 0x1234_5678);
            assert!(racer.context_build(&world, &at(0), &race));
            let tail = racer.route.collection.elements.last_mut().unwrap();
            tail.extra[0] = 2.4;
            let from = tail.coord;
            assert!(racer.context_build(&world, &at(3), &race));
            let elements = &racer.route.collection.elements;
            let next = elements.iter().find(|e| e.coord > from).unwrap();
            let wanted = 2.4 - rate * (next.coord - from);
            assert!(
                (next.extra[0] - wanted).abs() < 1e-3,
                "street {street}: {} m on, {} of {wanted}",
                next.coord - from,
                next.extra[0]
            );
        }
    }

    /// S9's core on the original's files: a skill-5 racer drives the canon
    /// 240SX (`vita_vehicle`'s fixture) from the speedway's (4705) longest
    /// route's first node, flat ground, 60 frames a second and two physics
    /// steps a frame. For its first 12 s it plans along the route, node to
    /// node, and keeps within 6 m of a node's road. Past that the speedway's
    /// nodes ask 100 m/s and its first fast corner takes the full-physics car
    /// wide: the original's ordinary racer runs the mellow mover (N10 a),
    /// whose grip this car does not have.
    #[test]
    fn a_racer_drives_the_speedway() {
        let Some(file) = route_file("G", "Routes4705F.bin") else {
            return;
        };
        let Some(globalb) = game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let tuning = AiTuning::from_globalb(&globalb).expect("the tuning chunk");
        let network = &file.network;
        let (_, route) = network.iter().max_by_key(|(_, s)| s.nodes.len()).unwrap();
        let start = route.nodes[0];
        let heading = (f64::from(start.direction[1])).atan2(f64::from(start.direction[0])) as f32;
        let collection = collection_tuning(
            0,
            false,
            Curve {
                min: 0.0,
                reciprocal: 0.01,
                values: vec![3.0, 3.0],
            },
        );
        let world = RacerWorld {
            network,
            extents: &file.extents,
            intersections: &file.intersections,
            tuning: &tuning,
            thresholds: &tuning.thresholds,
            collection: &collection,
            level: 0.0,
            endpoints: &file.endpoints,
            roads: &file.roads,
        };
        let config = vita_vehicle::tests::canon_config();
        let mut state = VehicleState::at(0.0, heading, 800.0);
        let mut p = start.xy;
        let mut racer = Racer::new(5, 1.0, 0x1234_5678);
        let mut travelled = 0.0f64;
        let mut worst_outside = f64::MIN;
        let mut nodes = Vec::new();
        for frame in 0..(60 * 12) {
            let car = racer_car(&state, &config, p);
            let race = RaceView {
                tick: (frame * 4000 / 60) as u32,
                dt: 1.0 / 60.0,
                frame: i64::from(frame),
                slot: 0,
                cars: 1,
                stage: 4,
                race_route: false,
                modes: RaceModes::default(),
                street: false,
                // The go at tick 0: the seconds since it, negated.
                countdown: -(frame as f32 / 60.0),
                track: 0,
                backward: false,
                start_gate: false,
                track_gate: -1.0,
            };
            let driven = racer.frame(&world, &car, &race, &Default::default());
            let input = drive_input(&driven, false);
            for _ in 0..2 {
                vita_vehicle::step(&mut state, &config, input, [Some(0.0); 4], 1.0 / 120.0);
                let v = state.origin_velocity(config.yaw_centre());
                p[0] += v[0] / 120.0;
                p[1] += v[1] / 120.0;
                travelled += f64::from(v[0].hypot(v[1])) / 120.0;
            }
            if let Some(node) = racer.route.node {
                if nodes.last() != Some(&node) {
                    nodes.push(node);
                }
            }
            // How far outside the nearest node's road the car stands.
            let nearest = network
                .values()
                .flat_map(|s| s.nodes.iter())
                .min_by(|a, b| {
                    let d = |n: &crate::ai_planner::Node| (n.xy[0] - p[0]).hypot(n.xy[1] - p[1]);
                    d(a).total_cmp(&d(b))
                })
                .unwrap();
            worst_outside = worst_outside.max(outside_across(nearest, p));
        }
        println!(
            "travelled {travelled:.0} m, {:.1} m/s, worst outside {worst_outside:.2} m, {} nodes",
            state.speed(),
            nodes.len()
        );
        assert!(travelled > 250.0, "{travelled}");
        // 3.54 m until first gear's reaction (`0x5AA8E7`, DRAG_SHIFTS A):
        // first keeps its revs, the driven wheels slip longer and the Auto
        // holds first while they do (`0x5AAA5C`), 8.09 m since.
        assert!(worst_outside < 9.0, "{worst_outside}");
        assert!(nodes.len() >= 5, "{nodes:?}");
        assert!(racer.target_speed > 50.0);
    }

    /// A race's car plans as one (`+0x1C`, the race entry `0x60BEA0`
    /// reads): its planner takes a drift's 5 m tolerance and meets its lane
    /// bounds (`0x420D40`, `0x41D530`, `0x40FC80`); a car without one,
    /// traffic's, does not.
    #[test]
    fn a_race_car_plans_as_a_participant() {
        let traffic = RacerCar {
            position: [0.0, 0.0, 0.0],
            velocity: [10.0, 0.0, 0.0],
            heading: 0.0,
            forward_speed: 10.0,
            half_width: 0.9,
            half_length: 2.2,
            front_contact: true,
            wheel_contact: true,
            slips: [(0.0, 0.0); 4],
            slip_angle: 0.0,
            coord: 0.0,
            model_flag: false,
            mover: 3,
            participant: false,
        };
        assert!(!traffic.plan_car().child);
        let racer = RacerCar {
            participant: true,
            ..traffic
        };
        assert!(racer.plan_car().child);
    }

    /// The contact the driver steers by (`0x42175D`, N57b B09): the first
    /// of the car's contacts begun over 0.6 s ago and still touching, a wall
    /// or a slow car; a fast car's or a fresh one's not.
    #[test]
    fn the_driver_steers_from_the_first_held_contact() {
        let car = RacerCar {
            position: [0.0, 0.0, 0.0],
            velocity: [10.0, 0.0, 0.0],
            heading: 0.0,
            forward_speed: 10.0,
            half_width: 0.9,
            half_length: 2.2,
            front_contact: true,
            wheel_contact: true,
            slips: [(0.0, 0.0); 4],
            slip_angle: 0.0,
            coord: 0.0,
            model_flag: false,
            mover: 3,
            participant: false,
        };
        let touch = |start: u32, point: [f32; 3], other: Option<(i32, f32)>| {
            crate::ai_controller::Touching {
                severity: 0.0,
                start,
                last: 10_000,
                point,
                car: other,
                wall: other.is_none(),
            }
        };
        let tick = 10_000;
        // Fresh (0.5 s), a fast car, then a wall held 1 s on the right.
        let contacts = [
            touch(8_000, [2.0, 1.0, 0.0], None),
            touch(6_000, [2.0, 1.0, 0.0], Some((2, 30.0))),
            touch(6_000, [1.0, -1.0, 0.0], None),
        ];
        let contact = contact_steering(&car, &contacts, tick).expect("the wall");
        assert!(!contact.car_pair && contact.type3_slow);
        assert!((contact.start_age - 1.0).abs() < 1e-3);
        let steer = crate::ai_driver::contact_override(&contact, car.speed()).unwrap();
        // The motion frame's x (`0x591FC0`) is positive to the car's left;
        // its sign is the steering's (`0x42175D` negates at or under 0).
        assert!(contact.local_x < 0.0 && steer < 0.0, "{contact:?} {steer}");
        assert!(contact_steering(&car, &contacts[..2], tick).is_none());
        // A face record (the ground, a slope) held 1 s steers nothing: not
        // `0x5A0160`'s.
        let face = [crate::ai_controller::Touching {
            wall: false,
            ..touch(6_000, [1.0, -1.0, 0.0], None)
        }];
        assert!(contact_steering(&car, &face, tick).is_none());
        // A traffic car is a car like any other (`0x592C60`, `0x421810`: no
        // role test): held 1 s under 26.8 m/s it steers the racer away; at
        // 30 m/s it does not (item 200).
        let traffic = crate::car_contact::other_id(crate::car_contact::TRAFFIC_PAIR_KEY + 3);
        assert_eq!(traffic, crate::car_contact::TRAFFIC_OTHER_ID + 3);
        let slow = [touch(6_000, [2.0, 1.0, 0.0], Some((traffic, 20.0)))];
        let contact = contact_steering(&car, &slow, tick).expect("the slow traffic car");
        assert!(contact.car_pair && !contact.type3_slow && contact.other_speed == 20.0);
        let fast = [touch(6_000, [2.0, 1.0, 0.0], Some((traffic, 30.0)))];
        assert!(contact_steering(&car, &fast, tick).is_none());
    }

    /// What a racer did on the mellow mover.
    struct Drive {
        travelled: f64,
        worst_outside: f64,
        nodes: usize,
        speed: f32,
    }

    /// A skill-5 racer on the canon 240SX's mellow mover (N10 a), as the
    /// original's ordinary racer runs, from `file`'s longest segment's first
    /// node over `ground`, 60 frames a second for `seconds`; how far it
    /// strays outside the road counts from `settle` seconds.
    fn drive_mellow(
        file: &RouteFile,
        ground: &dyn crate::ai_mellow::Ground,
        seconds: i32,
        settle: i32,
    ) -> Option<Drive> {
        drive_mellow_at(file, ground, seconds, settle, false)
    }

    /// [`drive_mellow`], in Street X (`street`: its friction circle of two
    /// and the race's street flag) or not.
    fn drive_mellow_at(
        file: &RouteFile,
        ground: &dyn crate::ai_mellow::Ground,
        seconds: i32,
        settle: i32,
        street: bool,
    ) -> Option<Drive> {
        drive_mellow_from(file, ground, seconds, settle, street, None).map(|(drive, _)| drive)
    }

    /// One node a racer passed: where, and the car's lateral to the node's
    /// line then (positive to its right), lane 0's offset (the node's
    /// `+0x22` byte over 128 of the wider width), its widths and its
    /// lane-0 speed byte.
    #[derive(Clone, Debug)]
    struct Passed {
        node: (i32, i32),
        lateral: f32,
        lane0: f32,
        widths: [f32; 2],
        speed: u8,
        car_speed: f32,
    }

    /// [`drive_mellow_at`] from `start`, a segment's node and whether it is
    /// driven against the node's direction, and the nodes it passed.
    fn drive_mellow_from(
        file: &RouteFile,
        ground: &dyn crate::ai_mellow::Ground,
        seconds: i32,
        settle: i32,
        street: bool,
        start: Option<(i32, usize, bool)>,
    ) -> Option<(Drive, Vec<Passed>)> {
        use crate::ai_mellow::{Car, Mellow, MellowSpec};
        let globalb = game_file("nfsu2/GLOBAL/GLOBALB.BUN")?;
        let tuning = AiTuning::from_globalb(&globalb).expect("the tuning chunk");
        let network = &file.network;
        let (start, reverse) = match start {
            Some((segment, at, reverse)) => (*network.get(&segment)?.nodes.get(at)?, reverse),
            None => {
                let (_, route) = network.iter().max_by_key(|(_, s)| s.nodes.len()).unwrap();
                (route.nodes[0], false)
            }
        };
        let heading = (f64::from(start.direction[1])).atan2(f64::from(start.direction[0])) as f32
            + if reverse { std::f32::consts::PI } else { 0.0 };
        let collection = collection_tuning(
            0,
            false,
            Curve {
                min: 0.0,
                reciprocal: 0.01,
                values: vec![3.0, 3.0],
            },
        );
        let world = RacerWorld {
            network,
            extents: &file.extents,
            intersections: &file.intersections,
            tuning: &tuning,
            thresholds: &tuning.thresholds,
            collection: &collection,
            level: 0.0,
            endpoints: &file.endpoints,
            roads: &file.roads,
        };
        // Street X's record: the race mode's changes on it (`0x5B4DC0`'s
        // mode 10, `0x5A77C0`), as a racer's car is built for the race.
        let spec = if street {
            let at = crate::car_suspension::find_record(&globalb, "240SX")?;
            let mut record = globalb[at..at + crate::car_suspension::RECORD_STRIDE].to_vec();
            crate::test_track::race_mode(
                &mut record,
                crate::test_track::Mode::StreetX,
                &[0.0; 10],
                0,
            );
            MellowSpec::from_record(&record, 0x2C0).expect("the 240SX")
        } else {
            MellowSpec::read(&globalb, "240SX").expect("the 240SX")
        };
        let body = vita_vehicle::tests::canon_config().body;
        let p0 = [
            start.xy[0],
            start.xy[1],
            f32::from(start.height) * 0.125 + 5.0,
        ];
        let floor = ground.under(p0).map_or(p0[2] - 5.0, |(z, _)| z);
        let z = floor + spec.radius[0] - (spec.wheels[0][2] - spec.body.cog[2]);
        let mut car = Mellow::new(
            spec,
            5.0,
            [start.xy[0], start.xy[1], z],
            heading,
            &Car::default(),
            ground,
        );
        let mut racer = Racer::new(5, 1.0, 0x1234_5678);
        let mut travelled = 0.0f64;
        let mut worst_outside = f64::MIN;
        let mut nodes = Vec::new();
        let mut passed = Vec::new();
        for frame in 0..(60 * seconds) {
            let view = mellow_car(&car, body[1] * 0.5, body[0] * 0.5);
            let race = RaceView {
                tick: (frame * 4000 / 60) as u32,
                dt: 1.0 / 60.0,
                frame: i64::from(frame),
                slot: 0,
                cars: 1,
                stage: 4,
                race_route: false,
                modes: RaceModes::default(),
                street,
                // The go at tick 0: the seconds since it, negated.
                countdown: -(frame as f32 / 60.0),
                track: 0,
                backward: false,
                start_gate: false,
                track_gate: -1.0,
            };
            let driven = racer.frame(&world, &view, &race, &Default::default());
            let before = car.rigid.position;
            let state = Car {
                tick: race.tick,
                friction: crate::ai_mellow::friction(street, 0),
                ..Car::default()
            };
            car.frame(1.0 / 60.0, &mellow_controls(&driven), &state, ground);
            let p = car.rigid.position;
            travelled += f64::from((p[0] - before[0]).hypot(p[1] - before[1]));
            if let Some(node) = racer.route.node {
                if nodes.last() != Some(&node) {
                    nodes.push(node);
                    if let Some(n) = network
                        .get(&node.0)
                        .and_then(|segment| segment.nodes.get(node.1 as usize))
                    {
                        let d = [f32::from(n.direction[0]), f32::from(n.direction[1])];
                        let length = d[0].hypot(d[1]).max(1e-6);
                        let r = [p[0] - n.xy[0], p[1] - n.xy[1]];
                        let widths = n.widths.map(|w| f32::from(w) / 256.0);
                        let wider = widths[0].max(widths[1]);
                        // Driven against the node's direction, its lane 0
                        // is the reverse one (`ai_planner::mapped`: 1),
                        // across the node's frame.
                        let moving = [p[0] - before[0], p[1] - before[1]];
                        let lane0 = if moving[0] * d[0] + moving[1] * d[1] < 0.0 {
                            -f32::from(n.lanes[1]) / 128.0 * wider
                        } else {
                            f32::from(n.lanes[0]) / 128.0 * wider
                        };
                        passed.push(Passed {
                            node,
                            lateral: (r[0] * d[1] - r[1] * d[0]) / length,
                            lane0,
                            widths,
                            speed: n.speeds[0],
                            car_speed: car.forward_speed,
                        });
                    }
                }
            }
            let outside = off_road(network, [p[0], p[1]]);
            if frame >= 60 * settle {
                worst_outside = worst_outside.max(outside);
            }
            if frame % 120 == 0 {
                println!(
                    "{:>4.1} s: {:>5.1} m/s, gear {}, gas {:.2} brake {:.2}, word {:>6}, outside {outside:>6.2} m, {:>5.0} m, node {:?}",
                    frame as f32 / 60.0,
                    car.forward_speed,
                    car.wheels.gear,
                    driven.gas,
                    driven.brake,
                    driven.steering_word as i16,
                    travelled,
                    racer.route.node
                );
            }
        }
        println!(
            "travelled {travelled:.0} m, {:.1} m/s, worst outside {worst_outside:.2} m, {} nodes",
            car.forward_speed,
            nodes.len()
        );
        Some((
            Drive {
                travelled,
                worst_outside,
                nodes: nodes.len(),
                speed: car.forward_speed,
            },
            passed,
        ))
    }

    /// How far a point lies outside every road of a network: past the
    /// nearest stretch's width on its side, its widths interpolated between
    /// its two nodes (a node's alone misreads junctions and parallel
    /// routes); negative on a road.
    fn off_road(network: &Network, p: [f32; 2]) -> f64 {
        let width = |w: u16| f64::from(w) / 256.0;
        let mut best = f64::MAX;
        for segment in network.values() {
            for pair in segment.nodes.windows(2) {
                let (a, b) = (&pair[0], &pair[1]);
                let d = [c(b.xy[0]) - c(a.xy[0]), c(b.xy[1]) - c(a.xy[1])];
                let length2 = d[0] * d[0] + d[1] * d[1];
                if length2 < 1e-6 {
                    continue;
                }
                let r = [c(p[0]) - c(a.xy[0]), c(p[1]) - c(a.xy[1])];
                let t = ((r[0] * d[0] + r[1] * d[1]) / length2).clamp(0.0, 1.0);
                let q = [r[0] - t * d[0], r[1] - t * d[1]];
                let gap = q[0].hypot(q[1]);
                let right = q[0] * d[1] - q[1] * d[0] > 0.0;
                let lerp = |k: usize| width(a.widths[k]) * (1.0 - t) + width(b.widths[k]) * t;
                let outside = gap - if right { lerp(1) } else { lerp(0) };
                best = best.min(outside);
            }
        }
        best
    }

    use super::route_surface::RouteSurface;

    /// The speedway (4705) on the mellow mover, on its route's own heights.
    /// Its nodes all ask 100 m/s and the driver's lateral cap is compiled
    /// off (`LATERAL_LIMIT` 999), so the racer takes every bend flat out at
    /// the friction circle's 4 g and runs wide where a bend is tighter than
    /// that, at most 14 m, where the full-physics car was 80 m off by 19 s;
    /// on its own look-ahead (`0x415F80` by mover, item 180) it makes
    /// 1,149 m in 40 s.
    #[test]
    fn a_racer_takes_the_speedway_on_the_mellow_mover() {
        let Some(file) = route_file("G", "Routes4705F.bin") else {
            return;
        };
        let Some(drive) = drive_mellow(&file, &RouteSurface::of(&file), 40, 0) else {
            return;
        };
        assert!(drive.travelled > 1100.0, "{}", drive.travelled);
        assert!(drive.nodes >= 40, "{}", drive.nodes);
        assert!(drive.worst_outside < 20.0, "{}", drive.worst_outside);
        assert!(drive.speed > 25.0, "{}", drive.speed);
    }

    /// Street X's 4602 forward (run 0265's race, item 180) on the mellow
    /// mover in Street X: its friction circle of two, the street flag and
    /// the record's race-mode changes (`0x5A77C0`), over the route's own
    /// surface and no walls. A probe that pins what it found on 2026-11-13:
    /// the route asks 100 at every node, so the racer never brakes; at
    /// about 36 m/s its steering word stays near +-1000 and it runs 11 to
    /// 18 m wide at (101 25) and (102 18), the two corners where run 0265's
    /// racers met the barriers and took Get Unstuck lap after lap. On the
    /// raw record (no race mode) it spins at both instead. At 51 s it holds
    /// full lock for 2.5 s and turns back along the route. What canon does
    /// at those corners is not read yet; `cargo test -- --nocapture` prints
    /// the lap.
    ///
    /// *2026-11-14*: what canon does is read (`tools/research-ai-line/
    /// REPORT.md`): it builds the route's speeds at the race's load
    /// (`route_speeds`), 27 to 36 m/s at those corners for a class-3 field,
    /// and the road goal asks the line back at 0.2 m a metre on Street X
    /// (`ai_route::Request::road`, the fields the port had swapped). With
    /// both the racer keeps to its road all lap (0.1 m outside at worst,
    /// where it ran 11 to 18 m wide) at 17 to 20 m/s, and never turns back.
    #[test]
    fn a_racer_takes_street_x_on_the_mellow_mover() {
        let Some(mut file) = route_file("F", "Routes4602F.bin") else {
            return;
        };
        let Some(globalb) = game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let curves = crate::route_speeds::level_curves(&globalb).unwrap();
        crate::route_speeds::build(
            &mut file,
            &crate::route_speeds::Setup {
                level: 3,
                track_type: 4,
                suv: false,
            },
            &curves,
        );
        let Some(drive) = drive_mellow_at(&file, &RouteSurface::of(&file), 60, 5, true) else {
            return;
        };
        eprintln!(
            "Street X: {:.0} m, {} nodes, worst {:.1} m outside, {:.1} m/s at the end",
            drive.travelled, drive.nodes, drive.worst_outside, drive.speed
        );
        assert!(drive.travelled > 1000.0, "{}", drive.travelled);
        assert!(drive.nodes >= 60, "{}", drive.nodes);
        assert!(drive.worst_outside < 2.0, "{}", drive.worst_outside);
    }

    /// A Bayview race's route (4001) on the mellow mover, over the route's
    /// own surface. The turn round onto its route (segment 513 against its
    /// node order) takes it off its node's road at 6 s, where Get Unstuck
    /// (`0x40E7C0`, item 180) backs it round onto the road by 12 s.
    ///
    /// *2026-11-14*: its nodes' speeds are the ones the original builds at
    /// the load (`route_speeds`, class 3, the circuit's type 2), no longer
    /// the file's 100 m/s, which ran it to the governor (130 mph) believing
    /// the original slowed it only at its corner records; from 15 s it keeps
    /// within 0.3 m of a road (2.6 m before) at up to 44 m/s.
    ///
    /// *2026-11-29*: with the junctions linked as the original links them
    /// (`route_speeds`, `0x5E8AF5`), a fork brakes for its slower way: the
    /// minute's 2013 m and 52 nodes are 1901 m and 49, within 0.46 m of the
    /// road.
    /// Where runs 0265 to 0284's racers met the road-edge fences and took
    /// Get Unstuck (item 180): a skill-5 racer on the mellow mover, no
    /// walls, from a few nodes before each place, the route speeds built as
    /// the original builds them; each node passed with the car's lateral to
    /// the node's line (positive right) against lane 0's offset. Whether
    /// the steering alone takes the racer inside the bend past lane 0, as
    /// the runs found them 2 to 8 m (`cargo test the_racers_line --
    /// --nocapture` prints each place).
    ///
    /// Found 2026-11-29, with nothing in the racer's way: free roam's 734
    /// holds lane 0 within 1.2 m; joining 464 from 627 (reversed) it swings
    /// 3.8 m past lane 0 at 464:13, 0.5 m from the road's edge, where run
    /// 0284's Greg met the fence; 4101's 900:9 3.4 m off lane 0, 0.3 m from
    /// the edge (run 0272's Jon); the drift's hairpin 309 on the second lap,
    /// arriving at speed from 301, 7.5 m off lane 0 at 309:4-6, 0.6 m off
    /// the road on the inside at 309:6 (run 0274's three), then 6.5 to 7.8 m
    /// the other way at 309:9-14; the first lap from rest within 1.7 m. The
    /// steering alone takes them there; why is item 180's next read.
    ///
    /// *2026-11-29, later*: the cause was the collection's cleanup kept the
    /// tail's fillers (`0x40A620`, inverted): both laps of 309 within 2.2 m
    /// of lane 0 (the second's worst 1.85 m), 464:8-13 within 0.5 m of its
    /// reverse lane once joined from 627, 900:9 2.0 m off.
    ///
    /// *2026-12-03*: 4101's ramp (segment 900) traced. Lane 0 swings an S
    /// there, 0.7 m right at 900:3, 5.6 m at 900:5, 5.1 m left at 900:9,
    /// and the racer at 28 to 31 m/s cuts it: 5.0 m inside it at 900:6, 2.0
    /// m at 900:9, 7.0 m left of the node's line against the road's 8.1 m,
    /// on the road throughout (1.5 m inside its edge at the worst sample).
    /// The cut is the look-ahead's (`0x7E9D94` by speed, about 30 m here,
    /// times the level's `0x7E9DE4`) under the steering's lock at speed
    /// (`0x7E9E0C`), each canon (`tools/research-ai-line/REPORT.md`, tasks
    /// 1 and 4: no difference in the line): nothing to change unless a run
    /// shows a racer on the fence there again.
    ///
    /// *2026-12-10*: the racers keep the elements behind them as the
    /// original's (`0x428030`'s `virtual28`, ten here: the drive's race type
    /// is free roam's 0). The planner's searches run from the collection's
    /// first element as the original's (`0x4198C0` from 0, called so by
    /// `0x419B20` and `0x41D530`), and on this 295 m loop the kept elements
    /// move the second lap's line: 309's worst 6.10 m off lane 0 at 309:13
    /// (2.16 m keeping none), every pass inside the node's road. The first
    /// lap is unchanged (2.35 m). The drift's own racers (full physics, the
    /// alternative driver) are unchanged on the loop in the racers' sweep.
    #[test]
    fn the_racers_line_through_the_runs_bends() {
        let Some(curves) = game_file("nfsu2/GLOBAL/GLOBALB.BUN")
            .and_then(|globalb| crate::route_speeds::level_curves(&globalb))
        else {
            return;
        };
        // (region, file, level, track type, start, the nodes to report)
        let places: [(
            &str,
            &str,
            usize,
            usize,
            (i32, usize, bool),
            &[(i32, std::ops::RangeInclusive<i32>)],
        ); 4] = [
            (
                "A",
                "RoutesFreeRoam.bin",
                2,
                0,
                (734, 14, false),
                &[(734, 14..=22)],
            ),
            (
                "A",
                "RoutesFreeRoam.bin",
                0,
                0,
                (627, 7, false),
                &[(627, 7..=10), (464, 8..=15)],
            ),
            (
                "A",
                "Routes4101F.bin",
                1,
                2,
                (435, 12, false),
                &[(435, 12..=24), (900, 0..=10), (423, 30..=40)],
            ),
            (
                "C",
                "Routes4311F.bin",
                1,
                1,
                (309, 2, false),
                &[(309, 2..=14)],
            ),
        ];
        let mut found = 0;
        let mut worst_309 = 0.0f32;
        let mut worst_464 = 0.0f32;
        for (region, name, level, track_type, start, report) in places {
            let Some(mut file) = route_file(region, name) else {
                continue;
            };
            crate::route_speeds::build(
                &mut file,
                &crate::route_speeds::Setup {
                    level,
                    track_type,
                    suv: false,
                },
                &curves,
            );
            let ground = RouteSurface::of(&file);
            let Some((drive, passed)) =
                drive_mellow_from(&file, &ground, 25, 0, false, Some(start))
            else {
                println!("{name} {start:?}: no start");
                continue;
            };
            println!("== {name} from {start:?}: {:.0} m", drive.travelled);
            for each in &passed {
                if report
                    .iter()
                    .any(|(segment, range)| each.node.0 == *segment && range.contains(&each.node.1))
                {
                    println!(
                        "  {:?}: lateral {:>6.2} m, lane 0 {:>6.2} m, off lane 0 {:>6.2} m, widths {:.1}/{:.1}, byte {:>3} m/s, car {:>5.1} m/s",
                        each.node,
                        each.lateral,
                        each.lane0,
                        each.lateral - each.lane0,
                        each.widths[0],
                        each.widths[1],
                        each.speed,
                        each.car_speed
                    );
                    found += 1;
                    let off = (each.lateral - each.lane0).abs();
                    match each.node.0 {
                        309 => {
                            worst_309 = worst_309.max(off);
                            assert!(
                                -each.widths[0] < each.lateral && each.lateral < each.widths[1],
                                "{:?} off its road",
                                each.node
                            );
                        }
                        // Past the join (464:14, still coming off 627).
                        464 if each.node.1 <= 13 => worst_464 = worst_464.max(off),
                        _ => {}
                    }
                }
            }
        }
        println!("{found} nodes reported; worst 309 {worst_309:.2} m, 464 {worst_464:.2} m");
        assert!(found >= 40, "{found}");
        assert!(worst_309 < 6.5, "{worst_309}");
        assert!(worst_464 < 1.0, "{worst_464}");
    }

    #[test]
    fn a_racer_drives_a_bayview_race_on_the_mellow_mover() {
        let Some(mut file) = route_file("A", "Routes4001F.bin") else {
            return;
        };
        if let Some(curves) = game_file("nfsu2/GLOBAL/GLOBALB.BUN")
            .and_then(|globalb| crate::route_speeds::level_curves(&globalb))
        {
            crate::route_speeds::build(
                &mut file,
                &crate::route_speeds::Setup {
                    level: 3,
                    track_type: 2,
                    suv: false,
                },
                &curves,
            );
        }
        let longest = file.network.values().max_by_key(|s| s.nodes.len()).unwrap();
        let speeds: Vec<u8> = longest.nodes.iter().map(|n| n.speeds[0]).collect();
        println!(
            "{} segments, longest {} nodes, lane 0 speeds {:?}",
            file.network.len(),
            longest.nodes.len(),
            &speeds[..speeds.len().min(60)]
        );
        let ground = RouteSurface::of(&file);
        let Some(drive) = drive_mellow(&file, &ground, 60, 15) else {
            return;
        };
        assert!(drive.travelled > 1800.0, "{}", drive.travelled);
        assert!(drive.nodes >= 45, "{}", drive.nodes);
        assert!(drive.worst_outside < 1.0, "{}", drive.worst_outside);
        // The speed at the end, wherever the minute ends it: in a bend's
        // braking it is the bend's.
        assert!(drive.speed > 25.0, "{}", drive.speed);
    }
}
