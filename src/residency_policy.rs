//! Which records should be resident, decided from where the car is and
//! where it is going. Pure: rectangles in, actions out, nothing loaded.
//!
//! The rules, in the order they win:
//!
//! 1. **The collision halo.** The record under the car and every record
//!    whose rectangle comes within [`HALO_M`] of it must have physics. That
//!    is what keeps the ground under the wheels: physics for a record is one
//!    or two megabytes and loads long before its visuals. A missing halo
//!    record is always the first load, and the first non-resident record
//!    along the velocity ray within a short reach is the second. Physics is
//!    never held back by a visual budget.
//! 2. **The forward cone.** A sector from the car along its velocity
//!    (its heading below [`MOVING_SPEED`]), half-angle [`CONE_HALF_ANGLE`]
//!    (wider at junction speeds), with a range that grows with speed and the
//!    measured load time so a record is asked for before the car can reach
//!    it. Records the sector touches get visuals, nearest first. Range past
//!    the view distance is the soft preload.
//! 3. **The tail.** Records within [`TAIL_M`] behind the car keep visuals,
//!    so the mirror and a spin do not show a void.
//! 4. **Eviction.** Visuals outside cone and tail are evictable, farthest
//!    behind first, then oldest, and only when a budget asks for it or a
//!    load needs the room. Physics of a record that no longer draws is
//!    dropped once it is outside the halo, the cone, the tail and a
//!    [`PHYSICS_KEEP_M`] disc, cap or no cap; a cap reaches into the keep
//!    disc too, never into the halo. Nothing kept within [`HYSTERESIS_S`]
//!    is evicted on distance, so a turn does not thrash; a cap counts from
//!    the load instead, so what a budget forces out is unchanged.
//! 5. Budgets default to none; [`probe`] reports what caps would have cost,
//!    so the caps can be chosen from hardware runs rather than guessed.

/// Records whose rectangle comes within this of the car must have physics.
pub const HALO_M: f32 = 48.0;
/// Records within this behind the car keep their visuals.
pub const TAIL_M: f32 = 20.0;
/// Physics is kept for records within this, halo or not.
pub const PHYSICS_KEEP_M: f32 = 120.0;
/// Half-angle of the forward cone at speed, radians (35 degrees).
pub const CONE_HALF_ANGLE: f32 = 0.610_865;
/// Half-angle below [`JUNCTION_SPEED`], radians (60 degrees).
pub const JUNCTION_HALF_ANGLE: f32 = 1.047_198;
/// Below this speed the cone opens up, because at a junction the next
/// record could be in any of three directions.
pub const JUNCTION_SPEED: f32 = 8.0;
/// Below this the velocity is noise and the heading gives the direction.
pub const MOVING_SPEED: f32 = 0.35;
/// The cone reaches at least this far whatever the speed.
pub const MIN_CONE_RANGE: f32 = 150.0;
/// And never further than this.
pub const MAX_CONE_RANGE: f32 = 700.0;
/// How long a record is held after the distance rules last kept it, and
/// how long after its load a cap may take it.
///
/// Until 2026-09-24 both counted from the load. A record resident for longer
/// than this then went on the tick a turn swung the cone off it, and came back
/// when the cone swung back: in run 0036, 460 of 1,032 visual loads were for
/// a record evicted under 5 s earlier, with the resident set at 8 to 11 MiB
/// of a 24 MiB cap, so none of it was for room.
pub const HYSTERESIS_S: f32 = 3.0;
/// How far ahead the halo's second look reaches, in seconds of travel.
pub const AHEAD_S: f32 = 1.5;
/// And the least it reaches in metres.
pub const AHEAD_MIN_M: f32 = 20.0;

/// A record's footprint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RecordRect {
    pub record: usize,
    pub min: [f32; 2],
    pub max: [f32; 2],
}

impl RecordRect {
    pub fn centre(&self) -> [f32; 2] {
        [
            (self.min[0] + self.max[0]) * 0.5,
            (self.min[1] + self.max[1]) * 0.5,
        ]
    }

    pub fn contains(&self, p: [f32; 2]) -> bool {
        p[0] >= self.min[0] && p[0] <= self.max[0] && p[1] >= self.min[1] && p[1] <= self.max[1]
    }

    /// The nearest point of the rectangle to `p`. An empty one (Region G's
    /// `R26` and `S24` carry their topology's inverted bounds, `+-FLT_MAX`) is
    /// as far as can be, where `clamp` would panic.
    pub fn closest_point(&self, p: [f32; 2]) -> [f32; 2] {
        [
            p[0].max(self.min[0]).min(self.max[0]),
            p[1].max(self.min[1]).min(self.max[1]),
        ]
    }

    /// Distance from `p` to the rectangle, zero inside it.
    pub fn distance(&self, p: [f32; 2]) -> f32 {
        let q = self.closest_point(p);
        ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt()
    }

    pub fn intersects_disc(&self, centre: [f32; 2], radius: f32) -> bool {
        self.distance(centre) <= radius
    }
}

/// What is resident now, per record.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResidentState {
    pub record: usize,
    pub physics: bool,
    pub visual: bool,
    /// When the record was added, in the caller's clock.
    pub added_at_s: f32,
    /// When the distance rules last kept it: the latest tick it was in the
    /// cone, the tail, the halo or the physics keep disc, from
    /// [`Plan::kept`]. A record never yet kept carries its `added_at_s`.
    pub wanted_at_s: f32,
    pub cpu_bytes: usize,
    pub gpu_bytes: usize,
}

