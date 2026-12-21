//! The tuning's test tracks (item 80, `tools/research-dyno/DYNO.md` 6): the
//! setup each profile's Test Run loads (`0x526970`, `0x4FEF80..0x4FF160`),
//! its track's start grid and lines out of Region G's
//! `TrackPosMarkersAll.bin`, and the laps.
//!
//! **The markers** are the `0x34146` records of `TrackPosMarkersAll.bin`,
//! `0x30` bytes from the chunk's first 16-aligned offset: the name's hash at
//! `+0x08` (`ForwardStartingPosition` and the others, by `bStringHash`),
//! the position at `+0x10`, a 16-bit angle at `+0x20` and the track at
//! `+0x24`. A grid slot's angle is the way its car faces; a line's is the
//! line itself, and the race runs a quarter turn from it (`0x42FC60` adds
//! `0x4000`). Angles run as the runtime's headings do, from +x toward +y.
//!
//! **The laps** (`0x5F7C30`): a race counts a lap when the car crosses the
//! start line's checkpoint forward, and takes one back when it crosses it
//! backward, never below the laps it has made; a drag's checkpoint is its
//! finish line (`0x42FC60` with the sprint flag `0x89E7B4`). The original
//! measures a crossing along its route (`0x5EE150`, `0x5D5D10`); here it is
//! measured across the line within [`LINE_REACH`] of its marker (ours). At
//! the finish a test run restarts itself (`0x603EB0` case 1: every racer
//! reset, the restart event `0x601020(10)`), and a race shows its results,
//! once the close's delay has passed on the race's 60 Hz clock
//! ([`close_delay`], `0x5EA530`; [`Race::close_due`], `0x60B5AA`).

/// How a test run races, which picks its track and the race mode's changes
/// to the car (`0x5B4DC0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Circuit,
    Drag,
    Drift,
    StreetX,
}

/// A run's race: the track, its laps and how it races; a profile's test
/// run, or a career race (`career_race`, N4) on the profile its type tunes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    pub profile: usize,
    pub track: u32,
    pub laps: u8,
    pub mode: Mode,
    /// Run to a finish line: a drag, or a sprint's track (`+0x85`,
    /// `0x89E7B4`).
    pub sprint: bool,
    /// Raced the other way round (the event's track flag bit 0,
    /// `0x89E7A4`): the backward grid and lines.
    pub backward: bool,
    /// A career race rather than a test run.
    pub career: bool,
}

/// The tuning profiles' test runs (`0x526970(0)` by the profile
/// `0x83A63C`): Circuit and URL on Speedway Industrial #5 (4705), ten laps;
/// Drag on SW Drag Tune (4709), one; Drift and Street X on SW Drift/StreetX
/// Tune (4708), ten. URL takes the Circuit setup.
pub fn setup(profile: usize) -> Setup {
    let (track, laps, mode) = match profile {
        1 => (4709, 1, Mode::Drag),
        2 => (4708, 10, Mode::Drift),
        3 => (4708, 10, Mode::StreetX),
        _ => (4705, 10, Mode::Circuit),
    };
    Setup {
        profile: profile.min(4),
        track,
        laps,
        mode,
        sprint: mode == Mode::Drag,
        backward: false,
        career: false,
    }
}

/// A career race's setup (N4): the race type's mode and tuning profile
/// (`0x5322E0`: Street X, drag and drift their own, a sprint and a U.R.L.
/// race a circuit's car), its track, laps and way.
pub fn career(
    race_type: u8,
    url: bool,
    track: u32,
    laps: u8,
    sprint: bool,
    backward: bool,
) -> Setup {
    let (mode, profile) = match race_type {
        2 => (Mode::StreetX, 3),
        4 => (Mode::Drag, 1),
        5 => (Mode::Drift, 2),
        _ if url => (Mode::Circuit, 4),
        _ => (Mode::Circuit, 0),
    };
    Setup {
        profile,
        track,
        laps: laps.max(1),
        mode,
        sprint: sprint || mode == Mode::Drag,
        backward,
        career: true,
    }
}

impl Setup {
    /// Whether the race runs to a finish line rather than round laps.
    pub fn sprint(&self) -> bool {
        self.sprint
    }

    /// Whether it takes the drift camera (`0x83AA74` = 4, the car's Super
    /// Far view), as a drift race does; any other puts a drift camera back
    /// to Far (`0x532540`).
    pub fn drift_camera(&self) -> bool {
        self.mode == Mode::Drift
    }
}

const MARKERS_CHUNK: u32 = 0x0003_4146;
const MARKER_BYTES: usize = 0x30;

/// The slots the race's grid has (`0x6065B0` gives `0x5EB5D0` six).
pub const GRID_SLOTS: usize = 6;

/// How far along a line from its marker a crossing counts, metres (ours:
/// the original measures along its route).
pub const LINE_REACH: f32 = 30.0;

/// What a marker marks, by its name's hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    ForwardStartingPosition,
    ForwardStartLine,
    ForwardFinishLine,
    BackwardStartingPosition,
    BackwardStartLine,
    BackwardFinishLine,
    Other(u32),
}

impl Kind {
    fn of(hash: u32) -> Kind {
        let named = |name: &str| bstring_hash(name) == hash;
        if named("ForwardStartingPosition") {
            Kind::ForwardStartingPosition
        } else if named("ForwardStartLine") {
            Kind::ForwardStartLine
        } else if named("ForwardFinishLine") {
            Kind::ForwardFinishLine
        } else if named("BackwardStartingPosition") {
            Kind::BackwardStartingPosition
        } else if named("BackwardStartLine") {
            Kind::BackwardStartLine
        } else if named("BackwardFinishLine") {
            Kind::BackwardFinishLine
        } else {
            Kind::Other(hash)
        }
    }
}

/// One marker.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    pub kind: Kind,
    pub track: u32,
    pub position: [f32; 3],
    /// Its own angle, radians from +x.
    pub angle: f32,
    /// `+0x0C`: which grid slot a starting position fills, 0 the pole.
    pub variant: u32,
}

