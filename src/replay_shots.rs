//! The instant replay's authored shots (item 175): which there are, which
//! suits the car as it drives now, and the camera of the one showing
//! (`replay_director` decides when; `0x44FE80`, `0x44F9A0`, `0x453F50`).
//!
//! **The files.** `GLOBAL/InGameCommon.bun`'s container `0x8003B202` holds
//! six generic groups, one an event, 60 tracks of 2 or 3 seconds beside the
//! car. `TRACKS/L4R?.BUN`'s `0x8003B200` holds the regions' own (35 in
//! `L4RA`, 9 in `L4RD`, 2 in `L4RG`), one a road of the race's route file
//! and a direction: the hash's low half is the road's id (`+0x0A`), its high
//! half the direction (`+0x70` bit 1). The keys, the curves and the finish
//! are `nis_camera`'s.
//!
//! **The choice** (`0x44F9A0`). On a race route the road the car is on comes
//! first: its group's tracks with a camera at the car's place along it
//! (`0x5D4540`), at least [`HELD`] seconds of that camera left at the car's
//! pace (`0x44F7B0`), and the shot suiting (below); one of them at random.
//! Else a generic one: each group weighed by what the car is doing
//! ([`weight`]), its weight shared by its tracks that suit and are none of
//! the last three, and one drawn by weight. A weight of 10 and over (the
//! burnout on the spot) takes its tracks whatever they look like.
//!
//! **What suits** (`0x448280`): nothing between the car and where the shot
//! starts, no car standing there, and the cut from the camera as it stands
//! one the eye follows: on the same side of the car, not turned past 120
//! degrees, not to nearly the same picture, and moving the same way.
//!
//! **Its camera** (`0x453F50`, `0x451B70`). A road's track runs on the
//! car's place along the road, a generic one on the game's clock. A key
//! may hold the car's orientation as it began (`+8`: the eye rides along
//! without turning with the car), and lag behind the car's acceleration
//! (`+9`). A corner to the right and a slide to the right mirror a generic
//! shot. The view is then kept out of the world, a generic shot always and
//! a road's where its key says so, and lifted over any car it stands in.
//!
//! **A canon oddity kept.** The test reads a key's points in the car's
//! space whatever space they are in: a camera standing in the world is
//! tested somewhere a world coordinate off the car, and three in four fail.
//! The roads' cameras show seldom: five times in Bayview's 31 races driven
//! once round (`the_races_are_filmed`), beside some 1200 generic shots.
//!
//! **Ours.** The weight of a jump, a walk of the ground ahead, is taken
//! every eighth frame and held between (as the Jump Camera asks it). The
//! walls about the car are gathered once for a choice ([`NEAR`]). A
//! road's camera is offered only where the world under it and halfway to
//! the car is drawn ([`World::drawn`]): the original's streamer follows the
//! camera's section, the port's the car. The car's trail of points, the
//! corner's curvature, starts again as a snapshot is put back.
//!
//! Left out: a track's time past its end, which the director never shows;
//! a drag's roads, whose player has no tracker here to say which one the
//! car is on (one of them has a camera, `L4RD`'s 106, 3.8 km from it).

use crate::ai_driver::sine16;
use crate::camera_constraint::{self, CamPoly, OtherCar, Own};
use crate::car_camera::Shot;
use crate::nis_bundle::{read_chunks, Loader};
use crate::nis_camera::{
    channels, compatible, cut_state, endpoint, finish_at, lag_offset, lens_angle, parse_groups,
    share, space, CamTrack, Filter, Group, Key, Ring,
};
use crate::nis_cars::{point, Matrix, IDENTITY};
use crate::racer_look_back::Moving;
use crate::replay_director::{Cut, Director, Draw, Shots, Tick, HELD};

type P = [f32; 3];

/// The containers: the regions' roads', the generic ones.
pub const ROADS: u32 = 0x8003_B200;
pub const GENERIC: u32 = 0x8003_B202;
/// The generic groups' file, under the game's root.
pub const COMMON_FILE: &str = "GLOBAL/InGameCommon.bun";

/// What a generic group is for, in the table's order (`0x7EC1F8`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Nos,
    Jump,
    Speed,
    Corner,
    Burnout,
    PowerSlide,
}

/// The table, by the hashes of the names above.
pub const EVENTS: [(Event, u32); 6] = [
    (Event::Nos, 0x0000_C9EF),
    (Event::Jump, 0x0018_7BBB),
    (Event::Speed, 0x03C7_EEB0),
    (Event::Corner, 0x5768_69E8),
    (Event::Burnout, 0x057A_894E),
    (Event::PowerSlide, 0x8140_9F9D),
];

/// One track of the library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Track {
    group: usize,
    track: usize,
}

/// The cameras of a region: the generic groups and its roads'.
#[derive(Clone, Debug, Default)]
pub struct Library {
    groups: Vec<Group>,
}

impl Library {
    /// Reads the container of each file that has one, [`COMMON_FILE`] at
    /// `common` and the region's bundle at `region`, and nothing else of
    /// them.
    pub fn read(common: &str, region: Option<&str>) -> Result<Library, String> {
        let mut groups = Vec::new();
        let files = [(Some(common), GENERIC), (region, ROADS)];
        for (file, wanted) in files {
            let Some(file) = file else { continue };
            for (id, body) in read_chunks(file, &[wanted])? {
                let mut whole = Vec::with_capacity(body.len() + 8);
                whole.extend_from_slice(&id.to_le_bytes());
                whole.extend_from_slice(&(body.len() as u32).to_le_bytes());
                whole.extend_from_slice(&body);
                groups.extend(parse_groups(&whole));
            }
        }
        Ok(Library { groups })
    }

    /// `(generic groups, their tracks, roads' groups)`, for the log.
    pub fn counts(&self) -> (usize, usize, usize) {
        let generic = self.groups.iter().filter(|group| group.mode == 2);
        (
            generic.clone().count(),
            generic.map(|group| group.tracks.len()).sum(),
            self.groups.iter().filter(|group| group.mode == 1).count(),
        )
    }

    /// `0x4429C0`: a road's group.
    fn road(&self, id: u16, backward: bool) -> Option<usize> {
        let hash = u32::from(backward) << 16 | u32::from(id);
        self.groups
            .iter()
            .position(|group| group.mode == 1 && group.hash == hash)
    }

    fn track(&self, track: Track) -> (&Group, &CamTrack) {
        let group = &self.groups[track.group];
        (group, &group.tracks[track.track])
    }

    /// What a track is, for the log: `Corner Track 3`, `road 330 Track 0`.
    pub fn name(&self, track: Track) -> String {
        let (group, inner) = self.track(track);
        match event_of(group) {
            Some(event) => format!("{event:?} {}", inner.name),
            None => format!("road {} {}", group.hash & 0xFFFF, inner.name),
        }
    }

    /// Whether a track is a road's.
    pub fn is_road(&self, track: Track) -> bool {
        self.track(track).0.mode == 1
    }
}

/// The library as the frame loop holds it: read once on a thread of its
/// own, from the first race that records; empty until then, and without the
/// files, when the car's own views swap alone.
#[derive(Default)]
pub struct Cameras {
    asked: bool,
    loader: Option<Loader<Library>>,
    library: Library,
}

impl Cameras {
    /// Starts the read, the first time: [`COMMON_FILE`] under `root` and
    /// the region's bundle.
    pub fn ask(&mut self, root: &str, region: &str) {
        if !std::mem::replace(&mut self.asked, true) {
            let (common, region) = (format!("{root}/{COMMON_FILE}"), region.to_string());
            self.loader = Some(Loader::spawn(move || Library::read(&common, Some(&region))));
        }
    }

    /// A line for the log on the frame the read ends.
    pub fn poll(&mut self) -> Option<String> {
        let read = self.loader.as_mut()?.take()?;
        self.loader = None;
        Some(match read {
            Ok(library) => {
                self.library = library;
                let (events, tracks, roads) = self.library.counts();
                format!("cameras: {events} events, {tracks} shots, {roads} roads")
            }
            Err(error) => format!("no cameras: {error}"),
        })
    }

