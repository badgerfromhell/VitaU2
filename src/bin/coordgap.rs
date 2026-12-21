//! Why a race file's point coordinates (`Routes<id>F/B.bin`, point `+0x08`)
//! and the port's projection of the same points on its race route disagree.
//!
//! In the shipped game nothing projects them at a race's load: `0x5E9E80`
//! runs the race pass (`0x5E41A0`, whose race branch alone calls
//! `0x5DD7E0`) only when `0x88A330 == 1`, and that flag has no writer
//! in `SPEED2.EXE` (two reads, `0x57F4EF`, `0x5E9F1F`), so a race
//! reads `+0x08` as filed. This prints what decides which side a gap is on:
//!
//! 0. the layout's `+4` (`0x5E5BB0` lays branch groups, the shortcuts, after
//!    the main route when it is set; the port lays the main route alone) and
//!    `+5` (the race's width, `0x88F2B8`, the bit-29 reach);
//! 1. the path points' filed `+0x14` against the port's `lay` per section
//!    (the Paths file is shared by every race, so `+0x14` is whichever race
//!    the tool laid last, not this one's: expect it off);
//! 2. per race point (bit 29) more than `--gap` metres off: the file's
//!    coordinate, the port's (`main.rs`'s loop: a fresh place per route,
//!    kept across off-route points), the port's with the place dropped after
//!    an off-route point as `0x5DD7E0` drops its seed (`+0x18` cleared when
//!    the previous point was off the race), the path route the port picked,
//!    the path route the file's value falls on and that point's distance,
//!    and the race point's distance from the port's curve point;
//! 3. a per-route summary, and the count again with `0x5774C0`'s own step
//!    (the secant's slope from the second pass, which the port replaces with
//!    the curve's speed; no count moves).
//!
//! Usage:
//!   coordgap <ROUTES dir> <track> <F|B> [--gap 2] [--quiet]
//!   e.g. coordgap <nfsu2>/TRACKS/ROUTESL4RA 4001 F

#![allow(dead_code)]

#[path = "../race_route.rs"]
mod race_route;
#[path = "../shops.rs"]
mod shops;
#[path = "../traffic_lanes.rs"]
mod traffic_lanes;

use race_route::{Paths, Place, RaceRoute};
use traffic_lanes::Network;

fn bstring_hash(name: &str) -> u32 {
    let mut hash: u32 = 0xFFFF_FFFF;
    for byte in name.as_bytes() {
        hash = hash.wrapping_mul(33).wrapping_add(u32::from(*byte));
    }
    hash
}

