//! The races' sweep: does every race the game holds load whole? Every career
//! event and tournament round, every track of Quick Race's modes both ways,
//! and the tuning's test runs are loaded through the runtime's own modules
//! as `main.rs` loads them at a race's start, and what comes out is asked,
//! nothing driven in real time:
//!
//! - **data**: the track's record, its region held, the laps, the purse,
//!   the opponents and the cars they get, the traffic's level and count;
//! - **grid**: six slots, a start line, a finish line on a race run to one;
//!   ground of the original's under every slot at its marker's height, no
//!   wall standing in the car, the car facing along the route, behind the
//!   start;
//! - **route**: built (`race_route`), its length against the record's, no
//!   gap between its roads; walked at a metre a step for the race's laps the
//!   way it is raced, the progress rising, every lap counted and the finish
//!   crossed once, the wrong way never warned, ground under it all; then
//!   walked back, the wrong way warned; its coordinate against the one the
//!   original cooked into the road file (`0x34148`'s `+0x08`);
//! - **barriers**: the track's groups in the region, what stands of them,
//!   no barrier across the route or the race's roads, and every road the
//!   path links close standing behind one;
//! - **tables**: the race's times by the road walk (`race_walk`), the road
//!   files, the traffic's placements;
//! - **places**: every event's square in free roam on the ground, and each
//!   timed task's (the magazines', the unique parts') two places and the
//!   GPS's way between them against its seconds; the outruns' racers
//!   placed ahead from every road at every stage, and each unique part's
//!   wins under its stage's cap;
//! - **screens**: the map's calibration and picture with the whole route on
//!   it, the names and the comment in every language offered, an intro for
//!   every role on the grid with its files, a race-end scene and its line.
//!
//! A flag is a line `FLAG <class>: <race> <detail>`; the classes are counted
//! at the end. What the original does too is [`KNOWN`], and a whole run
//! fails on anything else. The second test, [`quick_races_driven`], drives
//! the racers where only Quick Race goes.
//!
//! Usage: `cargo +nightly test --release --bin pcdrive race_sweep -- --ignored --nocapture`
//! from the crate's folder, the game's files in `../nfsu2` and the build's
//! cook in `../vita-build` (`racer_sweep::cooked_files`; without a region's
//! cook its ground and walls are not asked). `RACE_SWEEP_TRACKS=4001,4212`
//! takes those tracks alone, `RACE_SWEEP_VERBOSE=1` prints a line a race.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::career::{bstring_hash, Catalogue};
use crate::career_race::{self, Race};
use crate::race_barriers::{group_names, setup_names, On};
use crate::race_route::{self, Checkpoints, Crossing, Paths, Place, Progress, RaceRoute};
use crate::racer_sweep::{game_file, load_region, RaceWorld, RegionData, ROOT};
use crate::test_track::{self, Setup, Track};
use crate::track_region::{self, Region};
use crate::traffic_lanes::Network;

/// The walk's step, metres.
const STEP: f32 = 1.0;
/// How far past an open path's end the walk goes on, steps.
const PAST: usize = 200;
/// A gap between a route's roads, metres.
const GAP: f32 = 12.0;
/// The car's half length and width for the grid's walls, and the height they
/// are looked for at over the ground.
const HALF: [f32; 2] = [2.2, 0.9];
const WAIST: f32 = 0.6;

/// One race to sweep, and who asks for it.
struct Entry {
    who: String,
    setup: Setup,
    region: &'static Region,
    race: Option<Race>,
    quick_kind: Option<u32>,
}

/// The flags of a sweep, by class.
/// What the game's own data gives, by class: how many flags of it a whole
/// run finds, and why the original does the same (or, of the last, does
/// not). A whole run fails on any other count.
const KNOWN: [(&str, usize, &str); 15] = [
    ("a wall on a race road, a line past", 40, "the original's own polygons beside a road's line"),
    ("a wall on a race road, no line past", 6, "TrackRoutesA41's stacked ramp, the original's own polygons; raced"),
    ("a word no language holds", 211, "QR_TRACK_<id>_COMMENT, which no screen shows, and thirty tracks' REVERSE_TRACK_NAME_<id>, where the label keeps the package's text (0x50C900)"),
    ("grid not facing along the route", 1, "4105's pole, its path beginning on a bend"),
    ("ground off the road on a race road, a line past", 12, "crests between two nodes"),
    ("ground off the road on a race road, no line past", 18, "crests between two nodes"),
    ("length against the record's", 10, "the record's own length, on the downhill drifts and the organic drags"),
    ("no barrier group in the region", 2, "4201 has none"),
    ("no intro", 121, "the scenes' tables: SUV races, 4402, a car alone, and some places on the grids of 4001, 4041 and 4107 forward"),
    ("no opponents", 16, "the downhill drifts and the races of one"),
    ("no race-end scene", 40, "the scenes' tables: 4001 and the downhill drifts"),
    ("race times carried, not walked", 12, "0x5F6E70 finds no road within 40 m of the start line's marker, at its own height"),
    ("route off its map", 2, "4402, a drag, which shows no map"),
    ("traffic with no placement", 32, "the drag strips' records have none"),
    ("more opponents than the port seats", 73, "ours: `career_field::MOST` of U.R.L.'s five"),
];

#[derive(Default)]
struct Flags {
    lines: Vec<(String, String, String)>,
}

impl Flags {
    fn add(&mut self, class: &str, entry: &str, detail: impl Into<String>) {
        self.lines
            .push((class.to_string(), entry.to_string(), detail.into()));
    }
}

fn way(backward: bool) -> &'static str {
    if backward {
        "B"
    } else {
        "F"
    }
}

/// Every race: the career's by event and round, Quick Race's by mode, track
/// and way, the four test runs.
fn entries(globalb: &[u8], catalogue: &Catalogue, flags: &mut Flags) -> Vec<Entry> {
    let mut out = Vec::new();
    for (index, event) in catalogue.events.iter().enumerate() {
        if event.tracks.is_empty() {
            flags.add("event with no track", &event.name, "");
        }
        for round in 0..event.tracks.len() {
            let who = if event.tracks.len() > 1 {
                format!("{} round {}", event.name, round + 1)
            } else {
                event.name.clone()
            };
            let Some(race) = Race::of_round(catalogue, globalb, index, round) else {
                flags.add(
                    "track with no record",
                    &who,
                    format!("{}", event.tracks[round].track),
                );
                continue;
            };
            if race.track.track == 4000 {
                continue; // D-Day's two, free roam's own.
            }
            let Some(region) = track_region::held(&race.track.region) else {
                flags.add("region not held", &who, race.track.region.clone());
                continue;
            };
            let setup = test_track::career(
                race.race_type,
                race.category == 2,
                race.track.track as u32,
                race.laps,
                race.sprint(),
                race.backward,
            );
            out.push(Entry {
                who,
                setup,
                region,
                race: Some(race),
                quick_kind: None,
            });
        }
    }
    use crate::quick_race::{kind, option_rows, OptionRow, RaceSetup, Settings, SESSION};
    let tracks = crate::quick_race_tracks::tracks(globalb);
    for (mode, name) in [
        (kind::CIRCUIT, "circuit"),
        (kind::SPRINT, "sprint"),
        (kind::DRAG, "drag"),
        (kind::DRIFT, "drift"),
        (kind::URL, "U.R.L."),
        (kind::STREET_X, "street_x"),
    ] {
        for track in tracks
            .iter()
            .filter(|track| crate::quick_race_tracks::eligible(track, mode))
        {
            let mut settings = Settings::initial();
            settings.kind = mode;
            settings.current_mut().track = track.id as u16;
            let (rows, _) = option_rows(&mut settings, SESSION, track.facts(), true);
            let reverse = rows
                .iter()
                .any(|row| row.row == OptionRow::Direction && row.enabled);
            for backward in [false, true] {
                if backward && !reverse {
                    continue;
                }
                settings.current_mut().direction = u32::from(backward);
                let setup = RaceSetup::of(&settings, track.drift_type);
                let who = format!("Quick Race {name} {}{}", track.id, way(backward));
                let slots = crate::quick_race::opponent_slots(
                    setup.opponents,
                    None,
                    &["A", "B", "C", "D", "E"],
                    &mut {
                        let mut n = 0;
                        move |upper| {
                            n += 1;
                            n % upper
                        }
                    },
                    &mut || 0.5,
                );
                let Some(race) = Race::quick(globalb, &setup, slots) else {
                    flags.add("track with no record", &who, "");
                    continue;
                };
                let Some(region) = track_region::held(&race.track.region) else {
                    flags.add("region not held", &who, race.track.region.clone());
                    continue;
                };
                let setup = test_track::career(
                    race.race_type,
                    race.category == 2,
                    race.track.track as u32,
                    race.laps,
                    race.sprint(),
                    race.backward,
                );
                out.push(Entry {
                    who,
                    setup,
                    region,
                    race: Some(race),
                    quick_kind: Some(mode),
                });
            }
        }
    }
    for (profile, name) in ["Circuit", "Drag", "Drift", "Street X"].iter().enumerate() {
        out.push(Entry {
            who: format!("Test run {name}"),
            setup: test_track::setup(profile),
            region: &track_region::TEST_TRACKS,
            race: None,
            quick_kind: None,
        });
    }
    out
}

