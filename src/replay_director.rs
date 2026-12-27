//! The instant replay's director: the camera that cuts by itself (item 175;
//! `0x5FB050`, which the player's update `0x6005F0` runs each real frame of
//! the replay, flow state 5).
//!
//! **What it does.** While the camera button's index (`+0x21C`) is 0 the
//! replay is the director's: it asks for an authored shot (`0x44FE80`,
//! [`Shots::choose`]; the camera request `0x12`), holds one at least
//! [`HELD`] seconds and keeps it until its track runs out, a stretch of it
//! holds no camera, a wall stands between it and the car, or the car jumps
//! or rolls over; then it asks for the next. With no shot to show it goes
//! to one of the car's five views at random (`0x7A5530`, equal weights),
//! and from there to another with a chance of [`SWAP_CHANCE`] a frame once
//! the view has stood [`SWAP_AFTER`] seconds and the car does
//! [`SWAP_SPEED`]. The other five indices are one of the car's views each,
//! held (`0x5FAFD0`, `replay::next_camera`).
//!
//! **Held still.** Nothing is chosen while the replay is paused (the
//! transport's `+0x14`), nor (ours: the original's world waits for its
//! streamer instead) while a seek waits for its ground. Slow motion does
//! not hold it: its clock (`0x8651AC`) is the real one. A snapshot put back
//! starts it anew ([`Director::reset`], `0x5FAF80`): the first shot is due
//! at once. Leaving gives the race its own camera back (`0x5FFDD0`), and
//! the mid-race replay the race.
//!
//! **Its random draws** are the original's generator on a state of its own
//! (ours: the original's one state, `0x7EA624`, is the simulation's too,
//! and the replay here is the race simulated again).
//!
//! Left out: the draw before a choice, whose bound (`0x7A5548`) is 0, so
//! never refuses; the two-player and online arms; the byte `+0x24A`, with
//! which the free-roam flow runs the same director outside the replay.

use crate::native_math;
use crate::replay::CAMERA_POVS;

/// `0x802148`: the shortest a shot stands, seconds, and the shortest a
/// car's view does before the next choice.
pub const HELD: f64 = 1.5;
/// `0x7A5554`: how long a car's view stands before another may take over.
pub const SWAP_AFTER: f64 = 4.0;
/// `0x7A5550`: the chance of it, a frame.
pub const SWAP_CHANCE: f64 = 0.300_000_011_920_928_96;
/// `0x7A554C`: the speed it wants, metres a second.
pub const SWAP_SPEED: f32 = 10.0;
/// `0x7A5530`: the camera table's weights, the director's own index first.
pub const WEIGHTS: [f32; 6] = [0.0, 1.0, 1.0, 1.0, 1.0, 1.0];

/// What the director asks of the authored shots (`replay_shots`), by a
/// track of theirs.
pub trait Shots {
    type Track: Copy + PartialEq;
    /// `0x442DE0`: the kind of the key `track` shows now, 0 a stretch
    /// without a camera; `None` when its time is outside 0 to 1.
    fn kind(&mut self, track: Self::Track) -> Option<u8>;
    /// The camera's `+0x84`: a wall stood between the shot and the car the
    /// last frame.
    fn obstructed(&self) -> bool;
    /// The car is about to jump (`0x441B40` over 0) or stands on its roof
    /// (its up axis under the horizon).
    fn urgent(&mut self) -> bool;
    /// `0x44FE80`: a track for the car as it drives now, none of the
    /// `recent` ones, and its key's kind.
    fn choose(
        &mut self,
        draw: &mut Draw,
        recent: &[Option<Self::Track>; 3],
    ) -> Option<(Self::Track, u8)>;
}

/// No authored shots: the director goes through the car's views alone.
pub struct ViewsOnly;