/// Layout `track`'s bytes `+4` and `+5` in the Paths file's `0x3414C`.
fn layout_bytes(bytes: &[u8], track: u16) -> Option<(u8, u8)> {
    fn walk(bytes: &[u8], start: usize, end: usize) -> Option<(usize, usize)> {
        let mut at = start;
        while at + 8 <= end {
            let id = u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?);
            let size = u32::from_le_bytes(bytes.get(at + 4..at + 8)?.try_into().ok()?) as usize;
            if id == 0x0003_414C {
                return Some((at + 8, size));
            }
            if id & 0x8000_0000 != 0 {
                if let Some(found) = walk(bytes, at + 8, (at + 8 + size).min(end)) {
                    return Some(found);
                }
            }
            at += 8 + size;
        }
        None
    }
    let (at, size) = walk(bytes, 0, bytes.len())?;
    (0..size / 0x110).find_map(|index| {
        let l = at + 0x110 * index;
        (u16::from_le_bytes([bytes[l], bytes[l + 1]]) == track)
            .then(|| (bytes[l + 4], bytes[l + 5]))
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        eprintln!("usage: coordgap <ROUTES dir> <track> <F|B> [--gap 2] [--quiet]");
        std::process::exit(2);
    }
    let dir = &args[1];
    let track: u16 = args[2].parse().expect("track id");
    let way = args[3].as_str();
    let mut limit = 2.0f32;
    let mut quiet = false;
    let mut k = 4;
    while k < args.len() {
        match args[k].as_str() {
            "--gap" => {
                limit = args[k + 1].parse().expect("--gap metres");
                k += 1;
            }
            "--quiet" => quiet = true,
            other => panic!("unknown argument {other}"),
        }
        k += 1;
    }
    let paths_bytes = std::fs::read(format!("{dir}/Paths{track}.bin")).expect("Paths file");
    let filed = Paths::parse(&paths_bytes).expect("Paths parse");
    let active = [
        format!("BARRIERS_{track}"),
        format!("PLAYER_BARRIERS_{track}"),
    ]
    .map(|name| bstring_hash(&name));
    let route =
        RaceRoute::build_way(filed.clone(), track, &active, way == "B").expect("the race's route");
    let net = Network::parse(&std::fs::read(format!("{dir}/Routes{track}{way}.bin")).unwrap())
        .expect("Routes parse");

    println!(
        "track {track}{way}: {} sections, total {:.2} m, looped {}",
        route.sections.len(),
        route.total,
        route.looped
    );
    if let Some((branches, width)) = layout_bytes(&paths_bytes, track) {
        println!(
            "layout +4 {branches} ({}), +5 width {width} m",
            if branches != 0 {
                "0x5E5BB0 lays branch groups; the port does not"
            } else {
                "main route only"
            }
        );
    }

    // 1. The path points' filed +0x14 against the port's lay.
    println!(
        "\n# sections: path route, way, start, span, filed +0x14 vs port at first/last, worst"
    );
    let mut section_worst = 0.0f32;
    for (s, section) in route.sections.iter().enumerate() {
        let r = &route.paths.routes[section.route];
        let mut worst = (0.0f32, 0usize);
        for index in r.first..r.end {
            let gap = route.coordinate_delta(
                route.paths.points[index].coordinate,
                filed.points[index].coordinate,
            );
            if gap.abs() > worst.0.abs() {
                worst = (gap, index - r.first);
            }
        }
        section_worst = section_worst.max(worst.0.abs());
        if !quiet || worst.0.abs() > 0.5 {
            println!(
                "  s{s:>2} path {:>4} {:<16} dir {} start {:>8.2} span {:>7.2} | first {:>8.2}/{:>8.2} last {:>8.2}/{:>8.2} | worst {:>7.2} at {}",
                section.route,
                r.name,
                section.direction,
                section.start,
                section.span,
                filed.points[r.first].coordinate,
                route.paths.points[r.first].coordinate,
                filed.points[r.end - 1].coordinate,
                route.paths.points[r.end - 1].coordinate,
                worst.0,
                worst.1
            );
        }
    }
    println!("  worst path point off its filed +0x14: {section_worst:.2} m");

    // Where a coordinate lies on the port's route: the race path point
    // whose port coordinate is nearest it.
    let locate = |coord: f32| -> Option<(usize, f32)> {
        let mut best: Option<(usize, f32)> = None;
        for section in &route.sections {
            let r = &route.paths.routes[section.route];
            for index in r.first..r.end {
                let d = route
                    .coordinate_delta(route.paths.points[index].coordinate, coord)
                    .abs();
                if best.is_none_or(|(_, b)| d < b) {
                    best = Some((index, d));
                }
            }
        }
        best
    };
    let dist = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);

    // 2. Per race point.
    println!("\n# gap points: route k  x y | file  port  dropped | port's path  file's path (its point's distance)");
    let (mut over_port, mut over_drop, mut on_race) = (0usize, 0usize, 0usize);
    let (mut over_secant, mut copy_off) = (0usize, 0.0f32);
    let mut secant_worst: Vec<(f32, u16, usize, f32)> = Vec::new();
    let copy = Copy::of(&route);
    let mut summary: Vec<(u16, usize, usize, f32, f32)> = Vec::new();
    for (index, r) in net.routes.iter().enumerate() {
        let mut place = Place::default();
        let mut dropped = Place::default();
        let (mut mine, mut theirs) = (State::default(), State::default());
        let mut previous_on = true;
        let (mut n_over, mut n_race, mut worst, mut sum) = (0usize, 0usize, 0.0f32, 0.0f32);
        for k in 0..r.count {
            let p = net.point(index, k).unwrap();
            let q = [p.position[0], p.position[1]];
            route.project(&mut place, q);
            let copied = copy.project(&route, &mut mine, q, false);
            let secant = copy.project(&route, &mut theirs, q, true);
            if p.on_race() {
                if let Some(c) = copied {
                    copy_off = copy_off.max((c - place.coordinate).abs());
                }
                let g = secant.map_or(f32::INFINITY, |c| route.coordinate_delta(c, p.coord));
                if g.abs() > limit {
                    over_secant += 1;
                    secant_worst.push((g, r.id, k, dist(place.point, q)));
                }
            }
            if !previous_on {
                dropped = Place::default();
            }
            route.project(&mut dropped, q);
            previous_on = p.on_race();
            if !p.on_race() {
                continue;
            }
            on_race += 1;
            n_race += 1;
            let gap = route.coordinate_delta(place.coordinate, p.coord);
            let gap_drop = route.coordinate_delta(dropped.coordinate, p.coord);
            over_drop += usize::from(gap_drop.abs() > limit);
            sum += gap;
            if gap.abs() <= limit {
                continue;
            }
            over_port += 1;
            n_over += 1;
            worst = if gap.abs() > worst.abs() { gap } else { worst };
            if quiet {
                continue;
            }
            let file_at = locate(p.coord);
            let (file_path, file_far) = file_at.map_or((usize::MAX, f32::NAN), |(i, _)| {
                (
                    route.paths.points[i].route,
                    dist(route.paths.points[i].position, q),
                )
            });
            println!(
                "  {:>4} {:>2} {:>9.2} {:>9.2} | {:>8.2} {:>8.2} {:>8.2} | path {:>4} path {:>4} ({:>6.1} m) off line {:>5.1}",
                r.id,
                k,
                q[0],
                q[1],
                p.coord,
                place.coordinate,
                dropped.coordinate,
                place.road(&route),
                file_path,
                file_far,
                dist(place.point, q)
            );
        }
        if n_race > 0 {
            summary.push((r.id, n_race, n_over, worst, sum / n_race as f32));
        }
    }
    println!("\n# routes: id, race points, over, worst gap (port - file), mean gap");
    for (id, n, over, worst, mean) in &summary {
        if *over > 0 {
            println!("  {id:>4} {n:>3} {over:>3} {worst:>9.2} {mean:>8.2}");
        }
    }
    secant_worst.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
    println!("\n# with 0x5774C0's secant step, still over: gap, route, k, off line");
    for (g, id, k, off) in secant_worst
        .iter()
        .take(if quiet { 10 } else { usize::MAX })
    {
        println!("  {g:>9.2} {id:>4} {k:>2} {off:>6.1}");
    }
    println!(
        "\n{on_race} race points; over {limit} m: {over_port} (main.rs's projection), {over_drop} (place dropped after an off-route point), {over_secant} (0x5774C0's secant step); the copy's port step off the port's by at most {copy_off:.3} m"
    );
}

