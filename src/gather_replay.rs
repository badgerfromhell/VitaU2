//! Whether the collision grid's own lists of the original's polygons
//! (`CollisionGrid::original`) answer every query as the whole grid did
//! with the drawn walls taken out after (`drawn_walls::keep_original`, the
//! runtime to v87), and what they save. The queries are replayed through
//! the old path and the new at the dyno's anchor, (580, -340), the city
//! centre and the free-roam route points of Bayview (the records
//! `topologycheck` reads) and of the test tracks, over the shipped cook:
//! the circles' box (`player_physics::chassis_query_box`), the contact's
//! (`region_geometry::gather_contact`) and the camera's polygons
//! (`Polygon::collect`, the original's kept); then the original's contact
//! (`chassis_contact`) stepped through both, alone and two cars in one
//! list, one meeting the drawn walls and one not, every step's result, its
//! pairs and its impacts compared bit for bit. Each gather is timed on
//! this host.
//!
//! Usage: `cargo +nightly test --release --bin pcdrive gather_replay -- --ignored --nocapture`
//! (`GATHER_ROUTE_STEP=n` every n-th route point, 10 by default;
//! `GATHER_CONTACT_STEP=n` the contact stepped at every n-th of those, 4).

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use crate::chassis_contact::{self, ContactWorld, EventBudget, Polygon, PortBody};
    use crate::race_barriers::On;
    use crate::racer_sweep::{self, RaceWorld};
    use crate::region_geometry::{self, coarse_cell, fine_cell, PhysicsTri};
    use crate::track_region::{self, Region};

    /// The whole collision grid's gather as it was to v87, word for word.
    fn walls_before(world: &RaceWorld, low: [f32; 2], high: [f32; 2], out: &mut Vec<usize>) {
        let grid = &world.collision;
        out.clear();
        let (x0, y0) = fine_cell(low);
        let (x1, y1) = fine_cell(high);
        for y in y0..=y1 {
            for x in x0..=x1 {
                if let Some(held) = grid.cells.get(&(x, y)) {
                    out.extend(held.iter().copied());
                }
            }
        }
        let (x0, y0) = coarse_cell(low);
        let (x1, y1) = coarse_cell(high);
        for y in y0..=y1 {
            for x in x0..=x1 {
                if let Some(held) = grid.coarse_cells.get(&(x, y)) {
                    out.extend(held.iter().copied());
                }
            }
        }
        out.extend(grid.global_triangles.iter().copied());
        out.sort_unstable();
        out.dedup();
    }

    /// `main.rs`'s `gather_contact_candidates` as it was to v87, word for
    /// word: the whole collision grid and the surface grid, every wall
    /// whoever asks; the contact took the drawn walls out after.
    fn contact_before(world: &RaceWorld, low: [f32; 2], high: [f32; 2], out: &mut Vec<usize>) {
        walls_before(world, low, high, out);
        let grid = &world.surface;
        let (x0, y0) = fine_cell(low);
        let (x1, y1) = fine_cell(high);
        for y in y0..=y1 {
            for x in x0..=x1 {
                if let Some(held) = grid.cells.get(&(x, y)) {
                    out.extend(held.iter().copied());
                }
            }
        }
        let (x0, y0) = coarse_cell(low);
        let (x1, y1) = coarse_cell(high);
        for y in y0..=y1 {
            for x in x0..=x1 {
                if let Some(held) = grid.coarse_cells.get(&(x, y)) {
                    out.extend(held.iter().copied());
                }
            }
        }
        out.extend(grid.global_triangles.iter().copied());
        out.sort_unstable();
        out.dedup();
    }

    fn contact_now(
        world: &RaceWorld,
        low: [f32; 2],
        high: [f32; 2],
        drawn_walls: bool,
        out: &mut Vec<usize>,
    ) {
        region_geometry::gather_contact(
            &world.collision,
            &world.surface,
            low,
            high,
            drawn_walls,
            out,
        );
    }

    fn keep(list: &mut Vec<usize>, triangles: &[PhysicsTri]) {
        crate::drawn_walls::keep_original(list, triangles);
    }

    /// The highest of the original's ground under `at`, from the surface
    /// grid.
    fn ground(world: &RaceWorld, at: [f32; 2]) -> Option<f32> {
        let mut under = Vec::new();
        contact_now(world, at, at, false, &mut under);
        under
            .iter()
            .filter(|&&index| !world.triangles[index].body_collision)
            .filter_map(|&index| {
                crate::surface_height::triangle_height_at_xy(&world.triangles[index].p, at)
            })
            .max_by(f32::total_cmp)
    }

    /// Microseconds a call of `f`, over `reps` calls.
    fn time(reps: usize, mut f: impl FnMut()) -> f64 {
        let started = Instant::now();
        for _ in 0..reps {
            f();
        }
        started.elapsed().as_secs_f64() * 1.0e6 / reps as f64
    }

    #[derive(Default)]
    struct Tally {
        queries: usize,
        mismatches: usize,
        /// The circles' box: the whole grid's entries, the original's.
        circles: (usize, usize),
        circles_max: (usize, usize),
        circles_us: (f64, f64),
        /// The contact's box: the old list before its filter, the new.
        contact: (usize, usize),
        contact_us: (f64, f64),
        camera_polygons: usize,
        steps: usize,
        step_events: usize,
        steps_us: (f64, f64),
        together_steps: usize,
        together_events: usize,
    }

    impl Tally {
        fn miss(&mut self, what: String) {
            if self.mismatches < 8 {
                println!("  MISMATCH {what}");
            }
            self.mismatches += 1;
        }
    }

    /// Every gather at `at` facing `heading`, old against new.
    fn replay_gathers(
        world: &RaceWorld,
        radius: f32,
        at: [f32; 2],
        heading: f32,
        reps: usize,
        tally: &mut Tally,
        print: Option<&str>,
    ) {
        let triangles = &world.triangles;
        let (mut old, mut new) = (Vec::new(), Vec::new());
        tally.queries += 1;
        // The circles (`resolve_chassis_collision`).
        let (low, high) = crate::player_physics::chassis_query_box(at, heading);
        walls_before(world, low, high, &mut old);
        let walked = old.len();
        keep(&mut old, triangles);
        world.collision.gather_original(low, high, &mut new);
        if old != new {
            tally.miss(format!("circles at {at:?} {heading}"));
        }
        let circles_found = new.len();
        tally.circles.0 += walked;
        tally.circles.1 += circles_found;
        tally.circles_max.0 = tally.circles_max.0.max(walked);
        tally.circles_max.1 = tally.circles_max.1.max(new.len());
        let circles_us = (
            time(reps, || {
                walls_before(world, low, high, &mut old);
                keep(&mut old, triangles);
            }),
            time(reps, || {
                world.collision.gather_original(low, high, &mut new)
            }),
        );
        tally.circles_us.0 += circles_us.0;
        tally.circles_us.1 += circles_us.1;
        // The original's contact (`ContactWorld::gather`): its bounds and
        // a step's travel.
        let reach = radius + 1.0;
        let (low, high) = (
            [at[0] - reach, at[1] - reach],
            [at[0] + reach, at[1] + reach],
        );
        contact_before(world, low, high, &mut old);
        let contact_walked = old.len();
        contact_now(world, low, high, true, &mut new);
        if old != new {
            tally.miss(format!("contact with the drawn walls at {at:?}"));
        }
        keep(&mut old, triangles);
        contact_now(world, low, high, false, &mut new);
        if old != new {
            tally.miss(format!("contact at {at:?}"));
        }
        let contact_found = new.len();
        tally.contact.0 += contact_walked;
        tally.contact.1 += contact_found;
        let contact_us = (
            time(reps, || {
                contact_before(world, low, high, &mut old);
                keep(&mut old, triangles);
            }),
            time(reps, || {
                contact_now(world, low, high, false, &mut new);
                keep(&mut new, triangles);
            }),
        );
        tally.contact_us.0 += contact_us.0;
        tally.contact_us.1 += contact_us.1;
        // The camera's (`camera_constraint`): the original's polygons kept.
        for reach in [
            crate::camera_constraint::PROBE_REACH + crate::camera_constraint::PROBE_GROW,
            10.0,
        ] {
            let (low, high) = (
                [at[0] - reach, at[1] - reach],
                [at[0] + reach, at[1] + reach],
            );
            contact_before(world, low, high, &mut old);
            contact_now(world, low, high, false, &mut new);
            let (mut before, mut now) = (Vec::new(), Vec::new());
            Polygon::collect(triangles, &old, &mut before);
            Polygon::collect(triangles, &new, &mut now);
            before.retain(|polygon| polygon.original);
            if format!("{before:?}") != format!("{now:?}") {
                tally.miss(format!("camera polygons at {at:?} within {reach}"));
            }
            tally.camera_polygons += now.len();
        }
        if let Some(name) = print {
            println!(
                "  {name} heading {:.0}: circles {walked} -> {} ({:.1} -> {:.1} us), contact {contact_walked} -> {} ({:.1} -> {:.1} us)",
                heading.to_degrees(),
                circles_found,
                circles_us.0,
                circles_us.1,
                contact_found,
                contact_us.0,
                contact_us.1,
            );
        }
    }

    /// A body on the ground at `at`, moving along `heading` and rolled so
    /// its hull's edge meets the ground.
    fn body(world: &ContactWorld, at: [f32; 2], z: f32, heading: f32, side: f32) -> PortBody {
        let floor = world
            .shape
            .raw
            .iter()
            .map(|v| v[2])
            .fold(f32::INFINITY, f32::min);
        let left = [-heading.sin(), heading.cos()];
        let speed = 20.0;
        PortBody {
            origin: [
                at[0] + left[0] * side,
                at[1] + left[1] * side,
                z - floor + 0.05,
            ],
            heading,
            pitch: 0.04,
            roll: 0.25,
            yaw_rate: 0.6,
            pitch_rate: 0.0,
            roll_rate: 0.3,
            origin_velocity: [speed * heading.cos(), speed * heading.sin(), -1.0],
            wheels_in_contact: 4,
            previous_contacts: 4,
        }
    }

    fn advance(body: &mut PortBody, dt: f32) {
        body.origin_velocity[2] -= 9.81 * dt;
        for k in 0..3 {
            body.origin[k] += body.origin_velocity[k] * dt;
        }
        body.heading += body.yaw_rate * dt;
        body.pitch += body.pitch_rate * dt;
        body.roll += body.roll_rate * dt;
    }

    /// The original's contact stepped from `at` through the old gather and
    /// the new, the drawn walls off: every result, pair and impact the
    /// same.
    fn replay_contact(
        world: &RaceWorld,
        car: &dyn Fn() -> ContactWorld,
        at: [f32; 2],
        z: f32,
        heading: f32,
        tally: &mut Tally,
    ) {
        const STEPS: usize = 45;
        let dt = 1.0 / 60.0;
        let triangles = &world.triangles;
        let mut old_world = car();
        let mut new_world = car();
        old_world.set_drawn_walls(false);
        new_world.set_drawn_walls(false);
        let mut old_body = body(&old_world, at, z, heading, 0.0);
        let mut new_body = old_body;
        let mut old_gather = |low: [f32; 2], high: [f32; 2], _: bool, out: &mut Vec<usize>| {
            contact_before(world, low, high, out)
        };
        let mut new_gather = |low: [f32; 2], high: [f32; 2], drawn: bool, out: &mut Vec<usize>| {
            contact_now(world, low, high, drawn, out)
        };
        for step in 0..STEPS {
            old_world.begin_step(&old_body, dt);
            new_world.begin_step(&new_body, dt);
            advance(&mut old_body, dt);
            advance(&mut new_body, dt);
            let started = Instant::now();
            let old = old_world.step_within(
                &old_body,
                triangles,
                &mut old_gather,
                &mut EventBudget::frame(),
            );
            let between = Instant::now();
            let new = new_world.step_within(
                &new_body,
                triangles,
                &mut new_gather,
                &mut EventBudget::frame(),
            );
            tally.steps_us.0 += (between - started).as_secs_f64() * 1.0e6;
            tally.steps_us.1 += between.elapsed().as_secs_f64() * 1.0e6;
            tally.steps += 1;
            tally.step_events += new.stats.events as usize;
            let same = format!("{old:?}") == format!("{new:?}")
                && format!("{:?}", old_world.pairs) == format!("{:?}", new_world.pairs)
                && format!("{:?}", old_world.take_impacts())
                    == format!("{:?}", new_world.take_impacts());
            if !same {
                tally.miss(format!("contact step {step} from {at:?} {heading}"));
                return;
            }
            old_body = old.body;
            new_body = new.body;
            let wheels = if (step / 10) % 2 == 0 { 4 } else { 0 };
            old_body.previous_contacts = old_body.wheels_in_contact;
            old_body.wheels_in_contact = wheels;
            new_body.previous_contacts = new_body.wheels_in_contact;
            new_body.wheels_in_contact = wheels;
        }
    }

    /// Two cars in one list (`step_together`, the runtime's traffic and
    /// racers): one meeting the drawn walls (a racer under Racers only),
    /// one not. The old gather ignored who asked and each contact
    /// filtered; the new is told.
    fn replay_together(
        world: &RaceWorld,
        car: &dyn Fn() -> ContactWorld,
        at: [f32; 2],
        z: f32,
        heading: f32,
        tally: &mut Tally,
    ) {
        const STEPS: usize = 30;
        let dt = 1.0 / 60.0;
        let triangles = &world.triangles;
        let mut worlds = [car(), car(), car(), car()];
        worlds[0].set_drawn_walls(true);
        worlds[1].set_drawn_walls(false);
        worlds[2].set_drawn_walls(true);
        worlds[3].set_drawn_walls(false);
        let mut bodies = [
            body(&worlds[0], at, z, heading, 0.0),
            body(&worlds[1], at, z, heading, 3.0),
            body(&worlds[0], at, z, heading, 0.0),
            body(&worlds[1], at, z, heading, 3.0),
        ];
        let old_gather = |low: [f32; 2], high: [f32; 2], _: bool, out: &mut Vec<usize>| {
            contact_before(world, low, high, out)
        };
        let new_gather = |low: [f32; 2], high: [f32; 2], drawn: bool, out: &mut Vec<usize>| {
            contact_now(world, low, high, drawn, out)
        };
        let serial = |count: usize, task: &(dyn Fn(usize) + Sync)| (0..count).for_each(task);
        for step in 0..STEPS {
            for (world, body) in worlds.iter_mut().zip(bodies.iter_mut()) {
                world.begin_step(body, dt);
                advance(body, dt);
            }
            let [a, b, c, d] = &mut worlds;
            let mut old_turns = vec![(a, bodies[0]), (b, bodies[1])];
            let mut new_turns = vec![(c, bodies[2]), (d, bodies[3])];
            let old = chassis_contact::step_together(
                &mut old_turns,
                triangles,
                &old_gather,
                &mut EventBudget::frame(),
                &serial,
            );
            let new = chassis_contact::step_together(
                &mut new_turns,
                triangles,
                &new_gather,
                &mut EventBudget::frame(),
                &serial,
            );
            tally.together_steps += 1;
            tally.together_events += new
                .iter()
                .map(|out| out.stats.events as usize)
                .sum::<usize>();
            let pairs = |k: usize| format!("{:?}", worlds[k].pairs);
            if format!("{old:?}") != format!("{new:?}")
                || pairs(0) != pairs(2)
                || pairs(1) != pairs(3)
            {
                tally.miss(format!("two cars, step {step} from {at:?} {heading}"));
                return;
            }
            for (k, out) in old.iter().chain(new.iter()).enumerate() {
                bodies[k] = out.body;
            }
            for world in &mut worlds {
                world.take_impacts();
            }
        }
    }

    fn route_points(region: &Region, step: usize) -> Vec<[f32; 2]> {
        let Some(bytes) =
            racer_sweep::game_file(&format!("nfsu2/{}/RoutesFreeRoam.bin", region.routes))
        else {
            return Vec::new();
        };
        let Ok(network) = crate::route_network::parse_route_network(&bytes) else {
            return Vec::new();
        };
        network
            .routes
            .iter()
            .flat_map(|route| route.points.iter().map(|point| point.position))
            .step_by(step.max(1))
            .collect()
    }

    fn env(name: &str, default: usize) -> usize {
        std::env::var(name)
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(default)
    }

    #[test]
    #[ignore]
    fn gather_replay() {
        let Some(globalb) = racer_sweep::game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
            println!("no game data beside the checkout");
            return;
        };
        let car = || racer_sweep::contact_world(&globalb, "240SX").expect("the 240SX's hull");
        let radius = car().shape.radius;
        let route_step = env("GATHER_ROUTE_STEP", 10);
        let contact_step = env("GATHER_CONTACT_STEP", 4);
        let named: [(&str, &Region, [f32; 2]); 5] = [
            (
                "the dyno's anchor",
                &track_region::TEST_TRACKS,
                [-1682.089, -1957.297],
            ),
            ("(580, -340)", &track_region::BAYVIEW, [580.0, -340.0]),
            (
                "the city centre, rec 195",
                &track_region::BAYVIEW,
                [-321.7, -438.8],
            ),
            (
                "the casino, rec 189",
                &track_region::BAYVIEW,
                [-471.8, -424.7],
            ),
            (
                "P34 spawn, rec 243",
                &track_region::BAYVIEW,
                [663.6, -111.0],
            ),
        ];
        let headings = [0.0f32, 45.0, 90.0, 135.0].map(f32::to_radians);
        let mut mismatches = 0;
        for region in [&track_region::TEST_TRACKS, &track_region::BAYVIEW] {
            let Some(data) = racer_sweep::load_region(region) else {
                println!("{}: no cook", region.name);
                continue;
            };
            let world = RaceWorld::new(&data, &On::none());
            let grid = &world.collision;
            let all = grid.cells.values().map(Vec::len).sum::<usize>()
                + grid.coarse_cells.values().map(Vec::len).sum::<usize>()
                + grid.global_triangles.len();
            let original = grid.original.entries();
            println!(
                "{}: {} triangles, the collision grid {} triangles in {} entries over {}+{} cells, its original lists {} triangles in {} entries over {}+{} cells (+{:.1}% entries)",
                region.name,
                world.triangles.len(),
                grid.triangle_count,
                all,
                grid.cells.len(),
                grid.coarse_cells.len(),
                world
                    .triangles
                    .iter()
                    .filter(|t| region_geometry::CollisionGrid::accepts_original(t))
                    .count(),
                original,
                grid.original.cells.len(),
                grid.original.coarse_cells.len(),
                original as f64 * 100.0 / all.max(1) as f64,
            );
            // The named points, each at four headings, timed hard.
            let mut tally = Tally::default();
            for (name, _, at) in named.iter().filter(|(_, r, _)| r.name == region.name) {
                let Some(z) = ground(&world, *at) else {
                    println!("  {name}: no ground");
                    continue;
                };
                for &heading in &headings {
                    replay_gathers(&world, radius, *at, heading, 400, &mut tally, Some(name));
                    replay_contact(&world, &car, *at, z, heading, &mut tally);
                    replay_together(&world, &car, *at, z, heading, &mut tally);
                }
            }
            println!(
                "  named points: {} queries, {} steps ({} events) {:.0} -> {:.0} us a step, two cars {} steps ({} events), {} mismatches",
                tally.queries,
                tally.steps,
                tally.step_events,
                tally.steps_us.0 / tally.steps.max(1) as f64,
                tally.steps_us.1 / tally.steps.max(1) as f64,
                tally.together_steps,
                tally.together_events,
                tally.mismatches
            );
            mismatches += tally.mismatches;
            // The route points.
            let mut tally = Tally::default();
            let points = route_points(region, route_step);
            for (k, at) in points.iter().enumerate() {
                let heading = headings[k % headings.len()];
                replay_gathers(&world, radius, *at, heading, 10, &mut tally, None);
                if k % contact_step.max(1) == 0 {
                    if let Some(z) = ground(&world, *at) {
                        replay_contact(&world, &car, *at, z, heading, &mut tally);
                        if k % (contact_step.max(1) * 4) == 0 {
                            replay_together(&world, &car, *at, z, heading, &mut tally);
                        }
                    }
                }
            }
            let n = tally.queries.max(1) as f64;
            println!(
                "  {} route points: circles {:.1} -> {:.1} entries a query (most {} -> {}), {:.2} -> {:.2} us; contact {:.1} -> {:.1}, {:.2} -> {:.2} us; {} camera polygons; {} steps ({} events) {:.1} -> {:.1} us a step; two cars {} steps ({} events); {} mismatches",
                points.len(),
                tally.circles.0 as f64 / n,
                tally.circles.1 as f64 / n,
                tally.circles_max.0,
                tally.circles_max.1,
                tally.circles_us.0 / n,
                tally.circles_us.1 / n,
                tally.contact.0 as f64 / n,
                tally.contact.1 as f64 / n,
                tally.contact_us.0 / n,
                tally.contact_us.1 / n,
                tally.camera_polygons,
                tally.steps,
                tally.step_events,
                tally.steps_us.0 / tally.steps.max(1) as f64,
                tally.steps_us.1 / tally.steps.max(1) as f64,
                tally.together_steps,
                tally.together_events,
                tally.mismatches
            );
            mismatches += tally.mismatches;
        }
        assert_eq!(mismatches, 0, "the original's lists answered differently");
    }
}