/// What a race's track answers whatever event asks for it: one a track, way
/// and run to a finish or laps.
type Key = (&'static str, u32, bool, bool);

fn seen(
    world: &RaceWorld,
    recent: &RefCell<crate::original_ground::Recent>,
    p: [f32; 3],
) -> Option<f32> {
    crate::world_ground::original_height(
        &world.triangles,
        &world.drive,
        &mut recent.borrow_mut(),
        Some(&world.data.sections),
        &|section| world.span(section),
        p,
    )
}

/// The race's track asked on the ground and along its route.
fn sweep_track(
    globalb: &[u8],
    data: Option<&RegionData>,
    region: &'static Region,
    setup: &Setup,
    markers: &[test_track::Marker],
    flags: &mut Flags,
) -> String {
    let number = setup.track;
    let label = format!(
        "{} {number}{}{}",
        region.name,
        way(setup.backward),
        if setup.sprint() { " to a finish" } else { "" }
    );
    let folder = format!("nfsu2/{}", region.routes);
    let info = career_race::track_info(globalb, number as i16);
    // The grid and the lines.
    let Some(track) = Track::raced(markers, number, setup.backward) else {
        flags.add("no grid or start line (fatal)", &label, "");
        return format!("{label}: no markers");
    };
    if track.grid.len() != test_track::GRID_SLOTS {
        flags.add(
            "grid not six slots",
            &label,
            format!("{}", track.grid.len()),
        );
    }
    if setup.sprint() && track.finish.is_none() {
        flags.add("no finish line", &label, "");
    }
    for (a, (at, _)) in track.grid.iter().enumerate() {
        for (b, (other, _)) in track.grid.iter().enumerate().skip(a + 1) {
            let d = (at[0] - other[0]).hypot(at[1] - other[1]);
            if d < 2.4 {
                flags.add(
                    "grid slots too close",
                    &label,
                    format!("{a} and {b}: {d:.1} m"),
                );
            }
        }
    }
    // The barriers.
    let names = setup_names(number as u16, true, 0, false, 1, 0);
    let on = data
        .and_then(|data| data.barriers.as_ref())
        .map_or(On::none(), |barriers| {
            barriers.on_names(&names, setup.backward)
        });
    if let Some(barriers) = data.and_then(|data| data.barriers.as_ref()) {
        let has: Vec<&String> = names
            .iter()
            .filter(|name| barriers.groups.contains(name))
            .collect();
        if has.is_empty() {
            flags.add("no barrier group in the region", &label, "");
        }
    }
    let world = data.map(|data| RaceWorld::new(data, &on));
    let standing = world.as_ref().map_or(0, |world| {
        world
            .triangles
            .iter()
            .filter(|triangle| crate::race_barriers::switched(triangle.barrier))
            .count()
    });
    // The route.
    let active = group_names(number as u16).map(|name| bstring_hash(&name));
    let paths = game_file(&format!("{folder}/Paths{number}.bin"))
        .as_deref()
        .and_then(Paths::parse);
    if paths.is_none() {
        flags.add("no path file", &label, "");
    }
    let route =
        paths.and_then(|paths| RaceRoute::build_way(paths, number as u16, &active, setup.backward));
    let Some(route) = route else {
        flags.add("no route", &label, "");
        return format!("{label}: no route");
    };
    if route.looped == setup.sprint() {
        flags.add(
            "route's loop against the race's",
            &label,
            format!("looped {}", route.looped),
        );
    }
    let checkpoints = Checkpoints::of(
        &route,
        Some(track.start.point),
        track.finish.map(|line| line.point),
    );
    let raced = if checkpoints.finish == checkpoints.start {
        route.total
    } else {
        route.total * (checkpoints.finish - checkpoints.start) * 0.01
    };
    if let Some(info) = info.as_ref() {
        let share = raced / (info.length as f32).max(1.0);
        if !(0.9..=1.1).contains(&share) {
            flags.add(
                "length against the record's",
                &label,
                format!("{raced:.0} m raced, the record's {} m", info.length),
            );
        }
    }
    let line: Vec<[f32; 2]> = {
        let mut line: Vec<[f32; 2]> = Vec::new();
        for points in route.lines() {
            if let Some(last) = line.last() {
                let d = (last[0] - points[0][0]).hypot(last[1] - points[0][1]);
                if d > GAP {
                    flags.add(
                        "gap in the route",
                        &label,
                        format!("{d:.1} m at {:.0?} to {:.0?}", last, points[0]),
                    );
                }
            }
            line.extend(points);
        }
        if route.looped {
            let (a, b) = (line[line.len() - 1], line[0]);
            let d = (a[0] - b[0]).hypot(a[1] - b[1]);
            if d > GAP {
                flags.add(
                    "gap in the route",
                    &label,
                    format!("{d:.1} m at the loop's close"),
                );
            }
        }
        // A metre a step.
        let mut out = Vec::new();
        for pair in line.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let steps = ((a[0] - b[0]).hypot(a[1] - b[1]) / STEP).ceil().max(1.0) as usize;
            for k in 0..steps {
                let t = k as f32 / steps as f32;
                out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
            }
        }
        out.extend(line.last().copied());
        out
    };
    // The grid on the ground, along the route.
    let recent = RefCell::new(crate::original_ground::Recent::default());
    let mut pole_place = Place::default();
    for (slot, (at, heading)) in track.grid.iter().enumerate() {
        let mut place = Place::default();
        route.project(&mut place, [at[0], at[1]]);
        if slot == 0 {
            pole_place = place;
        }
        let facing = heading.cos() * place.tangent[0] + heading.sin() * place.tangent[1];
        if facing < 0.9 {
            flags.add(
                "grid not facing along the route",
                &label,
                format!(
                    "slot {slot}, {:.0} degrees off",
                    facing.clamp(-1.0, 1.0).acos().to_degrees()
                ),
            );
        }
        let behind = route.percent_delta(place.percent(), checkpoints.start) * 0.01 * route.total;
        if !(-60.0..=0.5).contains(&behind) {
            flags.add(
                "grid not behind the start line",
                &label,
                format!("slot {slot}, {behind:.1} m past it"),
            );
        }
        let car = race_route::Car {
            heading: *heading,
            velocity: [0.0; 2],
            forward: 0.0,
            wheels_down: 4,
        };
        if race_route::wrong_way(false, &place, &route.paths.zones, &car) {
            flags.add("wrong way on the grid", &label, format!("slot {slot}"));
        }
        if let Some(world) = world.as_ref() {
            match seen(world, &recent, [at[0], at[1], at[2] + 1.0]) {
                None => flags.add(
                    "no ground under the grid",
                    &label,
                    format!("slot {slot} at {at:.1?}"),
                ),
                // A marker's own height is right in Bayview alone.
                Some(height) if region.is_bayview() && (height - at[2]).abs() > 2.5 => flags.add(
                    "grid off its ground",
                    &label,
                    format!(
                        "slot {slot}, the ground {:.1} m over the marker",
                        height - at[2]
                    ),
                ),
                Some(height) => {
                    let (sin, cos) = heading.sin_cos();
                    let z = height + WAIST;
                    let corner = |along: f32, across: f32| {
                        [
                            at[0] + cos * along - sin * across,
                            at[1] + sin * along + cos * across,
                            z,
                        ]
                    };
                    let [l, w] = HALF;
                    for (a, b) in [
                        (corner(-l, -w), corner(l, w)),
                        (corner(-l, w), corner(l, -w)),
                        (corner(-l, 0.0), corner(l, 0.0)),
                    ] {
                        if let Some((_, hit, _)) = world.wall_crossed(a, b) {
                            flags.add(
                                "a wall in a grid slot",
                                &label,
                                format!("slot {slot} at {hit:.1?}"),
                            );
                            break;
                        }
                    }
                }
            }
        }
    }
    // The race walked: from the pole round the laps, or to past the finish.
    let start = (0..line.len())
        .min_by(|&a, &b| {
            let d = |p: [f32; 2]| (p[0] - pole_place.point[0]).hypot(p[1] - pole_place.point[1]);
            d(line[a]).total_cmp(&d(line[b]))
        })
        .unwrap_or(0);
    let laps = if setup.sprint() {
        1
    } else {
        usize::from(setup.laps)
    };
    let walk: Vec<[f32; 2]> = if route.looped {
        let count = line.len() * laps + 80;
        (0..count).map(|k| line[(start + k) % line.len()]).collect()
    } else {
        // Past the path's end, as a car drives on over a finish beyond it.
        let mut walk = line[start..].to_vec();
        let (a, b) = (walk[walk.len().saturating_sub(4)], walk[walk.len() - 1]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let length = d[0].hypot(d[1]).max(1e-3);
        walk.extend((1..=PAST).map(|k| {
            let k = k as f32 / length;
            [b[0] + d[0] * k, b[1] + d[1] * k]
        }));
        walk
    };
    let mut progress = Progress::default();
    let mut place = Place::default();
    let (mut warned, mut fell, mut crossings) = (Vec::new(), Vec::new(), [0usize; 2]);
    let mut wrong = false;
    let mut best = f32::MIN;
    for (k, point) in walk.iter().enumerate() {
        route.project(&mut place, *point);
        match progress.update(&route, &checkpoints, &place) {
            Some(Crossing::Forward) => crossings[0] += 1,
            Some(Crossing::Backward) => crossings[1] += 1,
            None => {}
        }
        if k > 80 && progress.value < best - 0.02 && crossings[1] == 0 && fell.len() < 4 {
            fell.push(format!(
                "{:.3} after {best:.3} at {point:.0?}",
                progress.value
            ));
        }
        best = if k <= 80 {
            progress.value
        } else {
            best.max(progress.value)
        };
        // The heading a car has here: over ten metres, not a joint's kink.
        let (from, to) = (walk[k.saturating_sub(5)], walk[(k + 5).min(walk.len() - 1)]);
        let d = [to[0] - from[0], to[1] - from[1]];
        if d[0].hypot(d[1]) > 1e-3 {
            let length = d[0].hypot(d[1]);
            let car = race_route::Car {
                heading: d[1].atan2(d[0]),
                velocity: [d[0] / length * 30.0, d[1] / length * 30.0],
                forward: 30.0,
                wheels_down: 4,
            };
            wrong = race_route::wrong_way(wrong, &place, &route.paths.zones, &car);
            if wrong && warned.len() < 4 {
                warned.push(format!("{point:.0?}"));
            }
        }
    }
    let wanted = if setup.sprint() { 1 } else { laps + 1 };
    // A lap race's first crossing is its start; one that starts on the line
    // or past it has none.
    if progress.most as usize != wanted || crossings[1] > 0 {
        flags.add(
            "laps counted",
            &label,
            format!(
                "{} of {wanted} forward, {} back over {laps} laps (start {:.2}, finish {:.2})",
                progress.most, crossings[1], checkpoints.start, checkpoints.finish
            ),
        );
    }
    if !fell.is_empty() {
        flags.add("progress falling", &label, fell.join("; "));
    }
    if !warned.is_empty() {
        flags.add("wrong way forward", &label, warned.join("; "));
    }
    // Driven back: the wrong way warned but where a zone clears it.
    let mut place = Place::default();
    let (mut wrong, mut on_way, mut asked) = (false, 0usize, 0usize);
    let mut quiet = BTreeMap::<String, (usize, [f32; 2])>::new();
    let driven = if route.looped {
        &walk[..line.len()]
    } else {
        &line[start..]
    };
    for pair in driven.windows(2).rev() {
        let (a, b) = (pair[1], pair[0]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let length = d[0].hypot(d[1]);
        if length < 1e-3 {
            continue;
        }
        route.project(&mut place, a);
        let car = race_route::Car {
            heading: d[1].atan2(d[0]),
            velocity: [d[0] / length * 30.0, d[1] / length * 30.0],
            forward: 30.0,
            wheels_down: 4,
        };
        wrong = race_route::wrong_way(wrong, &place, &route.paths.zones, &car);
        asked += 1;
        on_way += usize::from(!wrong);
        if !wrong {
            let zone = route
                .paths
                .zones
                .iter()
                .filter(|zone| zone.kind < 4 && zone.contains(a))
                .map(|zone| zone.kind)
                .min();
            let facing = place.tangent[0] * d[0] / length + place.tangent[1] * d[1] / length;
            let why = match zone {
                Some(kind) => format!("zone {kind}"),
                None if !place.on_route() => "off the route".to_string(),
                None => format!(
                    "route within {} degrees",
                    (facing.clamp(-1.0, 1.0).acos().to_degrees() / 30.0).ceil() * 30.0
                ),
            };
            let entry = quiet.entry(why).or_insert((0usize, a));
            entry.0 += 1;
        }
    }
    if on_way * 20 > asked {
        flags.add(
            "wrong way not warned",
            &label,
            format!("{on_way} of {asked} m driven back: {quiet:.0?}"),
        );
    }
    // The race's roads: the coordinate the original cooked, the barriers
    // across them, the times' walk.
    let roads = game_file(&format!(
        "{folder}/Routes{number}{}.bin",
        way(setup.backward)
    ))
    .and_then(|bytes| Network::parse(&bytes).ok());
    let mut worst = (0.0f32, [0.0f32; 3], 0usize, 0usize);
    let mut walked = 0.0f32;
    match roads.as_ref() {
        None => flags.add("no road file", &label, ""),
        Some(network) => {
            for road in &network.routes {
                let points = &network.points[road.first..road.first + road.count];
                let mut place = Place::default();
                for point in points.iter().filter(|point| point.on_race()) {
                    let at = [point.position[0], point.position[1]];
                    route.project(&mut place, at);
                    // Along the road, or found afresh where it left the race.
                    let mut fresh = Place::default();
                    route.project(&mut fresh, at);
                    let gap = [place.coordinate, fresh.coordinate]
                        .map(|c| route.coordinate_delta(c, point.coord).abs())
                        .into_iter()
                        .fold(f32::MAX, f32::min);
                    worst.2 += 1;
                    worst.3 += usize::from(gap > 10.0);
                    if gap > worst.0 {
                        (worst.0, worst.1) = (gap, point.position);
                    }
                }
                // The ground and the walls along the road's own line where
                // the race runs on it, its heights the points'.
                let Some(world) = world.as_ref() else {
                    continue;
                };
                let recent = RefCell::new(crate::original_ground::Recent::default());
                let on = |point: &crate::traffic_lanes::Point| {
                    let mut place = Place::default();
                    route.project(&mut place, [point.position[0], point.position[1]]);
                    let off = (place.point[0] - point.position[0])
                        .hypot(place.point[1] - point.position[1]);
                    let way =
                        place.tangent[0] * point.tangent[0] + place.tangent[1] * point.tangent[1];
                    // A mouth beside the route turns off it; the race's own
                    // roads run its way.
                    point.on_race() && drivable(point) && off < 8.0 && way.abs() > 0.94
                };
                let raced: Vec<bool> = points.iter().map(on).collect();
                let mut told = BTreeSet::new();
                for index in 0..points.len().saturating_sub(1) {
                    if !(raced[index] && raced[index + 1]) {
                        continue;
                    }
                    walked += points[index].length;
                    let mut last = None::<[f32; 3]>;
                    for p in along(&points[index..index + 2], 0.0) {
                        let height = seen(world, &recent, [p[0], p[1], p[2] + 0.5]);
                        let mut found = None;
                        match height {
                            None => found = Some(("no ground", p)),
                            Some(height) if (height - p[2]).abs() > 1.5 => {
                                found = Some(("ground off the road", p));
                                last = None;
                            }
                            Some(height) => {
                                let here = [p[0], p[1], height + WAIST];
                                if let Some((key, hit, _)) =
                                    last.and_then(|before| world.wall_crossed(before, here))
                                {
                                    let tag = world.triangles[key].barrier;
                                    found = Some((
                                        if crate::race_barriers::switched(tag) {
                                            "a race barrier"
                                        } else {
                                            "a wall"
                                        },
                                        hit,
                                    ));
                                }
                                last = Some(here);
                            }
                        }
                        let Some((what, at)) = found else {
                            continue;
                        };
                        if !told.insert((what, index / 3)) {
                            continue;
                        }
                        let from = index.saturating_sub(1);
                        let [clear, lines] =
                            room_beside(world, &points[from..(index + 3).min(points.len())]);
                        flags.add(
                            &format!(
                                "{what} on a race road, {}",
                                if clear == 0 {
                                    "no line past"
                                } else {
                                    "a line past"
                                }
                            ),
                            &label,
                            format!(
                                "{} point {index} {at:.1?}, {clear} of {lines} lines clear ({})",
                                road.name,
                                describe(world, at)
                            ),
                        );
                    }
                }
            }
            if worst.3 * 100 > worst.2 {
                flags.add(
                    "coordinate against the cooked one",
                    &label,
                    format!(
                        "{} of {} race points over 10 m off, at most {:.0} m at {:.0?}",
                        worst.3, worst.2, worst.0, worst.1
                    ),
                );
            }
            if worst.2 == 0 {
                flags.add("no race point in the road file", &label, "");
            }
            let crossing = track.start;
            let nodes = crate::race_walk::table(
                Some(network),
                &route,
                &checkpoints,
                [crossing.point[0], crossing.point[1], crossing.height],
            )
            .map_or(0, |(_, nodes)| nodes);
            // A drag's has no board: the runtime builds it none.
            if setup.mode != test_track::Mode::Drag && nodes == 0 {
                flags.add(
                    "race times carried, not walked",
                    &label,
                    format!(
                        "start {:.0?} at {:.1}, nearest road {:.0?}",
                        crossing.point,
                        crossing.height,
                        crate::race_walk::nearest(
                            network,
                            [crossing.point[0], crossing.point[1], crossing.height],
                            1.0e4,
                        )
                        .map(|(node, d)| (network.routes[node.0].name.clone(), d))
                    ),
                );
            }
            for (what, file) in [(
                "racers' road file",
                crate::ai_route::parse_route_file(
                    &game_file(&format!(
                        "{folder}/Routes{number}{}.bin",
                        way(setup.backward)
                    ))
                    .unwrap_or_default(),
                )
                .map(|file| file.network.len()),
            )] {
                if !file.is_ok_and(|roads| roads > 0) {
                    flags.add(what, &label, "does not read");
                }
            }
        }
    }
    // The roads the race closes: each path route off the race's that a link
    // of its own barriers closes, walked from the race's road.
    let laid: BTreeSet<usize> = route.all_sections().map(|s| s.route).collect();
    let closed_links: Vec<bool> = route
        .paths
        .links
        .iter()
        .map(|hashes| hashes.iter().any(|hash| active.contains(hash)))
        .collect();
    let (mut closed, mut open_closed) = (0usize, Vec::new());
    if let Some(world) = world.as_ref() {
        for (index, road) in route.paths.routes.iter().enumerate() {
            if !road
                .links
                .iter()
                .any(|&l| closed_links.get(l) == Some(&true))
            {
                continue;
            }
            closed += 1;
            if laid.contains(&index) {
                flags.add("a closed road raced", &label, road.name.clone());
            }
            let points = &route.paths.points[road.first..road.end];
            let mut blocked = false;
            for pair in points.windows(2) {
                let (a, b) = (pair[0].position, pair[1].position);
                // Any standing barrier over the segment, whatever its height.
                blocked |= barrier_over(world, a, b);
            }
            if !blocked {
                open_closed.push(road.name.clone());
            }
        }
    }
    if !open_closed.is_empty() {
        flags.add(
            "a closed road with no barrier on it",
            &label,
            format!(
                "{} of {closed}: {}",
                open_closed.len(),
                open_closed.join(" ")
            ),
        );
    }
    // The map.
    match crate::minimap::find_calibration(globalb, number as i16) {
        None => flags.add("no map calibration", &label, ""),
        Some(calibration) => {
            let off = line
                .iter()
                .filter(|p| {
                    let [u, v] = calibration.uv(p[0], p[1]);
                    !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v)
                })
                .count();
            if off > 0 {
                flags.add(
                    "route off its map",
                    &label,
                    format!("{off} of {} m", line.len()),
                );
            }
        }
    }
    let name = format!("TRACKMAP{number}");
    let picture = game_file(&format!("nfsu2/TRACKS/{name}.BIN")).and_then(|bytes| {
        crate::world_texture_decode::find_in_packs(&[bytes], bstring_hash(&name))
    });
    if picture.is_none() {
        flags.add("no map picture", &label, "");
    }
    format!(
        "{label}: {} routes and {} branches, {raced:.0} m, start {:.2} finish {:.2}, {standing} barrier triangles, {closed} roads closed, coordinate {:.1} m off at most, {:.0} m of race roads walked",
        route.sections.len(),
        route.branches.len(),
        checkpoints.start,
        checkpoints.finish,
        worst.0,
        walked
    )
}

/// The lines along a race road a car could take past a place, 1.5 m apart.
const OFFSETS: usize = 13;

/// How many of the lines along the road's points `span`, up to 9 m either
/// side of its own but inside its width, run clear: ground under each within
/// a metre and a half of the road's height and no wall.
fn room_beside(world: &RaceWorld, points: &[crate::traffic_lanes::Point]) -> [usize; 2] {
    let mut asked = 0;
    let clear = (0..OFFSETS)
        .filter(|&n| {
            let offset = (n as f32 - (OFFSETS / 2) as f32) * 1.5;
            if !points
                .iter()
                .all(|p| (-p.widths[0]..=p.widths[1]).contains(&-offset) || offset == 0.0)
            {
                return false;
            }
            asked += 1;
            let recent = RefCell::new(crate::original_ground::Recent::default());
            let mut last = None::<[f32; 3]>;
            along(points, offset).all(|p| {
                let Some(height) = seen(world, &recent, [p[0], p[1], p[2] + 0.5]) else {
                    return false;
                };
                if (height - p[2]).abs() > 1.5 {
                    return false;
                }
                let here = [p[0], p[1], height + WAIST];
                let clear = last.is_none_or(|before| world.wall_crossed(before, here).is_none());
                last = Some(here);
                clear
            })
        })
        .count();
    [clear, asked]
}

/// A point a race's cars may drive on (`+0x0C` bit 11, `0x5DCBE0`'s mode
/// 0): the cook clears it on the roads the race's barriers close.
fn drivable(point: &crate::traffic_lanes::Point) -> bool {
    point.flags & 0x800 != 0
}

/// The line `offset` metres left of a road's points, two metres a step.
fn along(
    points: &[crate::traffic_lanes::Point],
    offset: f32,
) -> impl Iterator<Item = [f32; 3]> + '_ {
    points.windows(2).flat_map(move |pair| {
        let side = |p: &crate::traffic_lanes::Point| {
            [
                p.position[0] - p.tangent[1] * offset,
                p.position[1] + p.tangent[0] * offset,
                p.position[2],
            ]
        };
        let (a, b) = (side(&pair[0]), side(&pair[1]));
        let steps = ((a[0] - b[0]).hypot(a[1] - b[1]) / 2.0).ceil().max(1.0) as usize;
        (0..=steps).map(move |k| {
            let t = k as f32 / steps as f32;
            std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
        })
    })
}

