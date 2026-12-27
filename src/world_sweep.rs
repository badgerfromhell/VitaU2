//! The world's sweep: is every place the game puts the player, or shows on
//! its maps, a place a car can stand and drive to? The cooked collision of
//! the build, asked through the runtime's own ground and walls:
//!
//! - **teleports**: each of the pause menu's targets: a road under the car
//!   at the height it is dropped to, no wall in the car's box, a free-roam
//!   road beside it;
//! - **doors**: each shop's square and exit marker: the exit's road as
//!   `marker_on_road` finds it, no wall in the car's box, a way on wheels
//!   from the marker to a road;
//! - **zones**: every zone free roam marks (the races', messages' and
//!   special places' 13 to 15, the tips' 18, the cash's 19): ground at its
//!   centre near its own height, a way on wheels from a road into it, its
//!   place on the map's picture, and the GPS's way to it from a teleport;
//! - **roads**: free roam's roads walked a metre a step on their line and
//!   either side of it: no ground, a step in it, a wall across the line;
//! - **fences**: the original's walls through the world's whole height
//!   (`original_barriers`), which the cook stands as a band a level: every
//!   metre of each, crossed on the ground beside it; and those the cook has
//!   no wall for, the races' barriers with them, where a car reaches them;
//! - **unmet**: the original's upright polygons that neither of the
//!   contact's grids takes, where a car can stand at their foot;
//! - **driven**: a stock 240SX's hull driven at 15 m/s at each upright
//!   polygon the original does not flag as a wall (`SWEEP_SKIRTS=1`: at the
//!   `0x0800` class instead; `SWEEP_FACES=off`: with the contact as it was
//!   before it took them): whether it stops at the face.
//!
//! "A way on wheels" is a flood over a metre and a half's grid, ground to
//! ground within [`CLIMB`], no wall between at a car's waist.
//!
//! Usage: `cargo +nightly test --release --bin pcdrive world_sweep -- --ignored --nocapture`
//! from the crate's folder, the game's files in `../nfsu2` and the build's
//! cook in `../vita-build` (`racer_sweep::cooked_files`). `WORLD_SWEEP=roads,fences`
//! takes those parts alone, `WORLD_SWEEP_REGIONS=L4RA,L4RD` those regions
//! (free roam's own is Bayview; the fences are asked in all six).

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet, VecDeque};

use crate::original_ground::Recent;
use crate::race_barriers::setup_names;
use crate::racer_sweep::{game_file, load_region, RaceWorld, RegionData};
use crate::track_region::{self, Region};
use crate::traffic_lanes::Network;

/// The car's half length and width, and its waist over the ground.
const HALF: [f32; 2] = [2.2, 0.9];
const WAIST: f32 = 0.6;
/// The flood's grid, how far it goes and the step a car climbs, metres.
const CELL: f32 = 1.5;
const REACH: f32 = 120.0;
const CLIMB: f32 = 0.9;

#[derive(Default)]
struct Flags(Vec<(String, String)>);

impl Flags {
    fn add(&mut self, class: &str, detail: String) {
        self.0.push((class.to_string(), detail));
    }
}

fn seen(world: &RaceWorld, recent: &RefCell<Recent>, p: [f32; 3]) -> Option<f32> {
    crate::world_ground::original_height(
        &world.triangles,
        &world.drive,
        &mut recent.borrow_mut(),
        Some(&world.data.sections),
        &|section| world.span(section),
        p,
    )
}

/// The world a car meets as shipped: the original's walls alone (Drawn walls
/// at No one).
fn as_shipped<'a>(data: &'a RegionData, on: &crate::race_barriers::On) -> RaceWorld<'a> {
    let mut world = RaceWorld::new(data, on);
    world.original_only = true;
    world
}

/// The wall between two points, a one-sided one met from behind left out:
/// the original's contact pushes the car on to its face (`0x593DF0`).
fn wall(world: &RaceWorld, a: [f32; 3], b: [f32; 3]) -> Option<(usize, [f32; 3])> {
    world
        .wall_crossed(a, b)
        .filter(|(_, _, behind)| !behind)
        .map(|(key, hit, _)| (key, hit))
}

/// The first wall in a car's box at `at`, `heading`: its two diagonals and
/// its middle line at the waist, from the middle out.
fn wall_in_car(world: &RaceWorld, at: [f32; 3], heading: f32) -> Option<[f32; 3]> {
    let (sin, cos) = heading.sin_cos();
    let corner = |x: f32, y: f32| {
        [
            at[0] + cos * x * HALF[0] - sin * y * HALF[1],
            at[1] + sin * x * HALF[0] + cos * y * HALF[1],
            at[2] + WAIST,
        ]
    };
    let middle = [at[0], at[1], at[2] + WAIST];
    let ends = [
        corner(-1.0, -1.0),
        corner(1.0, 1.0),
        corner(-1.0, 1.0),
        corner(1.0, -1.0),
        corner(-1.0, 0.0),
        corner(1.0, 0.0),
    ];
    // And the upright faces no wall flag marks, which the body meets too
    // (`region_geometry::is_original_face`), over a kerb's height.
    let face = || {
        world
            .triangles
            .iter()
            .filter(|triangle| {
                triangle
                    .p
                    .iter()
                    .any(|p| (p[0] - at[0]).hypot(p[1] - at[1]) < 40.0)
                    && crate::region_geometry::is_original_face(triangle)
            })
            .find_map(|triangle| {
                ends.iter().find_map(|to| {
                    [0.3 - WAIST, 0.0, 1.0 - WAIST].iter().find_map(|&up| {
                        crate::car_reset::segment_crosses(
                            [middle[0], middle[1], middle[2] + up],
                            [to[0], to[1], to[2] + up],
                            &triangle.p,
                        )
                        .then_some(triangle.p[0])
                    })
                })
            })
    };
    ends.into_iter()
        .find_map(|to| wall(world, middle, to).map(|(_, hit)| hit))
        .or_else(face)
}