/// Caps the policy evicts to satisfy. `None` means no cap.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Budgets {
    pub visual_gpu_bytes: Option<usize>,
    pub physics_cpu_bytes: Option<usize>,
}

pub struct PolicyInput<'a> {
    pub position: [f32; 2],
    pub velocity: [f32; 2],
    pub heading: f32,
    pub speed: f32,
    /// The renderer's far plane; the cone reaches at least this far.
    pub view_distance: f32,
    /// How long a load has been taking, seconds.
    pub ready_est_s: f32,
    pub now_s: f32,
    pub records: &'a [RecordRect],
    pub resident: &'a [ResidentState],
    pub budgets: Budgets,
    /// GPU bytes the next visual load will need, for headroom.
    pub incoming_gpu_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    LoadPhysics(usize),
    LoadVisual(usize),
    EvictVisual(usize),
    EvictRecord(usize),
}

/// The decision, with the sets it was made from so a log can show them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// In execution order: at most one load, then any evictions.
    pub actions: Vec<Action>,
    pub halo: Vec<usize>,
    pub cone: Vec<usize>,
    pub tail: Vec<usize>,
    /// Every resident record the distance rules keep this tick. The caller
    /// stamps their `wanted_at_s` with now.
    pub kept: Vec<usize>,
    pub cone_range: f32,
    pub direction: [f32; 2],
}

fn travel_direction(input: &PolicyInput<'_>) -> [f32; 2] {
    if input.speed > MOVING_SPEED {
        let length = (input.velocity[0].powi(2) + input.velocity[1].powi(2)).sqrt();
        if length > 1e-6 {
            return [input.velocity[0] / length, input.velocity[1] / length];
        }
    }
    [input.heading.cos(), input.heading.sin()]
}

/// How far the cone reaches: enough that a record asked for now is ready
/// before the car arrives, with a margin, and never less than the view.
pub fn cone_range(speed: f32, ready_est_s: f32, view_distance: f32) -> f32 {
    (30.0 + speed * (ready_est_s * 1.25 + 1.0))
        .clamp(view_distance.max(MIN_CONE_RANGE), MAX_CONE_RANGE)
}

/// Whether a sector (apex, unit direction, half-angle, range) touches the
/// rectangle: the rectangle contains the apex, or one of its nearest point
/// and corners lies within range and within the angle.
pub fn sector_intersects_rect(
    rect: &RecordRect,
    apex: [f32; 2],
    direction: [f32; 2],
    half_angle: f32,
    range: f32,
) -> bool {
    rect.contains(apex)
        || rect.distance(apex) <= range
            && corner_in_sector(rect, apex, direction, half_angle.cos(), range)
}

/// Whether the rectangle's nearest point, a corner or its centre lies within
/// the sector, whose half-angle's cosine is `cos_limit`.
fn corner_in_sector(
    rect: &RecordRect,
    apex: [f32; 2],
    direction: [f32; 2],
    cos_limit: f32,
    range: f32,
) -> bool {
    let candidates = [
        rect.closest_point(apex),
        [rect.min[0], rect.min[1]],
        [rect.min[0], rect.max[1]],
        [rect.max[0], rect.min[1]],
        [rect.max[0], rect.max[1]],
        rect.centre(),
    ];
    candidates.iter().any(|p| {
        let rel = [p[0] - apex[0], p[1] - apex[1]];
        let length = (rel[0].powi(2) + rel[1].powi(2)).sqrt();
        if length > range || length < 1e-6 {
            return length < 1e-6;
        }
        (rel[0] * direction[0] + rel[1] * direction[1]) / length >= cos_limit
    })
}

/// First record along the ray from `origin` that has no physics, within
/// `reach`, stepping `step` metres.
/// `near` has every rectangle within `reach` and a metre of the origin.
fn first_without_physics_along_ray(
    input: &PolicyInput<'_>,
    near: &[(f32, &RecordRect)],
    direction: [f32; 2],
    reach: f32,
    step: f32,
) -> Option<usize> {
    let mut distance = 0.0;
    while distance <= reach {
        let p = [
            input.position[0] + direction[0] * distance,
            input.position[1] + direction[1] * distance,
        ];
        if let Some(record) = record_among(near.iter().map(|&(_, rect)| rect), p) {
            if !has_physics(input.resident, record) {
                return Some(record);
            }
        }
        distance += step;
    }
    None
}

/// The record whose rectangle holds `p`, ties to the nearest centre.
pub fn record_at(records: &[RecordRect], p: [f32; 2]) -> Option<usize> {
    record_among(records.iter(), p)
}

fn record_among<'a>(records: impl Iterator<Item = &'a RecordRect>, p: [f32; 2]) -> Option<usize> {
    records
        .filter(|rect| rect.contains(p))
        .min_by(|a, b| {
            let da = {
                let c = a.centre();
                (c[0] - p[0]).powi(2) + (c[1] - p[1]).powi(2)
            };
            let db = {
                let c = b.centre();
                (c[0] - p[0]).powi(2) + (c[1] - p[1]).powi(2)
            };
            da.total_cmp(&db)
        })
        .map(|rect| rect.record)
}

fn has_physics(resident: &[ResidentState], record: usize) -> bool {
    resident
        .iter()
        .any(|state| state.record == record && state.physics)
}

fn has_visual(resident: &[ResidentState], record: usize) -> bool {
    resident
        .iter()
        .any(|state| state.record == record && state.visual)
}