    pub fn library(&self) -> &Library {
        &self.library
    }
}

fn event_of(group: &Group) -> Option<Event> {
    (group.mode == 2)
        .then(|| EVENTS.iter().find(|row| row.1 == group.hash))
        .flatten()
        .map(|row| row.0)
}

/// The replay's car as the shots read it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Car {
    /// Its axes (`+0x90`) at its centre of gravity (`+0x60`): the camera's
    /// frame.
    pub matrix: Matrix,
    /// Its model's origin (`+0x50`).
    pub origin: P,
    /// Its model's centre in the world and the half diagonal of its box.
    pub centre: P,
    pub half_diagonal: f32,
    pub velocity: P,
    /// `+0x430`, and along its nose (`+0x42C`).
    pub speed: f32,
    pub forward_speed: f32,
    /// `0x59FA10`, radians.
    pub slip_angle: f32,
    /// The bottle's fill while the nitrous fires (`0x59FA30`, `0x5925B0`).
    pub boost: Option<f32>,
    /// Its top speed, metres a second.
    pub top_speed: f32,
    pub rpm: f32,
    /// The wheels' slips along the ground, signed.
    pub wheel_slips: [f32; 4],
    /// A wheel or the body on something (`0x5ED220`).
    pub supported: bool,
}

impl Car {
    fn place(&self) -> P {
        [self.matrix[12], self.matrix[13], self.matrix[14]]
    }

    /// `+0xB8`: how far up its up axis points.
    fn upright(&self) -> f32 {
        self.matrix[10]
    }
}

/// The car's place on a race route.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnRoute {
    /// The road its controller's node is on: its id and direction.
    pub road: Option<(u16, bool)>,
    /// That road's race coordinates (`+0x38`, `+0x3C`).
    pub span: [f32; 2],
    /// The car's own (`+0x8FC`), the route's length (`0x88F2B0`) and how
    /// fast the car goes along it, metres a second.
    pub coordinate: f32,
    pub total: f32,
    pub rate: f32,
}

/// One frame.
pub struct Now<'a> {
    pub car: Car,
    /// `None` off a race route.
    pub route: Option<OnRoute>,
    /// The camera as the last frame drew it.
    pub camera: Option<Moving>,
    /// The game's clock (`0x86518C`) and this frame's step, seconds; the
    /// step is 0 while the world is held.
    pub clock: f64,
    pub dt: f32,
    /// Every other car.
    pub cars: &'a [OtherCar],
}

/// What a shot asks of the world.
pub trait World {
    /// The original's collision polygons about a sphere.
    fn polygons(&mut self, centre: P, radius: f32, out: &mut Vec<CamPoly>);
    /// `0x5EC3D0` over [`JUMP_HORIZON`] seconds, to the first landing: the
    /// highest over the ground and the longest in the air.
    fn jump(&mut self) -> (f32, f32);
    /// The world about a point is drawn (ours).
    fn drawn(&mut self, at: [f32; 2]) -> bool;
}

/// `0x441B40`: how far ahead a jump is looked for, seconds, and what makes
/// one: over this high, over this long.
pub const JUMP_HORIZON: f32 = 3.0;
pub const JUMP_HEIGHT: f32 = 1.0;
pub const JUMP_TIME: f32 = 1.5;
/// `0x787064`: a weight not over this is none.
pub const LEAST_WEIGHT: f32 = 0.1;
/// `0x786FB0`: a weight from here on takes its shots untested.
pub const CERTAIN_WEIGHT: f32 = 10.0;

/// `0x441AF0` to `0x441E90`: a group's weight as the car drives, `corner`
/// the curvature of its way ([`Trail::curvature`]) and `jump` [`Jump`]'s.
pub fn weight(event: Event, car: &Car, corner: f32, jump: f32) -> f32 {
    let unit = |x: f32| x.clamp(0.0, 1.0);
    match event {
        Event::Nos => car.boost.map_or(0.0, |fill| fill * 0.25 + 0.5),
        Event::Jump => jump,
        Event::Speed => {
            let top = if car.top_speed > 0.0 {
                car.top_speed
            } else {
                60.0
            };
            if car.forward_speed > 10.0 {
                unit(car.forward_speed / top * 0.7 + 0.3)
            } else {
                0.0
            }
        }
        Event::Corner => {
            if car.forward_speed > 5.0 {
                unit(corner.abs() * 20.0)
            } else {
                0.0
            }
        }
        Event::Burnout => {
            let v = car.forward_speed;
            if !(-10.0..=20.0).contains(&v) {
                return 0.0;
            }
            let slips: f32 = car.wheel_slips.iter().sum();
            let spin = unit(slips * 0.1 - 1.0);
            if (-1.0..=1.0).contains(&v) && car.rpm > 3000.0 {
                spin + 11.0
            } else {
                spin
            }
        }
        Event::PowerSlide => {
            // From 5 degrees.
            let past = (car.slip_angle.abs() - 0.087_266_46) * 1.432_394_5;
            if car.speed > 4.0 && past > 0.0 {
                unit(past + 0.1)
            } else {
                0.0
            }
        }
    }
}

/// The table's mirror tests (`+0x10`): a right corner, a slide to the
/// right.
pub fn mirrored(event: Event, car: &Car, corner: f32) -> bool {
    match event {
        Event::Corner => corner < 0.0,
        Event::PowerSlide => car.slip_angle < 0.0,
        _ => false,
    }
}

/// The car's last four places, each [`Trail::STEP`] metres from the last
/// (`0x5EB280`), and the curvature through three (`0x5EB310`, `0x5D4770`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Trail {
    points: [[f32; 2]; 4],
    count: usize,
    next: usize,
}

impl Trail {
    /// `0x7A5584`.
    pub const STEP: f32 = 8.0;

    fn back(&self, steps: usize) -> [f32; 2] {
        self.points[(self.next + 4 - steps) % 4]
    }

    pub fn push(&mut self, at: [f32; 2]) {
        if self.count > 0 {
            let last = self.back(1);
            if (at[0] - last[0]).hypot(at[1] - last[1]) < Self::STEP {
                return;
            }
        }
        self.points[self.next] = at;
        self.next = (self.next + 1) % 4;
        self.count = (self.count + 1).min(4);
    }

    /// One over the radius of the circle through the last three, negative
    /// to the right; 0 on a straight line.
    pub fn curvature(&self) -> f32 {
        if self.count < 3 {
            return 0.0;
        }
        let at = |steps: usize| self.back(steps).map(f64::from);
        let (last, middle, first) = (at(1), at(2), at(3));
        let a = [last[0] - middle[0], last[1] - middle[1]];
        let b = [first[0] - middle[0], first[1] - middle[1]];
        let turn = b[1] * a[0] - b[0] * a[1];
        if turn == 0.0 {
            return 0.0;
        }
        // The circle's centre from the middle point.
        let (aa, bb) = (a[0] * a[0] + a[1] * a[1], b[0] * b[0] + b[1] * b[1]);
        let centre = [
            (b[1] * aa - a[1] * bb) / (2.0 * turn),
            (a[0] * bb - b[0] * aa) / (2.0 * turn),
        ];
        let radius = centre[0].hypot(centre[1]).max(0.001);
        (1.0 / radius).copysign(turn) as f32
    }
}

/// `0x441B40`'s weight, taken every eighth frame (ours).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Jump {
    frame: u32,
    predicted: bool,
}

impl Jump {
    fn step(&mut self, car: &Car, world: &mut dyn World) {
        if self.frame % 8 == 0 {
            self.predicted = car.supported && {
                let (height, time) = world.jump();
                height > JUMP_HEIGHT && time > JUMP_TIME
            };
        }
        self.frame = self.frame.wrapping_add(1);
    }