impl Shots for ViewsOnly {
    type Track = ();
    fn kind(&mut self, _: ()) -> Option<u8> {
        None
    }
    fn obstructed(&self) -> bool {
        false
    }
    fn urgent(&mut self) -> bool {
        false
    }
    fn choose(&mut self, _: &mut Draw, _: &[Option<()>; 3]) -> Option<((), u8)> {
        None
    }
}

/// The original's generator (`0x43C1C0`, `0x43C1F0`) on its own state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Draw(pub u32);

impl Draw {
    /// `0x43C1F0(scale)`.
    pub fn scaled(&mut self, scale: f32) -> f64 {
        let (seed, value) = native_math::scaled(self.0, f64::from(scale));
        self.0 = seed;
        value
    }

    /// `0x43C1C0(count)`.
    pub fn bounded(&mut self, count: u32) -> u32 {
        let (seed, value) = native_math::bounded(self.0, count);
        self.0 = seed;
        value
    }
}

/// One real frame, as the director reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tick {
    /// The real clock, seconds.
    pub now: f64,
    /// The replay paused, or a seek pending.
    pub paused: bool,
    /// The camera button's index (`+0x21C`).
    pub index: usize,
    /// The car's view as it stands (`0x5F1FD0`'s POV); `None` for the
    /// port's own free camera.
    pub pov: Option<u16>,
    /// The racer's camera (mover `0x13`) shows.
    pub racer: bool,
    /// The car's speed (`+0x430`).
    pub speed: f32,
}

/// What a frame changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cut<T> {
    /// The camera goes on.
    None,
    /// The authored shot `track` starts (the request `0x12`).
    Shot(T),
    /// The car's view of this POV.
    View(u16),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Director<T> {
    draw: Draw,
    /// `+0x218`: the button's index a frame ago.
    before: usize,
    /// `+0x220`.
    track: Option<T>,
    /// The mover is an authored shot (`0x12`).
    showing: bool,
    /// `+0x224`: no shot since the replay started or was put back.
    fresh: bool,
    /// `+0x214`: when the camera was last asked for.
    stamp: f64,
    /// `0x828774`, `0x828770`: the last three shots.
    recent: [Option<T>; 3],
    next: usize,
}

impl<T: Copy + PartialEq> Director<T> {
    /// A replay opened at `now`; `seed` its draws' state.
    pub fn new(seed: u32, now: f64) -> Self {
        Director {
            draw: Draw(seed),
            before: 0,
            track: None,
            showing: false,
            fresh: true,
            stamp: now,
            recent: [None; 3],
            next: 0,
        }
    }

    /// `0x5FAF80`, run as a snapshot is put back (`0x57C1D0`, which clears
    /// the last three): the car's view, a shot due.
    pub fn reset(&mut self, now: f64) {
        self.track = None;
        self.showing = false;
        self.fresh = true;
        self.stamp = now;
        self.recent = [None; 3];
        self.next = 0;
    }

    /// `0x5FAFD0`: the camera button turned the index to `index`. A car's
    /// view takes over from a shot at once; back at 0 the camera stands
    /// until the director's own frame.
    pub fn button(&mut self, index: usize, now: f64) {
        if index != 0 && self.showing {
            self.showing = false;
            self.stamp = now;
        }
    }

    /// The authored shot showing.
    pub fn shot(&self) -> Option<T> {
        self.track.filter(|_| self.showing)
    }

    /// One real frame of the replay (`0x5FB050`).
    pub fn step<S: Shots<Track = T>>(&mut self, tick: &Tick, shots: &mut S) -> Cut<T> {
        if tick.paused {
            return Cut::None;
        }
        let cut = self.direct(tick, shots);
        self.before = tick.index;
        cut
    }