/// The ground at a point for a flag: the drivable section and every
/// polygon of the original's collision over it, by section and height.
pub(crate) fn describe(world: &RaceWorld, p: [f32; 3]) -> String {
    let at = [p[0], p[1]];
    let section = world.data.sections.at(at);
    let mut near = Vec::new();
    world.gather(
        [at[0] - 0.1, at[1] - 0.1],
        [at[0] + 0.1, at[1] + 0.1],
        false,
        &mut near,
    );
    near.sort_unstable();
    near.dedup();
    let cross =
        |o: [f32; 3], q: [f32; 3]| (q[0] - o[0]) * (at[1] - o[1]) - (q[1] - o[1]) * (at[0] - o[0]);
    let mut heights = Vec::new();
    for index in near {
        let triangle = &world.triangles[index];
        let [a, b, c] = triangle.p;
        let s = [cross(a, b), cross(b, c), cross(c, a)];
        if !triangle.original_collision
            || !(s.iter().all(|&s| s >= 0.0) || s.iter().all(|&s| s <= 0.0))
        {
            continue;
        }
        let total = s[0] + s[1] + s[2];
        if total.abs() < 1e-6 {
            continue;
        }
        let height = (s[1] * a[2] + s[2] * b[2] + s[0] * c[2]) / total;
        heights.push(format!("{height:.1}/{:04X}", triangle.collision_flags));
    }
    format!(
        "from {:.1}, drivable section {section:?} over {:?}, polygons {}",
        p[2],
        section.map(|section| world.data.sections.collision_section(section)),
        heights.join(" ")
    )
}