    fn weight(&self, car: &Car) -> f32 {
        if self.predicted || car.upright() < 0.0 {
            5.0
        } else {
            0.0
        }
    }
}

/// `x` within `0..m`.
fn wrap(x: f64, m: f64) -> f64 {
    let turns = x / m;
    (turns - turns.floor()) * m
}

/// `0x5D4520`: a road's length along the race.
fn road_length(span: [f32; 2], total: f32) -> f64 {
    let length = f64::from(span[1]) - f64::from(span[0]);
    if length < 0.0 {
        length + f64::from(total)
    } else {
        length
    }
}

/// `0x5D4540`: how far along a road a race coordinate is, 0 to 1 on it and
/// past them off it, the race's wrap put opposite the road.
pub fn progress(span: [f32; 2], coordinate: f32, total: f32) -> f32 {
    let (start, all) = (f64::from(span[0]), f64::from(total));
    let length = road_length(span, total);
    if length.abs() <= 0.001 || all <= 0.0 {
        return 0.0;
    }
    let shift = all * 0.5 - wrap(length * 0.5 + start, all);
    ((wrap(shift + f64::from(coordinate), all) - wrap(shift + start, all)) / length) as f32
}

/// `0x44F7B0`: the seconds of the camera left at `t` of a road's track, to
/// the end of the last key that goes on from this one.
pub fn time_left(track: &CamTrack, t: f32, length: f64, rate: f32) -> f64 {
    let onward = rate >= 0.0;
    let step = if onward { 1i32 } else { -1 };
    let at = track.index_at(t).max(0);
    let mut end = if onward { 1.0 } else { 0.0 };
    let key = &track.keys[at as usize];
    let mut i = at + step;
    while let Some(next) = usize::try_from(i).ok().and_then(|i| track.keys.get(i)) {
        if next.kind == 0 || !compatible(key, onward, next, !onward) {
            end = next.time;
            break;
        }
        i += step;
    }
    if f64::from(rate).abs() <= 1.0e-4 {
        return 1000.0;
    }
    ((f64::from(end) - f64::from(t)) * length / f64::from(rate)).max(0.0)
}

fn sub(a: P, b: P) -> [f64; 3] {
    std::array::from_fn(|k| f64::from(a[k]) - f64::from(b[k]))
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `0x43CF10`.
fn unit(a: [f64; 3]) -> [f64; 3] {
    let length = dot(a, a).sqrt();
    if length == 0.0 {
        [1.0, 0.0, 0.0]
    } else {
        a.map(|x| x / length)
    }
}

/// `0x440F50`: the tangent of half a lens word.
fn half_tangent(word: u16) -> f64 {
    let half = i64::from(word >> 1);
    sine16(half) / sine16(half + 0x4000)
}

/// The cut's part of `0x448280`: whether a shot starting with `key` follows
/// the camera as it stands.
pub fn follows(key: &Key, mirror: bool, car: &Car, camera: &Moving) -> bool {
    let place = car.place();
    // The original turns the velocity as a point too: the car's place off
    // the world's origin is most of what it reads.
    let local = |p: P| -> [f64; 3] {
        let from = sub(p, place);
        std::array::from_fn(|k| {
            let axis: [f64; 3] = std::array::from_fn(|j| f64::from(car.matrix[4 * k + j]));
            dot(from, axis)
        })
    };
    let raw = |look: bool, end: bool| endpoint(key, look, end, mirror, &|_, _, _| 0.0);
    let (eye, look) = (local(camera.shot.eye), local(camera.shot.look_at));
    let way = unit(std::array::from_fn(|k| look[k] - eye[k]));
    let start = raw(false, false);
    let new_way = unit(sub(raw(true, false), start));
    if new_way[1] * way[1] < 0.0 {
        return false;
    }
    let turn = dot(new_way, way);
    if turn <= -0.5 {
        return false;
    }
    if turn >= 0.866 {
        // The car's size in the picture, before and after.
        let now = (camera.fov * 65_536.0 / 360.0) as i64 as u16;
        let size = |from: [f64; 3], word: u16| 1.0 / (dot(from, from).sqrt() * half_tangent(word));
        let before = size(eye, now);
        let after = size(start.map(f64::from), lens_angle(key.start_lens));
        if (after - before).abs() / before.max(after) <= 0.5 {
            return false;
        }
    } else if turn <= 0.0 {
        return true;
    }
    let moving = unit(local(camera.eye_velocity));
    let new_moving = unit(sub(raw(false, true), start));
    dot(moving, new_moving) > 0.0
}

/// `0x5F14F0`: another car within half a metre of the eye.
pub fn in_a_car(eye: P, cars: &[OtherCar]) -> bool {
    const NEAR: f64 = 0.5;
    cars.iter().filter(|car| car.eligible).any(|car| {
        let from = sub(eye, car.position);
        // The square of the distance, against 5.5.
        dot(from, from) < NEAR + 5.0
            && (0..3).all(|k| {
                let at = dot(from, car.axes[k].map(f64::from));
                f64::from(car.low[k]) - NEAR <= at && at <= f64::from(car.high[k]) + NEAR
            })
    })
}

/// `0x5E7ED0`'s pieces of a line, metres (`0x7A4644`).
const PIECE: f32 = 30.0;
/// Ours: how many of them are asked, from the car out; past that nothing is
/// in to stand in the way.
const PIECES: usize = 20;

/// Ours: every generic shot starts within 22 m of the car, so the polygons
/// within this of it are gathered once for a choice's lines, not a line at
/// a time (the crossing is the line's own: more polygons change nothing).
const NEAR: f32 = 23.0;

/// The world round the car for one frame's lines.
#[derive(Clone, Debug, Default)]
struct Near {
    polys: Vec<CamPoly>,
    taken: bool,
}

/// `0x5E7ED0`: whether the world stands between `from`, the car, and `to`,
/// asked from the car out.
fn blocked(
    from: P,
    to: P,
    world: &mut dyn World,
    near: &mut Near,
    polys: &mut Vec<CamPoly>,
) -> bool {
    let along = sub(to, from).map(|x| x as f32);
    let length = along.iter().map(|x| x * x).sum::<f32>().sqrt();
    if length < NEAR {
        if !near.taken {
            near.polys.clear();
            world.polygons(from, NEAR + camera_constraint::PROBE_GROW, &mut near.polys);
            near.taken = true;
        }
        return camera_constraint::crosses(from, to, camera_constraint::PROBE_GROW, &near.polys);
    }
    let pieces = (length / PIECE).ceil().max(1.0);
    let at = |share: f32| -> P { std::array::from_fn(|k| from[k] + along[k] * share) };
    (0..(pieces as usize).min(PIECES)).any(|i| {
        let (a, b) = (at(i as f32 / pieces), at((i + 1) as f32 / pieces));
        let middle = std::array::from_fn(|k| (a[k] + b[k]) * 0.5);
        polys.clear();
        world.polygons(middle, length / pieces * 0.5, polys);
        camera_constraint::crosses(a, b, camera_constraint::PROBE_GROW, polys)
    })
}

/// The camera a shot draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Picture {
    pub shot: Shot,
    /// Degrees, as the car's views' stored angles.
    pub fov: f32,
    /// The depth of field's centre and width.
    pub dof: Option<(f32, f32)>,
}

/// The shot showing: `0x453C00`'s object.
#[derive(Clone, Debug)]
struct Rig {
    track: Track,
    key: Option<usize>,
    /// The car's axes as the key's cut began (`+0x90`).
    held: Matrix,
    lag: Ring,
    filters: [Filter; 3],
    picture: Option<Picture>,
}

#[derive(Clone, Copy, Debug)]
struct Candidate {
    track: Track,
    weight: f32,
    mirror: bool,
}