/// The executable's name hash (`bStringHash`), as `car_materials` has it.
fn bstring_hash(name: &str) -> u32 {
    name.bytes().fold(0xFFFF_FFFFu32, |hash, byte| {
        hash.wrapping_mul(33).wrapping_add(u32::from(byte))
    })
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn f32_at(bytes: &[u8], at: usize) -> Option<f32> {
    u32_at(bytes, at).map(f32::from_bits)
}

/// Every marker of a `TrackPosMarkers*.bin`.
pub fn parse_markers(bytes: &[u8]) -> Vec<Marker> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + 8 <= bytes.len() {
        let (Some(id), Some(size)) = (u32_at(bytes, at), u32_at(bytes, at + 4)) else {
            break;
        };
        let payload = at + 8;
        let end = payload.saturating_add(size as usize).min(bytes.len());
        if id == MARKERS_CHUNK {
            let first = (payload + 15) & !15;
            let count = end.saturating_sub(first) / MARKER_BYTES;
            for index in 0..count {
                let record = first + index * MARKER_BYTES;
                let (
                    Some(hash),
                    Some(variant),
                    Some(x),
                    Some(y),
                    Some(z),
                    Some(angle),
                    Some(track),
                ) = (
                    u32_at(bytes, record + 0x08),
                    u32_at(bytes, record + 0x0C),
                    f32_at(bytes, record + 0x10),
                    f32_at(bytes, record + 0x14),
                    f32_at(bytes, record + 0x18),
                    bytes
                        .get(record + 0x20..record + 0x22)
                        .map(|b| u16::from_le_bytes([b[0], b[1]])),
                    u32_at(bytes, record + 0x24),
                )
                else {
                    continue;
                };
                out.push(Marker {
                    kind: Kind::of(hash),
                    track,
                    position: [x, y, z],
                    angle: f32::from(angle) / 65_536.0 * std::f32::consts::TAU,
                    variant,
                });
            }
        }
        at = end;
    }
    out
}

/// A line the race crosses: its marker's place, the way the race runs
/// across it, and the line's own direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub point: [f32; 2],
    pub forward: [f32; 2],
    pub along: [f32; 2],
    /// The marker's height (`+0x18`), for the race's road walk's search
    /// (`0x5E4080` from the race's `+0xC10`).
    pub height: f32,
}

impl Line {
    fn of(marker: &Marker) -> Line {
        let (sin, cos) = marker.angle.sin_cos();
        Line {
            point: [marker.position[0], marker.position[1]],
            // `0x42FC60`: the marker's angle and a quarter turn.
            forward: [-sin, cos],
            along: [cos, sin],
            height: marker.position[2],
        }
    }

    /// Where `p` stands: ahead of the line (positive) or behind it, and how
    /// far along it from the marker.
    fn measure(&self, p: [f32; 2]) -> (f32, f32) {
        let d = [p[0] - self.point[0], p[1] - self.point[1]];
        (
            d[0] * self.forward[0] + d[1] * self.forward[1],
            d[0] * self.along[0] + d[1] * self.along[1],
        )
    }

    /// Whether moving from `from` to `to` crosses the line forward (`Some
    /// (true)`), backward (`Some(false)`) or not at all.
    pub fn crossing(&self, from: [f32; 2], to: [f32; 2]) -> Option<bool> {
        let (before, _) = self.measure(from);
        let (after, reach) = self.measure(to);
        if reach.abs() > LINE_REACH {
            return None;
        }
        if before < 0.0 && after >= 0.0 {
            Some(true)
        } else if before >= 0.0 && after < 0.0 {
            Some(false)
        } else {
            None
        }
    }
}

/// A track as the test run uses it: where the car starts and the lines it
/// crosses.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// The grid's slots, the pole first: place and heading. Each car takes
    /// the slot of its role (`race_grid`).
    pub grid: Vec<([f32; 3], f32)>,
    pub start: Line,
    pub finish: Option<Line>,
}

impl Track {
    /// Track `track`'s forward grid and lines out of the region's markers.
    pub fn from_markers(markers: &[Marker], track: u32) -> Option<Track> {
        Self::raced(markers, track, false)
    }

    /// Track `track`'s grid and lines the way it is raced: the forward
    /// markers, or the backward ones (`0x89E7A4`).
    pub fn raced(markers: &[Marker], track: u32, backward: bool) -> Option<Track> {
        let (slot, start_line, finish_line) = if backward {
            (
                Kind::BackwardStartingPosition,
                Kind::BackwardStartLine,
                Kind::BackwardFinishLine,
            )
        } else {
            (
                Kind::ForwardStartingPosition,
                Kind::ForwardStartLine,
                Kind::ForwardFinishLine,
            )
        };
        let ours = markers.iter().filter(|marker| marker.track == track);
        let starting: Vec<&Marker> = ours.clone().filter(|marker| marker.kind == slot).collect();
        // The grid builder (`0x5EB5D0`) is given six slots and, with at
        // least six starting positions, fills slot `i` from the one whose
        // `+0x0C` is `i`: every track has eight, 0 to 7, and the last two
        // go unused. With fewer it makes the slots up from the path (not
        // built), so the markers there are all kept as they come.
        let six: Vec<&Marker> = (0..GRID_SLOTS as u32)
            .filter_map(|i| starting.iter().copied().find(|marker| marker.variant == i))
            .collect();
        let chosen = if starting.len() >= GRID_SLOTS && six.len() == GRID_SLOTS {
            six
        } else {
            starting
        };
        let grid: Vec<([f32; 3], f32)> = chosen
            .iter()
            .map(|marker| (marker.position, marker.angle))
            .collect();
        let start = ours
            .clone()
            .find(|marker| marker.kind == start_line)
            .map(Line::of)?;
        let finish = ours
            .clone()
            .find(|marker| marker.kind == finish_line)
            .map(Line::of);
        (!grid.is_empty()).then_some(Track {
            grid,
            start,
            finish,
        })
    }