/// Whether a race barrier that stands crosses the ground segment `a` to `b`
/// at any height.
fn barrier_over(world: &RaceWorld, a: [f32; 2], b: [f32; 2]) -> bool {
    let cross = |o: [f32; 2], p: [f32; 2], q: [f32; 2]| {
        (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0])
    };
    let mut near = Vec::new();
    world.gather(
        [a[0].min(b[0]) - 1.0, a[1].min(b[1]) - 1.0],
        [a[0].max(b[0]) + 1.0, a[1].max(b[1]) + 1.0],
        false,
        &mut near,
    );
    near.iter().any(|&index| {
        let triangle = &world.triangles[index];
        crate::race_barriers::switched(triangle.barrier)
            && (0..3).any(|k| {
                let p = [triangle.p[k][0], triangle.p[k][1]];
                let q = [triangle.p[(k + 1) % 3][0], triangle.p[(k + 1) % 3][1]];
                cross(a, b, p) * cross(a, b, q) <= 0.0 && cross(p, q, a) * cross(p, q, b) <= 0.0
            })
    })
}

/// What only the event asks: its field, its purse, its traffic, its words
/// and its scenes.
#[allow(clippy::too_many_arguments)]
fn sweep_event(
    globalb: &[u8],
    entry: &Entry,
    race: &Race,
    markers: &[test_track::Marker],
    languages: &[(crate::language::Language, crate::language::Strings)],
    tables: &crate::nis_select::Tables,
    scenes: &mut BTreeMap<String, Result<(), String>>,
    flags: &mut Flags,
) {
    let who = &entry.who;
    let exists =
        |name: &str| std::fs::metadata(format!("{ROOT}/nfsu2/CARS/{name}/GEOMETRY.BIN")).is_ok();
    let kind_is_sprint = race.race_type == 1 || race.race_type == 4;
    // The downhill drifts are the sprint tracks 4174 to 4179.
    if race.track.sprint != kind_is_sprint
        && !(race.race_type == 5 && (4174..=4179).contains(&race.track.track))
    {
        flags.add(
            "race type against the track's",
            who,
            format!(
                "type {}, the track's sprint byte {}",
                race.race_type, race.track.sprint
            ),
        );
    }
    if entry.quick_kind.is_none() {
        if race.cash <= 0 {
            flags.add("no purse", who, format!("{}", race.cash));
        }
        if race.stage < 0 || race.stage > 5 {
            flags.add("stage", who, format!("{}", race.stage));
        }
    }
    if race.slots.is_empty() {
        flags.add("no opponents", who, "");
    }
    if race.slots.len() > crate::career_field::MOST {
        flags.add(
            "more opponents than the port seats",
            who,
            format!("{}", race.slots.len()),
        );
    }
    // The field against every car the player may drive.
    let random = bstring_hash("RANDOM");
    for slot in &race.slots {
        if slot.car != random && crate::career_field::preset_model(globalb, slot.car).is_none() {
            flags.add(
                "an opponent's car names no preset",
                who,
                format!("{} {:08X}", slot.name, slot.car),
            );
        }
        if slot.name.is_empty() {
            flags.add("an opponent with no name", who, "");
        }
    }
    // At each Career Difficulty, every slot the event holds.
    for difficulty in 0..3 {
        crate::career_field::set_difficulty(difficulty);
        for player in [3usize, 14, 22] {
            for seed in [1u32, 0x1234_5678] {
                let picks = crate::career_field::choose(
                    globalb,
                    race,
                    player,
                    -1.0,
                    -1.0,
                    seed,
                    race.slots.len(),
                    &exists,
                );
                if picks.len() != race.slots.len() {
                    flags.add(
                        "an opponent not seated",
                        who,
                        format!(
                            "{} of {}, difficulty {difficulty}",
                            picks.len(),
                            race.slots.len()
                        ),
                    );
                }
            }
        }
    }
    crate::career_field::set_difficulty(0);
    // The traffic, as `main.rs` asks for it.
    if race.traffic > 0 && (entry.setup.mode == test_track::Mode::Drag || entry.region.is_bayview())
    {
        let count =
            crate::traffic::race_count(globalb, race.track.track, race.traffic, race.backward);
        let file = game_file(&format!(
            "nfsu2/{}/Routes{}{}.bin",
            entry.region.routes,
            entry.setup.track,
            way(race.backward)
        ))
        .and_then(|bytes| Network::parse(&bytes).ok());
        if count.unwrap_or(0) > 0 && !file.is_some_and(|network| network.has_placements()) {
            flags.add("traffic with no placement", who, format!("{count:?} asked"));
        }
    } else if race.traffic > 0 {
        let count =
            crate::traffic::race_count(globalb, race.track.track, race.traffic, race.backward);
        let file = game_file(&format!(
            "nfsu2/{}/Routes{}{}.bin",
            entry.region.routes,
            entry.setup.track,
            way(race.backward)
        ))
        .and_then(|bytes| Network::parse(&bytes).ok());
        if count.unwrap_or(0) > 0 && file.is_some_and(|network| network.has_placements()) {
            flags.add(
                "traffic the port leaves out",
                who,
                format!("{count:?} asked in {}", entry.region.name),
            );
        }
    }
    // The words.
    let id = race.track.track;
    let name = if race.backward {
        format!("REVERSE_TRACK_NAME_{id}")
    } else {
        format!("TRACK_NAME_{id}")
    };
    let mut labels = vec![race.type_label().to_string()];
    if entry.quick_kind.is_some() {
        labels.push(name);
        labels.push(crate::quick_race_tracks::comment_label(id));
    } else {
        let (subject, race_type) = race.subject_labels();
        labels.push(subject.to_string());
        labels.push(race_type.to_string());
        let mut lines = BTreeSet::new();
        for n in 0..32 {
            lines.extend(race.body_line(&mut |upper| n % upper.max(1)));
        }
        if lines.is_empty() {
            flags.add("no prompt line", who, "");
        }
        labels.extend(lines);
    }
    for label in &labels {
        let lacking: Vec<&str> = languages
            .iter()
            .filter(|(_, strings)| {
                strings
                    .label(label)
                    .is_none_or(|text| text.trim().is_empty())
            })
            .map(|(language, _)| language.name())
            .collect();
        if !lacking.is_empty() {
            let class = if lacking.len() == languages.len() {
                "a word no language holds"
            } else {
                "a word missing"
            };
            flags.add(class, who, format!("{label}: {}", lacking.join(" ")));
        }
    }
    if race.sender_label != 0
        && languages
            .iter()
            .any(|(_, strings)| strings.get(race.sender_label).is_none())
    {
        flags.add(
            "a word missing",
            who,
            format!("sender {:08X}", race.sender_label),
        );
    }
    // The intro: every size of field the setting allows, the player in
    // every role on it.
    let class = crate::nis_intro::track_class(globalb, id);
    if class.is_none() {
        flags.add("no track class", who, "");
    }
    if crate::nis_intro::start_line(markers, id as u32, race.backward).is_none() {
        flags.add("no intro line", who, "");
    }
    let most = 1 + race.slots.len().min(crate::career_field::MOST);
    for cars in most.min(2)..=most {
        for role in 0..cars {
            let roles: Vec<usize> = std::iter::once(role)
                .chain((0..cars).filter(|&r| r != role))
                .collect();
            let request = crate::nis_intro::RaceRequest {
                cars: roles
                    .iter()
                    .enumerate()
                    .map(|(i, &role)| crate::nis_select::RaceCar {
                        kind: if i == 0 { 1 } else { 2 },
                        role: role as i8 + 1,
                        remote: false,
                    })
                    .collect(),
                track: i32::from(id),
                track_class: i32::from(class.unwrap_or(0)),
                backward: race.backward,
                seed: 1,
                crowd: true,
                suv: race.suv,
                hydraulics: 0,
            };
            match crate::nis_intro::plan(tables, &request) {
                Err(error) => flags.add(
                    "no intro",
                    who,
                    format!("{cars} cars, role {}: {error}", role + 1),
                ),
                Ok(plan) => {
                    for &row in &plan.candidates {
                        let row = &tables.normal[row];
                        let hash = row.hash;
                        let files = tables
                            .files(hash)
                            .map(<[String]>::to_vec)
                            .unwrap_or_default();
                        let key = files.join(" ");
                        scenes.entry(key.clone()).or_insert_with(|| {
                            let bundle = files
                                .iter()
                                .find(|file| file.contains("BundleB"))
                                .ok_or(format!("scene {hash:08X} has no bundle"))?
                                .replace('\\', "/");
                            for file in [
                                bundle.clone(),
                                bundle.replace("_BundleB.bun", "_EvtTrk.txt"),
                            ] {
                                std::fs::metadata(format!("{ROOT}/nfsu2/{file}"))
                                    .map_err(|error| format!("{file}: {error}"))?;
                            }
                            Ok(())
                        });
                    }
                }
            }
        }
    }
    // The race-end scene.
    if crate::nis_ending::wanted(
        crate::nis_ending::RACE,
        false,
        entry.setup.mode == test_track::Mode::Drag,
    ) {
        if crate::nis_ending::line(markers, id as u32, race.backward, entry.setup.sprint())
            .is_none()
        {
            flags.add("no race-end line", who, "");
        }
        for rear_share in [0.0f32, 1.0] {
            let request = crate::nis_ending::Request {
                track: i32::from(id),
                backward: race.backward,
                rear_share,
                free: crate::nis_ending::PORT_FREE,
                players: crate::nis_ending::Players::PORT,
                seed: 1,
            };
            let order: Vec<usize> = (0..most).collect();
            if let Err(error) = crate::nis_ending::plan(tables, &request, &order) {
                flags.add("no race-end scene", who, error);
            }
        }
    }
}