/// The shots' state beside the director's.
#[derive(Clone, Debug, Default)]
struct Set {
    rig: Option<Rig>,
    /// The time of the track showing, taken once a frame for its key and
    /// its camera alike.
    time: f32,
    /// The road of the track showing.
    span: [f32; 2],
    /// `+0x210`: the game's clock as the camera was asked for.
    asked_at: f64,
    /// `0x828649`.
    mirror: bool,
    /// `+0x84`.
    obstructed: bool,
    trail: Trail,
    jump: Jump,
    /// The car's velocity a frame ago and its acceleration (`+0x80`).
    velocity: Option<P>,
    acceleration: P,
    polys: Vec<CamPoly>,
    near: Near,
    candidates: Vec<Candidate>,
}

impl Set {
    /// `0x442B70`: where a track is now, 0 to 1; `None` past its ends.
    fn place(&self, library: &Library, track: Track, now: &Now) -> Option<f32> {
        let (group, inner) = library.track(track);
        let time = if group.mode == 1 {
            now.route.map_or(0.0, |route| {
                progress(self.span, route.coordinate, route.total)
            })
        } else if inner.length > 0.0 {
            ((now.clock - self.asked_at) as f32 / inner.length).max(0.0)
        } else {
            0.0
        };
        (0.0..=1.0).contains(&time).then_some(time)
    }

    /// The car's acceleration over the frame; none over the first after a
    /// snapshot is put back.
    fn accelerate(&mut self, now: &Now) {
        if now.dt > 0.0 {
            let last = self.velocity.unwrap_or(now.car.velocity);
            self.acceleration = std::array::from_fn(|k| (now.car.velocity[k] - last[k]) / now.dt);
            self.velocity = Some(now.car.velocity);
        }
    }
}

/// A replay's camera: the director and the shots it shows.
#[derive(Clone, Debug)]
pub struct Stage {
    director: Director<Track>,
    set: Set,
}

/// The shots as the director asks them, for one frame.
struct Asked<'a, 'b> {
    library: &'a Library,
    set: &'a mut Set,
    now: &'a Now<'b>,
    world: &'a mut dyn World,
}

impl Asked<'_, '_> {
    fn weight(&self, event: Event) -> f32 {
        let car = &self.now.car;
        weight(
            event,
            car,
            self.set.trail.curvature(),
            self.set.jump.weight(car),
        )
    }

    /// `0x448280`: the cheap part first (ours: the original asks the world
    /// first; the answer is the same).
    fn suits(&mut self, key: &Key, mirror: bool) -> bool {
        let car = &self.now.car;
        let Some(camera) = self.now.camera.as_ref() else {
            return false;
        };
        if !follows(key, mirror, car, camera) {
            return false;
        }
        let eye = point(
            &car.matrix,
            endpoint(key, false, false, mirror, &|_, _, _| 0.0),
        );
        !in_a_car(eye, self.now.cars)
            && !blocked(
                car.place(),
                eye,
                self.world,
                &mut self.set.near,
                &mut self.set.polys,
            )
    }

    /// Ours: the world is drawn under both ends of a road's key and halfway
    /// from them to the car.
    fn drawn(&mut self, key: &Key) -> bool {
        if key.eye_space != 1 {
            return true;
        }
        let place = self.now.car.place();
        [key.start_eye, key.end_eye].iter().all(|eye| {
            self.world.drawn([eye[0], eye[1]])
                && self
                    .world
                    .drawn([(eye[0] + place[0]) * 0.5, (eye[1] + place[1]) * 0.5])
        })
    }

    /// The road's camera; `Some(None)` when it has one but the car is past
    /// the road's ends, which leaves the frame without a shot (`0x44FE80`).
    fn road(&mut self, draw: &mut Draw) -> Option<Option<(Track, u8)>> {
        let route = self.now.route?;
        let (id, backward) = route.road?;
        let library = self.library;
        let group = library.road(id, backward)?;
        let at = progress(route.span, route.coordinate, route.total);
        let length = road_length(route.span, route.total);
        self.set.candidates.clear();
        for (index, track) in library.groups[group].tracks.iter().enumerate() {
            let Some(key) = usize::try_from(track.index_at(at))
                .ok()
                .and_then(|i| track.keys.get(i))
            else {
                continue;
            };
            if key.kind != 0
                && time_left(track, at, length, route.rate) >= HELD
                && self.drawn(key)
                && self.suits(key, self.set.mirror)
            {
                self.set.candidates.push(Candidate {
                    track: Track {
                        group,
                        track: index,
                    },
                    weight: 0.0,
                    mirror: false,
                });
            }
        }
        let count = self.set.candidates.len() as u32;
        if count == 0 {
            return None;
        }
        let picked = self.set.candidates[draw.bounded(count) as usize].track;
        if !(0.0..=1.0).contains(&at) {
            return Some(None);
        }
        self.set.span = route.span;
        let (_, track) = library.track(picked);
        Some(Some((
            picked,
            track.keys[track.index_at(at).max(0) as usize].kind,
        )))
    }

    /// The generic shot.
    fn generic(&mut self, draw: &mut Draw, recent: &[Option<Track>; 3]) -> Option<(Track, u8)> {
        let library = self.library;
        let mut total = 0.0f32;
        self.set.candidates.clear();
        for (group, inner) in library.groups.iter().enumerate() {
            let Some(event) = event_of(inner) else {
                continue;
            };
            let weight = self.weight(event);
            if !(weight > LEAST_WEIGHT) {
                continue;
            }
            total += weight;
            let mirror = mirrored(event, &self.now.car, self.set.trail.curvature());
            let first = self.set.candidates.len();
            for (index, track) in inner.tracks.iter().enumerate() {
                let Some(key) = track.keys.first().filter(|key| key.kind != 0) else {
                    continue;
                };
                let track = Track {
                    group,
                    track: index,
                };
                if weight >= CERTAIN_WEIGHT
                    || (!recent.contains(&Some(track)) && self.suits(key, mirror))
                {
                    self.set.candidates.push(Candidate {
                        track,
                        weight,
                        mirror,
                    });
                }
                self.set.mirror = false;
            }
            let count = (self.set.candidates.len() - first) as f32;
            for candidate in &mut self.set.candidates[first..] {
                candidate.weight /= count;
            }
        }
        if self.set.candidates.is_empty() {
            return None;
        }
        let mut left = draw.scaled(total);
        for candidate in &self.set.candidates {
            if left < f64::from(candidate.weight) {
                self.set.mirror = candidate.mirror;
                let (_, track) = library.track(candidate.track);
                return Some((candidate.track, track.keys[0].kind));
            }
            left -= f64::from(candidate.weight);
        }
        // Past every one that suits: none, the more of them the fewer suit.
        None
    }
}

impl Shots for Asked<'_, '_> {
    type Track = Track;

    /// `0x442DE0`.
    fn kind(&mut self, track: Track) -> Option<u8> {
        let time = self.set.place(self.library, track, self.now)?;
        let (_, inner) = self.library.track(track);
        let index = usize::try_from(inner.index_at(time)).ok()?;
        let key = inner.keys.get(index)?;
        // A key the track comes to is asked as one chosen (ours).
        let new = self
            .set
            .rig
            .as_ref()
            .is_none_or(|rig| rig.key != Some(index));
        if new && !self.drawn(key) {
            return Some(0);
        }
        Some(key.kind)
    }

    fn obstructed(&self) -> bool {
        self.set.obstructed
    }

    fn urgent(&mut self) -> bool {
        self.set.jump.weight(&self.now.car) > 0.0
    }

    fn choose(&mut self, draw: &mut Draw, recent: &[Option<Track>; 3]) -> Option<(Track, u8)> {
        match self.road(draw) {
            Some(road) => road,
            None => self.generic(draw, recent),
        }
    }
}

impl Stage {
    /// A replay opened at `now`, its draws' state `seed`.
    pub fn new(seed: u32, now: f64) -> Stage {
        Stage {
            director: Director::new(seed, now),
            set: Set {
                // No heap in the frames (ours).
                polys: Vec::with_capacity(128),
                near: Near {
                    polys: Vec::with_capacity(512),
                    taken: false,
                },
                candidates: Vec::with_capacity(64),
                ..Set::default()
            },
        }
    }