    /// The first slot, the pole: role 1's (`race_grid`).
    pub fn pole(&self) -> ([f32; 3], f32) {
        self.grid[0]
    }

    /// Slot `slot`'s place and heading, from 0, the car of role `slot + 1`
    /// on it (`0x606480`); the pole's for a slot the track does not have.
    pub fn slot(&self, slot: usize) -> ([f32; 3], f32) {
        self.grid.get(slot).copied().unwrap_or(self.grid[0])
    }
}

/// What a frame's move did to the race.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The car crossed the start line first; without a go (ours) its clock
    /// starts here.
    Started,
    /// Lap `n` done in `ticks` (race ticks, `P+0x94`).
    Lap { lap: u8, ticks: u32 },
    /// The last lap, or the drag's finish line: the whole run's ticks
    /// (`P+0x198`) and the best lap's (`P+0x6C`).
    Finished { ticks: u32, best: u32 },
    /// Crossed back over the line.
    Back,
}

/// `0x7A54A0` x `0x787590`, truncated (`0x75BED4`): a race closes 3 s of
/// the 60 Hz clock after the result.
pub const CLOSE_DELAY: i32 = 180;
/// `0x7A549C` x `0x787590`: 6 s with the Jump Camera showing at the result.
pub const CLOSE_DELAY_JUMP: i32 = 360;
/// The race kinds (`0x89E7B0`) the delay tells apart: the outrun and the
/// dyno (`0x4FF1A3`).
const KIND_OUTRUN: u32 = 7;
const KIND_DYNO: u32 = 8;
/// The session (`0x850078`) an outrun's delay waits in (I: no front-end
/// row sets it, `front_end::session`).
const SESSION_FOUR: u32 = 4;

/// `0x5EA5D4..0x5EA61C`: the close's delay in ticks of 60 by the player's
/// camera mode (`+0x58`) at the result, the race kind and the session.
pub fn close_delay(camera_mode: u8, race_kind: u32, session: u32) -> i32 {
    if camera_mode == 6 || camera_mode == 7 {
        CLOSE_DELAY_JUMP
    } else if race_kind == KIND_OUTRUN {
        if session == SESSION_FOUR {
            CLOSE_DELAY
        } else {
            0
        }
    } else if race_kind == KIND_DYNO {
        0
    } else {
        CLOSE_DELAY
    }
}

/// `0x60B5AA..0x60B5B9`: the clock strictly past the result's stamp plus
/// its delay.
pub fn close_due(now: i32, stamp: i32, delay: i32) -> bool {
    now > stamp.wrapping_add(delay)
}

/// The result's close, as `0x5EA530` records it: the player's `+0x50`
/// (the 60 Hz clock at the result), `+0x54` (the delay) and the camera's
/// mode that chose the delay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Close {
    pub stamp: i32,
    pub delay: i32,
    pub camera_mode: u8,
}

/// One run of a test track: the laps and their times (`0x5F7C30`'s lap
/// counter and the racer's times at `+0x30`, `+0x6C`, `+0x94`), on the
/// race's clock from the go ([`Race::now`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Race {
    /// The lap the car is on by the line (`+8`): -1 before it first crosses
    /// (`0x5FC349`). A sprint's is 0 from its first crossing (ours, for the
    /// start's event: the go sets the original's to 0, `0x5FC9E6`).
    lap_at: i8,
    /// The most laps it has made (`+9`).
    pub laps_done: u8,
    /// The race's clock, seconds since the go (`now - race+0x10`;
    /// [`Self::go`]: `0x5FC900`'s status 4 stamps `race+0x10` and each
    /// racer's `+0x30`), running on past this car's finish as the race
    /// does; `None` before. The racers' finishes and laps are stamped on it
    /// too ([`Self::now`]). Without a go (ours: no run is raced without its
    /// countdown) the first crossing of the start line starts it.
    pub clock: Option<f32>,
    /// The stamp the lap now running started on (`+0x30`), race ticks: the
    /// go's, then each lap's crossing. The first crossing stamps nothing
    /// (`0x5F7D09`: its count, lap 0's, is not past the go's `+6`, 0), so
    /// lap 1 runs from the go and the laps sum to the finish.
    lap_started: u32,
    /// The last lap's and the best lap's race ticks (`+0x94`, `+0x6C`) and
    /// the finish's (`+0x198`): stamps rounded to 0.01 s
    /// (`race_board::hundredths`, `0x5F7D2B`) and their differences.
    pub last_lap: Option<u32>,
    pub best_lap: Option<u32>,
    /// The lap's before the last (`+0x90` at the laps made), for Split
    /// Time's Last Lap (`hud_options`).
    pub lap_before: Option<u32>,
    pub finished: Option<u32>,
    /// The race over before its finish: a drag's (`0x607B10`, `drag_rules`)
    /// 8 a blown engine, 9 totaled; a Lap KO's 3 knocked out (`0x6079AF`,
    /// `race_knockout`); a drift's countdown's `0xB` time up (`0x607C80`).
    pub result: Option<u8>,
    /// The result's close (`0x5EA530`), once.
    pub close: Option<Close>,
}

impl Race {
    pub fn new() -> Race {
        Race {
            lap_at: -1,
            ..Race::default()
        }
    }

    /// The go (`0x5FC900`'s status 4): the clock from 0 and the lap's stamp
    /// there (`0x5FC9D3`), once.
    pub fn go(&mut self) {
        if self.clock.is_none() && self.finished.is_none() {
            self.clock = Some(0.0);
            self.lap_started = 0;
        }
    }

    /// The 60 Hz clock (`0x7FB720`) on the race's clock: whole sixtieths
    /// (ours: `0x57A0E0` keeps a residual, at most a tick apart).
    pub fn clock_ticks(&self) -> i32 {
        (f64::from(self.clock.unwrap_or(0.0)) * 60.0) as i32
    }