/// The free-roam road point nearest `at` that a car may drive on, and how
/// far off its edge `at` is.
fn road_beside(network: &Network, at: [f32; 3]) -> Option<(f32, [f32; 3])> {
    network
        .routes
        .iter()
        .filter(|route| route.kind == 0)
        .flat_map(|route| &network.points[route.first..route.first + route.count])
        .filter(|point| point.flags & 0x800 != 0 && (point.position[2] - at[2]).abs() < 4.0)
        .map(|point| {
            let away = (point.position[0] - at[0]).hypot(point.position[1] - at[1]);
            ((away - point.half_width).max(0.0), point.position)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// Whether a car on wheels gets from `from` to a road, and how far it went:
/// `Err` with the cells it could stand on.
fn way_to_road(world: &RaceWorld, network: &Network, from: [f32; 3]) -> Result<f32, usize> {
    let recent = RefCell::new(Recent::default());
    let points: Vec<([f32; 3], f32)> = network
        .routes
        .iter()
        .filter(|route| route.kind == 0)
        .flat_map(|route| &network.points[route.first..route.first + route.count])
        .filter(|point| {
            point.flags & 0x800 != 0
                && (point.position[0] - from[0]).hypot(point.position[1] - from[1]) < REACH + 30.0
        })
        .map(|point| (point.position, point.half_width.max(3.0)))
        .collect();
    let on_road = |p: [f32; 3]| {
        points.iter().any(|(at, half)| {
            (at[0] - p[0]).hypot(at[1] - p[1]) < *half && (at[2] - p[2]).abs() < 2.0
        })
    };
    let mut been = HashSet::from([(0i32, 0i32)]);
    let mut queue = VecDeque::from([((0i32, 0i32), from[2])]);
    while let Some((cell, height)) = queue.pop_front() {
        let here = [
            from[0] + cell.0 as f32 * CELL,
            from[1] + cell.1 as f32 * CELL,
            height,
        ];
        if on_road(here) {
            return Ok((here[0] - from[0]).hypot(here[1] - from[1]));
        }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let next = (cell.0 + dx, cell.1 + dy);
            let to = [
                from[0] + next.0 as f32 * CELL,
                from[1] + next.1 as f32 * CELL,
            ];
            if (to[0] - from[0]).hypot(to[1] - from[1]) > REACH || been.contains(&next) {
                continue;
            }
            let Some(ground) = seen(world, &recent, [to[0], to[1], height + CLIMB]) else {
                continue;
            };
            if (ground - height).abs() > CLIMB
                || wall(
                    world,
                    [here[0], here[1], height + WAIST],
                    [to[0], to[1], ground + WAIST],
                )
                .is_some()
            {
                continue;
            }
            been.insert(next);
            queue.push_back((next, ground));
        }
    }
    Err(been.len())
}

fn teleports(world: &RaceWorld, network: &Network, flags: &mut Flags) {
    for target in &crate::pause_menu::TELEPORTS {
        let ground = crate::chassis_ground::surface_height_near(
            &world.triangles,
            &world.drive,
            [target.x, target.y],
            target.ground,
        );
        let Some(ground) = ground else {
            flags.add("a teleport with no road under it", target.name.to_string());
            continue;
        };
        let at = [target.x, target.y, ground];
        if (ground - target.ground).abs() > 0.5 {
            flags.add(
                "a teleport's height off its road's",
                format!("{}: {:.2} for {ground:.2}", target.name, target.ground),
            );
        }
        if let Some(hit) = wall_in_car(world, at, target.heading) {
            flags.add(
                "a wall in a teleport's car",
                format!("{} at {hit:.1?}", target.name),
            );
        }
        let beside = road_beside(network, at);
        let way = way_to_road(world, network, at);
        if way.is_err() {
            flags.add(
                "a teleport with no way to a road",
                format!("{}: {way:?}, nearest {beside:.1?}", target.name),
            );
        }
        // How many unflagged upright faces the car's own test had to look
        // through, so that none in it is an answer.
        let faces = world
            .triangles
            .iter()
            .filter(|triangle| {
                crate::region_geometry::is_original_face(triangle)
                    && triangle
                        .p
                        .iter()
                        .any(|p| (p[0] - at[0]).hypot(p[1] - at[1]) < 40.0)
            })
            .count();
        println!(
            "teleport {}: ground {ground:.2}, road {:.1} m off, {faces} upright faces by it",
            target.name,
            beside.map_or(f32::NAN, |(away, _)| away)
        );
    }
}

/// The shops' ways out, in the world of the stage each opens at: where the
/// exit scene (`ShopExit1`) leaves the car.
fn doors(
    worlds: &[(RaceWorld, Network)],
    doors: &[crate::shops::Entrance],
    scene: &crate::shop_scene::ShopScene,
    flags: &mut Flags,
) {
    for door in doors {
        let (world, network) = &worlds[usize::from(door.shop.stage).min(5)];
        let Some(exit) = door.exit else {
            flags.add("a shop with no way out", door.shop.name.clone());
            continue;
        };
        let road = |place: [f32; 2], height: f32| {
            crate::chassis_ground::surface_height_near(
                &world.triangles,
                &world.drive,
                place,
                height,
            )
        };
        let place = [exit.position[0], exit.position[1]];
        let Some(ground) = road(place, door.zone.height) else {
            flags.add("a shop's exit with no road", door.shop.name.clone());
            continue;
        };
        let frame = crate::shop_scene::Frame::at_marker([place[0], place[1], ground], exit.heading);
        let (point, yaw) = scene.car(scene.seconds());
        let (left, heading) = (frame.point(point), frame.yaw(yaw));
        let Some(ground) = road([left[0], left[1]], left[2]) else {
            flags.add(
                "a shop's leaving car with no road",
                format!("{} {left:.1?}", door.shop.name),
            );
            continue;
        };
        let at = [left[0], left[1], ground];
        if let Some(hit) = wall_in_car(world, at, heading) {
            flags.add(
                "a wall in a shop's leaving car",
                format!("{} at {hit:.1?}", door.shop.name),
            );
        }
        let way = way_to_road(world, network, at);
        if let Err(cells) = way {
            flags.add(
                "a shop's exit with no way to a road",
                format!("{} {at:.1?}: {cells} cells", door.shop.name),
            );
        }
        // And in: the square itself from a road.
        let square = [door.zone.centre[0], door.zone.centre[1]];
        let entry = road(square, door.zone.height)
            .map(|ground| way_to_road(world, network, [square[0], square[1], ground]));
        if !matches!(entry, Some(Ok(_))) {
            flags.add(
                "a shop's door no car can reach",
                format!("{} {square:.1?}: {entry:?}", door.shop.name),
            );
        }
        println!(
            "door {} (stage {}): out at {at:.1?}, way {way:.0?}, in {entry:.0?}",
            door.shop.name, door.shop.stage
        );
    }
}

/// The zones of `kinds`, their ground, the way to them, the map and the GPS.
fn zones(
    worlds: &[(RaceWorld, Network)],
    zones: &[crate::shops::Zone],
    catalogue: &crate::career::Catalogue,
    calibration: crate::minimap::Calibration,
    flags: &mut Flags,
) {
    let mut counts = BTreeMap::<u32, [usize; 3]>::new();
    for (index, zone) in zones.iter().enumerate() {
        if ![13, 14, 15, 18, 19].contains(&zone.kind) {
            continue;
        }
        let who = format!(
            "zone {index} kind {} {:08X} {:.0?}",
            zone.kind, zone.name_hash, zone.centre
        );
        // An event's in the world of its own stage, the rest in the last's,
        // every gate open.
        let event = catalogue
            .events
            .iter()
            .find(|event| event.zone_hash == zone.name_hash);
        let stage = event.map_or(5, |event| event.stage.clamp(0, 5) as usize);
        let who = match event {
            Some(event) => format!("{who} {} (stage {stage})", event.name),
            None => who,
        };
        let (world, network) = &worlds[stage];
        let recent = RefCell::new(Recent::default());
        let count = counts.entry(zone.kind).or_default();
        count[0] += 1;
        let [cx, cy] = zone.centre;
        // A height of 0 asks for the ground under the middle, the top one
        // (`event_markers`, `0x6054B0`).
        let from = if zone.height == 0.0 {
            500.0
        } else {
            zone.height + 1.0
        };
        let Some(ground) = seen(world, &recent, [cx, cy, from]) else {
            // Any of the zone will do: the car has to touch it.
            let [x0, y0] = zone.box_min;
            let [x1, y1] = zone.box_max;
            let some = (0..=20)
                .flat_map(|i| (0..=20).map(move |j| (i, j)))
                .map(|(i, j)| {
                    [
                        x0 + (x1 - x0) * i as f32 / 20.0,
                        y0 + (y1 - y0) * j as f32 / 20.0,
                    ]
                })
                .filter(|&p| zone.contains(p))
                .find_map(|p| {
                    let ground = seen(world, &recent, [p[0], p[1], from])?;
                    way_to_road(world, network, [p[0], p[1], ground]).ok()
                });
            flags.add(
                "no ground at a zone's middle",
                format!("{who}, height {:.1}: elsewhere in it {some:?}", zone.height),
            );
            continue;
        };
        if zone.height != 0.0 && (ground - zone.height).abs() > 1.0 {
            flags.add(
                "a zone's height off its ground",
                format!("{who}: {:.1} for {ground:.1}", zone.height),
            );
        }
        match way_to_road(world, network, [cx, cy, ground]) {
            Ok(_) => count[1] += 1,
            Err(cells) => {
                // Some other point of the zone will do: it is the zone the
                // car has to touch.
                let other = zone.polygon.iter().any(|corner| {
                    let p = [
                        cx + (corner[0] - cx) * 0.9,
                        cy + (corner[1] - cy) * 0.9,
                        zone.height + 1.0,
                    ];
                    seen(world, &recent, p).is_some_and(|ground| {
                        way_to_road(world, network, [p[0], p[1], ground]).is_ok()
                    })
                });
                flags.add(
                    if other {
                        "a zone's middle closed in, an edge open"
                    } else {
                        "a zone no car can reach"
                    },
                    format!("{who}: {cells} cells"),
                );
            }
        }
        let uv = calibration.uv(cx, cy);
        if !uv.iter().all(|t| (0.0..=1.0).contains(t)) {
            flags.add("a zone off the map", format!("{who}: {uv:.2?}"));
        }
        let target = zone.words.map(|word| word as i32 as f32);
        if zone.kind != 18 && zone.kind != 19 {
            // From a street, not the start's lot, which has no road to seed on.
            let start = &crate::pause_menu::TELEPORTS[2];
            let mut search = crate::gps::Search::new(
                network,
                [start.x, start.y, start.ground],
                [start.heading.cos(), start.heading.sin()],
                target,
                crate::gps::HUMAN,
            );
            match search.run(network, || false) {
                Some(crate::gps::Outcome::Found(path)) => {
                    count[2] += 1;
                    let trail = path.trail(network, target);
                    let last = trail.last().map(|at| {
                        network.points[network.routes[at.route].first + at.point].position
                    });
                    let short = last.map_or(f32::MAX, |p| (p[0] - cx).hypot(p[1] - cy));
                    if short > crate::gps::ARRIVAL + 20.0 {
                        flags.add(
                            "the GPS's way ending short of a zone",
                            format!("{who}: {short:.0} m, target {target:.0?}"),
                        );
                    }
                }
                outcome => flags.add(
                    "no GPS way to a zone",
                    format!("{who}: target {target:.0?}, {outcome:?}"),
                ),
            }
        }
    }
    for (kind, [all, reached, guided]) in counts {
        println!("zones of kind {kind}: {all}, reached {reached}, the GPS to {guided}");
    }
}

/// Every road walked, its line and four beside it, at `stage`'s gates.
fn roads(world: &RaceWorld, network: &Network, what: &str, flags: &mut Flags) {
    let (mut metres, mut lines) = (0usize, 0usize);
    for route in network.routes.iter().filter(|route| route.kind == 0) {
        let points = &network.points[route.first..route.first + route.count];
        for share in [0.0f32, -0.45, 0.45, -0.8, 0.8] {
            lines += 1;
            let recent = RefCell::new(Recent::default());
            let mut last = None::<[f32; 3]>;
            for pair in points.windows(2) {
                if pair[0].flags & pair[1].flags & 0x800 == 0 {
                    last = None;
                    continue;
                }
                let side = |p: &crate::traffic_lanes::Point| {
                    let offset = share * p.widths[usize::from(share > 0.0)];
                    [
                        p.position[0] + p.tangent[1] * offset,
                        p.position[1] - p.tangent[0] * offset,
                        p.position[2],
                    ]
                };
                let (a, b) = (side(&pair[0]), side(&pair[1]));
                let steps = (a[0] - b[0]).hypot(a[1] - b[1]).ceil().max(1.0) as usize;
                for k in 0..steps {
                    metres += 1;
                    let t = k as f32 / steps as f32;
                    let p: [f32; 3] = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
                    let from = last.map_or(p[2] + 1.0, |last| last[2] + CLIMB);
                    let Some(ground) = seen(world, &recent, [p[0], p[1], from])
                        .or_else(|| seen(world, &recent, [p[0], p[1], p[2] + 1.0]))
                    else {
                        let class = if share == 0.0 {
                            "no ground on a road's line"
                        } else {
                            "no ground beside a road's line"
                        };
                        flags.add(
                            class,
                            format!(
                                "{what} {} {p:.1?} share {share}, {}",
                                route.name,
                                crate::race_sweep::describe(world, p)
                            ),
                        );
                        last = None;
                        continue;
                    };
                    let here = [p[0], p[1], ground];
                    if let Some(before) = last {
                        let up = ground - before[2];
                        if up.abs() > 0.6 {
                            let class = if share == 0.0 {
                                "a step in a road's line"
                            } else {
                                "a step beside a road's line"
                            };
                            flags.add(
                                class,
                                format!("{what} {} {here:.1?} {up:+.2} share {share}", route.name),
                            );
                        }
                        let waist = |p: [f32; 3]| [p[0], p[1], p[2] + WAIST];
                        if share.abs() < 0.5 {
                            if let Some((key, hit, behind)) =
                                world.wall_crossed(waist(before), waist(here))
                            {
                                let class = if share == 0.0 {
                                    "a wall across a road's line"
                                } else {
                                    "a wall across a line beside"
                                };
                                flags.add(
                                    class,
                                    format!(
                                        "{what} {} {hit:.1?} flags {:04X} group {} share {share}{}",
                                        route.name,
                                        world.triangles[key].collision_flags,
                                        world.triangles[key].barrier,
                                        if behind { " from behind" } else { "" }
                                    ),
                                );
                            }
                        }
                    }
                    last = Some(here);
                }
            }
        }
    }
    println!("{what}: {metres} m walked on {lines} lines");
}

/// The original's fences crossed on the ground beside them.
/// The places found open, four metres apart.
fn fences(
    world: &RaceWorld,
    region: &Region,
    network: Option<&Network>,
    flags: &mut Flags,
) -> Vec<([f32; 3], u16)> {
    let mut places = Vec::new();
    let (Some(bundle), Some(stream)) = (
        game_file(&region.bundle.replace("ux0:data/", "")),
        game_file(&region.stream.replace("ux0:data/", "")),
    ) else {
        return places;
    };
    let directory = crate::track_streamer::parse_track_streamer(&bundle).expect("a directory");
    let recent = RefCell::new(Recent::default());
    let (mut fences, mut metres, mut open, mut short) = (0usize, 0usize, 0usize, 0usize);
    let mut rises = [0usize; 8];
    for record in directory.payload_records() {
        let Ok(bytes) = record.stream_slice(&stream) else {
            continue;
        };
        let Ok(collision) = crate::world_collision::parse_world_collision(bytes) else {
            continue;
        };
        for polygon in &collision.polygons {
            if !crate::original_barriers::is_fence(polygon) {
                continue;
            }
            fences += 1;
            let v = &polygon.vertices;
            let (a, b) = (0..4)
                .map(|i| (v[i], v[(i + 1) % 4]))
                .max_by(|x, y| {
                    let d = |(a, b): &([f32; 3], [f32; 3])| (a[0] - b[0]).hypot(a[1] - b[1]);
                    d(x).total_cmp(&d(y))
                })
                .unwrap();
            let length = (b[0] - a[0]).hypot(b[1] - a[1]);
            let across = [-(b[1] - a[1]) / length, (b[0] - a[0]) / length];
            let top = v.iter().map(|p| p[2]).fold(f32::MIN, f32::max);
            let bottom = v.iter().map(|p| p[2]).fold(f32::MAX, f32::min);
            // A place every two metres.
            let steps = (length / 2.0).ceil().max(1.0) as usize;
            for k in 0..steps {
                metres += 2;
                let t = (k as f32 + 0.5) / steps as f32;
                let on = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                let beside = |d: f32| [on[0] + across[0] * d, on[1] + across[1] * d];
                for d in [-1.0f32, 1.0] {
                    let p = beside(d);
                    // Every level of ground on this side.
                    let mut from = top + 1.0;
                    while let Some(ground) = seen(world, &recent, [p[0], p[1], from]) {
                        // A ground over the one before: the last one again.
                        if ground < bottom || ground - 2.0 >= from {
                            break;
                        }
                        from = ground - 2.0;
                        let far = beside(-d);
                        let crossed = |z: f32| {
                            world
                                .wall_crossed([p[0], p[1], z], [far[0], far[1], z])
                                .is_some()
                        };
                        if !crossed(ground + WAIST) {
                            open += 1;
                            let at = [p[0], p[1], ground];
                            let near = network
                                .and_then(|network| road_beside(network, at))
                                .map_or(f32::NAN, |(away, _)| away);
                            let known = places.iter().any(|(q, _): &([f32; 3], u16)| {
                                (q[0] - at[0]).hypot(q[1] - at[1]) < 4.0
                                    && (q[2] - at[2]).abs() < 2.0
                            });
                            if !known {
                                places.push((at, polygon.flags));
                            }
                            flags.add(
                                "a fence open on the ground beside it",
                                format!(
                                    "{} {} [{:.1}, {:.1}, {ground:.1}] flags {:04X} road {near:.0} m off",
                                    region.name, record.name, p[0], p[1], polygon.flags
                                ),
                            );
                        } else if !crossed(ground + 1.5) {
                            short += 1;
                        }
                        for (n, rise) in rises.iter_mut().enumerate() {
                            *rise += usize::from(crossed(ground + 0.5 + n as f32));
                        }
                    }
                }
            }
        }
    }
    println!(
        "{}: {fences} fences, {metres} m; {open} open at the waist, {short} open at 1.5 m; \
         closed at 0.5, 1.5 .. 7.5 m over the ground: {rises:?}",
        region.name
    );
    places
}

/// A stock 240SX driven at 15 m/s at each upright polygon of the original's
/// that the cook carries as ground: whether it stops at the face.
fn driven(world: &RaceWorld, network: &Network, flags: &mut Flags) {
    use crate::car_hull::{read_hulls, BodyShape, RigidBody};
    use crate::chassis_contact::{ContactWorld, Polygon, PortBody};
    let (Some(globalb), Some(car)) = (
        game_file("nfsu2/GLOBAL/GLOBALB.BUN"),
        game_file("nfsu2/CARS/240SX/GEOMETRY.BIN"),
    ) else {
        return;
    };
    let hulls = read_hulls(&car);
    let hull = hulls
        .iter()
        .find(|hull| hull.name == "240SX_CV")
        .expect("a hull");
    let rigid = RigidBody::read(&globalb, "240SX").expect("a body");
    let shape = BodyShape::new(hull, rigid.cog);
    let front = shape.raw.iter().map(|v| v[0]).fold(f32::MIN, f32::max);
    let floor = shape.raw.iter().map(|v| v[2]).fold(f32::MAX, f32::min);
    let recent = RefCell::new(Recent::default());
    // `SWEEP_SKIRTS=1` drives at the `0x0800` class instead.
    let skirts = std::env::var("SWEEP_SKIRTS").is_ok();
    let (mut tried, mut stopped, mut lifted) = (0usize, 0usize, 0usize);
    for (index, triangle) in world.triangles.iter().enumerate() {
        let p = triangle.p;
        let normal = crate::vecmath::triangle_normal(&p);
        let size = normal.iter().map(|n| n * n).sum::<f32>().sqrt();
        if !triangle.original_collision
            || triangle.body_collision
            || triangle.collision_flags & 0x0200 != 0
            || (triangle.collision_flags & 0x0800 != 0) != skirts
            || !(normal[2].abs() < 0.3 * size)
        {
            continue;
        }
        let flat = normal[0].hypot(normal[1]).max(1e-6);
        let out = [normal[0] / flat, normal[1] / flat];
        let middle: [f32; 2] = std::array::from_fn(|k| (p[0][k] + p[1][k] + p[2][k]) / 3.0);
        let low = p.iter().map(|p| p[2]).fold(f32::MAX, f32::min);
        let high = p.iter().map(|p| p[2]).fold(f32::MIN, f32::max);
        for side in [1.0f32, -1.0] {
            let off = |d: f32| [middle[0] + out[0] * side * d, middle[1] + out[1] * side * d];
            let Some(foot) = seen(world, &recent, [off(1.0)[0], off(1.0)[1], low + 1.0]) else {
                continue;
            };
            if high - foot < 0.4 || low - foot > 1.2 {
                continue;
            }
            let start = off(front + 2.5);
            let Some(ground) = seen(world, &recent, [start[0], start[1], foot + 1.0]) else {
                continue;
            };
            if (ground - foot).abs() > 0.5
                || way_to_road(world, network, [start[0], start[1], ground]).is_err()
            {
                continue;
            }
            tried += 1;
            let heading = (-out[1] * side).atan2(-out[0] * side);
            let mut body = PortBody {
                origin: [start[0], start[1], ground - floor + 0.15],
                heading,
                pitch: 0.0,
                roll: 0.0,
                yaw_rate: 0.0,
                pitch_rate: 0.0,
                roll_rate: 0.0,
                origin_velocity: [-out[0] * side * 15.0, -out[1] * side * 15.0, 0.0],
                wheels_in_contact: 4,
                previous_contacts: 4,
            };
            let mut contact = ContactWorld::new(shape.clone(), rigid);
            let (mut through, mut top) = (f32::MIN, f32::MIN);
            for _ in 0..30 {
                contact.begin_step(&body, 1.0 / 60.0);
                for axis in 0..2 {
                    body.origin[axis] += body.origin_velocity[axis] / 60.0;
                }
                let step = contact.step(&body, &world.triangles, &mut |low, high, drawn, out| {
                    world.gather(low, high, drawn, out)
                });
                body = step.body;
                body.origin_velocity[2] = 0.0;
                let nose = (middle[0] - body.origin[0]) * out[0] * side
                    + (middle[1] - body.origin[1]) * out[1] * side
                    + front;
                through = through.max(nose);
                top = top.max(body.origin[2]);
            }
            let stops = through < 0.5;
            let rise = rise(&p, middle);
            // The polygon the contact makes of it, if it lists it, and
            // whether its face looks at the car: a one-sided wall met from
            // behind lets the car through in the original too.
            let mut near = Vec::new();
            world.gather(
                [middle[0] - 0.5, middle[1] - 0.5],
                [middle[0] + 0.5, middle[1] + 0.5],
                false,
                &mut near,
            );
            let mut polygons = Vec::new();
            Polygon::collect(&world.triangles, &near, &mut polygons);
            let face = polygons
                .iter()
                .find(|polygon| {
                    polygon.key == index || polygon.count == 4 && polygon.key + 1 == index
                })
                .map(|polygon| {
                    let n = polygon.normal;
                    let to_car = (n[0] * out[0] + n[1] * out[1]) * side;
                    (polygon.two_sided, to_car > 0.0)
                });
            stopped += usize::from(stops);
            lifted += usize::from(top > ground - floor + 1.0);
            flags.add(
                if stops {
                    "an upright stops a car"
                } else {
                    "an upright lets a car through"
                },
                format!(
                    "record {:?} flags {:04X} [{:.1}, {:.1}, {foot:.1}] {:.1} m tall, {rise:.2} m \
                     at its middle, side {side}: \
                     nose {through:.1} m past it, {:.1} m up, \
                     (two-sided, facing the car) {face:?}",
                    world.record_of(index),
                    triangle.collision_flags,
                    middle[0],
                    middle[1],
                    high - foot,
                    top - (ground - floor)
                ),
            );
        }
    }
    println!("driven at {tried} uprights: {stopped} stop it, {lifted} throw it up a metre");
}

/// How tall an upright triangle stands on the vertical through its middle: a
/// kerb's riser along a slope spans the slope's height and stands 10 cm.
fn rise(p: &[[f32; 3]; 3], middle: [f32; 2]) -> f32 {
    let (a, b) = (0..3)
        .map(|i| (p[i], p[(i + 1) % 3]))
        .max_by(|x, y| {
            let d = |(a, b): &([f32; 3], [f32; 3])| (a[0] - b[0]).hypot(a[1] - b[1]);
            d(x).total_cmp(&d(y))
        })
        .unwrap();
    let length = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-4);
    let along =
        |q: [f32; 2]| ((q[0] - a[0]) * (b[0] - a[0]) + (q[1] - a[1]) * (b[1] - a[1])) / length;
    let at = along(middle);
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for i in 0..3 {
        let (c, e) = (p[i], p[(i + 1) % 3]);
        let (s, t) = (along([c[0], c[1]]), along([e[0], e[1]]));
        if (s - at) * (t - at) <= 0.0 && (t - s).abs() > 1e-4 {
            let z = c[2] + (at - s) / (t - s) * (e[2] - c[2]);
            low = low.min(z);
            high = high.max(z);
        }
    }
    (high - low).max(0.0)
}

/// The original's extruded polygons that stand in `world`'s run and have no
/// wall in the cook, where a car reaches their line from one of `network`'s
/// roads: `append_fence_walls` stands one only on drawn ground within 0.6 m
/// of its line. With `barriers` the run's own groups, else the static
/// fences.
fn dropped(
    world: &RaceWorld,
    region: &Region,
    network: &Network,
    barriers: Option<(
        &crate::race_barriers::RaceBarriers,
        &crate::race_barriers::On,
    )>,
    what: &str,
    flags: &mut Flags,
) {
    let (Some(bundle), Some(stream)) = (
        game_file(&region.bundle.replace("ux0:data/", "")),
        game_file(&region.stream.replace("ux0:data/", "")),
    ) else {
        return;
    };
    let key = |a: [f32; 3], b: [f32; 3]| {
        let round = |p: [f32; 3]| [(p[0] * 50.0).round() as i32, (p[1] * 50.0).round() as i32];
        let (a, b) = (round(a), round(b));
        if a < b {
            (a, b)
        } else {
            (b, a)
        }
    };
    let stood: HashSet<_> = world
        .triangles
        .iter()
        .filter(|triangle| triangle.original_collision && triangle.body_collision)
        .flat_map(|triangle| {
            let [a, b, c] = triangle.p;
            [key(a, b), key(b, c), key(c, a)]
        })
        .collect();
    let directory = crate::track_streamer::parse_track_streamer(&bundle).expect("a directory");
    let recent = RefCell::new(Recent::default());
    let (mut polygons, mut without, mut reached) = (0usize, 0usize, 0usize);
    let mut asked = Vec::<([f32; 3], bool)>::new();
    for record in directory.payload_records() {
        let Ok(bytes) = record.stream_slice(&stream) else {
            continue;
        };
        let Ok(collision) = crate::world_collision::parse_world_collision(bytes) else {
            continue;
        };
        for polygon in &collision.polygons {
            let stands = match barriers {
                None => crate::original_barriers::is_fence(polygon) && polygon.surface & 0xFF == 0,
                Some((barriers, on)) => {
                    polygon.surface & 0xFF != 0
                        && !polygon.visible_in_free_roam()
                        && barriers
                            .polygon_bits((polygon.surface & 0xFF) as u8)
                            .is_some_and(|bits| bits != 0 && on.stands(bits))
                }
            };
            if !stands {
                continue;
            }
            polygons += 1;
            let v = &polygon.vertices;
            let (a, b) = (0..4)
                .map(|i| (v[i], v[(i + 1) % 4]))
                .max_by(|x, y| {
                    let d = |(a, b): &([f32; 3], [f32; 3])| (a[0] - b[0]).hypot(a[1] - b[1]);
                    d(x).total_cmp(&d(y))
                })
                .unwrap();
            let length = (b[0] - a[0]).hypot(b[1] - a[1]);
            if length < 0.05 || stood.contains(&key(a, b)) {
                continue;
            }
            without += 1;
            let across = [-(b[1] - a[1]) / length, (b[0] - a[0]) / length];
            let steps = (length / 2.0).ceil().max(1.0) as usize;
            let mut met = None;
            'line: for k in 0..steps {
                let t = (k as f32 + 0.5) / steps as f32;
                let on = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                for d in [0.5f32, -0.5, 1.0, -1.0, 1.7, -1.7, 2.4, -2.4] {
                    let p = [on[0] + across[0] * d, on[1] + across[1] * d];
                    let mut from = 1000.0;
                    while let Some(ground) = seen(world, &recent, [p[0], p[1], from]) {
                        if ground - 2.0 >= from {
                            break;
                        }
                        from = ground - 2.0;
                        let at = [p[0], p[1], ground];
                        let up = |q: [f32; 2]| [q[0], q[1], ground + WAIST];
                        if wall(world, up(p), up(on)).is_some() {
                            continue;
                        }
                        let near = asked.iter().find(|(q, _)| {
                            (q[0] - at[0]).hypot(q[1] - at[1]) < 3.0 && (q[2] - at[2]).abs() < 2.0
                        });
                        let way = match near {
                            Some((_, way)) => *way,
                            None => {
                                let way = way_to_road(world, network, at).is_ok();
                                asked.push((at, way));
                                way
                            }
                        };
                        if way {
                            met = Some((at, d));
                            break 'line;
                        }
                    }
                }
            }
            if let Some((at, d)) = met {
                reached += 1;
                let away = road_beside(network, at).map_or(f32::NAN, |(away, _)| away);
                flags.add(
                    "a wall of the original's not in the cook",
                    format!(
                        "{what} {} {at:.1?} {length:.1} m long flags {:04X} group {:02X}, {:.1} m \
                         off its line, {away:.0} m off a road",
                        record.name,
                        polygon.flags,
                        polygon.surface & 0xFF,
                        d.abs()
                    ),
                );
            }
        }
    }
    println!(
        "{what}: {polygons} extruded polygons, {without} with no wall cooked, {reached} of them \
         reached from a road"
    );
}