    /// A snapshot put back (`0x5FAF80`).
    pub fn reset(&mut self, now: f64) {
        self.director.reset(now);
        self.set.rig = None;
        self.set.obstructed = false;
        self.set.trail = Trail::default();
        self.set.jump = Jump::default();
        self.set.velocity = None;
        self.set.acceleration = [0.0; 3];
    }

    /// The camera button (`0x5FAFD0`).
    pub fn button(&mut self, index: usize, now: f64) {
        self.director.button(index, now);
        if self.director.shot().is_none() {
            self.set.rig = None;
        }
    }

    /// The shot showing.
    pub fn shot(&self) -> Option<Track> {
        self.director.shot()
    }

    /// Where the shot showing stands in the world, for the streaming.
    pub fn eye(&self) -> Option<P> {
        let picture = self.set.rig.as_ref()?.picture?;
        Some(picture.shot.eye)
    }

    /// One real frame's decision (`0x5FB050`), once the world has moved.
    pub fn frame(
        &mut self,
        tick: &Tick,
        library: &Library,
        now: &Now,
        world: &mut dyn World,
    ) -> Cut<Track> {
        if tick.paused {
            return Cut::None;
        }
        let place = now.car.place();
        self.set.near.taken = false;
        self.set.trail.push([place[0], place[1]]);
        self.set.accelerate(now);
        if tick.index == 0 {
            self.set.jump.step(&now.car, world);
        }
        let cut = self.director.step(
            tick,
            &mut Asked {
                library,
                set: &mut self.set,
                now,
                world,
            },
        );
        match cut {
            Cut::Shot(track) => {
                self.set.asked_at = now.clock;
                self.set.obstructed = false;
                self.set.rig = Some(Rig {
                    track,
                    key: None,
                    held: now.car.matrix,
                    lag: Ring::default(),
                    filters: std::array::from_fn(|_| Filter::new(false)),
                    picture: None,
                });
            }
            Cut::View(_) => self.set.rig = None,
            Cut::None => {}
        }
        if let Some(time) = self
            .director
            .shot()
            .and_then(|track| self.set.place(library, track, now))
        {
            self.set.time = time;
        }
        cut
    }