/// The plan for this tick. See the module doc for the rules.
pub fn plan(input: &PolicyInput<'_>) -> Plan {
    let direction = travel_direction(input);
    let half_angle = if input.speed < JUNCTION_SPEED {
        JUNCTION_HALF_ANGLE
    } else {
        CONE_HALF_ANGLE
    };
    let range = cone_range(input.speed, input.ready_est_s, input.view_distance);

    // The records within any reach below, in the records' order, each with
    // its distance: the plan is made every frame, and each rule measured the
    // whole map again (ours, item 62).
    let ahead = (input.speed * AHEAD_S).max(AHEAD_MIN_M);
    let reach = range.max(PHYSICS_KEEP_M).max(ahead + 1.0);
    let mut near = Vec::with_capacity(input.records.len());
    near.extend(input.records.iter().filter_map(|rect| {
        let nearest = rect.closest_point(input.position);
        // Too far along one axis is too far: most records, without the root.
        if (0..2).any(|axis| (nearest[axis] - input.position[axis]).abs() > reach) {
            return None;
        }
        let distance = rect.distance(input.position);
        (distance <= reach).then_some((distance, rect))
    }));
    let within = |radius: f32| near.iter().filter(move |(distance, _)| *distance <= radius);

    // 1. The halo, nearest first.
    let mut halo = within(HALO_M)
        .map(|&(distance, rect)| (distance, rect.record))
        .collect::<Vec<_>>();
    halo.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let halo = halo
        .into_iter()
        .map(|(_, record)| record)
        .collect::<Vec<_>>();

    // 2. The cone, nearest first along the travel direction.
    let cos_limit = half_angle.cos();
    let mut cone = within(range)
        .filter(|(_, rect)| {
            rect.contains(input.position)
                || corner_in_sector(rect, input.position, direction, cos_limit, range)
        })
        .map(|&(distance, rect)| (distance, rect.record))
        .collect::<Vec<_>>();
    cone.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let cone = cone
        .into_iter()
        .map(|(_, record)| record)
        .collect::<Vec<_>>();

    // 3. The tail.
    let tail = within(TAIL_M)
        .map(|(_, rect)| rect.record)
        .collect::<Vec<_>>();

    let mut actions = Vec::new();

    // The one load this tick: halo physics first, then the ray ahead, then
    // the nearest cone record without visuals.
    let load = halo
        .iter()
        .copied()
        .find(|&record| !has_physics(input.resident, record))
        .map(Action::LoadPhysics)
        .or_else(|| {
            first_without_physics_along_ray(input, &near, direction, ahead, 6.0)
                .map(Action::LoadPhysics)
        })
        .or_else(|| {
            cone.iter()
                .copied()
                .find(|&record| !has_visual(input.resident, record))
                .map(Action::LoadVisual)
        });
    let loading_visual = matches!(load, Some(Action::LoadVisual(_)));
    if let Some(load) = load {
        actions.push(load);
    }

    // 4. Evictions, only to satisfy a cap or to make room for the load.
    let keep_visual = |record: usize| cone.contains(&record) || tail.contains(&record);
    let keep_physics = |record: usize| {
        halo.contains(&record)
            || near
                .iter()
                .any(|(distance, rect)| rect.record == record && *distance <= PHYSICS_KEEP_M)
    };
    let behind = |record: usize| -> f32 {
        input
            .records
            .iter()
            .find(|rect| rect.record == record)
            .map(|rect| {
                let c = rect.centre();
                -((c[0] - input.position[0]) * direction[0]
                    + (c[1] - input.position[1]) * direction[1])
            })
            .unwrap_or(0.0)
    };
    // The distance rules hold a record for the hysteresis after they last
    // kept it; a cap reads age from the load, as it always has.
    let unwanted = |state: &&ResidentState| {
        input.now_s - state.wanted_at_s.max(state.added_at_s) >= HYSTERESIS_S
    };
    let evictable = |state: &&ResidentState| input.now_s - state.added_at_s >= HYSTERESIS_S;

    // Visuals go by distance first, cap or no cap.
    //
    // Until v49 this whole section was gated on the cap, so a record outside
    // the cone and the tail kept its visuals until the resident total pushed
    // past the budget. That was survivable while the budget was measured and
    // dipped below the resident total several times a minute, because each
    // dip forced a round of evictions. v48 fixed the budget at 24 MiB, the
    // dips stopped, and run 0033 held **39 records resident against run
    // 0032's 9.4 mean**: nothing was ever far enough past the cap to trigger
    // a cleanup, so records simply accumulated.
    //
    // Physics rides on that, because a record only drops its physics once
    // its visuals are gone. Merged physics went from 57,820 triangles at the
    // median to 159,629, `physics_merge` from 465 ms worst to 1,025 ms, and
    // ten merges failed to allocate outright at 12.7 MB. `world_cull_ms`
    // went 4.4 to 11.4 and quiet frames went 20.3 ms to 35.5.
    //
    // A record outside the cone, the tail and the halo is behind the car and
    // not coming back into view without a new plan asking for it. Dropping
    // its visuals on distance is what the physics rule below has always done
    // and is what keeps the resident set bounded by geometry rather than by
    // whatever the budget happens to be.
    {
        let mut candidates = input
            .resident
            .iter()
            .filter(|state| {
                state.visual && !keep_visual(state.record) && !keep_physics(state.record)
            })
            .filter(unwanted)
            .collect::<Vec<_>>();
        candidates.sort_by(|a, b| {
            behind(b.record)
                .total_cmp(&behind(a.record))
                .then(a.added_at_s.total_cmp(&b.added_at_s))
        });
        for state in candidates {
            actions.push(Action::EvictVisual(state.record));
        }
    }

    // Then the cap, for anything still resident that the distance rule kept.
    if let Some(cap) = input.budgets.visual_gpu_bytes {
        let dropped = actions
            .iter()
            .filter_map(|action| match action {
                Action::EvictVisual(record) => Some(*record),
                _ => None,
            })
            .collect::<Vec<_>>();
        let mut resident_gpu = input
            .resident
            .iter()
            .filter(|state| state.visual && !dropped.contains(&state.record))
            .map(|state| state.gpu_bytes)
            .sum::<usize>();
        let incoming = if loading_visual {
            input.incoming_gpu_bytes
        } else {
            0
        };
        let mut candidates = input
            .resident
            .iter()
            .filter(|state| {
                state.visual && !keep_visual(state.record) && !dropped.contains(&state.record)
            })
            .filter(evictable)
            .collect::<Vec<_>>();
        candidates.sort_by(|a, b| {
            behind(b.record)
                .total_cmp(&behind(a.record))
                .then(a.added_at_s.total_cmp(&b.added_at_s))
        });
        for state in candidates {
            if resident_gpu + incoming <= cap {
                break;
            }
            actions.push(Action::EvictVisual(state.record));
            resident_gpu = resident_gpu.saturating_sub(state.gpu_bytes);
        }
    }

    // Physics is dropped by distance, cap or no cap: a record with no
    // visuals left, outside the halo, the keep disc, the cone and the tail,
    // is behind the car for good as far as the wheels are concerned, and its
    // triangles are the largest CPU cost a record has. A record that still
    // draws keeps its physics until its visuals go. A cap only makes the
    // same list go further.
    let mut resident_cpu = input
        .resident
        .iter()
        .filter(|state| state.physics)
        .map(|state| state.cpu_bytes)
        .sum::<usize>();
    let mut candidates = input
        .resident
        .iter()
        .filter(|state| {
            state.physics
                && !state.visual
                && !keep_physics(state.record)
                && !keep_visual(state.record)
        })
        .filter(unwanted)
        .collect::<Vec<_>>();
    candidates.sort_by(|a, b| {
        behind(b.record)
            .total_cmp(&behind(a.record))
            .then(a.added_at_s.total_cmp(&b.added_at_s))
    });
    for state in candidates {
        actions.push(Action::EvictRecord(state.record));
        resident_cpu = resident_cpu.saturating_sub(state.cpu_bytes);
    }
    if let Some(cap) = input.budgets.physics_cpu_bytes {
        // Over the cap even after the distant ones went: take records in the
        // keep disc as well, farthest behind first, but never the halo and
        // never one that still draws.
        let mut more = input
            .resident
            .iter()
            .filter(|state| {
                state.physics
                    && !state.visual
                    && !halo.contains(&state.record)
                    && !keep_visual(state.record)
                    && keep_physics(state.record)
            })
            .filter(evictable)
            .collect::<Vec<_>>();
        more.sort_by(|a, b| behind(b.record).total_cmp(&behind(a.record)));
        for state in more {
            if resident_cpu <= cap {
                break;
            }
            actions.push(Action::EvictRecord(state.record));
            resident_cpu = resident_cpu.saturating_sub(state.cpu_bytes);
        }
    }

    let kept = input
        .resident
        .iter()
        .filter(|state| keep_visual(state.record) || keep_physics(state.record))
        .map(|state| state.record)
        .collect::<Vec<_>>();
    Plan {
        actions,
        halo,
        cone,
        tail,
        kept,
        cone_range: range,
        direction,
    }
}