/// The open places a car reaches from `network`'s roads with `world`'s walls.
fn open_reached(
    world: &RaceWorld,
    network: &Network,
    places: &[([f32; 3], u16)],
    what: &str,
    flags: &mut Flags,
) {
    let mut reached = 0;
    for (at, bits) in places {
        if let Ok(far) = way_to_road(world, network, *at) {
            reached += 1;
            flags.add(
                "an open fence reached from a road",
                format!("{what} {at:.1?} flags {bits:04X}, {far:.0} m"),
            );
        }
    }
    println!("{what}: {reached} of {} open places reached", places.len());
}

/// The original's upright polygons no car meets: `0x5AE930` takes every
/// polygon whatever its flags or slope. Each asked on the ground at its
/// foot: how tall it stands there, and whether a wall the car does meet
/// stands with it.
fn unmet(world: &RaceWorld, region: &Region, network: Option<&Network>, flags: &mut Flags) {
    let recent = RefCell::new(Recent::default());
    let mut classes = BTreeMap::<String, [usize; 6]>::new();
    for (index, triangle) in world.triangles.iter().enumerate() {
        if !triangle.original_collision
            || crate::region_geometry::CollisionGrid::accepts(triangle)
            || crate::region_geometry::SurfaceGrid::accepts(triangle)
        {
            continue;
        }
        let p = triangle.p;
        let count = classes
            .entry(format!("flags {:04X}", triangle.collision_flags))
            .or_default();
        count[0] += 1;
        let low = p.iter().map(|p| p[2]).fold(f32::MAX, f32::min);
        let high = p.iter().map(|p| p[2]).fold(f32::MIN, f32::max);
        // Its line on the ground: the longest edge seen from above.
        let (a, b) = (0..3)
            .map(|i| (p[i], p[(i + 1) % 3]))
            .max_by(|x, y| {
                let d = |(a, b): &([f32; 3], [f32; 3])| (a[0] - b[0]).hypot(a[1] - b[1]);
                d(x).total_cmp(&d(y))
            })
            .unwrap();
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        if length < 0.3 {
            count[1] += 1;
            continue;
        }
        let across = [-(b[1] - a[1]) / length, (b[0] - a[0]) / length];
        let middle: [f32; 2] = std::array::from_fn(|k| (p[0][k] + p[1][k] + p[2][k]) / 3.0);
        // A car at the foot on either side, the face from its bumper's
        // height up in its way.
        let mut foot = None;
        for d in [-1.2f32, 1.2] {
            let at = [middle[0] + across[0] * d, middle[1] + across[1] * d];
            let Some(ground) = seen(world, &recent, [at[0], at[1], low + 1.0]) else {
                continue;
            };
            if high - ground < 0.4 || ground - high > 0.0 || low - ground > 1.2 {
                continue;
            }
            let far = [middle[0] - across[0] * d, middle[1] - across[1] * d];
            let met = wall(
                world,
                [at[0], at[1], ground + WAIST],
                [far[0], far[1], ground + WAIST],
            )
            .is_some();
            foot = Some((
                at,
                ground,
                met,
                seen(world, &recent, [far[0], far[1], high + 0.5]),
            ));
            if !met {
                break;
            }
        }
        let Some((at, ground, met, beyond)) = foot else {
            count[2] += 1;
            continue;
        };
        if met {
            count[3] += 1;
            continue;
        }
        let reached = network
            .is_none_or(|network| way_to_road(world, network, [at[0], at[1], ground]).is_ok());
        if !reached {
            count[4] += 1;
            continue;
        }
        count[5] += 1;
        flags.add(
            "an upright polygon of the original's no car meets",
            format!(
                "{} record {:?} flags {:04X} at [{:.1}, {:.1}, {ground:.1}] stands {:.1} m over it, \
                 {length:.1} m long, ground beyond {beyond:.1?}",
                region.name,
                world.record_of(index),
                triangle.collision_flags,
                at[0],
                at[1],
                high - ground
            ),
        );
    }
    println!(
        "{}: the original's polygons no car meets: triangles, too short, off the ground, \
         with a wall it meets, out of reach, open",
        region.name
    );
    for (what, count) in classes {
        println!("  {what}: {count:?}");
    }
}