/// Free roam's side of the races: every career event's place on the map,
/// and every timed task (the magazines' and the unique parts'), its meeting
/// place, its target and the way between them at the stage's own closed
/// roads, against its seconds.
fn sweep_places(
    globalb: &[u8],
    catalogue: &Catalogue,
    languages: &[(crate::language::Language, crate::language::Strings)],
    flags: &mut Flags,
) -> usize {
    let region = &track_region::BAYVIEW;
    let folder = format!("nfsu2/{}", region.routes);
    let (Some(paths), Some(routes)) = (
        game_file(&format!("{folder}/PathsFreeRoam.bin")),
        game_file(&format!("{folder}/RoutesFreeRoam.bin")),
    ) else {
        return 0;
    };
    let zones = crate::shops::parse_zones(&paths);
    let zone_of = |hash: u32| {
        zones
            .iter()
            .find(|zone| zone.name_hash == hash && career_race::KEY_ZONE_TYPES.contains(&zone.kind))
    };
    let data = load_region(region);
    let world_at = |stage: i32| {
        let names = setup_names(4000, false, stage, true, 1, 0);
        let on = data
            .as_ref()
            .and_then(|data| data.barriers.as_ref())
            .map_or(On::none(), |barriers| barriers.on_names(&names, false));
        let roads = crate::route_gates::closed_roads(&routes, &paths, &names)
            .and_then(|(roads, _)| Network::parse(&roads).ok());
        (data.as_ref().map(|data| RaceWorld::new(data, &on)), roads)
    };
    let worlds: Vec<_> = (0..=5).map(world_at).collect();
    let recent = RefCell::new(crate::original_ground::Recent::default());
    let ground = |stage: usize, zone: &crate::shops::Zone| {
        let world = worlds[stage.min(5)].0.as_ref()?;
        Some(seen(
            world,
            &recent,
            [zone.centre[0], zone.centre[1], zone.height + 1.0],
        ))
    };
    for event in &catalogue.events {
        if event.tracks.first().is_some_and(|slot| slot.track == 4000) {
            continue;
        }
        match zone_of(event.zone_hash) {
            None => flags.add(
                "an event with no place",
                &event.name,
                format!("{:08X}", event.zone_hash),
            ),
            Some(zone) => {
                if ground(event.stage.max(0) as usize, zone) == Some(None) {
                    flags.add(
                        "no ground under an event's place",
                        &event.name,
                        format!("{:.0?}", zone.centre),
                    );
                }
            }
        }
    }
    // The outruns: a racer to challenge spawned from every road the player
    // may drive, at each stage's closed roads (`career_outrun::spawn_walk`),
    // on the ground and moving; and the stage's wins under its cap enough
    // for its unique parts' rows.
    for (stage, (world, network)) in worlds.iter().enumerate() {
        let (Some(world), Some(network)) = (world.as_ref(), network.as_ref()) else {
            continue;
        };
        let who = format!("outruns at stage {stage}");
        let mut state = 1u32;
        let mut draw = || {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (state >> 16 & 0x7FFF) as f32 / 32_768.0
        };
        let recent = RefCell::new(crate::original_ground::Recent::default());
        let (mut asked, mut found, mut told) = (0usize, 0usize, 0usize);
        for (route, road) in network.routes.iter().enumerate() {
            for point in (0..road.count).step_by(12) {
                if !drivable(&network.points[road.first + point]) {
                    continue;
                }
                for forward in [true, false] {
                    let start = crate::traffic_lanes::RoadPoint {
                        route,
                        point,
                        forward,
                    };
                    let player = network.points[road.first + point].position;
                    let steps = crate::career_outrun::spawn_walk(
                        network,
                        start,
                        player,
                        &|_| true,
                        &mut draw,
                    );
                    asked += 1;
                    let now = 6 * 4000;
                    let Some((_, spawn)) =
                        crate::career_outrun::spawn([0; 3], now, &[Some((false, true)); 3], &steps)
                    else {
                        continue;
                    };
                    found += 1;
                    let p = spawn.position;
                    let height = seen(world, &recent, [p[0], p[1], p[2] + 0.5]);
                    let wrong = match height {
                        None => Some("no ground".to_string()),
                        Some(height) if (height - p[2]).abs() > 1.5 => {
                            Some(format!("ground {:.1} m off", height - p[2]))
                        }
                        _ if spawn.speed <= 0.0 => Some("at rest".to_string()),
                        _ => None,
                    };
                    if let Some(wrong) = wrong.filter(|_| told < 12) {
                        told += 1;
                        flags.add(
                            "an outrun racer's spawn",
                            &who,
                            format!(
                                "{} point {} {p:.0?}: {wrong}",
                                network.routes[spawn.route].name, spawn.point
                            ),
                        );
                    }
                }
            }
        }
        println!("{who}: a racer ahead from {found} of {asked} places and ways");
        if let Some(row) = catalogue.stages.get(stage) {
            println!("{who}: cap {}, ${} a win", row.outrun_cap, row.outrun_cash);
        }
    }
    let Some(messages) = crate::sms_data::MessageData::parse(globalb) else {
        flags.add("no message tables", "GLOBALB", "");
        return 0;
    };
    let shops = crate::shops::parse_shops(globalb);
    let mut timed = 0;
    for row in &messages.generic {
        if row.seconds <= 0 {
            continue;
        }
        timed += 1;
        if crate::unique_task::is_unique(row) {
            let cap = usize::try_from(row.stage)
                .ok()
                .and_then(|stage| catalogue.stages.get(stage))
                .map_or(0, |stage| stage.outrun_cap);
            if cap >= 0 && row.threshold > cap {
                flags.add(
                    "a unique part past the stage's outruns",
                    &row.name,
                    format!("wants {} of a cap of {cap}", row.threshold),
                );
            }
        }
        let who = format!("{} (stage {}, {} s)", row.name, row.stage, row.seconds);
        let target = match messages.resource_by_event(row.resource_hash) {
            Some(at) => zone_of(messages.resources[at].zone_hash),
            None => shops
                .iter()
                .find(|shop| shop.hash == row.resource_hash)
                .and_then(|shop| zone_of(shop.zone_hash)),
        };
        let (Some(from), Some(to)) = (zone_of(row.zone_hash), target) else {
            flags.add(
                "a timed task with no place",
                &who,
                format!(
                    "meeting {}, target {}",
                    zone_of(row.zone_hash).is_some(),
                    target.is_some()
                ),
            );
            continue;
        };
        let stage = usize::try_from(row.stage).unwrap_or(0).min(5);
        for (what, zone) in [("meeting", from), ("target", to)] {
            if ground(stage, zone) == Some(None) {
                flags.add(
                    "no ground under a task's place",
                    &who,
                    format!("{what} {:.0?}", zone.centre),
                );
            }
        }
        let Some(net) = worlds[stage].1.as_ref() else {
            flags.add("no free roam roads", &who, "");
            continue;
        };
        let place = |zone: &crate::shops::Zone| [zone.centre[0], zone.centre[1], zone.height];
        // The GPS's target, `main.rs`'s `zone_target` (`0x529480`).
        let target = to.words.map(|word| word as i32 as f32);
        // From the place itself, else from the road nearest it.
        let near = net
            .routes
            .iter()
            .filter(|route| route.kind == 0)
            .flat_map(|route| &net.points[route.first..route.first + route.count])
            .map(|point| point.position)
            .min_by(|a, b| {
                let d = |p: &[f32; 3]| (p[0] - from.centre[0]).hypot(p[1] - from.centre[1]);
                d(a).total_cmp(&d(b))
            })
            .unwrap_or(place(from));
        let mut best: Option<f32> = None;
        let mut outcomes = Vec::new();
        for start in [place(from), near] {
            for axis in [[1.0f32, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]] {
                let mut search =
                    crate::gps::Search::new(net, start, axis, target, crate::gps::HUMAN);
                if let Some(crate::gps::Outcome::Found(path)) = search.run(net, || false) {
                    let trail = path.trail(net, target);
                    let metres: f32 = trail
                        .windows(2)
                        .map(|pair| {
                            let p = |r: &crate::gps::Ref| {
                                net.points[net.routes[r.route].first + r.point].position
                            };
                            let (a, b) = (p(&pair[0]), p(&pair[1]));
                            (a[0] - b[0]).hypot(a[1] - b[1])
                        })
                        .sum();
                    best = Some(best.map_or(metres, |b: f32| b.min(metres)));
                }
                outcomes.push(format!("{}/{}", search.seeded, search.popped));
            }
            if best.is_some() {
                break;
            }
        }
        match best {
            None => flags.add(
                "no way to a task's target",
                &who,
                format!(
                    "{:.0?} to {:.0?}, road {:.0} m off, seeds/popped {}",
                    from.centre,
                    target,
                    (near[0] - from.centre[0]).hypot(near[1] - from.centre[1]),
                    outcomes.join(" ")
                ),
            ),
            Some(metres) => {
                let speed = metres / row.seconds as f32;
                if speed > 45.0 {
                    flags.add(
                        "a task's time too short",
                        &who,
                        format!("{metres:.0} m, {speed:.0} m/s"),
                    );
                }
                println!("{who}: {metres:.0} m, {speed:.0} m/s");
            }
        }
        for (language, strings) in languages {
            let (body, subject) = if crate::unique_task::is_unique(row) {
                crate::unique_task::offer_text(row, 0, strings)
            } else {
                crate::magazine_task::offer_text(row.seconds, 0, strings)
            };
            let default = strings.resolve(crate::language::DEFAULT_STRING);
            if [&body, &subject]
                .iter()
                .any(|text| text.is_empty() || text.as_str() == default)
            {
                flags.add("a word missing", &who, language.name());
            }
        }
    }
    timed
}

