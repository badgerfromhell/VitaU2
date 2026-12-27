//! The outrun's sweep (item 62): a racer chasing a leader over free roam's
//! roads on the host, its step timed and counted. Run 0434's racers' step
//! took 64 to 147 ms eight times, every one in an outrun with the player
//! ahead: goal 5's road search (`ai_chase`), asked anew at each full
//! planning, twice when it finds no way.
//!
//! - [`chase_search_cost`]: the search alone over thousands of places of
//!   free roam's roads with the leader 0 to 330 m of road on: the nodes it
//!   looks at, the states it takes back, its time.
//! - [`outrun_step_cost`]: a racer of free roam (`Entrant::roam`, race type
//!   7) over the original's ground out of the shipped cook, each step's
//!   time, the worst with what it did, and a digest of the racer's every
//!   frame (its place, speed, controls, node and path), for a before and an
//!   after. Three ways: behind a leader driven along the roads at an
//!   outrun's pace; the same with six cars on the roads about it, whose
//!   Avoid tries up to fifty paths in a step (18 to 39 ms on the device);
//!   those cars and no leader.
//!
//! The harness's own: the leader and the cars are moved along their roads at
//! a pace of their own, their turnings drawn; no contact with the world or
//! the cars; every section held, none swapped as the player drives; the race
//! over at 300 m, as the original's, and begun again beside the leader.
//!
//! Usage: `cargo +nightly test --release --bin pcdrive outrun_sweep -- --ignored --nocapture`
//! (`OUTRUN_SEEDS=n`, 8 by default; `OUTRUN_SECONDS=s`, 120;
//! `OUTRUN_PASSES=n`, 3).

use std::sync::Arc;
use std::time::Instant;

use crate::ai_chase;
use crate::ai_collection::Network;
use crate::ai_controller::{Goal, Other};
use crate::ai_racer::PlanWork;
use crate::career_field::{Car, Entrant};
use crate::racer_sweep::{game_file, load_region, RaceWorld, RacerGround};

fn draw(seed: &mut u64) -> f32 {
    *seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*seed >> 40) as f32 / (1u64 << 24) as f32
}

/// A leader on its road: its node, its way and how far past the node.
#[derive(Clone, Copy)]
struct Leader {
    node: (i32, i32),
    forward: bool,
    past: f32,
}

impl Leader {
    fn unit(network: &Network, key: (i32, i32)) -> [f32; 2] {
        let n = &network[&key.0].nodes[key.1 as usize];
        [
            f32::from(n.direction[0]) / 32767.0,
            f32::from(n.direction[1]) / 32767.0,
        ]
    }

    fn at(&self, network: &Network) -> ([f32; 3], [f32; 2]) {
        let n = &network[&self.node.0].nodes[self.node.1 as usize];
        let u = Self::unit(network, self.node);
        let way = if self.forward { u } else { [-u[0], -u[1]] };
        (
            [
                n.xy[0] + way[0] * self.past,
                n.xy[1] + way[1] * self.past,
                f32::from(n.height) / 8.0,
            ],
            way,
        )
    }

    /// On along the road by `metres`, a turning drawn at each junction;
    /// false at a road's end.
    fn go(&mut self, network: &Network, metres: f32, seed: &mut u64) -> bool {
        self.past += metres;
        loop {
            let segment = &network[&self.node.0];
            let here = segment.nodes[self.node.1 as usize];
            let mut next = None;
            for c in segment
                .connections
                .get(&self.node.1)
                .map_or(&[][..], Vec::as_slice)
            {
                if (c.flags >> 18 & 1 == 1) == self.forward || c.flags & 15 == 3 {
                    continue;
                }
                if c.flags & 15 == 2 || draw(seed) < 0.3 {
                    let exists = network
                        .get(&c.segment)
                        .is_some_and(|s| (c.index as usize) < s.nodes.len());
                    if exists {
                        next = Some((
                            (c.segment, c.index),
                            self.forward ^ (c.flags >> 23 & 1 == 1),
                        ));
                        break;
                    }
                }
            }
            let (to, forward) = match next {
                Some(next) => next,
                None => {
                    let k = self.node.1 + if self.forward { 1 } else { -1 };
                    if k < 0 || k as usize >= segment.nodes.len() {
                        return false;
                    }
                    ((self.node.0, k), self.forward)
                }
            };
            let there = network[&to.0].nodes[to.1 as usize];
            let step = (there.xy[0] - here.xy[0]).hypot(there.xy[1] - here.xy[1]);
            if self.past < step {
                return true;
            }
            self.past -= step;
            self.node = to;
            self.forward = forward;
        }
    }
}