// A copy of `race_route`'s curve and `0x5D9E30` projection, its Newton
// step switchable between the port's (`error / speed` every pass) and the
// original's `0x5774C0` (`error / -(error - previous) / previous_step` from
// the second pass: the speed variable is overwritten by the secant's
// slope before the step is taken).
struct Copy {
    curves: Vec<Vec<[f64; 4]>>,
}

fn control(c: &[[f64; 4]], k: i64) -> [f64; 4] {
    let n = c.len() as i64;
    if k < 0 {
        let (a, b) = (c[0], c[1]);
        std::array::from_fn(|j| a[j] + k as f64 * (b[j] - a[j]))
    } else if k >= n {
        let (a, b) = (c[n as usize - 2], c[n as usize - 1]);
        std::array::from_fn(|j| b[j] + (k - n + 1) as f64 * (b[j] - a[j]))
    } else {
        c[k as usize]
    }
}

fn eval(c: &[[f64; 4]], t: f64, slope: bool) -> [f64; 4] {
    let index = t.floor();
    let u = t - index;
    let i = index as i64;
    let [p0, p1, p2, p3] = [i - 1, i, i + 1, i + 2].map(|k| control(c, k));
    std::array::from_fn(|j| {
        let c1 = (p2[j] - p0[j]) * 0.5;
        let c2 = p0[j] - 2.5 * p1[j] + 2.0 * p2[j] - 0.5 * p3[j];
        let c3 = -0.5 * p0[j] + 1.5 * p1[j] - 1.5 * p2[j] + 0.5 * p3[j];
        if slope {
            c1 + 2.0 * c2 * u + 3.0 * c3 * u * u
        } else {
            p1[j] + c1 * u + c2 * u * u + c3 * u * u * u
        }
    })
}

fn measure(c: &mut Vec<[f64; 4]>) {
    let mut total = 0.0;
    let last = c.len() - 1;
    for k in 0..c.len() {
        c[k][3] = total;
        if k < last {
            let mut previous = eval(c, k as f64, false);
            for step in 1..=16 {
                let point = eval(c, k as f64 + step as f64 / 16.0, false);
                total +=
                    ((point[0] - previous[0]).powi(2) + (point[1] - previous[1]).powi(2)).sqrt();
                previous = point;
            }
        }
    }
}