/// The sweep. `#[ignore]`d: it reads every region's cook (a minute).
#[test]
#[ignore]
fn race_sweep() {
    let Some(globalb) = game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
        return;
    };
    let catalogue = Catalogue::parse(&globalb).expect("the career's catalogue");
    let only: Option<Vec<u32>> = std::env::var("RACE_SWEEP_TRACKS").ok().map(|list| {
        list.split(',')
            .filter_map(|n| n.trim().parse().ok())
            .collect()
    });
    let verbose = std::env::var_os("RACE_SWEEP_VERBOSE").is_some();
    let mut flags = Flags::default();
    let mut entries = entries(&globalb, &catalogue, &mut flags);
    if let Some(only) = &only {
        entries.retain(|entry| only.contains(&entry.setup.track));
    }
    let languages: Vec<_> = crate::language::OFFERED
        .iter()
        .map(|&language| {
            let bytes = game_file(&format!("nfsu2/{}", language.file())).unwrap_or_default();
            (language, crate::language::Strings::parse_wide(&bytes))
        })
        .collect();
    let tables =
        crate::nis_select::Tables::read(&format!("{ROOT}/nfsu2/{}", crate::nis_intro::COMMON_FILE))
            .expect("the scenes' tables");
    let mut regions: Vec<&'static Region> = Vec::new();
    for entry in &entries {
        if !regions
            .iter()
            .any(|region| region.name == entry.region.name)
        {
            regions.push(entry.region);
        }
    }
    let markers: HashMap<&str, Vec<test_track::Marker>> = regions
        .iter()
        .map(|region| {
            let bytes = game_file(&format!("nfsu2/{}/TrackPosMarkersAll.bin", region.routes));
            (
                region.name,
                test_track::parse_markers(&bytes.unwrap_or_default()),
            )
        })
        .collect();
    // The tracks, one a way, a region's cook loaded at a time.
    let mut tracks = BTreeMap::<Key, (Setup, Vec<String>)>::new();
    for entry in &entries {
        let setup = entry.setup;
        let slot = tracks
            .entry((
                entry.region.name,
                setup.track,
                setup.backward,
                setup.sprint(),
            ))
            .or_insert((setup, Vec::new()));
        slot.0.laps = slot.0.laps.max(setup.laps.min(3));
        slot.1.push(entry.who.clone());
    }
    for region in &regions {
        let data = load_region(region);
        if data.is_none() {
            flags.add("region with no cook here", region.name, "");
        }
        let jobs: Vec<&(Setup, Vec<String>)> = tracks
            .iter()
            .filter(|((name, ..), _)| *name == region.name)
            .map(|(_, job)| job)
            .collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let results = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| loop {
                    let at = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((setup, _)) = jobs.get(at) else {
                        break;
                    };
                    let mut found = Flags::default();
                    let line = sweep_track(
                        &globalb,
                        data.as_ref(),
                        region,
                        setup,
                        &markers[region.name],
                        &mut found,
                    );
                    results.lock().unwrap().push((at, line, found));
                });
            }
        });
        let mut results = results.into_inner().unwrap();
        results.sort_by_key(|(at, ..)| *at);
        for (at, line, found) in results {
            if verbose {
                println!("{line} [{}]", jobs[at].1.join(", "));
            }
            flags.lines.extend(found.lines);
        }
    }
    let mut scenes = BTreeMap::new();
    for entry in &entries {
        if let Some(race) = &entry.race {
            sweep_event(
                &globalb,
                entry,
                race,
                &markers[entry.region.name],
                &languages,
                &tables,
                &mut scenes,
                &mut flags,
            );
        }
    }
    let timed = if only.is_none() {
        sweep_places(&globalb, &catalogue, &languages, &mut flags)
    } else {
        0
    };
    for (files, result) in &scenes {
        if let Err(error) = result {
            flags.add("an intro's files", files, error.clone());
        }
    }
    println!(
        "\n==== {} races ({} career, {} Quick Race, {} test runs) on {} tracks and ways, {} intro scenes, {timed} timed tasks ====",
        entries.len(),
        entries.iter().filter(|e| e.race.is_some() && e.quick_kind.is_none()).count(),
        entries.iter().filter(|e| e.quick_kind.is_some()).count(),
        entries.iter().filter(|e| e.race.is_none()).count(),
        tracks.len(),
        scenes.len()
    );
    for (class, who, detail) in &flags.lines {
        println!("FLAG {class}: {who} {detail}");
    }
    let mut classes = BTreeMap::<&str, usize>::new();
    for (class, ..) in &flags.lines {
        *classes.entry(class).or_default() += 1;
    }
    println!("\n==== {} flags ====", flags.lines.len());
    let known: BTreeMap<&str, (usize, &str)> = KNOWN
        .iter()
        .map(|&(class, count, why)| (class, (count, why)))
        .collect();
    for (class, count) in &classes {
        let why = known.get(class).map_or("NEW", |&(_, why)| why);
        println!("{count:5} {class}: {why}");
    }
    let whole = only.is_none() && !classes.contains_key("region with no cook here");
    if whole {
        let wanted: BTreeMap<&str, usize> = known
            .iter()
            .map(|(&class, &(count, _))| (class, count))
            .collect();
        assert_eq!(classes, wanted, "flags the original does not account for");
    }
}