fn any_node(network: &Network, seed: &mut u64) -> (i32, i32) {
    let at = (draw(seed) * network.len() as f32) as usize;
    let (&id, segment) = network.iter().nth(at.min(network.len() - 1)).unwrap();
    (id, (draw(seed) * (segment.nodes.len() - 1) as f32) as i32)
}

struct Spread(Vec<f64>);

impl Spread {
    fn line(&mut self) -> String {
        self.0.sort_by(f64::total_cmp);
        let at = |q: f64| self.0[((self.0.len() - 1) as f64 * q) as usize];
        format!(
            "mean {:.1}, half {:.1}, 90% {:.1}, 99% {:.1}, most {:.1}",
            self.0.iter().sum::<f64>() / self.0.len() as f64,
            at(0.5),
            at(0.9),
            at(0.99),
            at(1.0)
        )
    }
}

#[test]
#[ignore = "a measurement"]
fn chase_search_cost() {
    let bytes = game_file("nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin").expect("the routes");
    let file = crate::ai_route::parse_route_file(&bytes).unwrap();
    let network = &file.network;
    println!(
        "{} routes, {} nodes, {} connections",
        network.len(),
        network.values().map(|s| s.nodes.len()).sum::<usize>(),
        ai_chase::connection_count(network)
    );
    let made = Instant::now();
    let roads = ai_chase::Roads::new(network);
    println!(
        "its tables {} KiB, made in {:.0} us",
        roads.bytes() / 1024,
        made.elapsed().as_secs_f64() * 1e6
    );
    let mut seed = 1u64;
    for metres in [50.0f32, 150.0, 250.0, 330.0] {
        let (mut nodes, mut reached) = (Vec::new(), Vec::new());
        let (mut pops, mut us) = (Vec::new(), Vec::new());
        let (mut found, mut asked) = (0, 0);
        while asked < 2000 {
            let mut leader = Leader {
                node: any_node(network, &mut seed),
                forward: draw(&mut seed) < 0.5,
                past: 0.0,
            };
            let (pos, way) = leader.at(network);
            if !leader.go(network, metres * (0.5 + draw(&mut seed) * 0.5), &mut seed) {
                continue;
            }
            asked += 1;
            let aim = ai_chase::aim(network, Some(leader.node), leader.at(network).0);
            ai_chase::WORK.with(|w| w.set((0, 0)));
            let started = Instant::now();
            let (got, states) = ai_chase::chase(
                network,
                &file.roads,
                pos,
                [way[0] * 30.0, way[1] * 30.0],
                way,
                30.0,
                aim,
            );
            us.push(started.elapsed().as_secs_f64() * 1e6);
            let (n, r) = ai_chase::WORK.with(|w| w.get());
            nodes.push(n as f64);
            reached.push(r as f64);
            pops.push(f64::from(states));
            found += usize::from(got.is_some());
        }
        println!("up to {metres} m: found {found} of {asked}");
        println!("  stretches {}", Spread(nodes).line());
        println!("  looked along {}", Spread(reached).line());
        println!("  pops  {}", Spread(pops).line());
        println!("  us    {}", Spread(us).line());
    }
}

fn mix(digest: &mut u64, value: u64) {
    *digest = (*digest ^ value).wrapping_mul(0x0000_0100_0000_01B3);
}

/// Cars in traffic's place about the racer: each on its road at a pace of
/// its own (one in four standing), put again ahead of the racer once left
/// behind.
struct Cars(Vec<(Leader, f32)>);