    fn direct<S: Shots<Track = T>>(&mut self, tick: &Tick, shots: &mut S) -> Cut<T> {
        let elapsed = tick.now - self.stamp;
        // The racer's camera gives way to a shot (ours: on the original it
        // asks for itself again each frame, and the shot under it starts
        // again each frame).
        let own_view = !self.showing && !tick.racer;
        if own_view && elapsed > HELD && elapsed < SWAP_AFTER {
            return Cut::None;
        }
        let before = self.track;
        let mut kind = None;
        let mut choose = false;
        if tick.index == 0 {
            let free = self.fresh || elapsed >= HELD;
            choose = free;
            if let Some(track) = self.track {
                kind = shots.kind(track);
                choose = kind.unwrap_or(0) == 0
                    || (free && ((self.showing && shots.obstructed()) || shots.urgent()));
            }
        }
        if choose {
            kind = shots
                .choose(&mut self.draw, &self.recent)
                .map(|(track, kind)| {
                    self.track = Some(track);
                    kind
                });
        }
        if let Some(track) = self.track.filter(|_| kind.unwrap_or(0) > 1) {
            if self.showing && self.track == before {
                return Cut::None;
            }
            self.recent[self.next] = Some(track);
            self.next = (self.next + 1) % self.recent.len();
            self.showing = true;
            self.stamp = tick.now;
            self.fresh = false;
            return Cut::Shot(track);
        }
        self.track = None;
        let mut other_than = None;
        if self.showing {
            // The shot over and none after it: the car's view, any of them.
            self.showing = false;
        } else {
            if tick.racer || tick.index != 0 {
                return Cut::None;
            }
            if self.before != 0 {
                // The button came round to the director: another view.
                other_than = tick.pov;
            } else if !(tick.speed >= SWAP_SPEED
                && elapsed > SWAP_AFTER
                && self.draw.scaled(1.0) < SWAP_CHANCE)
            {
                return Cut::None;
            }
        }
        self.stamp = tick.now;
        Cut::View(self.view(other_than))
    }