/// The sweep. `#[ignore]`d: it reads the regions' cooks (minutes).
#[test]
#[ignore]
fn world_sweep() {
    let list = |name: &str| {
        std::env::var(name)
            .ok()
            .map(|list| list.split(',').map(str::to_string).collect::<Vec<_>>())
    };
    let parts = list("WORLD_SWEEP");
    let regions = list("WORLD_SWEEP_REGIONS");
    let part = |name: &str| {
        parts
            .as_ref()
            .is_none_or(|parts| parts.iter().any(|p| p == name))
    };
    let mut flags = Flags::default();
    for region in [
        &track_region::BAYVIEW,
        &track_region::DRAG_STRIPS,
        &track_region::DRIFT_LOTS,
        &track_region::ORGANIC_DRAGS,
        &track_region::STREET_X,
        &track_region::TEST_TRACKS,
    ] {
        if regions
            .as_ref()
            .is_some_and(|names| !names.iter().any(|name| name == region.name))
        {
            continue;
        }
        let home = region.name == track_region::BAYVIEW.name;
        if !home && !part("fences") && !part("unmet") {
            continue;
        }
        let Some(data) = load_region(region) else {
            println!("{}: no cook here", region.name);
            continue;
        };
        if !home {
            let world = as_shipped(&data, &crate::race_barriers::On::none());
            if part("fences") {
                let places = fences(&world, region, None, &mut flags);
                let tracks = data
                    .barriers
                    .as_ref()
                    .map(|barriers| (barriers, &barriers.tracks));
                for (barriers, track) in tracks.iter().flat_map(|(barriers, tracks)| {
                    tracks.iter().map(move |track| (barriers, track))
                }) {
                    let on = barriers.on_names(&crate::race_barriers::group_names(*track), false);
                    let file = format!("nfsu2/{}/Routes{track}F.bin", region.routes);
                    if let Some(network) = game_file(&file).and_then(|f| Network::parse(&f).ok()) {
                        let world = as_shipped(&data, &on);
                        open_reached(&world, &network, &places, &track.to_string(), &mut flags);
                        let what = track.to_string();
                        dropped(&world, region, &network, None, &what, &mut flags);
                        let run = Some((*barriers, &on));
                        dropped(&world, region, &network, run, &what, &mut flags);
                    }
                }
            }
            if part("unmet") {
                unmet(&world, region, None, &mut flags);
            }
            continue;
        }
        let folder = format!("nfsu2/{}", region.routes);
        let (Some(globalb), Some(paths), Some(routes), Some(markers)) = (
            game_file("nfsu2/GLOBAL/GLOBALB.BUN"),
            game_file(&format!("{folder}/PathsFreeRoam.bin")),
            game_file(&format!("{folder}/RoutesFreeRoam.bin")),
            game_file(&format!("{folder}/TrackPosMarkersFreeRoam.bin")),
        ) else {
            return;
        };
        let worlds: Vec<(RaceWorld, Network)> = (0..=5)
            .map(|stage| {
                let names = setup_names(4000, false, stage, true, 1, 0);
                let on = data
                    .barriers
                    .as_ref()
                    .map_or(crate::race_barriers::On::none(), |barriers| {
                        barriers.on_names(&names, false)
                    });
                let (roads, _) =
                    crate::route_gates::closed_roads(&routes, &paths, &names).expect("roads");
                (
                    as_shipped(&data, &on),
                    Network::parse(&roads).expect("a network"),
                )
            })
            .collect();
        let (open, network) = &worlds[5];
        let zone_list = crate::shops::parse_zones(&paths);
        let door_list = crate::shops::entrances(
            &crate::shops::parse_shops(&globalb),
            &zone_list,
            &crate::shops::parse_markers(&markers),
        );
        if part("teleports") {
            for (stage, (world, network)) in worlds.iter().enumerate() {
                println!("-- stage {stage}");
                teleports(world, network, &mut flags);
            }
        }
        if part("doors") {
            let scene = |name: &str| game_file(&format!("nfsu2/NIS/Scene_{name}"));
            let events = scene("ShopExit1_EvtTrk.txt").unwrap_or_default();
            let exit = crate::shop_scene::ShopScene::parse(
                crate::shop_scene::EXIT,
                &scene("ShopExit1_BundleB.bun").unwrap_or_default(),
                &String::from_utf8_lossy(&events),
                &game_file("nfsu2/GLOBAL/InGameFreeRoam.bun").unwrap_or_default(),
            )
            .expect("the shops' exit scene");
            doors(&worlds, &door_list, &exit, &mut flags);
        }
        if part("zones") {
            let calibration =
                crate::minimap::find_calibration(&globalb, crate::minimap::FREE_ROAM_TRACK)
                    .expect("the map's calibration");
            let catalogue = crate::career::Catalogue::parse(&globalb).expect("the catalogue");
            zones(&worlds, &zone_list, &catalogue, calibration, &mut flags);
        }
        if part("roads") {
            // The walls and roads that differ from stage to stage are the
            // districts' gates: the first and the last hold every other.
            for (stage, (world, network)) in worlds.iter().enumerate().step_by(5) {
                roads(world, network, &format!("stage {stage}"), &mut flags);
            }
        }
        if part("fences") {
            let places = fences(open, region, Some(network), &mut flags);
            open_reached(open, network, &places, "free roam", &mut flags);
            dropped(open, region, network, None, "free roam", &mut flags);
            for barriers in data.barriers.iter() {
                for track in &barriers.tracks {
                    let on = barriers.on_names(&crate::race_barriers::group_names(*track), false);
                    let file = format!("nfsu2/{}/Routes{track}F.bin", region.routes);
                    if let Some(network) = game_file(&file).and_then(|f| Network::parse(&f).ok()) {
                        let world = as_shipped(&data, &on);
                        let what = track.to_string();
                        let run = Some((barriers, &on));
                        dropped(&world, region, &network, run, &what, &mut flags);
                    }
                }
            }
        }
        if part("driven") {
            driven(open, network, &mut flags);
        }
        if part("unmet") {
            unmet(open, region, Some(network), &mut flags);
        }
    }
    let mut classes = BTreeMap::<&str, usize>::new();
    for (class, detail) in &flags.0 {
        println!("FLAG {class}: {detail}");
        *classes.entry(class).or_default() += 1;
    }
    println!("\n==== {} flags ====", flags.0.len());
    for (class, count) in classes {
        println!("{count:6} {class}");
    }
}