impl Cars {
    fn go(&mut self, network: &Network, racer: Leader, at: [f32; 3], dt: f32, seed: &mut u64) {
        for (car, pace) in &mut self.0 {
            let (place, _) = car.at(network);
            if (place[0] - at[0]).hypot(place[1] - at[1]) > 150.0 {
                *car = racer;
                car.go(network, 40.0 + draw(seed) * 100.0, seed);
                if draw(seed) < 0.5 {
                    car.forward = !car.forward;
                    car.past = 0.0;
                }
                *pace = (draw(seed) * 24.0 - 6.0).max(0.0);
            }
            if !car.go(network, *pace * dt, seed) {
                car.past = 0.0;
                *pace = 0.0;
            }
        }
    }

    fn others(&self, network: &Network) -> impl Iterator<Item = Other> + '_ {
        let places: Vec<_> = self
            .0
            .iter()
            .map(|(car, pace)| (car.at(network), *pace))
            .collect();
        places
            .into_iter()
            .enumerate()
            .map(|(k, ((at, way), pace))| {
                // Right of the road's middle.
                let place = [at[0] + way[1] * 2.0, at[1] - way[0] * 2.0, at[2]];
                Other {
                    id: 100 + k as i32,
                    descriptor: 3,
                    controller: 4,
                    position: place,
                    velocity: [way[0] * pace, way[1] * pace, 0.0],
                    heading: [way[0], way[1], 0.0],
                    signed_speed: pace,
                    speed: pace,
                    bounds: Some(crate::ai_planner::Bounds::Box {
                        center: [0.0; 3],
                        extent: [2.2, 0.9, 0.7],
                    }),
                    ..Other::default()
                }
            })
    }
}