/// The racers driven, in real time, on the tracks and ways only Quick Race
/// races: `racer_sweep` runs the career's. A line a race, then the lines of
/// its racers. `cargo +nightly test --release --bin pcdrive
/// quick_races_driven -- --ignored --nocapture`; `RACE_SWEEP_TRACKS` takes
/// those tracks alone, the career's too, `RACE_SWEEP_SEED` other draws (a
/// list) and `SWEEP_HUMAN` another place for the player.
#[test]
#[ignore]
fn quick_races_driven() {
    let Some(globalb) = game_file("nfsu2/GLOBAL/GLOBALB.BUN") else {
        return;
    };
    let catalogue = Catalogue::parse(&globalb).expect("the career's catalogue");
    std::env::set_var("SWEEP_ORIGINAL_ONLY", "1");
    let all = entries(&globalb, &catalogue, &mut Flags::default());
    let only: Option<Vec<u32>> = std::env::var("RACE_SWEEP_TRACKS").ok().map(|list| {
        list.split(',')
            .filter_map(|n| n.trim().parse().ok())
            .collect()
    });
    let seeds = crate::racer_sweep::seeds("RACE_SWEEP_SEED");
    let totals = std::sync::Mutex::new(crate::racer_sweep::Totals::default());
    let key = |race: &Race| (race.track.track, race.backward, race.race_type);
    // The first round of each event is what `racer_sweep` runs.
    let career: BTreeSet<_> = catalogue
        .events
        .iter()
        .enumerate()
        .filter_map(|(index, _)| Race::of(&catalogue, &globalb, index))
        .map(|race| key(&race))
        .collect();
    let mut done = BTreeSet::new();
    let races: Vec<&Entry> = all
        .iter()
        .filter(|entry| {
            entry.race.as_ref().is_some_and(|race| {
                !race.slots.is_empty()
                    && only.as_ref().map_or_else(
                        || !career.contains(&key(race)),
                        |only| only.contains(&entry.setup.track),
                    )
                    && done.insert(key(race))
            })
        })
        .collect();
    let mut regions: Vec<&'static Region> = Vec::new();
    for entry in &races {
        if !regions
            .iter()
            .any(|region| region.name == entry.region.name)
        {
            regions.push(entry.region);
        }
    }
    println!("{} races no career event's first round runs", races.len());
    for region in regions {
        let Some(data) = load_region(region) else {
            continue;
        };
        let jobs: Vec<(&&Entry, u32)> = races
            .iter()
            .filter(|entry| entry.region.name == region.name)
            .flat_map(|entry| seeds.iter().map(move |&seed| (entry, seed)))
            .collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| loop {
                    let at = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&(entry, seed)) = jobs.get(at) else {
                        break;
                    };
                    let race = entry.race.as_ref().expect("a race");
                    match crate::racer_sweep::driven(&globalb, &data, race, seed) {
                        Some((line, racers, one)) => {
                            totals.lock().unwrap().add(&one);
                            println!("RACE {} seed {seed}: {line}\n{racers}", entry.who);
                        }
                        None => println!("RACE {}: not raced", entry.who),
                    }
                });
            }
        });
    }
    println!("{}", totals.into_inner().unwrap().line());
}