/// How many visual records each candidate GPU cap would have evicted right
/// now **beyond what distance evicts anyway**, for the run log to report
/// until a cap is chosen.
///
/// The baseline subtraction matters. Visuals outside the cone, the tail and
/// the halo are dropped on distance whether or not a budget is set, so the
/// raw count at any cap includes evictions the cap had nothing to do with.
/// Reporting the raw number is how run 0032's probe came to say every cap
/// down to 16 MiB would evict nothing: at the time no eviction happened
/// without a cap at all, so the baseline was zero and the reading was right
/// for the wrong reason. What a cap costs is what it forces on top.
pub fn probe(input: &PolicyInput<'_>, caps: &[usize]) -> Vec<(usize, usize)> {
    let baseline = evictions(input, None);
    caps.iter()
        .map(|&cap| (cap, evictions(input, Some(cap)).saturating_sub(baseline)))
        .collect()
}

/// The visuals `input`'s plan evicts under `budget`.
fn evictions(input: &PolicyInput<'_>, budget: Option<usize>) -> usize {
    let probe_input = PolicyInput {
        budgets: Budgets {
            visual_gpu_bytes: budget,
            physics_cpu_bytes: None,
        },
        ..*input
    };
    plan(&probe_input)
        .actions
        .iter()
        .filter(|action| matches!(action, Action::EvictVisual(_)))
        .count()
}

/// [`probe`] a cap a frame (ours, the push's group 54): run 0205's report
/// step planned all five in one frame. Each step plans its own frame's
/// baseline and one cap on the same input, so each cap reads against the
/// resident set it was planned on: the main loop runs every action of a
/// frame's real plan in that frame, so a baseline kept from an earlier
/// frame would count a visual distance has already dropped. What each cap
/// evicts beyond distance is all the line asks, and four frames' inputs
/// lose nothing of it.
pub struct ProbeRun {
    caps: Vec<usize>,
    next: usize,
    results: Vec<(usize, usize)>,
}