fn newton(c: &[[f64; 4]], q: [f32; 2], t0: f64, secant: bool) -> f64 {
    let mut t = t0;
    let (mut limit, mut previous_step, mut previous_error) = (1.0f64, 0.0f64, 0.0f64);
    for _ in 0..998 {
        let point = eval(c, t, false);
        let slope = eval(c, t, true);
        let mut speed = (slope[0].powi(2) + slope[1].powi(2)).sqrt();
        if speed == 0.0 {
            return t;
        }
        let error = ((f64::from(q[0]) - point[0]) * slope[0]
            + (f64::from(q[1]) - point[1]) * slope[1])
            / speed;
        if error.abs() < 0.05 {
            return t;
        }
        if previous_step != 0.0 {
            let secant_slope = -((error - previous_error) / previous_step);
            if secant_slope == 0.0 {
                return t;
            }
            if secant {
                speed = secant_slope;
            }
        }
        let step = (error / speed).clamp(-limit, limit);
        t += step;
        if step * previous_step < 0.0 {
            limit *= 0.5;
        }
        previous_step = step;
        previous_error = error;
    }
    t
}

impl Copy {
    fn of(route: &RaceRoute) -> Copy {
        let paths = &route.paths;
        let list: Vec<(usize, u8)> = route
            .sections
            .iter()
            .map(|s| (s.route, s.direction))
            .collect();
        let count = list.len();
        let p = |index: usize| paths.points[index].position;
        let delta = |a: [f32; 2], b: [f32; 2]| [a[0] - b[0], a[1] - b[1]];
        let add = |a: [f32; 2], b: [f32; 2]| [a[0] + b[0], a[1] + b[1]];
        let outward = |neighbour: usize, entered: u8, before: bool| {
            let r = &paths.routes[neighbour];
            if (entered == 0) == before {
                delta(p(r.end - 2), p(r.end - 1))
            } else {
                delta(p(r.first + 1), p(r.first))
            }
        };
        let mut curves = Vec::new();
        for (k, &(route_index, direction)) in list.iter().enumerate() {
            let r = &paths.routes[route_index];
            let previous = (k > 0 || route.looped).then(|| list[(k + count - 1) % count]);
            let next = (k + 1 < count || route.looped).then(|| list[(k + 1) % count]);
            let (mut before, mut after) = (None, None);
            if let Some((n, e)) = previous {
                let d = outward(n, e, true);
                if direction == 0 {
                    before = Some(add(r.ends[0], d));
                } else {
                    after = Some(add(r.ends[1], d));
                }
            }
            if let Some((n, e)) = next {
                let d = outward(n, e, false);
                if direction == 0 {
                    after = Some(add(r.ends[1], d));
                } else {
                    before = Some(add(r.ends[0], d));
                }
            }
            let (first, last) = (r.first, r.end);
            let before = before.unwrap_or_else(|| {
                let d = delta(p(first + 1), p(first));
                [r.ends[0][0] - d[0], r.ends[0][1] - d[1]]
            });
            let after = after.unwrap_or_else(|| {
                let d = delta(p(last - 2), p(last - 1));
                [r.ends[1][0] - d[0], r.ends[1][1] - d[1]]
            });
            let mut c = vec![[f64::from(before[0]), f64::from(before[1]), 0.0, 0.0]];
            for index in first..last {
                c.push([f64::from(p(index)[0]), f64::from(p(index)[1]), 0.0, 0.0]);
            }
            c.push([f64::from(after[0]), f64::from(after[1]), 0.0, 0.0]);
            measure(&mut c);
            curves.push(c);
        }
        Copy { curves }
    }
}

/// A copy of the port's place (`0x5D9E30`'s `+0x18`, `+0x1C`, `+0x08`).
#[derive(Clone, Copy, Default)]
struct State {
    seed: Option<usize>,
    t: f64,
    query: [f32; 2],
}

fn segment(a: [f32; 2], b: [f32; 2], q: [f32; 2]) -> (f32, usize) {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let aq = [q[0] - a[0], q[1] - a[1]];
    let bq = [q[0] - b[0], q[1] - b[1]];
    let from_a = ab[0] * aq[0] + ab[1] * aq[1];
    let from_b = -(bq[1] * ab[1] + bq[0] * ab[0]);
    if from_a <= 0.0 {
        return (aq[0].hypot(aq[1]), 0);
    }
    if from_b <= 0.0 {
        return (bq[0].hypot(bq[1]), 1);
    }
    (
        (ab[1] * aq[0] - ab[0] * aq[1]).abs() / ab[0].hypot(ab[1]),
        usize::from(from_b < from_a),
    )
}