#[test]
#[ignore = "a measurement"]
fn outrun_step_cost() {
    let number = |name: &str, or: u64| {
        std::env::var(name)
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or(or)
    };
    let seeds = number("OUTRUN_SEEDS", 8);
    let seconds = number("OUTRUN_SECONDS", 120);
    let passes = number("OUTRUN_PASSES", 3);
    let globalb = game_file("nfsu2/GLOBAL/GLOBALB.BUN").expect("the game");
    let routes = game_file("nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin").expect("the routes");
    let file = Arc::new(crate::ai_route::parse_route_file(&routes).unwrap());
    let normalisers = crate::car_ratings::Normalisers::parse(&globalb).unwrap();
    let exists = |name: &str| game_file(&format!("nfsu2/CARS/{name}/GEOMETRY.BIN")).is_some();
    let data = load_region(&crate::track_region::BAYVIEW).expect("the cook");
    let world = RaceWorld::new(&data, &crate::race_barriers::On::none());

    let picks = |run: u64| {
        crate::career_outrun::ambient_picks(
            &globalb,
            3,
            4.0,
            None,
            1,
            0x1234_5678 + run as u32,
            &exists,
        )
    };
    for (label, goal, cars) in [
        ("an outrun", Some(Goal::Chase { target: 0 }), 0),
        ("an outrun among cars", Some(Goal::Chase { target: 0 }), 6),
        ("on the road among cars", None, 6),
    ] {
        let mut digest = 0xCBF2_9CE4_8422_2325u64;
        let mut least: Vec<f64> = Vec::new();
        let mut worst: Vec<(f64, String)> = Vec::new();
        // The same run again: a step's time is its least, the host's other
        // work left out.
        for pass in 0..passes {
            let mut step = 0;
            for run in 0..seeds {
                let picks = picks(run);
                let pick = &picks[run as usize % picks.len()];
                let record_at = crate::car_suspension::find_record(&globalb, &pick.car).unwrap();
                let record = &globalb[record_at..record_at + crate::car_suspension::RECORD_STRIDE];
                let network = &file.network;
                let mut seed = 0x9E37_79B9 + run * 7919;
                let mut leader = Leader {
                    node: any_node(network, &mut seed),
                    forward: true,
                    past: 0.0,
                };
                let (at, way) = leader.at(network);
                let ground = RacerGround::new(&world);
                let mut entrant = Entrant::new(1, pick);
                assert!(entrant.make(
                    &globalb,
                    &normalisers,
                    Car {
                        model: pick.model,
                        name: &pick.car,
                        record,
                        half: [0.9, 2.2],
                        full: None,
                    },
                    crate::test_track::Mode::Circuit,
                    Arc::clone(&file),
                    (at, way[1].atan2(way[0])),
                    pick.seed,
                    entrant.role(1, 2, 1.0, false),
                    &ground,
                ));
                entrant.drive.as_mut().unwrap().racer.set_goal(goal);
                let dt = 1.0 / 30.0;
                let mut pace = 40.0;
                let mut about = Cars(vec![(leader, 0.0); cars]);
                for frame in 0..seconds * 30 {
                    if frame % 120 == 0 {
                        pace = 20.0 + draw(&mut seed) * 45.0;
                    }
                    if !leader.go(network, pace * dt, &mut seed) {
                        leader.forward = !leader.forward;
                        leader.past = 0.0;
                    }
                    let (place, way) = leader.at(network);
                    let drive = entrant.drive.as_mut().unwrap();
                    let me = drive.position();
                    if (me[0] - place[0]).hypot(me[1] - place[1]) > 300.0 {
                        // The outrun over; another begun beside the leader.
                        drive.place_at((place, way[1].atan2(way[0])), 20.0, &ground);
                    }
                    drive.others = vec![Other {
                        id: 0,
                        descriptor: 1,
                        controller: 1,
                        participant: true,
                        position: place,
                        velocity: [way[0] * pace, way[1] * pace, 0.0],
                        heading: [way[0], way[1], 0.0],
                        signed_speed: pace,
                        speed: pace,
                        node: Some(leader.node),
                        ..Other::default()
                    }];
                    let own = drive.as_other((entrant.clock * 4000.0) as u32);
                    let drive = entrant.drive.as_mut().unwrap();
                    drive.others.push(own);
                    drive.humans = vec![place];
                    if cars > 0 {
                        let me = drive.position();
                        let on = drive.racer.route.node.map_or(leader, |node| Leader {
                            node,
                            forward: drive.racer.route.forward,
                            past: 0.0,
                        });
                        about.go(network, on, me, dt, &mut seed);
                        drive.others.extend(about.others(network));
                    }
                    ai_chase::WORK.with(|w| w.set((0, 0)));
                    let started = Instant::now();
                    entrant.roam(dt, 7, 2, Some(1), false, false, &ground);
                    let us = started.elapsed().as_secs_f64() * 1e6;
                    if pass == 0 {
                        least.push(us);
                    } else {
                        least[step] = least[step].min(us);
                    }
                    let us = least[step];
                    step += 1;
                    let drive = entrant.drive.as_ref().unwrap();
                    if pass + 1 == passes && (worst.len() < 12 || us > worst.last().unwrap().0) {
                        let (walked, reached) = ai_chase::WORK.with(|w| w.get());
                        let PlanWork { paths, states } = drive.racer.work;
                        let p = drive.position();
                        let apart = (p[0] - place[0]).hypot(p[1] - place[1]);
                        worst.push((
                            us,
                            format!(
                                "run {run} frame {frame}: planned {} {paths} times, searched \
                                 {walked} stretches {states} pops {reached} along, {apart:.0} m \
                                 apart; {}",
                                drive.racer.full_plan,
                                entrant.status()
                            ),
                        ));
                        worst.sort_by(|a, b| b.0.total_cmp(&a.0));
                        worst.truncate(12);
                    }
                    if pass > 0 {
                        continue;
                    }
                    let drive = entrant.drive.as_ref().unwrap();
                    for value in drive
                        .position()
                        .into_iter()
                        .chain(drive.velocity())
                        .chain([drive.racer.target_speed, drive.rpm()])
                    {
                        mix(&mut digest, u64::from(value.to_bits()));
                    }
                    mix(&mut digest, u64::from(drive.steering_word));
                    mix(
                        &mut digest,
                        format!("{:?}", drive.racer.route.node).len() as u64,
                    );
                    if let Some((segment, index)) = drive.racer.route.node {
                        mix(&mut digest, segment as u64);
                        mix(&mut digest, index as u64);
                    }
                    for node in &drive.racer.route.path.nodes {
                        for &value in node {
                            mix(&mut digest, u64::from(value.to_bits()));
                        }
                    }
                }
            }
        }
        println!(
            "{label}: {} steps, us: {}",
            least.len(),
            Spread(least).line()
        );
        for (us, what) in &worst {
            println!("{us:.0} us: {what}");
        }
        println!("digest {digest:016X}");
    }
}