impl ProbeRun {
    pub fn new(caps: &[usize]) -> Self {
        Self {
            caps: caps.to_vec(),
            next: 0,
            results: Vec::with_capacity(caps.len()),
        }
    }

    /// This frame's cap; every cap's evictions after the last.
    pub fn step(&mut self, input: &PolicyInput<'_>) -> Option<Vec<(usize, usize)>> {
        if let Some(&cap) = self.caps.get(self.next) {
            let baseline = evictions(input, None);
            self.results
                .push((cap, evictions(input, Some(cap)).saturating_sub(baseline)));
            self.next += 1;
        }
        (self.next >= self.caps.len()).then(|| std::mem::take(&mut self.results))
    }
}

impl<'a> Clone for PolicyInput<'a> {
    fn clone(&self) -> Self {
        Self { ..*self }
    }
}

impl<'a> Copy for PolicyInput<'a> {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Region G's `R26` and `S24` carry inverted topology bounds: such a
    /// record is never near, and asking does not panic.
    #[test]
    fn an_empty_record_is_never_near() {
        let empty = RecordRect {
            record: 12,
            min: [f32::MAX; 2],
            max: [-f32::MAX; 2],
        };
        assert!(!empty.contains([0.0, 0.0]));
        assert!(!empty.intersects_disc([2100.0, 900.0], 500.0));
        assert!(empty.distance([0.0, 0.0]).is_infinite());
    }

    /// A 3x3 grid of 200 m records, numbered 26..=34 row-major, car in the
    /// middle one (30).
    fn grid() -> Vec<RecordRect> {
        let mut out = Vec::new();
        for row in 0..3 {
            for column in 0..3 {
                out.push(RecordRect {
                    record: 26 + row * 3 + column,
                    min: [column as f32 * 200.0, row as f32 * 200.0],
                    max: [column as f32 * 200.0 + 200.0, row as f32 * 200.0 + 200.0],
                });
            }
        }
        out
    }