    /// `0x5EA530` at the result: the close's stamp and delay, once
    /// (`0x5EA53C`). Whether it recorded now.
    pub fn record_close(&mut self, camera_mode: u8, race_kind: u32, session: u32) -> bool {
        if self.close.is_some() {
            return false;
        }
        self.close = Some(Close {
            stamp: self.clock_ticks(),
            delay: close_delay(camera_mode, race_kind, session),
            camera_mode,
        });
        true
    }

    /// The close recorded and its delay past (`0x60B5AA`).
    pub fn close_due(&self) -> bool {
        self.close
            .is_some_and(|close| close_due(self.clock_ticks(), close.stamp, close.delay))
    }

    /// The clock on by `dt` seconds.
    pub fn tick(&mut self, dt: f32) {
        if let Some(clock) = self.clock.as_mut() {
            *clock += dt;
        }
    }

    /// The race's clock in race ticks since the go, 0 before it: the "now"
    /// every finish, lap stamp, gap and projection is taken at.
    pub fn now(&self) -> u32 {
        crate::race_board::race_ticks(self.clock.unwrap_or(0.0))
    }

    /// The clock now as a stamp: race ticks rounded to 0.01 s (`0x5F7D2B`).
    fn stamp(&self) -> u32 {
        crate::race_board::hundredths(self.now())
    }

    /// A sprint's or a drag's finish: its one lap the stamp less the go's,
    /// the finish the stamp (`0x606F7B`: the finish's checkpoint's stamp
    /// less `race+0x10`).
    fn finish_run(&mut self) -> Event {
        let ticks = self.stamp();
        let lap = ticks.saturating_sub(self.lap_started);
        self.laps_done = 1;
        self.last_lap = Some(lap);
        self.best_lap = Some(lap);
        self.finished = Some(ticks);
        Event::Finished { ticks, best: lap }
    }

    /// The car moved from `from` to `to` on `track` for `setup`.
    pub fn moved(
        &mut self,
        setup: &Setup,
        track: &Track,
        from: [f32; 2],
        to: [f32; 2],
    ) -> Option<Event> {
        if self.finished.is_some() {
            return None;
        }
        let start = track.start.crossing(from, to);
        if setup.sprint() {
            // The start line stamps nothing in a sprint (its count, 0, is
            // not past the go's `+6`): the time runs from the go.
            if self.lap_at < 0 && start == Some(true) {
                self.lap_at = 0;
                self.clock.get_or_insert(0.0);
                return Some(Event::Started);
            }
            self.clock?;
            if track.finish.and_then(|line| line.crossing(from, to)) == Some(true) {
                return Some(self.finish_run());
            }
            return None;
        }
        match start? {
            true => {
                self.lap_at = self.lap_at.saturating_add(1);
                if self.lap_at == 0 {
                    if self.clock.is_none() {
                        self.clock = Some(0.0);
                        self.lap_started = 0;
                    }
                    return Some(Event::Started);
                }
                if self.lap_at as i32 <= i32::from(self.laps_done) {
                    return None;
                }
                // `0x5F7D61`: the lap the crossing's stamp less the last.
                let stamp = self.stamp();
                let ticks = stamp.saturating_sub(self.lap_started);
                self.lap_started = stamp;
                self.laps_done = self.lap_at as u8;
                self.lap_before = self.last_lap;
                self.last_lap = Some(ticks);
                let best = self.best_lap.map_or(ticks, |best| best.min(ticks));
                self.best_lap = Some(best);
                if self.laps_done >= setup.laps {
                    self.finished = Some(stamp);
                    return Some(Event::Finished { ticks: stamp, best });
                }
                Some(Event::Lap {
                    lap: self.laps_done,
                    ticks,
                })
            }
            false => {
                // Back over the line, never below the laps made less one.
                let floor = i8::try_from(self.laps_done).unwrap_or(i8::MAX) - 1;
                self.lap_at = (self.lap_at - 1).max(floor);
                Some(Event::Back)
            }
        }
    }

    /// A sprint finished along its route (`0x5EE150`: the route's progress
    /// over the finish's checkpoint), which is how the original measures it.
    /// The finish marker's facing is not the race's on every track: track
    /// 4164's forward finish is the marker of its backward start, which
    /// faces back up the course, so the line test read the crossing as
    /// backward and run 0140's sprint never ended. A drag finishes so too,
    /// on its drag route (a drag is race kind 1 with the sprint flag,
    /// `0x4FEFF0`): the backward drags' finish faces back up the strip.
    pub fn finish_on_route(&mut self, setup: &Setup) -> Option<Event> {
        if !setup.sprint() || self.finished.is_some() {
            return None;
        }
        self.clock?;
        Some(self.finish_run())
    }

    /// The race lost (a drag's `0x607B10`, a knockout, the time up): over
    /// with `code`, once, at the clock.
    pub fn fail(&mut self, code: u8) -> bool {
        if self.finished.is_some() {
            return false;
        }
        self.finished = Some(self.now());
        self.result = Some(code);
        true
    }

    /// The lap the car is on, from 1, for the HUD.
    pub fn lap_shown(&self, setup: &Setup) -> u8 {
        (self.laps_done + 1).min(setup.laps.max(1))
    }

    /// The lap now running's time, seconds since its stamp; held at the
    /// finish once there is one.
    pub fn lap_clock(&self) -> Option<f32> {
        let clock = match self.finished {
            Some(finish) => crate::race_board::tick_seconds(finish),
            None => self.clock?,
        };
        Some(clock - crate::race_board::tick_seconds(self.lap_started))
    }

    /// The best lap's seconds, for the HUD.
    pub fn best_seconds(&self) -> Option<f32> {
        self.best_lap.map(crate::race_board::tick_seconds)
    }