    /// The shot's camera this frame (`0x453F50`); none while the car's own
    /// views show. A held world holds it (`0x571250`).
    pub fn picture(
        &mut self,
        library: &Library,
        now: &Now,
        world: &mut dyn World,
    ) -> Option<Picture> {
        let set = &mut self.set;
        let rig = set.rig.as_mut()?;
        if now.dt <= 0.0 {
            if let Some(picture) = rig.picture {
                return Some(picture);
            }
        }
        let car = &now.car;
        let (group, track) = library.track(rig.track);
        let road = group.mode == 1;
        if road {
            set.mirror = false;
        }
        set.obstructed = false;
        let index = track.index_at(set.time).max(0) as usize;
        let key = &track.keys[index];
        if rig.key != Some(index) {
            let old = rig.key.map(|old| &track.keys[old]);
            if cut_state(old, Some(key), false, true).capture_orientation {
                rig.held = car.matrix;
            }
            rig.key = Some(index);
        }
        let mut frame = car.matrix;
        if key.ignore_orientation != 0 {
            frame[..12].copy_from_slice(&rig.held[..12]);
        }
        let ch = channels(
            track,
            index,
            share(track, index, set.time),
            set.mirror,
            &|_, _, _| 0.0,
        );
        let mut eye = space(ch.eye, key.eye_space, &frame, &IDENTITY);
        let mut look = space(ch.look, key.look_space, &frame, &IDENTITY);
        if key.car_space_lag != 0 {
            rig.lag.push(set.acceleration);
            for (filter, average) in rig.filters.iter_mut().zip(rig.lag.average) {
                filter.tick(average, now.dt);
            }
            let offset = lag_offset(rig.filters.each_ref().map(|filter| filter.position));
            for k in 0..3 {
                eye[k] -= offset[k];
                look[k] -= offset[k];
            }
        }
        let clock = (now.clock * 4000.0) as i64 as i32;
        let view = finish_at(&ch, eye, look, clock, 0).view();
        let mut shot = Shot {
            eye: view.eye,
            look_at: view.look,
            up: view.up,
        };
        let framed = |shot: Shot, eye: P, about: P| {
            if eye == shot.eye {
                return shot;
            }
            Shot {
                eye,
                look_at: camera_constraint::reframe(shot.eye, shot.look_at, shot.up, eye, about),
                up: shot.up,
            }
        };
        // Kept out of the world (`0x444530`): a generic shot about the car
        // and clear of it, a road's about its own look where the key asks.
        if !road || key.constrain_to_world != 0 {
            let about = if road { look } else { car.centre };
            let (middle, radius) = camera_constraint::query_sphere(shot.eye, about);
            set.polys.clear();
            world.polygons(middle, radius, &mut set.polys);
            let kept = camera_constraint::world(shot.eye, about, &set.polys);
            let mut eye = kept.eye;
            if !road {
                set.obstructed = kept.segment_hit;
                let reach = car.half_diagonal + camera_constraint::MODEL_MARGIN;
                eye = camera_constraint::clear_of_car(eye, about, reach);
            }
            shot = framed(shot, eye, about);
        }
        // Over every car it stands in (`0x44B040`, no class filter).
        let own = (now.dt > 0.0).then_some(Own {
            position: car.origin,
            velocity: car.velocity,
        });
        let lifted = camera_constraint::lift(shot.eye, now.cars, own, false, &mut |_| ());
        let picture = Picture {
            shot: framed(shot, lifted, car.origin),
            fov: view.fov_degrees(),
            dof: view.dof,
        };
        rig.picture = Some(picture);
        Some(picture)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nis_bundle::game_file;
    use crate::racer_look_back::Follow;

    const FRAME: f32 = 1.0 / 30.0;

    /// An open world, or one with a wall across the car's way to its left.
    #[derive(Default)]
    struct Open {
        jump: (f32, f32),
        walls: Vec<CamPoly>,
        undrawn: bool,
        asked: usize,
    }

    impl World for Open {
        fn polygons(&mut self, _: P, _: f32, out: &mut Vec<CamPoly>) {
            self.asked += 1;
            out.extend_from_slice(&self.walls);
        }
        fn jump(&mut self) -> (f32, f32) {
            self.jump
        }
        fn drawn(&mut self, _: [f32; 2]) -> bool {
            !self.undrawn
        }
    }

    fn car_at(place: P, heading: f32, speed: f32) -> Car {
        let (sin, cos) = heading.sin_cos();
        let mut matrix = IDENTITY;
        matrix[..3].copy_from_slice(&[cos, sin, 0.0]);
        matrix[4..7].copy_from_slice(&[-sin, cos, 0.0]);
        matrix[12..15].copy_from_slice(&place);
        Car {
            matrix,
            origin: [place[0], place[1], place[2] - 0.4],
            centre: [place[0], place[1], place[2] + 0.2],
            half_diagonal: 2.4,
            velocity: [cos * speed, sin * speed, 0.0],
            speed,
            forward_speed: speed,
            slip_angle: 0.0,
            boost: None,
            top_speed: 70.0,
            rpm: 5000.0,
            wheel_slips: [0.0; 4],
            supported: true,
        }
    }

    /// A drive: the car along a circle or a line, the camera the chase
    /// view's when no shot shows.
    struct Drive {
        stage: Stage,
        library: Library,
        follow: Follow,
        world: Open,
        now: f64,
        heading: f32,
        place: P,
        speed: f32,
        /// Radians a second, left positive.
        turn: f32,
        paused: bool,
        index: usize,
        route: Option<OnRoute>,
        /// The car's pace along the route when its coordinate is set apart.
        rate: f32,
        change: fn(&mut Car),
    }

    impl Drive {
        fn new(library: Library) -> Drive {
            Drive {
                stage: Stage::new(12_345, 0.0),
                library,
                follow: Follow::default(),
                world: Open::default(),
                now: 0.0,
                heading: 0.0,
                place: [0.0, 0.0, 1.0],
                speed: 40.0,
                turn: 0.0,
                paused: false,
                index: 0,
                route: None,
                rate: 0.0,
                change: |_| (),
            }
        }

        fn step(&mut self) -> (Cut<Track>, Option<Picture>, Car) {
            let dt = if self.paused { 0.0 } else { FRAME };
            self.now += f64::from(FRAME);
            self.heading += self.turn * dt;
            let (sin, cos) = self.heading.sin_cos();
            self.place[0] += cos * self.speed * dt;
            self.place[1] += sin * self.speed * dt;
            if let Some(route) = self.route.as_mut() {
                route.coordinate += route.rate * dt;
            }
            let mut car = car_at(self.place, self.heading, self.speed);
            (self.change)(&mut car);
            let route = self.route.map(|route| OnRoute {
                rate: route.rate + self.rate,
                ..route
            });
            let now = Now {
                car,
                route,
                camera: self.follow.moving(),
                clock: self.now,
                dt,
                cars: &[],
            };
            let tick = Tick {
                now: self.now,
                paused: self.paused,
                index: self.index,
                pov: Some(1),
                racer: false,
                speed: self.speed,
            };
            let cut = self
                .stage
                .frame(&tick, &self.library, &now, &mut self.world);
            let picture = self.stage.picture(&self.library, &now, &mut self.world);
            let shot = picture.map_or_else(
                || Shot {
                    eye: point(&car.matrix, [-6.0, 0.0, 1.6]),
                    look_at: point(&car.matrix, [2.0, 0.0, 0.8]),
                    up: [0.0, 0.0, 1.0],
                },
                |picture| picture.shot,
            );
            let fov = picture.map_or(71.52, |picture| picture.fov);
            self.follow.observe(shot, fov, dt);
            (cut, picture, car)
        }
    }

    fn library(region: &str) -> Option<Library> {
        let common = game_file(COMMON_FILE)?;
        Some(Library::read(&common, Some(&game_file(region)?)).unwrap())
    }

    #[test]
    fn the_events_are_their_names_hashes() {
        let names = ["NOS", "Jump", "Speed", "Corner", "Burnout", "PowerSlide"];
        for ((event, hash), name) in EVENTS.into_iter().zip(names) {
            assert_eq!(crate::career::bstring_hash(name), hash, "{event:?}");
        }
    }

    #[test]
    fn the_libraries_are_the_files() {
        for (region, roads) in [
            ("TRACKS/L4RA.BUN", 35),
            ("TRACKS/L4RD.BUN", 9),
            ("TRACKS/L4RG.BUN", 2),
        ] {
            let Some(library) = library(region) else {
                return;
            };
            assert_eq!(library.counts(), (6, 60, roads), "{region}");
            // Every generic group an event's, its first keys a camera's in
            // the car's space: what the choice and the test take.
            for group in library.groups.iter().filter(|group| group.mode == 2) {
                assert!(event_of(group).is_some(), "{:x}", group.hash);
                for track in &group.tracks {
                    let key = &track.keys[0];
                    assert_eq!((key.kind, key.eye_space), (18, 0), "{}", track.name);
                    assert!(track.length >= 2.0, "{}", track.name);
                    let reach = key.start_eye.iter().map(|x| x * x).sum::<f32>().sqrt();
                    assert!(reach < NEAR, "{} {reach}", track.name);
                }
            }
        }
    }

    /// The read says its end once, whether it got the files or not, and is
    /// not started again.
    #[test]
    fn the_cameras_are_read_once() {
        let ends = |cameras: &mut Cameras| {
            let mut lines = Vec::new();
            for _ in 0..200 {
                lines.extend(cameras.poll());
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            lines
        };
        let mut none = Cameras::default();
        assert_eq!(none.poll(), None);
        none.ask("no such folder", "no such file");
        let lines = ends(&mut none);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with("no cameras"));
        none.ask("no such folder", "no such file");
        assert!(ends(&mut none).is_empty());
        let (Some(common), Some(region)) = (game_file(COMMON_FILE), game_file("TRACKS/L4RA.BUN"))
        else {
            return;
        };
        let mut some = Cameras::default();
        some.ask(common.strip_suffix(COMMON_FILE).unwrap(), &region);
        let line = std::iter::repeat_with(|| {
            std::thread::sleep(std::time::Duration::from_millis(5));
            some.poll()
        })
        .take(2000)
        .flatten()
        .next();
        assert_eq!(
            line.as_deref(),
            Some("cameras: 6 events, 60 shots, 35 roads")
        );
        assert_eq!(some.library().counts(), (6, 60, 35));
        assert!(ends(&mut some).is_empty());
    }

    #[test]
    fn a_roads_progress_wraps_with_the_race() {
        // A road over the race's start: 900 to 100 of 1000.
        let span = [900.0, 100.0];
        assert_eq!(road_length(span, 1000.0), 200.0);
        for (coordinate, expected) in [
            (900.0, 0.0),
            (950.0, 0.25),
            (0.0, 0.5),
            (50.0, 0.75),
            (100.0, 1.0),
            (150.0, 1.25),
            (850.0, -0.25),
        ] {
            let at = progress(span, coordinate, 1000.0);
            assert!((at - expected).abs() < 1.0e-5, "{coordinate}: {at}");
        }
        assert_eq!(progress([5.0, 5.0], 5.0, 1000.0), 0.0);
    }

    #[test]
    fn a_corners_curvature_is_its_circles() {
        for (radius, turn) in [(50.0f32, 1.0f32), (200.0, -1.0)] {
            let mut trail = Trail::default();
            for metre in 0..100 {
                let angle = metre as f32 / radius;
                trail.push([radius * angle.sin(), turn * radius * (1.0 - angle.cos())]);
                if metre < 8 {
                    assert_eq!(trail.curvature(), 0.0);
                }
            }
            let expected = turn / radius;
            assert!(
                (trail.curvature() - expected).abs() < 1.0e-3 / radius.sqrt(),
                "{} for {expected}",
                trail.curvature()
            );
        }
        let mut straight = Trail::default();
        for metre in 0..60 {
            straight.push([metre as f32, 3.0]);
        }
        assert_eq!(straight.curvature(), 0.0);
    }

    #[test]
    fn the_weights_are_the_events() {
        let still = car_at([0.0; 3], 0.0, 0.0);
        let fast = car_at([0.0; 3], 0.0, 70.0);
        assert_eq!(weight(Event::Speed, &fast, 0.0, 0.0), 1.0);
        assert_eq!(weight(Event::Speed, &still, 0.0, 0.0), 0.0);
        assert_eq!(weight(Event::Nos, &fast, 0.0, 0.0), 0.0);
        let boost = Car {
            boost: Some(0.4),
            ..fast
        };
        assert!((weight(Event::Nos, &boost, 0.0, 0.0) - 0.6).abs() < 1.0e-6);
        // A corner of 100 m; none under 5 m/s.
        assert!((weight(Event::Corner, &fast, -0.01, 0.0) - 0.2).abs() < 1.0e-6);
        assert_eq!(weight(Event::Corner, &still, -0.01, 0.0), 0.0);
        // On the spot at 5000 rpm: certain, its tires turning or not.
        assert_eq!(weight(Event::Burnout, &still, 0.0, 0.0), 11.0);
        let spun = Car {
            wheel_slips: [0.0, 0.0, 8.0, 8.0],
            forward_speed: 8.0,
            ..still
        };
        assert!((weight(Event::Burnout, &spun, 0.0, 0.0) - 0.6).abs() < 1.0e-6);
        assert_eq!(weight(Event::Burnout, &fast, 0.0, 0.0), 0.0);
        let sliding = |slip_angle| Car { slip_angle, ..fast };
        assert_eq!(weight(Event::PowerSlide, &sliding(0.08), 0.0, 0.0), 0.0);
        let slide = weight(Event::PowerSlide, &sliding(-0.5), 0.0, 0.0);
        assert!((slide - (0.5 - 0.087_266_46) * 1.432_394_5 - 0.1).abs() < 1.0e-5);
        assert_eq!(weight(Event::Jump, &fast, 0.0, 5.0), 5.0);
        // Right corners and slides turn the shot over.
        assert!(mirrored(Event::Corner, &fast, -0.01));
        assert!(!mirrored(Event::Corner, &fast, 0.01));
        assert!(mirrored(Event::PowerSlide, &sliding(-0.5), 0.0));
        assert!(!mirrored(Event::Speed, &sliding(-0.5), -0.01));
    }

    #[test]
    fn a_jump_or_a_roll_weighs_five() {
        let mut jump = Jump::default();
        let car = car_at([0.0; 3], 0.0, 40.0);
        let mut world = Open {
            jump: (1.5, 2.0),
            ..Open::default()
        };
        jump.step(&car, &mut world);
        assert_eq!(jump.weight(&car), 5.0);
        // Held until the eighth frame after (ours).
        world.jump = (0.5, 2.0);
        for _ in 0..7 {
            jump.step(&car, &mut world);
            assert_eq!(jump.weight(&car), 5.0);
        }
        jump.step(&car, &mut world);
        assert_eq!(jump.weight(&car), 0.0);
        let mut rolled = car;
        rolled.matrix[10] = -0.5;
        assert_eq!(jump.weight(&rolled), 5.0);
    }

    /// Two minutes at 145 km/h: shots cut by themselves, each held a second
    /// and a half, none of the last three again, the camera beside the car.
    #[test]
    fn a_fast_car_is_filmed() {
        let Some(library) = library("TRACKS/L4RA.BUN") else {
            return;
        };
        let mut drive = Drive::new(library);
        let mut cuts: Vec<(f64, Track)> = Vec::new();
        let mut shown = 0;
        for _ in 0..30 * 120 {
            let (cut, picture, car) = drive.step();
            if let Cut::Shot(track) = cut {
                if let Some(&(at, _)) = cuts.last() {
                    assert!(drive.now - at >= HELD, "{} s", drive.now - at);
                }
                let recent = cuts.iter().rev().take(3).any(|(_, old)| *old == track);
                assert!(!recent, "{} again", drive.library.name(track));
                assert!(drive.library.name(track).starts_with("Speed"));
                cuts.push((drive.now, track));
            }
            if let Some(picture) = picture {
                shown += 1;
                let from = sub(picture.shot.eye, car.centre);
                let distance = dot(from, from).sqrt();
                // Clear of the car, and with it: no key stands further off.
                assert!((3.39..60.0).contains(&distance), "{distance} m");
                assert!((10.0..150.0).contains(&picture.fov), "{}", picture.fov);
                assert!(picture.shot.eye.iter().all(|x| x.is_finite()));
            }
        }
        assert!(cuts.len() > 20, "{} shots", cuts.len());
        assert!(shown > 30 * 60, "{shown} frames of shots");
    }

    /// A slide and a corner bring their own shots, turned over to the right.
    #[test]
    fn a_right_corner_mirrors_its_shot() {
        for (turn, mirror) in [(0.8, false), (-0.8, true)] {
            let Some(library) = library("TRACKS/L4RA.BUN") else {
                return;
            };
            let mut drive = Drive::new(library);
            drive.turn = turn;
            drive.speed = 20.0;
            let mut corners = 0;
            for _ in 0..30 * 90 {
                let (cut, ..) = drive.step();
                if let Cut::Shot(track) = cut {
                    if drive.library.name(track).starts_with("Corner") {
                        corners += 1;
                        assert_eq!(drive.stage.set.mirror, mirror);
                    }
                }
            }
            assert!(corners > 3, "{corners} corner shots at {turn}");
        }
    }

    #[test]
    fn a_burnout_on_the_spot_is_certain() {
        let Some(library) = library("TRACKS/L4RA.BUN") else {
            return;
        };
        let mut drive = Drive::new(library);
        drive.speed = 0.0;
        let (cut, picture, _) = drive.step();
        let Cut::Shot(track) = cut else {
            panic!("{cut:?}");
        };
        assert!(drive.library.name(track).starts_with("Burnout"));
        assert!(picture.is_some());
    }

    /// The pause holds the picture; the button's views take over; a snapshot
    /// put back is filmed again at once.
    #[test]
    fn a_shot_holds_leaves_and_starts_again() {
        let Some(library) = library("TRACKS/L4RA.BUN") else {
            return;
        };
        let mut drive = Drive::new(library);
        let mut last = None;
        for _ in 0..300 {
            last = drive.step().1;
            if last.is_some() {
                break;
            }
        }
        let shot = drive.stage.shot().expect("a shot");
        drive.paused = true;
        for _ in 0..600 {
            let (cut, picture, _) = drive.step();
            assert_eq!(cut, Cut::None);
            assert_eq!(picture, last);
        }
        assert_eq!(drive.stage.shot(), Some(shot));
        drive.paused = false;
        drive.index = 1;
        drive.stage.button(1, drive.now);
        for _ in 0..300 {
            assert_eq!(drive.step().1, None);
        }
        drive.index = 0;
        drive.stage.button(0, drive.now);
        drive.stage.reset(drive.now);
        assert_eq!(drive.stage.shot(), None);
        let filmed = (0..60).any(|_| drive.step().1.is_some());
        assert!(filmed);
    }

    /// A wall beside the car: no shot starts behind it, and one it comes
    /// between is pulled in and cut from.
    #[test]
    fn a_wall_ends_a_shot() {
        let Some(library) = library("TRACKS/L4RA.BUN") else {
            return;
        };
        let mut drive = Drive::new(library);
        for _ in 0..300 {
            if drive.step().1.is_some() {
                break;
            }
        }
        let shot = drive.stage.shot().expect("a shot");
        for _ in 0..50 {
            drive.step();
        }
        // Walls round the car, two metres off it.
        let ring = |place: P| -> Vec<CamPoly> {
            (0..4)
                .map(|side| {
                    let angle = side as f32 * std::f32::consts::FRAC_PI_2;
                    CamPoly::door(
                        [
                            place[0] + 2.9 * angle.cos(),
                            place[1] + 2.9 * angle.sin(),
                            place[2] - 1.0,
                        ],
                        angle,
                    )
                })
                .collect()
        };
        let mut left = false;
        for _ in 0..90 {
            drive.world.walls = ring([
                drive.place[0] + drive.speed * FRAME,
                drive.place[1],
                drive.place[2],
            ]);
            drive.step();
            left |= drive.stage.shot() != Some(shot);
        }
        assert!(left, "{} still shows", drive.library.name(shot));
    }

    #[test]
    fn a_car_in_the_way_is_seen() {
        let other = OtherCar {
            eligible: true,
            class: camera_constraint::TRAFFIC_CLASS,
            position: [10.0, 0.0, 0.0],
            velocity: [0.0; 3],
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            low: [-2.2, -0.9, 0.0],
            high: [2.2, 0.9, 1.4],
            centre: [0.0, 0.0, 0.7],
        };
        assert!(in_a_car([10.5, 1.2, 1.0], &[other]));
        assert!(!in_a_car([10.5, 1.6, 1.0], &[other]));
        // Past the square root of 5.5 m the box is not asked.
        assert!(!in_a_car([12.4, 0.0, 1.0], &[other]));
        let own = OtherCar {
            eligible: false,
            ..other
        };
        assert!(!in_a_car([10.5, 0.0, 1.0], &[own]));
    }

    /// A road's camera: chosen on its road, on the car's place along it,
    /// left at the road's end, and not offered where the world is not drawn
    /// (ours).
    #[test]
    fn a_road_has_its_own_camera() {
        let Some(library) = library("TRACKS/L4RA.BUN") else {
            return;
        };
        // A road whose first key is one in the car's own space.
        let mut filmed = 0;
        for group in library.groups.iter().filter(|group| group.mode == 1) {
            let mut drive = Drive::new(library.clone());
            let id = (group.hash & 0xFFFF) as u16;
            let backward = group.hash >> 16 != 0;
            drive.route = Some(OnRoute {
                road: Some((id, backward)),
                span: [1000.0, 1400.0],
                coordinate: 1001.0,
                total: 5000.0,
                rate: 40.0,
            });
            let mut road = 0;
            for _ in 0..30 * 12 {
                let (_, picture, _) = drive.step();
                let coordinate = drive.route.unwrap().coordinate;
                if let Some(track) = drive.stage.shot() {
                    if drive.library.is_road(track) {
                        road += 1;
                        assert_eq!(drive.library.track(track).0.hash, group.hash);
                        assert!(picture.is_some());
                        assert!(coordinate <= 1400.0 + 40.0 * FRAME, "{coordinate}");
                        assert!((0.0..=1.0).contains(&drive.stage.set.time));
                        assert!(!drive.stage.set.mirror);
                    }
                }
            }
            filmed += usize::from(road > 0);
        }
        assert!(filmed > 0, "no road filmed");
        eprintln!("{filmed} roads filmed from a straight drive");
    }

    /// The camera left on a road: to the first key that does not go on.
    #[test]
    fn the_time_left_ends_at_a_cut() {
        let Some(library) = library("TRACKS/L4RA.BUN") else {
            return;
        };
        for track in library
            .groups
            .iter()
            .filter(|group| group.mode == 1)
            .flat_map(|group| &group.tracks)
        {
            let whole = time_left(track, 0.0, 400.0, 40.0);
            assert!((0.0..=10.0).contains(&whole), "{whole}");
            assert_eq!(time_left(track, 0.0, 400.0, 0.0), 1000.0);
            // Backwards from the start nothing is left.
            assert_eq!(time_left(track, 0.0, 400.0, -40.0), 0.0);
        }
    }

    /// An eye standing in the world with no record under it is passed over.
    #[test]
    fn an_undrawn_place_has_no_road_camera() {
        let Some(library) = library("TRACKS/L4RA.BUN") else {
            return;
        };
        for group in library.groups.iter().filter(|group| group.mode == 1) {
            let mut drive = Drive::new(library.clone());
            drive.world.undrawn = true;
            drive.route = Some(OnRoute {
                road: Some(((group.hash & 0xFFFF) as u16, group.hash >> 16 != 0)),
                span: [1000.0, 1400.0],
                coordinate: 1001.0,
                total: 5000.0,
                rate: 40.0,
            });
            for _ in 0..200 {
                drive.step();
                if let Some(track) = drive.stage.shot() {
                    let (group, inner) = drive.library.track(track);
                    if group.mode == 1 {
                        let key = &inner.keys[inner.index_at(drive.stage.set.time).max(0) as usize];
                        assert_ne!(key.eye_space, 1);
                    }
                }
            }
        }
    }

    /// Every Bayview race driven round at 145 km/h on its own route: what
    /// the replay shows, and how far its roads' cameras stand from the car.
    /// `--nocapture` prints the count.
    #[test]
    fn the_races_are_filmed() {
        use crate::race_route::{Paths, Place, RaceRoute};
        let Some(library) = library("TRACKS/L4RA.BUN") else {
            return;
        };
        let mut frames = [0usize; 4];
        let mut shots = [0usize; 3];
        let (mut far, mut roads, mut races) = (0.0f64, std::collections::BTreeSet::new(), 0);
        for id in 4001..4100u16 {
            let read = |name: String| {
                game_file(&format!("TRACKS/ROUTESL4RA/{name}"))
                    .and_then(|path| std::fs::read(path).ok())
            };
            let (Some(paths), Some(routes)) = (
                read(format!("Paths{id}.bin")),
                read(format!("Routes{id}F.bin")),
            ) else {
                continue;
            };
            let Some(route) =
                Paths::parse(&paths).and_then(|paths| RaceRoute::build(paths, id, &[]))
            else {
                continue;
            };
            let network = crate::ai_route::parse_route_file(&routes).unwrap().network;
            races += 1;
            // The road driven the car's way whose line is nearest: what the
            // tracker's node is on, near enough.
            let nearest = |at: [f32; 2], way: [f32; 2]| {
                let mut best = (f32::MAX, (0, [0.0; 2], false));
                for (id, segment) in &network {
                    let (span, backward) = crate::ai_route::camera_road(segment);
                    let sign = if backward { -1.0 } else { 1.0 };
                    for pair in segment.nodes.windows(2) {
                        let (a, b) = (pair[0].xy, pair[1].xy);
                        let along = [b[0] - a[0], b[1] - a[1]];
                        if (along[0] * way[0] + along[1] * way[1]) * sign <= 0.0 {
                            continue;
                        }
                        let from = [at[0] - a[0], at[1] - a[1]];
                        let share = ((from[0] * along[0] + from[1] * along[1])
                            / (along[0] * along[0] + along[1] * along[1]))
                            .clamp(0.0, 1.0);
                        let off = (from[0] - along[0] * share).hypot(from[1] - along[1] * share);
                        if off < best.0 {
                            best = (off, (*id, span, backward));
                        }
                    }
                }
                best.1
            };
            let line: Vec<[f32; 2]> = route.lines().into_iter().flatten().collect();
            let mut drive = Drive::new(library.clone());
            let mut place = Place::default();
            let mut along = 0.0f32;
            for pair in line.windows(2) {
                let step = [pair[1][0] - pair[0][0], pair[1][1] - pair[0][1]];
                let length = step[0].hypot(step[1]);
                while along < length {
                    let share = along / length;
                    along += drive.speed * FRAME;
                    // Its place before the drive's own step moves it on.
                    let at = [pair[0][0] + step[0] * share, pair[0][1] + step[1] * share];
                    drive.heading = step[1].atan2(step[0]);
                    let (sin, cos) = drive.heading.sin_cos();
                    drive.place = [
                        at[0] - cos * drive.speed * FRAME,
                        at[1] - sin * drive.speed * FRAME,
                        1.0,
                    ];
                    route.project(&mut place, at);
                    let (road, span, backward) = nearest(at, [cos, sin]);
                    drive.route = Some(OnRoute {
                        road: Some((road as u16, backward)),
                        span,
                        coordinate: place.coordinate,
                        total: route.total,
                        rate: 0.0,
                    });
                    drive.rate = drive.speed;
                    let (cut, picture, car) = drive.step();
                    let class = |track: Track, time: f32| -> usize {
                        let (group, inner) = drive.library.track(track);
                        let key = &inner.keys[inner.index_at(time).max(0) as usize];
                        match (group.mode, key.eye_space) {
                            (1, 1) => 2,
                            (1, _) => 1,
                            _ => 0,
                        }
                    };
                    let kind = drive
                        .stage
                        .shot()
                        .map(|track| class(track, drive.stage.set.time));
                    frames[kind.map_or(3, |kind| kind)] += 1;
                    if let (Cut::Shot(track), Some(kind)) = (cut, kind) {
                        shots[kind] += 1;
                        if kind > 0 {
                            roads.insert(drive.library.name(track));
                        }
                    }
                    if let (Some(picture), Some(2)) = (picture, kind) {
                        let from = sub(picture.shot.eye, car.centre);
                        far = far.max(from[0].hypot(from[1]));
                    }
                }
                along -= length;
            }
        }
        if races == 0 {
            return;
        }
        eprintln!(
            "{races} races: shots {} generic, {} roads' beside the car, {} standing in the \
             world (at most {far:.0} m off); frames {frames:?}; {roads:?}",
            shots[0], shots[1], shots[2]
        );
        assert!(shots[0] > 100 && shots[1] + shots[2] > 0);
        // Within the distance the port keeps the world drawn about the car
        // (`residency_policy::PHYSICS_KEEP_M`).
        assert!(far < 120.0, "{far}");
    }
}