    fn input<'a>(
        records: &'a [RecordRect],
        resident: &'a [ResidentState],
        position: [f32; 2],
        velocity: [f32; 2],
    ) -> PolicyInput<'a> {
        let speed = (velocity[0].powi(2) + velocity[1].powi(2)).sqrt();
        PolicyInput {
            position,
            velocity,
            heading: velocity[1].atan2(velocity[0]),
            speed,
            view_distance: 300.0,
            ready_est_s: 0.5,
            now_s: 100.0,
            records,
            resident,
            budgets: Budgets::default(),
            incoming_gpu_bytes: 0,
        }
    }

    fn state(record: usize, physics: bool, visual: bool, added_at_s: f32) -> ResidentState {
        ResidentState {
            record,
            physics,
            visual,
            added_at_s,
            wanted_at_s: added_at_s,
            cpu_bytes: 1_000_000,
            gpu_bytes: 2_000_000,
        }
    }

    /// The plan's sets are what each rule says read over the whole map, an
    /// empty record among them: from anywhere, at any speed.
    #[test]
    fn the_sets_are_each_rule_over_the_whole_map() {
        let mut state_of = 0x2026_1226u32;
        let mut draw = |low: f32, high: f32| {
            state_of = state_of.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            low + (state_of >> 8) as f32 / 16_777_216.0 * (high - low)
        };
        let mut records: Vec<RecordRect> = (26..281)
            .map(|record| {
                let min = [draw(-3000.0, 3000.0), draw(-3000.0, 3000.0)];
                let max = [min[0] + draw(20.0, 420.0), min[1] + draw(20.0, 420.0)];
                RecordRect { record, min, max }
            })
            .collect();
        records.push(RecordRect {
            record: 281,
            min: [f32::MAX; 2],
            max: [-f32::MAX; 2],
        });
        let resident: Vec<ResidentState> = (26..281)
            .step_by(3)
            .map(|record| state(record, record % 2 == 0, record % 5 != 0, 0.0))
            .collect();
        let (mut cones, mut ahead) = (0, 0);
        for step in 0..20_000 {
            let at = [draw(-3200.0, 3200.0), draw(-3200.0, 3200.0)];
            let speed = if step % 4 == 0 { 0.0 } else { draw(0.0, 95.0) };
            let turn = draw(-3.2, 3.2);
            let input = input(
                &records,
                &resident,
                at,
                [speed * turn.cos(), speed * turn.sin()],
            );
            let plan = plan(&input);
            let nearest_first = |keep: &dyn Fn(&RecordRect) -> bool| {
                let mut found: Vec<_> = records
                    .iter()
                    .filter(|rect| keep(rect))
                    .map(|rect| (rect.distance(at), rect.record))
                    .collect();
                found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                found.into_iter().map(|(_, record)| record).collect()
            };
            let halo: Vec<usize> = nearest_first(&|rect| rect.intersects_disc(at, HALO_M));
            let half_angle = if input.speed < JUNCTION_SPEED {
                JUNCTION_HALF_ANGLE
            } else {
                CONE_HALF_ANGLE
            };
            let cone: Vec<usize> = nearest_first(&|rect| {
                sector_intersects_rect(rect, at, plan.direction, half_angle, plan.cone_range)
            });
            let tail: Vec<usize> = records
                .iter()
                .filter(|rect| rect.intersects_disc(at, TAIL_M))
                .map(|rect| rect.record)
                .collect();
            let kept: Vec<usize> = resident
                .iter()
                .map(|state| state.record)
                .filter(|record| {
                    let rect = records.iter().find(|rect| rect.record == *record).unwrap();
                    cone.contains(record)
                        || tail.contains(record)
                        || halo.contains(record)
                        || rect.intersects_disc(at, PHYSICS_KEEP_M)
                })
                .collect();
            assert_eq!(plan.halo, halo);
            assert_eq!(plan.cone, cone);
            assert_eq!(plan.tail, tail);
            assert_eq!(plan.kept, kept);
            cones += cone.len();
            // The look ahead, a step at a time over the whole map.
            let physics = |record: usize| has_physics(&resident, record);
            if halo.iter().all(|&record| physics(record)) {
                let reach = (input.speed * AHEAD_S).max(AHEAD_MIN_M);
                let first = (0..)
                    .map(|k| k as f32 * 6.0)
                    .take_while(|distance| *distance <= reach)
                    .find_map(|distance| {
                        let p = [0, 1].map(|axis| at[axis] + plan.direction[axis] * distance);
                        record_at(&records, p).filter(|&record| !physics(record))
                    });
                if let Some(record) = first {
                    assert_eq!(plan.actions.first(), Some(&Action::LoadPhysics(record)));
                    ahead += 1;
                }
            }
        }
        assert!(cones > 20_000 && ahead > 150, "{cones} {ahead}");
    }

    /// Run 0036's thrash, reduced: a record loaded long ago leaves the cone
    /// on a turn. Counted from its load it went on that tick and was fetched
    /// again a moment later; counted from when it was last kept, it waits.
    #[test]
    fn a_record_the_cone_just_left_is_held_for_the_hysteresis() {
        let records = grid();
        // 26 is far behind the car, outside everything, loaded at t=0.
        let mut just_left = state(26, true, true, 0.0);
        just_left.wanted_at_s = 99.0;
        let resident = [state(30, true, true, 0.0), just_left];
        let held = plan(&input(&records, &resident, [300.0, 300.0], [30.0, 0.0]));
        assert!(
            !held.actions.contains(&Action::EvictVisual(26)),
            "kept a second ago: {:?}",
            held.actions
        );
        let mut long_gone = just_left;
        long_gone.wanted_at_s = 96.0;
        let resident = [state(30, true, true, 0.0), long_gone];
        let dropped = plan(&input(&records, &resident, [300.0, 300.0], [30.0, 0.0]));
        assert!(
            dropped.actions.contains(&Action::EvictVisual(26)),
            "unwanted for four seconds: {:?}",
            dropped.actions
        );
    }

    /// A cap still counts from the load, so a budget forces out exactly what
    /// it did before: a record kept a second ago but loaded long ago goes
    /// when the cap needs the room.
    #[test]
    fn a_cap_still_counts_from_the_load() {
        let records = grid();
        let mut just_left = state(26, true, true, 0.0);
        just_left.wanted_at_s = 99.5;
        let resident = [state(30, true, true, 0.0), just_left];
        let mut capped = input(&records, &resident, [300.0, 300.0], [30.0, 0.0]);
        capped.budgets.visual_gpu_bytes = Some(2_500_000);
        let plan = plan(&capped);
        assert!(
            plan.actions.contains(&Action::EvictVisual(26)),
            "{:?}",
            plan.actions
        );
    }

    /// What the caller stamps: the resident records the distance rules keep.
    #[test]
    fn kept_names_the_resident_records_the_rules_keep() {
        let records = grid();
        let resident = [
            state(30, true, true, 0.0),
            state(31, true, true, 0.0),
            state(26, true, true, 0.0),
        ];
        let plan = plan(&input(&records, &resident, [300.0, 300.0], [30.0, 0.0]));
        assert!(plan.kept.contains(&30), "{:?}", plan.kept);
        assert!(plan.kept.contains(&31), "ahead: {:?}", plan.kept);
        assert!(!plan.kept.contains(&26), "far behind: {:?}", plan.kept);
    }

    /// With nothing resident, the first thing asked for is the ground under
    /// the car, not the view ahead.
    #[test]
    fn the_halo_comes_before_the_cone() {
        let records = grid();
        let resident = [];
        let plan = plan(&input(&records, &resident, [300.0, 300.0], [30.0, 0.0]));
        assert_eq!(plan.actions.first(), Some(&Action::LoadPhysics(30)));
        assert!(plan.halo.contains(&30));
        // The car sits 100 m from every neighbour, outside the 48 m halo.
        assert_eq!(plan.halo, vec![30]);
    }

    /// Near an edge the halo takes in the neighbour across it, and asks for
    /// its physics before any visual.
    #[test]
    fn the_halo_reaches_across_an_edge() {
        let records = grid();
        let resident = [state(30, true, true, 0.0)];
        let plan = plan(&input(&records, &resident, [380.0, 300.0], [-30.0, 0.0]));
        assert!(plan.halo.contains(&31), "{:?}", plan.halo);
        assert_eq!(plan.actions.first(), Some(&Action::LoadPhysics(31)));
    }

    /// Once the halo is whole, the nearest record ahead without visuals is
    /// loaded, and the range grows with speed.
    #[test]
    fn the_cone_loads_ahead_and_scales_with_speed() {
        let records = grid();
        let resident = [state(30, true, true, 0.0)];
        // A load that takes four seconds needs the cone to reach past the
        // view distance at speed; at 20 m/s it does not, at 60 m/s it does.
        let mut slow_input = input(&records, &resident, [300.0, 300.0], [20.0, 0.0]);
        slow_input.ready_est_s = 4.0;
        let mut fast_input = input(&records, &resident, [300.0, 300.0], [60.0, 0.0]);
        fast_input.ready_est_s = 4.0;
        let slow = plan(&slow_input);
        let fast = plan(&fast_input);
        assert!(fast.cone_range > slow.cone_range);
        assert!(fast.cone_range <= MAX_CONE_RANGE);
        assert!(
            slow.cone_range >= 300.0,
            "never less than the view distance"
        );
        // Heading +x from the middle: the record to the east is first.
        assert_eq!(slow.actions.first(), Some(&Action::LoadVisual(31)));
        assert!(!slow.cone.contains(&29), "the record behind is not ahead");
    }

    /// At junction speed the cone opens so the records to either side count.
    #[test]
    fn a_junction_opens_the_cone() {
        let records = grid();
        let resident = [state(30, true, true, 0.0)];
        let crawl = plan(&input(&records, &resident, [390.0, 300.0], [3.0, 0.0]));
        assert!(
            crawl.cone.contains(&28) || crawl.cone.contains(&34),
            "{:?}",
            crawl.cone
        );
    }

    /// A record just behind keeps its visuals; one far behind does not.
    #[test]
    fn the_tail_keeps_what_is_just_behind() {
        let records = grid();
        let resident = [
            state(30, true, true, 0.0),
            state(29, true, true, 0.0),
            state(31, true, true, 0.0),
        ];
        // 10 m past the west edge of 30, heading east: 29 is in the tail.
        let mut probe_input = input(&records, &resident, [210.0, 300.0], [30.0, 0.0]);
        probe_input.budgets.visual_gpu_bytes = Some(1);
        let plan = plan(&probe_input);
        assert!(plan.tail.contains(&29));
        assert!(!plan.actions.contains(&Action::EvictVisual(29)));
        // 40 m past it, 29 has left the tail and is the first to go.
        let mut far = input(&records, &resident, [240.0, 300.0], [30.0, 0.0]);
        far.budgets.visual_gpu_bytes = Some(1);
        let plan = super::plan(&far);
        assert!(
            plan.actions.contains(&Action::EvictVisual(29)),
            "{:?}",
            plan.actions
        );
    }

    /// Distance evicts with or without a cap, and hysteresis still protects
    /// a record that has only just arrived.
    ///
    /// This asserted the opposite until v49 - that nothing is evicted
    /// without a cap - and that is exactly what run 0033 broke on. Record 26
    /// is 200 m behind the car, outside the cone, the tail, the halo and the
    /// keep disc, and there is no budget under which holding its visuals is
    /// useful.
    #[test]
    fn distance_evicts_without_a_cap_and_hysteresis_still_protects() {
        let records = grid();
        let resident = [
            state(30, true, true, 0.0),
            state(29, true, true, 99.0),
            state(26, true, true, 0.0),
        ];
        let free = plan(&input(&records, &resident, [300.0, 300.0], [30.0, 0.0]));
        assert!(
            free.actions.contains(&Action::EvictVisual(26)),
            "no cap must still drop what is far behind: {:?}",
            free.actions,
        );
        assert!(
            !free.actions.contains(&Action::EvictVisual(29)),
            "added 1 s ago, hysteresis must hold it: {:?}",
            free.actions,
        );
        let mut capped = input(&records, &resident, [300.0, 300.0], [30.0, 0.0]);
        capped.budgets.visual_gpu_bytes = Some(2_500_000);
        let plan = plan(&capped);
        assert!(plan.actions.contains(&Action::EvictVisual(26)));
        assert!(
            !plan.actions.contains(&Action::EvictVisual(29)),
            "added 1 s ago"
        );
    }

    /// Physics never waits on the visual budget, and is only dropped well
    /// away from the car.
    #[test]
    fn physics_is_never_budget_gated() {
        let records = grid();
        let resident = [state(30, true, true, 0.0), state(26, true, false, 0.0)];
        let mut capped = input(&records, &resident, [380.0, 300.0], [30.0, 0.0]);
        capped.budgets.visual_gpu_bytes = Some(0);
        capped.budgets.physics_cpu_bytes = Some(0);
        let plan = plan(&capped);
        assert_eq!(plan.actions.first(), Some(&Action::LoadPhysics(31)));
        // 26 is 200 m away: outside the keep disc, so it goes.
        assert!(plan.actions.contains(&Action::EvictRecord(26)));
        // 30 is under the car: never.
        assert!(!plan.actions.contains(&Action::EvictRecord(30)));
    }

    /// The probe answers for several caps without changing the plan, and
    /// reports only what each cap forces **on top of** the distance rule.
    ///
    /// Records 26 and 28 are both far behind and go on distance alone, so a
    /// generous cap costs nothing extra and a cap of one byte costs whatever
    /// is left resident in the cone and the tail.
    #[test]
    fn the_probe_counts_only_what_a_cap_costs_beyond_distance() {
        let records = grid();
        let resident = [
            state(30, true, true, 0.0),
            state(26, true, true, 0.0),
            state(28, true, true, 0.0),
        ];
        let probe_input = input(&records, &resident, [300.0, 300.0], [30.0, 0.0]);
        let baseline = plan(&probe_input)
            .actions
            .iter()
            .filter(|action| matches!(action, Action::EvictVisual(_)))
            .count();
        assert!(baseline > 0, "distance should already be evicting here");

        let counts = probe(&probe_input, &[1, 4_000_000, 10_000_000]);
        assert_eq!(counts[2].1, 0, "a 10 MB cap forces nothing extra");
        assert!(
            counts[0].1 >= counts[1].1 && counts[1].1 >= counts[2].1,
            "a tighter cap cannot cost less: {counts:?}",
        );
    }

    /// The push's group 54: the probe a cap a frame gives what the one-shot
    /// probe gives on a still input, and on inputs that change, each cap
    /// against its own frame's baseline.
    #[test]
    fn the_probe_a_cap_a_frame_matches_the_one_shot() {
        let records = grid();
        let caps = [1, 4_000_000, 10_000_000, 48 << 20];
        let resident = [
            state(30, true, true, 0.0),
            state(26, true, true, 0.0),
            state(28, true, true, 0.0),
        ];
        let still = input(&records, &resident, [300.0, 300.0], [30.0, 0.0]);
        let mut run = ProbeRun::new(&caps);
        for _ in 0..3 {
            assert_eq!(run.step(&still), None);
        }
        assert_eq!(run.step(&still), Some(probe(&still, &caps)));
        // The first frame still holds a visual distance drops (26, far
        // behind), the next three not: each cap reads its own frame.
        let dropped = [state(30, true, true, 0.0), state(28, true, true, 0.0)];
        let later = input(&records, &dropped, [300.0, 300.0], [30.0, 0.0]);
        let inputs = [still, later, later, later];
        let mut run = ProbeRun::new(&caps);
        let mut result = None;
        for frame in &inputs {
            result = run.step(frame);
        }
        let expected: Vec<(usize, usize)> = caps
            .iter()
            .zip(&inputs)
            .map(|(&cap, frame)| probe(frame, &[cap])[0])
            .collect();
        assert_eq!(result, Some(expected));
    }

    /// The sector test: in front yes, behind no, containing the apex yes.
    #[test]
    fn the_sector_test_is_directional() {
        let ahead = RecordRect {
            record: 1,
            min: [100.0, -50.0],
            max: [200.0, 50.0],
        };
        let behind = RecordRect {
            record: 2,
            min: [-200.0, -50.0],
            max: [-100.0, 50.0],
        };
        let here = RecordRect {
            record: 3,
            min: [-10.0, -10.0],
            max: [10.0, 10.0],
        };
        assert!(sector_intersects_rect(
            &ahead,
            [0.0; 2],
            [1.0, 0.0],
            CONE_HALF_ANGLE,
            300.0
        ));
        assert!(!sector_intersects_rect(
            &behind,
            [0.0; 2],
            [1.0, 0.0],
            CONE_HALF_ANGLE,
            300.0
        ));
        assert!(sector_intersects_rect(
            &here,
            [0.0; 2],
            [1.0, 0.0],
            CONE_HALF_ANGLE,
            300.0
        ));
        assert!(!sector_intersects_rect(
            &ahead,
            [0.0; 2],
            [1.0, 0.0],
            CONE_HALF_ANGLE,
            50.0
        ));
    }

    /// Run 0033's regression, pinned.
    ///
    /// v48 fixed the visual budget at 24 MiB. Until then every visual
    /// eviction was gated on being over that budget, and the budget it
    /// replaced was measured and dipped below the resident total several
    /// times a minute, so each dip did the cleanup by accident. With a
    /// steady budget the dips stopped and run 0033 held 39 records resident
    /// against run 0032's 9.4 mean, which tripled the merged physics and
    /// failed ten allocations.
    ///
    /// A record behind the car, outside the cone, the tail and the halo,
    /// must lose its visuals on distance whether or not a budget is set.
    #[test]
    fn visuals_behind_the_car_go_on_distance_with_no_budget_at_all() {
        let records = grid();
        // Sitting in the middle cell driving hard in +x, with every record
        // in the grid resident and old enough to evict.
        let resident = records
            .iter()
            .map(|rect| state(rect.record, true, true, 0.0))
            .collect::<Vec<_>>();
        let mut policy = input(&records, &resident, [300.0, 300.0], [40.0, 0.0]);
        policy.budgets = Budgets {
            visual_gpu_bytes: None,
            physics_cpu_bytes: None,
        };
        let plan = plan(&policy);

        let evicted = plan
            .actions
            .iter()
            .filter_map(|action| match action {
                Action::EvictVisual(record) => Some(*record),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(
            !evicted.is_empty(),
            "no budget must not mean no eviction; the cone is {:?}",
            plan.cone,
        );
        // Nothing the plan still wants may be thrown away.
        for record in &evicted {
            assert!(
                !plan.cone.contains(record) && !plan.tail.contains(record),
                "record {record} is in the cone or tail and was evicted anyway",
            );
        }
        // And an eviction must never be issued twice for the same record.
        let mut seen = evicted.clone();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), evicted.len(), "duplicate EvictVisual actions");
    }

    /// The cap still has to work on top of the distance rule, without
    /// double-issuing an eviction the distance rule already made.
    #[test]
    fn the_cap_and_the_distance_rule_do_not_evict_the_same_record_twice() {
        let records = grid();
        let resident = records
            .iter()
            .map(|rect| state(rect.record, true, true, 0.0))
            .collect::<Vec<_>>();
        let mut policy = input(&records, &resident, [300.0, 300.0], [40.0, 0.0]);
        policy.budgets = Budgets {
            visual_gpu_bytes: Some(2_000_000),
            physics_cpu_bytes: None,
        };
        let plan = plan(&policy);
        let evicted = plan
            .actions
            .iter()
            .filter_map(|action| match action {
                Action::EvictVisual(record) => Some(*record),
                _ => None,
            })
            .collect::<Vec<_>>();
        let mut seen = evicted.clone();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), evicted.len(), "duplicate EvictVisual actions");
    }
}