    /// `0x5FB496`: a view by weight, not `other_than`.
    fn view(&mut self, other_than: Option<u16>) -> u16 {
        let drawn = self.draw.scaled(WEIGHTS.iter().sum()) as f32;
        let mut reached = WEIGHTS[0];
        let mut view = 0;
        for (pov, weight) in CAMERA_POVS.iter().zip(WEIGHTS).skip(1) {
            reached += weight;
            view = pov.unwrap_or(0);
            if Some(view) != other_than && drawn <= reached {
                break;
            }
        }
        view
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f64 = 1.0 / 30.0;

    fn tick(now: f64) -> Tick {
        Tick {
            now,
            paused: false,
            index: 0,
            pov: Some(5),
            racer: false,
            speed: 40.0,
        }
    }

    /// Shots as a script: each track's end on the clock, the ones to offer.
    #[derive(Default)]
    struct Script {
        now: f64,
        /// The track, when it runs out, and its kind.
        tracks: Vec<(u32, f64, u8)>,
        offered: Vec<u32>,
        asked: usize,
        obstructed: bool,
        urgent: bool,
    }

    impl Shots for Script {
        type Track = u32;
        fn kind(&mut self, track: u32) -> Option<u8> {
            self.tracks
                .iter()
                .find(|(id, end, _)| *id == track && self.now <= *end)
                .map(|(_, _, kind)| *kind)
        }
        fn obstructed(&self) -> bool {
            self.obstructed
        }
        fn urgent(&mut self) -> bool {
            self.urgent
        }
        fn choose(&mut self, _: &mut Draw, recent: &[Option<u32>; 3]) -> Option<(u32, u8)> {
            self.asked += 1;
            let track = *self
                .offered
                .iter()
                .find(|track| !recent.contains(&Some(**track)))?;
            Some((track, 18))
        }
    }

    /// With no shots: nothing in the first four seconds, then another view
    /// within a few frames, each standing more than four seconds.
    #[test]
    fn the_views_swap_after_four_seconds() {
        let mut director = Director::new(1, 0.0);
        let mut cuts = Vec::new();
        for frame in 0..30 * 120 {
            let now = f64::from(frame) * FRAME;
            if let Cut::View(pov) = director.step(&tick(now), &mut ViewsOnly) {
                cuts.push((now, pov));
            }
        }
        assert!(cuts.len() > 20, "{} cuts in two minutes", cuts.len());
        assert!(cuts[0].0 > SWAP_AFTER);
        for pair in cuts.windows(2) {
            assert!(pair[1].0 - pair[0].0 > SWAP_AFTER);
            assert!(pair[1].0 - pair[0].0 < SWAP_AFTER + 2.0);
        }
        for pov in [0, 1, 2, 4, 5] {
            assert!(cuts.iter().any(|cut| cut.1 == pov), "view {pov}");
        }
    }

    #[test]
    fn a_slow_car_keeps_its_view() {
        let mut director = Director::new(1, 0.0);
        for frame in 0..3000 {
            let tick = Tick {
                speed: 9.9,
                ..tick(f64::from(frame) * FRAME)
            };
            assert_eq!(director.step(&tick, &mut ViewsOnly), Cut::None);
        }
    }

    #[test]
    fn a_paused_replay_holds_its_camera() {
        let mut director = Director::new(1, 0.0);
        let mut shots = Script {
            offered: vec![7],
            tracks: vec![(7, 100.0, 18)],
            ..Script::default()
        };
        let paused = Tick {
            paused: true,
            ..tick(20.0)
        };
        assert_eq!(director.step(&paused, &mut shots), Cut::None);
        assert_eq!(shots.asked, 0);
        assert_eq!(director.step(&tick(20.1), &mut shots), Cut::Shot(7));
        // Its track runs out under the pause: nothing until it plays on.
        shots.now = 200.0;
        assert_eq!(director.step(&paused, &mut shots), Cut::None);
        assert_eq!(director.shot(), Some(7));
    }

    /// The button's five views are held; back at the director's index it
    /// takes another view at once.
    #[test]
    fn the_button_holds_a_view_and_comes_back() {
        let mut director = Director::new(1, 0.0);
        let mut shots = Script {
            offered: vec![7, 8],
            tracks: vec![(7, 1000.0, 18), (8, 1000.0, 18)],
            ..Script::default()
        };
        assert_eq!(director.step(&tick(0.1), &mut shots), Cut::Shot(7));
        director.button(1, 1.0);
        assert_eq!(director.shot(), None);
        let held = |now: f64| Tick {
            index: 1,
            pov: Some(2),
            ..tick(now)
        };
        for frame in 0..600 {
            let now = 1.0 + f64::from(frame) * FRAME;
            assert_eq!(director.step(&held(now), &mut shots), Cut::None);
        }
        assert_eq!(shots.asked, 1);
        // Round to the director with a shot to show: the shot.
        director.button(0, 22.0);
        assert_eq!(director.step(&tick(22.0), &mut shots), Cut::Shot(8));

        // And with none: any view but the one it stands in.
        for seed in 1..200 {
            let mut director = Director::new(seed, 0.0);
            director.step(&held(0.1), &mut ViewsOnly);
            director.step(&held(10.0), &mut ViewsOnly);
            director.button(0, 10.1);
            let at = Tick {
                pov: Some(2),
                speed: 0.0,
                ..tick(10.1)
            };
            let Cut::View(pov) = director.step(&at, &mut ViewsOnly) else {
                panic!("no other view");
            };
            assert_ne!(pov, 2);
        }
    }

    /// A shot stands 1.5 s whatever happens, then goes to the next as it
    /// runs out, is obstructed or the car jumps; with none left, a view.
    #[test]
    fn a_shot_is_held_then_cut() {
        let start = |obstructed: bool, urgent: bool| {
            let mut director = Director::new(1, 0.0);
            let mut shots = Script {
                offered: vec![1, 2, 3, 4],
                tracks: vec![(1, 3.0, 18), (2, 6.0, 18), (3, 9.0, 18), (4, 12.0, 19)],
                ..Script::default()
            };
            assert_eq!(director.step(&tick(0.0), &mut shots), Cut::Shot(1));
            (shots.obstructed, shots.urgent) = (obstructed, urgent);
            (director, shots)
        };
        let (mut director, mut shots) = start(false, false);
        let mut cuts = Vec::new();
        for frame in 1..30 * 13 {
            let now = f64::from(frame) * FRAME;
            shots.now = now;
            match director.step(&tick(now), &mut shots) {
                Cut::None => {}
                cut => cuts.push((now, cut)),
            }
        }
        assert!((cuts[0].0 - 3.0).abs() < 0.05 && cuts[0].1 == Cut::Shot(2));
        assert!((cuts[1].0 - 6.0).abs() < 0.05 && cuts[1].1 == Cut::Shot(3));
        assert!((cuts[2].0 - 9.0).abs() < 0.05 && cuts[2].1 == Cut::Shot(4));
        // Track 1 is past the last three: offered again, though it has run
        // out, and so over a frame later.
        assert_eq!(cuts[3].1, Cut::Shot(1));

        for (obstructed, urgent) in [(true, false), (false, true)] {
            let (mut director, mut shots) = start(obstructed, urgent);
            shots.now = 1.4;
            assert_eq!(director.step(&tick(1.4), &mut shots), Cut::None);
            assert_eq!(director.step(&tick(1.6), &mut shots), Cut::Shot(2));
        }

        let (mut director, mut shots) = start(false, false);
        shots.offered.clear();
        shots.now = 3.1;
        assert!(matches!(
            director.step(&tick(3.1), &mut shots),
            Cut::View(_)
        ));
        assert_eq!(director.shot(), None);
    }

    /// A stretch of a road's track without a camera (kind 0) ends the shot
    /// though its time has not run out.
    #[test]
    fn a_key_without_a_camera_ends_the_shot() {
        let mut director = Director::new(1, 0.0);
        let mut shots = Script {
            offered: vec![1],
            tracks: vec![(1, 100.0, 18)],
            ..Script::default()
        };
        assert_eq!(director.step(&tick(0.0), &mut shots), Cut::Shot(1));
        shots.tracks[0].2 = 0;
        shots.offered.clear();
        assert!(matches!(
            director.step(&tick(0.5), &mut shots),
            Cut::View(_)
        ));
    }

    /// A seek puts a snapshot back: the shot goes, the next is due at once
    /// and the last three are forgotten.
    #[test]
    fn a_seek_starts_the_director_anew() {
        let mut director = Director::new(1, 0.0);
        let mut shots = Script {
            offered: vec![1, 2],
            tracks: vec![(1, 100.0, 18), (2, 100.0, 18)],
            ..Script::default()
        };
        assert_eq!(director.step(&tick(0.0), &mut shots), Cut::Shot(1));
        director.reset(0.5);
        assert_eq!(director.shot(), None);
        assert_eq!(director.step(&tick(0.5), &mut shots), Cut::Shot(1));
    }

    /// Look Back at a racer: no view is swapped under it, and a shot takes
    /// over once its 1.5 s are past.
    #[test]
    fn the_racers_camera_gives_way_to_a_shot() {
        let mut director = Director::new(1, 0.0);
        director.fresh = false;
        let racer = |now: f64| Tick {
            racer: true,
            ..tick(now)
        };
        for frame in 0..600 {
            let now = f64::from(frame) * FRAME;
            assert_eq!(director.step(&racer(now), &mut ViewsOnly), Cut::None);
        }
        let mut director = Director::new(1, 0.0);
        director.fresh = false;
        let mut shots = Script {
            offered: vec![1],
            tracks: vec![(1, 100.0, 18)],
            ..Script::default()
        };
        assert_eq!(director.step(&racer(1.0), &mut shots), Cut::None);
        assert_eq!(director.step(&racer(1.6), &mut shots), Cut::Shot(1));
    }
}