    /// The HUD's line (ours: the original's race HUD is not read): the
    /// profile, the lap and the times, or the run's result.
    pub fn line(&self, setup: &Setup, name: &str) -> String {
        let text = |ticks: u32| clock_text(crate::race_board::tick_seconds(ticks));
        let best = self
            .best_lap
            .map_or(String::new(), |best| format!("  best {}", text(best)));
        match (self.finished, self.clock) {
            (Some(_), _) if self.result.is_some() => format!(
                "{name}  {}",
                match self.result {
                    Some(3) => "knocked out",
                    Some(8) => "blown engine",
                    Some(11) => "time up",
                    _ => "totaled",
                }
            ),
            (Some(total), _) if setup.sprint() => format!("{name}  finished {}", text(total)),
            (Some(total), _) => format!("{name}  finished {}{best}", text(total)),
            (None, Some(clock)) if setup.sprint() => format!("{name}  {}", clock_text(clock)),
            (None, Some(_)) => format!(
                "{name}  lap {}/{}  {}{}{best}",
                self.lap_shown(setup),
                setup.laps,
                clock_text(self.lap_clock().unwrap_or(0.0)),
                self.last_lap
                    .map_or(String::new(), |last| format!("  last {}", text(last))),
            ),
            (None, None) => format!("{name}  cross the start line"),
        }
    }
}

/// A race mode's changes to a car's record after its tuning (`0x5B4DC0` ->
/// `0x5A7530`, the tables in `race_modes`), in the record's own offsets:
/// the physics block `0x5A7530` takes is the record from `+0x110`. The
/// downforce (`+0x374`, `+0x378`) by aero, the yaw factor (`+0x270`) and
/// the mass (`+0x220`) by weight, the centre of gravity (`+0x118`) lowered
/// by suspension, each axle's grips (`+0x1EC`, `+0x1F0`, `+0x20C`,
/// `+0x210`) by tyres, the brake bias (`+0x38C`) by brakes and the rear's
/// torque share (`+0x2D0`) by transmission, each by its table's pair at the
/// category's fitted amount over three; then the inertia rebuilt from the
/// box (`+0x224..+0x22C`) and the mass as the identity's diagonal
/// (`0x43C780`). A drift or Street X race also empties the nitrous
/// (`+0x3B0`). `amounts` are `car_upgrades::Category`'s, aero's tenth: each
/// the mean of its lanes, 0 to 1, which the original stores times
/// [`AMOUNT_SCALE`] (3) for this and takes a third of, so a whole category
/// reaches its table's Extreme end. `tier` is the gearbox fitted
/// (`car_upgrades::Fitted::gearbox_tier`): the original copies its block
/// over the stock one (`0x5A6BD0`) before this adds to the rear's share, and
/// the runtime reads the fitted block itself, so the share changed is that
/// block's. Returns the drive layout taken (0 front, 1 all, 2 rear), `None`
/// for a lap race or a record too short.
///
/// [`AMOUNT_SCALE`]: crate::race_modes::AMOUNT_SCALE
pub fn race_mode(record: &mut [u8], mode: Mode, amounts: &[f32; 10], tier: usize) -> Option<usize> {
    use crate::car_driveline::GEARBOX_BLOCKS;
    use crate::race_modes::{AMOUNT_SCALE, DRAG, DRIFT, INERTIA_SCALE, STREET_X, THIRD};
    let table = match mode {
        Mode::Drift => &DRIFT,
        Mode::StreetX => &STREET_X,
        Mode::Drag => &DRAG,
        Mode::Circuit => return None,
    };
    if record.len() < 0x3B4 {
        return None;
    }
    let get = |record: &[u8], at: usize| f32_at(record, at).unwrap_or(0.0);
    let put = |record: &mut [u8], at: usize, value: f32| {
        record[at..at + 4].copy_from_slice(&value.to_le_bytes());
    };
    // The fitted gearbox's rear share (`+0x2D0` once `0x5A6BD0` has copied
    // its block over the stock one).
    let share_at = Some(GEARBOX_BLOCKS[tier.min(GEARBOX_BLOCKS.len() - 1)] + 0x10)
        .filter(|at| at + 4 <= record.len())
        .unwrap_or(0x2D0);
    let layout = crate::car_tyre::drive_layout(get(record, share_at));
    let t = &table[layout];
    let pick = |field: usize, amount: f32| {
        t[field] + (t[field + 11] - t[field]) * amount * AMOUNT_SCALE * THIRD
    };
    let [weight, transmission, _, _, _, suspension, brakes, _, tyres, aero] = *amounts;
    let scale = |record: &mut [u8], at: usize, by: f32| {
        let value = get(record, at) * by;
        put(record, at, value);
    };
    scale(record, 0x374, pick(2, aero));
    scale(record, 0x378, pick(3, aero));
    scale(record, 0x270, pick(4, weight));
    scale(record, 0x220, pick(5, weight));
    let centre = get(record, 0x118) - pick(6, suspension);
    for axle in 0..2 {
        scale(record, 0x1EC + 0x20 * axle, pick(7 + axle, tyres));
        scale(record, 0x1F0 + 0x20 * axle, pick(9 + axle, tyres));
    }
    let brake_bias = get(record, 0x38C) + pick(0, brakes);
    let rear = get(record, share_at) + pick(1, transmission);
    put(record, share_at, rear);
    put(record, 0x118, centre.max(0.0));
    put(record, 0x38C, brake_bias.clamp(0.0, 1.0));
    let mass = get(record, 0x220);
    let [x, y, z] = [0x224, 0x228, 0x22C].map(|at| get(record, at).powi(2));
    for (index, at) in (0x230..0x270).step_by(4).enumerate() {
        let value = match index {
            0 => (z + y) * mass * INERTIA_SCALE,
            5 => (z + x) * mass * INERTIA_SCALE,
            10 => (y + x) * mass * INERTIA_SCALE,
            15 => 1.0,
            _ => 0.0,
        };
        put(record, at, value);
    }
    if matches!(mode, Mode::Drift | Mode::StreetX) {
        put(record, 0x3B0, 0.0);
    }
    Some(layout)
}