impl Copy {
    fn section_of(route: &RaceRoute, path: usize) -> Option<usize> {
        route.sections.iter().position(|s| s.route == path)
    }

    fn nearest(route: &RaceRoute, q: [f32; 2], radius: f32) -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for section in &route.sections {
            let r = &route.paths.routes[section.route];
            let [low, high] = r.bounds;
            if !(low[0] - radius <= q[0]
                && q[0] <= high[0] + radius
                && low[1] - radius <= q[1]
                && q[1] <= high[1] + radius)
            {
                continue;
            }
            for index in r.first..r.end {
                let p = route.paths.points[index].position;
                let d = (p[0] - q[0]).hypot(p[1] - q[1]);
                if best.is_none_or(|(_, b)| d < b) {
                    best = Some((index, d));
                }
            }
        }
        best.map(|(index, _)| index)
    }

    fn seed_segment(route: &RaceRoute, q: [f32; 2], seed: usize) -> (f32, Option<usize>) {
        let points = &route.paths.points;
        let r = &route.paths.routes[points[seed].route];
        let mut best = (9_999_999.0f32, None);
        if seed != r.first {
            let (d, which) = segment(points[seed - 1].position, points[seed].position, q);
            if d < 9_999_999.0 {
                best = (d, Some(seed - 1 + which));
            }
        }
        if seed + 1 >= r.end {
            return best;
        }
        let (d, which) = segment(points[seed].position, points[seed + 1].position, q);
        if best.0 <= d {
            return best;
        }
        (d, Some(seed + which))
    }

    /// `0x5D9E30` as `RaceRoute::project`, the step `secant` or the port's.
    fn project(
        &self,
        route: &RaceRoute,
        state: &mut State,
        q: [f32; 2],
        secant: bool,
    ) -> Option<f32> {
        let dist = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let start = match state.seed {
            Some(seed) if dist(q, state.query) <= 128.0 => Some(seed),
            _ => Self::nearest(route, q, 1.0e8),
        };
        let Some(start) = start else {
            *state = State {
                query: q,
                ..State::default()
            };
            return None;
        };
        let (mut d, found) = Self::seed_segment(route, q, start);
        let Some(mut seed) = found else {
            *state = State {
                query: q,
                ..State::default()
            };
            return None;
        };
        let points = &route.paths.points;
        let near = points[seed].near;
        if near != 0xFF {
            let far = f32::from(points[seed].far);
            let try_seed = |candidate: usize, d: &mut f32, seed: &mut usize| {
                if Self::section_of(route, points[candidate].route).is_none() {
                    return;
                }
                let (d2, found) = Self::seed_segment(route, q, candidate);
                let Some(found) = found else {
                    return;
                };
                if points[found].near == 0xFF {
                    return;
                }
                let gap = route
                    .coordinate_delta(points[*seed].coordinate, points[found].coordinate)
                    .abs();
                let cost = d2 + 1.0 + ((gap - 40.0) * 0.25).max(0.0);
                if cost < *d {
                    *d = cost;
                    *seed = found;
                }
            };
            if 2.0 * d < far {
                if f32::from(near) <= 2.0 * d {
                    for neighbour in points[seed].neighbours {
                        if let Ok(neighbour) = usize::try_from(neighbour) {
                            if neighbour < points.len() {
                                try_seed(neighbour, &mut d, &mut seed);
                            }
                        }
                    }
                }
            } else if let Some(candidate) = Self::nearest(route, q, 128.0) {
                try_seed(candidate, &mut d, &mut seed);
            }
        }
        let path = points[seed].route;
        let Some(s) = Self::section_of(route, path) else {
            *state = State {
                query: q,
                ..State::default()
            };
            return None;
        };
        let section = &route.sections[s];
        let r = &route.paths.routes[path];
        let t0 = if state.seed != Some(seed) || state.t == 0.0 {
            (seed - r.first + 1) as f64
        } else {
            state.t
        };
        let t = newton(&self.curves[s], q, t0, secant);
        let w = eval(&self.curves[s], t, false)[3] as f32;
        *state = State {
            seed: Some(seed),
            t,
            query: q,
        };
        Some((w - section.origin) * section.scale + section.start)
    }
}