/// A time as the HUD shows it, `m:ss.hh`.
pub fn clock_text(seconds: f32) -> String {
    let hundredths = (seconds.max(0.0) * 100.0).round() as u32;
    format!(
        "{}:{:02}.{:02}",
        hundredths / 6000,
        (hundredths / 100) % 60,
        hundredths % 100
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const MARKERS: &str = "../nfsu2/TRACKS/ROUTESL4RG/TrackPosMarkersAll.bin";

    /// A result's close once, at the race's clock then; 180 ticks, or 360
    /// with the Jump Camera showing.
    #[test]
    fn a_race_closes_after_its_delay() {
        let mut race = Race::new();
        race.go();
        race.tick(10.0);
        race.fail(8);
        assert!(race.record_close(0, 1, 1));
        assert_eq!(
            race.close,
            Some(Close {
                stamp: 600,
                delay: 180,
                camera_mode: 0
            })
        );
        assert!(!race.record_close(6, 1, 1));
        assert_eq!(race.close.map(|close| close.delay), Some(180));
        race.tick(3.0);
        assert!(!race.close_due());
        race.tick(0.05);
        assert!(race.close_due());
        let mut jump = Race::new();
        jump.go();
        jump.tick(10.0);
        jump.fail(8);
        assert!(jump.record_close(6, 1, 1));
        jump.tick(5.0);
        assert!(!jump.close_due());
        jump.tick(1.0);
        assert!(!jump.close_due());
        jump.tick(0.05);
        assert!(jump.close_due());
        // No close recorded: never due.
        assert!(!Race::new().close_due());
    }

    /// The four profiles' tracks as `0x526970` picks them.
    #[test]
    fn each_profile_takes_its_track() {
        assert_eq!(setup(0).track, 4705);
        assert_eq!(
            setup(1),
            Setup {
                profile: 1,
                track: 4709,
                laps: 1,
                mode: Mode::Drag,
                sprint: true,
                backward: false,
                career: false,
            }
        );
        assert_eq!(setup(2).track, 4708);
        assert!(setup(2).drift_camera() && !setup(3).drift_camera());
        assert_eq!(setup(3).mode, Mode::StreetX);
        assert_eq!((setup(4).track, setup(4).mode), (4705, Mode::Circuit));
    }

    /// A career race takes its type's mode and profile (N4): S2_CIRCUIT_2 a
    /// circuit's, a sprint to its finish, a U.R.L. race the URL profile,
    /// and Bayview's 4014 has a grid and a start line both ways.
    #[test]
    fn a_career_race_takes_its_types_setup() {
        let circuit = career(0, false, 4014, 2, false, false);
        assert_eq!(
            (circuit.mode, circuit.profile, circuit.laps),
            (Mode::Circuit, 0, 2)
        );
        assert!(circuit.career && !circuit.sprint());
        assert!(career(1, false, 4101, 1, true, false).sprint());
        assert_eq!(career(0, true, 4705, 3, false, false).profile, 4);
        let drag = career(4, false, 4201, 1, false, false);
        assert!(drag.sprint() && drag.mode == Mode::Drag && drag.profile == 1);
        assert_eq!(career(5, false, 4301, 1, false, false).mode, Mode::Drift);
        let Ok(bytes) = std::fs::read("../nfsu2/TRACKS/ROUTESL4RA/TrackPosMarkersAll.bin") else {
            return;
        };
        let markers = parse_markers(&bytes);
        let forward = Track::raced(&markers, 4014, false).expect("4014 forward");
        assert!(forward.grid.len() >= 4, "{}", forward.grid.len());
        let backward = Track::raced(&markers, 4014, true).expect("4014 backward");
        assert!(backward.grid.len() >= 4);
        assert_ne!(forward.pole().0, backward.pole().0);
    }

    /// The markers as `testtracks.py` reads them: each track's grid, its
    /// start line 2.7 m ahead of the pole, and the drag's finish 558 m on
    /// in the way the race runs.
    #[test]
    fn the_tracks_read_from_the_markers() {
        let Ok(bytes) = std::fs::read(MARKERS) else {
            return;
        };
        let markers = parse_markers(&bytes);
        for (track, pole) in [
            (4705, [-1646.62, -1982.96]),
            (4709, [-1923.57, -2108.28]),
            (4708, [-1745.16, -1946.81]),
        ] {
            let found = Track::from_markers(&markers, track).expect("the track");
            // Eight starting positions are authored, 0 to 7; the race's grid
            // takes the first six (`0x5EB5D0`), in the order of their slots.
            let authored: Vec<&Marker> = markers
                .iter()
                .filter(|m| m.track == track && m.kind == Kind::ForwardStartingPosition)
                .collect();
            assert_eq!(authored.len(), 8, "{track}");
            assert_eq!(
                authored.iter().map(|m| m.variant).collect::<Vec<_>>(),
                (0..8).collect::<Vec<_>>(),
                "{track}"
            );
            assert_eq!(found.grid.len(), GRID_SLOTS, "{track}");
            for (slot, (position, angle)) in found.grid.iter().enumerate() {
                assert_eq!(*position, authored[slot].position, "{track} slot {slot}");
                assert_eq!(*angle, authored[slot].angle, "{track} slot {slot}");
            }
            let (at, heading) = found.pole();
            assert!((at[0] - pole[0]).abs() < 0.01 && (at[1] - pole[1]).abs() < 0.01);
            // The pole faces the way the race crosses its line.
            let facing = [heading.cos(), heading.sin()];
            let dot = facing[0] * found.start.forward[0] + facing[1] * found.start.forward[1];
            assert!(dot > 0.999, "{track}: {dot}");
            let (ahead, _) = found.start.measure([at[0], at[1]]);
            assert!((-3.0..-2.5).contains(&ahead), "{track}: {ahead}");
        }
        let drag = Track::from_markers(&markers, 4709).expect("the drag");
        let finish = drag.finish.expect("its finish line");
        let (to_finish, _) = drag.start.measure(finish.point);
        assert!(to_finish > 500.0, "{to_finish}");
        assert!(Track::from_markers(&markers, 4705)
            .unwrap()
            .finish
            .is_none());
    }

    /// Two laps of a lap race with no go (ours): the first crossing starts
    /// the clock, each next one makes a lap, a crossing back and forward
    /// again makes none.
    #[test]
    fn laps_count_as_the_original_counts_them() {
        let track = Track {
            grid: vec![([0.0, -3.0, 0.0], std::f32::consts::FRAC_PI_2)],
            start: Line {
                point: [0.0, 0.0],
                forward: [0.0, 1.0],
                along: [1.0, 0.0],
                height: 0.0,
            },
            finish: None,
        };
        let setup = Setup {
            laps: 2,
            ..setup(0)
        };
        let mut race = Race::new();
        assert_eq!(
            race.moved(&setup, &track, [0.0, -1.0], [0.0, 1.0]),
            Some(Event::Started)
        );
        race.tick(60.0);
        assert_eq!(
            race.moved(&setup, &track, [0.0, -1.0], [0.0, 1.0]),
            Some(Event::Lap {
                lap: 1,
                ticks: 240_000
            })
        );
        // Backing over the line and forward again is no lap.
        assert_eq!(
            race.moved(&setup, &track, [0.0, 1.0], [0.0, -1.0]),
            Some(Event::Back)
        );
        assert_eq!(race.moved(&setup, &track, [0.0, -1.0], [0.0, 1.0]), None);
        // Far along the line is not over it.
        assert_eq!(
            race.moved(&setup, &track, [100.0, -1.0], [100.0, 1.0]),
            None
        );
        race.tick(55.0);
        assert_eq!(
            race.moved(&setup, &track, [0.0, -1.0], [0.0, 1.0]),
            Some(Event::Finished {
                ticks: 460_000,
                best: 220_000
            })
        );
        assert_eq!(race.moved(&setup, &track, [0.0, -1.0], [0.0, 1.0]), None);
        assert_eq!(clock_text(115.0), "1:55.00");
        assert_eq!(clock_text(61.234), "1:01.23");
    }

    /// Run 0196's Street X on the race's clock: the go, the car over the
    /// line 1.27 s later (no lap, `0x5F7D09`), then laps of 18.00, 15.88
    /// and 15.19 s by the crossings' own clock. Lap 1 runs from the go
    /// (19.27), each stamp rounded to 0.01 s (`0x5F7D2B`), the laps sum to
    /// the finish, and the finish is 50.34 s from the go, not the 49.07 the
    /// port took from the first crossing.
    #[test]
    fn a_race_is_timed_from_the_go() {
        let track = Track {
            grid: vec![([0.0, -3.0, 0.0], std::f32::consts::FRAC_PI_2)],
            start: Line {
                point: [0.0, 0.0],
                forward: [0.0, 1.0],
                along: [1.0, 0.0],
                height: 0.0,
            },
            finish: None,
        };
        let setup = Setup {
            laps: 3,
            mode: Mode::StreetX,
            ..setup(3)
        };
        let over = |race: &mut Race| race.moved(&setup, &track, [0.0, -1.0], [0.0, 1.0]);
        let mut race = Race::new();
        assert_eq!(race.lap_clock(), None);
        race.go();
        race.tick(1.27);
        assert_eq!(over(&mut race), Some(Event::Started));
        assert_eq!((race.laps_done, race.last_lap), (0, None));
        race.tick(17.998_375);
        assert_eq!(
            over(&mut race),
            Some(Event::Lap {
                lap: 1,
                ticks: 77_080
            })
        );
        race.tick(15.884_834);
        assert_eq!(
            over(&mut race),
            Some(Event::Lap {
                lap: 2,
                ticks: 63_520
            })
        );
        race.tick(15.186_455);
        assert_eq!(
            over(&mut race),
            Some(Event::Finished {
                ticks: 201_360,
                best: 60_760
            })
        );
        assert_eq!(77_080 + 63_520 + 60_760, 201_360);
        assert_eq!(race.finished, Some(201_360));
        // Split Time's Last Lap reads the lap before the last.
        assert_eq!(
            (race.last_lap, race.lap_before),
            (Some(60_760), Some(63_520))
        );
        assert_eq!(
            race.line(&setup, "Street X"),
            "Street X  finished 0:50.34  best 0:15.19"
        );
        // The race's clock runs on past the finish, the lap's held at it;
        // the go stamps once only.
        race.tick(5.0);
        race.go();
        assert_eq!(race.now(), 221_358);
        assert_eq!(race.lap_clock(), Some(0.0));
    }

    /// The race's one clock: 0 before the go, then the race's seconds
    /// whatever a racer's own clock says, so a racer whose own ran through
    /// the countdown's 3 s and finishes 49 s after the go reads 49.00
    /// (`0x606F7B`), not 52.00.
    #[test]
    fn the_race_clock_counts_from_the_go() {
        let mut race = Race::new();
        let mut own = 0.0f32;
        for _ in 0..12 {
            race.tick(0.25);
            own += 0.25;
        }
        assert_eq!(race.now(), 0);
        race.go();
        for _ in 0..196 {
            race.tick(0.25);
            own += 0.25;
        }
        assert_eq!(own, 52.0);
        assert_eq!(crate::race_board::hundredths(race.now()), 196_000);
        assert_eq!(crate::race_board::tick_seconds(race.now()), 49.0);
    }

    /// A sprint from the go: its start line stamps nothing, so its one lap
    /// and its finish are the finish's stamp, and the route's finish
    /// (`finish_on_route`) takes the same.
    #[test]
    fn a_sprint_is_timed_from_the_go() {
        let line = |y: f32| Line {
            point: [0.0, y],
            forward: [0.0, 1.0],
            along: [1.0, 0.0],
            height: 0.0,
        };
        let track = Track {
            grid: vec![([0.0, -3.0, 0.0], std::f32::consts::FRAC_PI_2)],
            start: line(0.0),
            finish: Some(line(900.0)),
        };
        let sprint = career(1, false, 4101, 1, true, false);
        let mut race = Race::new();
        race.go();
        race.tick(0.9);
        assert_eq!(
            race.moved(&sprint, &track, [0.0, -1.0], [0.0, 1.0]),
            Some(Event::Started)
        );
        // 42.015 s from the go, a half, up to 42.02.
        race.tick(41.1151);
        assert_eq!(
            race.finish_on_route(&sprint),
            Some(Event::Finished {
                ticks: 168_080,
                best: 168_080
            })
        );
        assert_eq!(race.last_lap, Some(168_080));
    }

    /// The race modes' changes as `testtracks.py --racemode` prints the
    /// tables: a stock rear-drive car's drift takes 0.15 off the rear's
    /// torque and 5% off its yaw factor and empties its nitrous; a drag
    /// takes 5% off the mass and adds a fifth to the downforce, 40% at an
    /// Extreme kit, a whole category (until 2026-10-04 a third of the way,
    /// the original's amount being three times the runtime's); a lap race
    /// changes nothing. On an upgraded gearbox the drift's 0.15 comes off
    /// that block's share.
    #[test]
    fn a_race_mode_changes_the_record() {
        let mut record = vec![0u8; 0x400];
        let put = |record: &mut Vec<u8>, at: usize, value: f32| {
            record[at..at + 4].copy_from_slice(&value.to_le_bytes());
        };
        let get = |record: &[u8], at: usize| f32_at(record, at).unwrap();
        put(&mut record, 0x2D0, 1.0);
        put(&mut record, 0x270, 2.0);
        put(&mut record, 0x220, 1.2);
        put(&mut record, 0x374, 0.1);
        put(&mut record, 0x3B0, 4.0);
        put(&mut record, 0x1EC, 1.5);
        put(&mut record, 0x224, 2.0);
        put(&mut record, 0x228, 0.9);
        put(&mut record, 0x22C, 0.6);
        let stock = [0.0f32; 10];
        let mut drift = record.clone();
        assert_eq!(race_mode(&mut drift, Mode::Drift, &stock, 0), Some(2));
        assert!((get(&drift, 0x2D0) - 0.85).abs() < 1e-6);
        assert!((get(&drift, 0x270) - 1.9).abs() < 1e-6);
        assert_eq!(get(&drift, 0x3B0), 0.0);
        assert!((get(&drift, 0x1EC) - 1.5).abs() < 1e-6);
        // The yaw inertia from the box: (0.81 + 4) x 1.2 / 12.
        assert!((get(&drift, 0x258) - 4.81 * 1.2 / 12.0).abs() < 1e-4);
        assert_eq!(get(&drift, 0x26C), 1.0);
        let mut drag = record.clone();
        assert_eq!(race_mode(&mut drag, Mode::Drag, &stock, 0), Some(2));
        assert!((get(&drag, 0x220) - 1.14).abs() < 1e-5);
        assert!((get(&drag, 0x374) - 0.12).abs() < 1e-6);
        assert_eq!(get(&drag, 0x3B0), 4.0);
        let mut kit = record.clone();
        let mut aero = stock;
        aero[9] = 1.0;
        race_mode(&mut kit, Mode::Drag, &aero, 0);
        assert!((get(&kit, 0x374) - 0.14).abs() < 1e-5);
        let mut lap = record.clone();
        assert_eq!(race_mode(&mut lap, Mode::Circuit, &stock, 0), None);
        assert_eq!(lap, record);
        // A front-drive car drifts on 5% less grip with 0.15 more to the rear.
        let mut front = record.clone();
        put(&mut front, 0x2D0, 0.0);
        assert_eq!(race_mode(&mut front, Mode::Drift, &stock, 0), Some(0));
        assert!((get(&front, 0x1EC) - 1.425).abs() < 1e-5);
        assert!((get(&front, 0x2D0) - 0.15).abs() < 1e-6);
        // The Extreme gearbox's block takes the drift's 0.15, the stock one
        // keeps its share.
        let mut whole = record.clone();
        whole.resize(0x890, 0);
        put(&mut whole, 0x4F0, 1.0);
        assert_eq!(race_mode(&mut whole, Mode::Drift, &stock, 3), Some(2));
        assert!((get(&whole, 0x4F0) - 0.85).abs() < 1e-6);
        assert_eq!(get(&whole, 0x2D0), 1.0);
        // Street X on a rear-drive car at Extreme tyres and weight: the
        // table's far end, 15% more grip and 10% less mass.
        let mut street = record.clone();
        let mut extreme = stock;
        extreme[0] = 1.0;
        extreme[8] = 1.0;
        assert_eq!(race_mode(&mut street, Mode::StreetX, &extreme, 0), Some(2));
        assert!((get(&street, 0x1EC) - 1.5 * 1.15).abs() < 1e-5);
        assert!((get(&street, 0x220) - 1.2 * 0.9).abs() < 1e-5);
    }

    /// A drag runs from the start line to the finish line.
    #[test]
    fn a_drag_runs_to_its_finish_line() {
        let line = |y: f32| Line {
            point: [0.0, y],
            forward: [0.0, 1.0],
            along: [1.0, 0.0],
            height: 0.0,
        };
        let track = Track {
            grid: vec![([0.0, -3.0, 0.0], std::f32::consts::FRAC_PI_2)],
            start: line(0.0),
            finish: Some(line(400.0)),
        };
        let setup = setup(1);
        let mut race = Race::new();
        assert_eq!(
            race.moved(&setup, &track, [0.0, -1.0], [0.0, 1.0]),
            Some(Event::Started)
        );
        race.tick(11.5);
        assert_eq!(race.moved(&setup, &track, [0.0, 200.0], [0.0, 201.0]), None);
        assert_eq!(
            race.moved(&setup, &track, [0.0, 399.0], [0.0, 401.0]),
            Some(Event::Finished {
                ticks: 46_000,
                best: 46_000
            })
        );
    }
}
