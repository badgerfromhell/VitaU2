//! The replay's snapshots (item 175, R3 and R4; research note N50,
//! `tools/research-next/n50_cadence_spec.json`, `n50_snapshot_io_spec.json`
//! and `n50_ui_spec.json`): the original's snapshot manager in the port's
//! terms. A snapshot is the race's world at the start of a recorded frame
//! with the stream's place at that frame, so a seek puts the world back and
//! the replay simulates on from the recorded input (`0x57BFE0`, `0x57C1D0`).
//!
//! **What the original keeps** (`0x57AAD0`, `0x581050`): each recorded
//! frame first offers an `INSTANT_REPLAY` (`0x5806B0`: one each 300 ticks
//! of the 60 Hz clock, the older of two recycled) and then a `LAP_SNAPSHOT`
//! (`0x57D060`: one each 15 s, at most five, the spacing doubling and every
//! other one dropped at the most), in one list in the order taken
//! (`0x57C080`, `0x579020`). Eight snapshots are allocated up front (ours to
//! read them as five laps, two instants and `THE_PRESENT`, which the replay
//! screen takes when it opens and seeks back to on its exit, `0x4C10B0`,
//! `0x4C1220`).
//!
//! **The port's snapshot** holds its own state for the original's
//! serialised one (`main`'s `RaceWorld`): a copy, taken whole at a frame's
//! start, since the port's structures are not the original's and its world
//! need not cross a file (ours).
//!
//! **The screen** (`0x4C0AA0`): its marks are the list's lap snapshots, one
//! within 20 s of the recording's end dropped once a mark stands, and its
//! first instant (`0x4C0C16`); it opens on the **last** mark, the first in
//! `0x430560`'s mode: the race over (the flow's `+0x40`, which `0x60AAA0`
//! sets at the finish; `replay_pause`). The port's post-race replay keeps
//! the mid-race opening (R3, ruled). A seek (`0x4A4BF0`)
//! holds the replay, asks the streamer for the snapshot's sections, and
//! restores it once half a real second has passed and the streamer is idle
//! (`0x4C10B0`), the replay playing on after it; an exit seeks
//! `THE_PRESENT` and then leaves (`0x4A50E0`), the snapshot deleted.
//!
//! **The port's world** is the caller's type `T`, held behind an [`Rc`]: an
//! instant and a lap snapshot taken on one frame share one copy (ours).

use std::rc::Rc;

use crate::replay::{
    lap_mark_admitted, skip_back, skip_forward, Controls, InstantSchedule, LapSchedule, ReadState,
};

/// The snapshots' names (`0x79544C`, `0x79545C`, `0x790618`).
pub const LAP_SNAPSHOT: &str = "LAP_SNAPSHOT";
pub const INSTANT_REPLAY: &str = "INSTANT_REPLAY";
pub const THE_PRESENT: &str = "THE_PRESENT";

/// `0x57AAD0`'s snapshots allocated up front; `0x57C080` makes more past
/// them (the port's list grows as it needs).
pub const ALLOCATED: usize = 8;

/// The real seconds a seek waits at least (`0x4C10B0`, `f32[0x78E000]`).
pub const SEEK_WAIT: f32 = 0.5;

/// A snapshot's kind: its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Lap,
    Instant,
    Present,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Lap => LAP_SNAPSHOT,
            Kind::Instant => INSTANT_REPLAY,
            Kind::Present => THE_PRESENT,
        }
    }
}

/// Where a snapshot is taken: the recorded frame it begins (`0x7FB724`,
/// `+0x30`), its 1/4000 s tick (`0x86518C`, `+0x28`), the ticks since the
/// recording's first (`+0x84`), the 60 Hz clock (`0x7FB720`), the stream's
/// place (`0x57A780`) and the controls the frame begins with (the
/// joysticks' state the snapshot serialises, `0x60A610`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub frame: u32,
    pub tick: i32,
    pub elapsed: i32,
    pub clock: i32,
    pub reader: ReadState,
    pub controls: Controls,
}

impl Moment {
    /// The recording's next frame (`+0x7C`, `+0x88`), before it runs.
    pub fn next_of(recording: &crate::replay::Recording) -> Moment {
        Moment {
            frame: recording.end,
            tick: recording.end_tick,
            elapsed: recording.end_tick - recording.first_tick,
            clock: recording.clock(),
            reader: recording.stream.checkpoint(),
            controls: recording.last,
        }
    }
}

/// One snapshot (`0x5714A0`'s header and its payload).
pub struct Snapshot<T> {
    pub kind: Kind,
    pub frame: u32,
    pub tick: i32,
    pub reader: ReadState,
    pub controls: Controls,
    pub world: Rc<T>,
}

impl<T> Snapshot<T> {
    fn at(kind: Kind, moment: &Moment, world: Rc<T>) -> Self {
        Snapshot {
            kind,
            frame: moment.frame,
            tick: moment.tick,
            reader: moment.reader,
            controls: moment.controls,
            world,
        }
    }
}

/// A seek's target: a list snapshot, or `THE_PRESENT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Snapshot(usize),
    Present,
}

/// A mark on the replay's bar (`0x4C0AA0`'s rows `+0x7C`, `+0x80`): its
/// seconds from the recording's start and its snapshot in the list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub seconds: f32,
    pub snapshot: usize,
}

/// The recorder's snapshots: the list in the order taken, its two
/// schedules, and `THE_PRESENT` (the list's last in the original; never a
/// mark, so kept apart here).
pub struct Store<T> {
    list: Vec<Snapshot<T>>,
    pub laps: LapSchedule,
    pub instants: InstantSchedule,
    present: Option<Snapshot<T>>,
}

impl<T> Default for Store<T> {
    fn default() -> Self {
        Store {
            list: Vec::with_capacity(ALLOCATED),
            laps: LapSchedule::default(),
            instants: InstantSchedule::default(),
            present: None,
        }
    }
}

impl<T> Store<T> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the frame at `moment` takes a snapshot (either schedule's),
    /// so its world is wanted before the frame runs.
    pub fn due(&self, moment: &Moment) -> bool {
        self.instants.due(moment.clock) || self.laps.due(moment.elapsed)
    }

    /// One recorded frame's snapshots (`0x581050`): the instant's
    /// (`0x5806B0`) and then the lap's (`0x57D060`), `capture` asked at
    /// most once and its world shared; `None` from it is a capture that
    /// failed, which counts nothing. Which were taken.
    pub fn step(
        &mut self,
        moment: &Moment,
        capture: &mut dyn FnMut() -> Option<Rc<T>>,
    ) -> (bool, bool) {
        let Store {
            list,
            laps,
            instants,
            ..
        } = self;
        let mut world: Option<Rc<T>> = None;
        let mut asked = false;
        let mut take = |kind: Kind, list: &mut Vec<Snapshot<T>>| {
            if !asked {
                asked = true;
                world = capture();
            }
            match world.as_ref() {
                Some(world) => {
                    list.push(Snapshot::at(kind, moment, Rc::clone(world)));
                    true
                }
                None => false,
            }
        };
        let instant = instants.step(moment.clock, moment.frame, &mut || {
            take(Kind::Instant, list)
        });
        let lap = laps.step(moment.elapsed, moment.frame, moment.tick, &mut || {
            take(Kind::Lap, list)
        });
        // The recycled ones leave the list, the rest keeping their order
        // (`0x579050`).
        list.retain(|snapshot| match snapshot.kind {
            Kind::Instant => instants.taken.contains(&snapshot.frame),
            Kind::Lap => laps.taken.iter().any(|&(frame, _)| frame == snapshot.frame),
            Kind::Present => true,
        });
        (instant, lap)
    }

    /// The list, in the order taken.
    pub fn list(&self) -> &[Snapshot<T>] {
        &self.list
    }

    /// The lap snapshots held (`+0xBC`): `0x4BEE10` admits the Replay row
    /// once above 0.
    pub fn lap_count(&self) -> i32 {
        self.laps.count
    }

    /// The instant snapshots held (`+0xB8`): `0x4C2640` greys the pause's
    /// Replay row while none is.
    pub fn instant_count(&self) -> i32 {
        self.instants.taken.len() as i32
    }

    /// The worlds held, a shared one once, `THE_PRESENT`'s included.
    pub fn worlds(&self) -> usize {
        let mut seen: Vec<*const T> = Vec::new();
        for snapshot in self.list.iter().chain(self.present.as_ref()) {
            let pointer = Rc::as_ptr(&snapshot.world);
            if !seen.contains(&pointer) {
                seen.push(pointer);
            }
        }
        seen.len()
    }

    /// `0x4C0C16`: the marks, in the list's order: each lap snapshot, one
    /// within 20 s of `end_tick` (`+0x88`) not once a mark stands, and the
    /// first instant; `seconds` a tick's seconds from the start.
    pub fn marks(&self, end_tick: i32, seconds: impl Fn(i32) -> f32) -> Vec<Mark> {
        let mut marks: Vec<Mark> = Vec::new();
        let mut instants = 0;
        for (index, snapshot) in self.list.iter().enumerate() {
            let admitted = match snapshot.kind {
                Kind::Lap => lap_mark_admitted(end_tick - snapshot.tick, marks.len()),
                Kind::Instant => {
                    instants += 1;
                    instants == 1
                }
                Kind::Present => false,
            };
            if admitted {
                marks.push(Mark {
                    seconds: seconds(snapshot.tick),
                    snapshot: index,
                });
            }
        }
        marks
    }

    /// `THE_PRESENT` taken (`0x4C10B0`: `0x57C080` by name), replacing one
    /// held.
    pub fn capture_present(&mut self, moment: &Moment, world: Rc<T>) {
        self.present = Some(Snapshot::at(Kind::Present, moment, world));
    }

    pub fn present(&self) -> Option<&Snapshot<T>> {
        self.present.as_ref()
    }

    /// `0x579050` on `THE_PRESENT` (`0x4A50E0`).
    pub fn delete_present(&mut self) {
        self.present = None;
    }

    /// A target's snapshot.
    pub fn get(&self, target: Target) -> Option<&Snapshot<T>> {
        match target {
            Target::Snapshot(index) => self.list.get(index),
            Target::Present => self.present.as_ref(),
        }
    }
}

/// `0x4C0AA0`'s first seek: the last mark, the first in `0x430560`'s mode.
pub fn opening_mark(marks: &[Mark], special: bool) -> Option<usize> {
    if marks.is_empty() {
        None
    } else if special {
        Some(0)
    } else {
        Some(marks.len() - 1)
    }
}

/// `0x4A4CA0` and `0x4A4DD0` on the marks from `now` (seconds from the
/// start; a pending seek's own seconds while one waits): the mark to seek.
pub fn skip(marks: &[Mark], now: f32, forward: bool) -> Option<usize> {
    let seconds: Vec<f32> = marks.iter().map(|mark| mark.seconds).collect();
    if forward {
        skip_forward(&seconds, now)
    } else {
        skip_back(&seconds, now)
    }
}

/// The replay screen's seek (`0x4A4BF0`, `0x4C10B0`, `0x4C1220`): its
/// fields at `ReplayControl+0xCC` to `+0xD4`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seek {
    /// `+0xCC`: the snapshot sought.
    pub pending: Option<Target>,
    /// `+0xD0`: `THE_PRESENT` still to take (`0x4C0AA0` sets it outside
    /// `0x430560`'s mode).
    pub capture_present: bool,
    /// `+0xD1`: the streamer asked for the pending snapshot's sections.
    pub streaming: bool,
    /// `+0xD2`: leaving.
    pub exiting: bool,
    /// `+0xD3`: the screen's first seek, which shows no band.
    pub initial: bool,
    /// `+0xD4`: the request's real seconds (`0x8651AC`).
    pub requested_at: f32,
    /// The screen's bottom band (`crate::replay::BAND`) shown: `Show` from
    /// a request with none pending, neither the first nor the exit's
    /// (`0x4A4C55`), to its restore's `Hide` (`0x4C1185`, or `0x4A50E0`'s
    /// on the way out).
    pub band: bool,
}

/// What a pump of the seek (`0x4C10B0`) asks of the caller, in order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pump {
    /// `0x57C080("THE_PRESENT")`: take the world as it is now.
    pub capture_present: bool,
    /// `0x5E7AF0`: bring the target's sections in.
    pub load: Option<Target>,
    /// `0x57C1D0`: put the target back; the replay plays on (`+0x14` = 0).
    pub restore: Option<Target>,
    /// `0x4A50E0`: leave the replay.
    pub final_exit: bool,
}

impl Seek {
    /// `0x4C0AA0`: the present to take unless `special` (`0x430560`).
    pub fn new(special: bool) -> Seek {
        Seek {
            pending: None,
            capture_present: !special,
            streaming: false,
            exiting: false,
            initial: true,
            requested_at: 0.0,
            band: false,
        }
    }

    /// `0x4A4BF0`: seek `target` at real second `now`; the replay holds
    /// (`+0x14` = 1). Whether the band shows: a seek with none pending,
    /// neither the first nor the exit's.
    pub fn request(&mut self, target: Target, now: f32) -> bool {
        let loading = self.pending.is_none() && !self.initial && !self.exiting;
        self.band |= loading;
        self.requested_at = now;
        self.pending = Some(target);
        self.streaming = false;
        loading
    }

    /// `0x4C1220`: leave, once: back to `THE_PRESENT` when there is one;
    /// else out at once unless a seek is pending (its restore leaves).
    /// Whether to leave now.
    pub fn exit(&mut self, has_present: bool, now: f32) -> bool {
        if self.exiting {
            return false;
        }
        self.exiting = true;
        if has_present {
            self.request(Target::Present, now);
            false
        } else {
            self.pending.is_none()
        }
    }

    /// `0x4C10B0` at real second `now`, `busy` while the streamer still
    /// loads (`0x5E7A40`); `captured` says whether `THE_PRESENT` was taken
    /// when asked (a failure leaves at once).
    pub fn pump(&mut self, now: f32, busy: bool, captured: &mut dyn FnMut() -> bool) -> Pump {
        let mut out = Pump::default();
        if self.capture_present {
            out.capture_present = true;
            if !captured() {
                // `0x4A50E0`, which hides the band too.
                self.band = false;
                out.final_exit = true;
                return out;
            }
            self.capture_present = false;
        }
        let Some(target) = self.pending else {
            return out;
        };
        if !self.streaming {
            out.load = Some(target);
            self.streaming = true;
            return out;
        }
        if f64::from(now) - f64::from(self.requested_at) < f64::from(SEEK_WAIT) || busy {
            return out;
        }
        self.initial = false;
        self.band = false;
        out.restore = Some(target);
        out.final_exit = self.exiting;
        self.streaming = false;
        self.pending = None;
        out
    }

    /// The replay held for the seek (`+0x14` from the request to the
    /// restore).
    pub fn holding(&self) -> bool {
        self.pending.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay::Stream;

    fn moment(frame: u32, tick: i32, clock: i32) -> Moment {
        Moment {
            frame,
            tick,
            elapsed: tick,
            clock,
            reader: Stream::new(0x200).checkpoint(),
            controls: Controls::default(),
        }
    }

    fn names<T>(store: &Store<T>) -> Vec<(&'static str, u32)> {
        store
            .list()
            .iter()
            .map(|snapshot| (snapshot.kind.name(), snapshot.frame))
            .collect()
    }

    /// `n50_cadence_spec.json`'s instant cadence on the list (clock in
    /// 60 Hz ticks, frames a tenth of it): two slots, the older recycled.
    #[test]
    fn instants_rotate_on_the_list() {
        let mut store = Store::<u32>::new();
        // The lap schedule held back so the instants show alone.
        store.laps.count = 1;
        store.laps.spacing = 1.0e9;
        for (clock, next, frames) in [
            (0, 300, vec![0]),
            (1, 300, vec![0]),
            (299, 300, vec![0]),
            (300, 600, vec![0, 30]),
            (301, 600, vec![0, 30]),
            (599, 600, vec![0, 30]),
            (600, 900, vec![30, 60]),
            (900, 1200, vec![60, 90]),
        ] {
            let at = moment((clock / 10) as u32, clock, clock);
            store.step(&at, &mut || Some(Rc::new(0)));
            assert_eq!(store.instants.next, next);
            let held: Vec<u32> = store.list().iter().map(|s| s.frame).collect();
            assert_eq!(held, frames, "at {clock}");
            assert!(store.list().iter().all(|s| s.kind == Kind::Instant));
        }
    }

    /// The lap boundary vectors: from `count` laps taken at frames `i *
    /// 1500` and ticks `i * 60000`, one call at `ticks` (frame 99999), the
    /// count, the spacing and the list's frames; a failed capture none.
    #[test]
    fn laps_thin_on_the_list() {
        for (count, ticks, fail, after, spacing, frames) in [
            (0, 0, false, 1, 15.0, vec![99_999]),
            (0, 0, true, 0, 15.0, vec![]),
            (1, 59_999, false, 1, 15.0, vec![0]),
            (1, 60_000, false, 2, 15.0, vec![0, 99_999]),
            (1, 60_001, false, 2, 15.0, vec![0, 99_999]),
            (5, 300_000, false, 3, 30.0, vec![0, 3000, 6000]),
            (5, 360_000, false, 4, 30.0, vec![0, 3000, 6000, 99_999]),
        ] {
            let mut store = Store::<u32>::new();
            store.instants.next = i32::MAX;
            for i in 0..count {
                let at = moment(i as u32 * 1500, i * 60_000, 0);
                store.laps.count = i;
                store.step(&at, &mut || Some(Rc::new(0)));
            }
            assert_eq!(store.laps.count, count);
            let at = moment(99_999, ticks, 0);
            store.step(&at, &mut || (!fail).then(|| Rc::new(0)));
            assert_eq!(store.laps.count, after, "{count} at {ticks}");
            assert_eq!(store.laps.spacing, spacing);
            let held: Vec<u32> = store.list().iter().map(|s| s.frame).collect();
            assert_eq!(held, frames, "{count} at {ticks}");
        }
    }

    /// One frame due on both schedules asks for the world once, and both
    /// snapshots share it: the instant first (`0x581050` calls `0x5806B0`
    /// before `0x57D060`).
    #[test]
    fn one_frame_shares_one_world() {
        let mut store = Store::<u32>::new();
        let mut asked = 0;
        let taken = store.step(&moment(0, 0, 0), &mut || {
            asked += 1;
            Some(Rc::new(7))
        });
        assert_eq!(taken, (true, true));
        assert_eq!(asked, 1);
        assert_eq!(names(&store), vec![(INSTANT_REPLAY, 0), (LAP_SNAPSHOT, 0)]);
        assert_eq!(store.worlds(), 1);
        assert!(!store.due(&moment(1, 1, 1)));
    }

    /// A race's 100 s at 30 frames a second: the list the screen reads,
    /// its marks and the one it opens on, the most worlds held at once.
    #[test]
    fn a_race_leaves_the_original_marks() {
        let mut store = Store::<u32>::new();
        let mut most = 0;
        let mut taken = 0;
        for frame in 0..=3000u32 {
            let tick = frame as i32 * 4000 / 30;
            let at = moment(frame, tick, frame as i32 * 2);
            assert_eq!(
                store.due(&at),
                store.instants.due(at.clock) || store.laps.due(at.elapsed)
            );
            let (instant, lap) = store.step(&at, &mut || {
                taken += 1;
                Some(Rc::new(frame))
            });
            if instant || lap {
                most = most.max(store.worlds());
            }
        }
        // Laps at 0, 30, 60 and 90 s (thinned at 75 s), instants at 95 and
        // 100 s.
        let seconds = |tick: i32| tick as f32 / 4000.0;
        let held: Vec<(&str, f32)> = store
            .list()
            .iter()
            .map(|s| (s.kind.name(), seconds(s.tick)))
            .collect();
        assert_eq!(
            held,
            vec![
                (LAP_SNAPSHOT, 0.0),
                (LAP_SNAPSHOT, 30.0),
                (LAP_SNAPSHOT, 60.0),
                (LAP_SNAPSHOT, 90.0),
                (INSTANT_REPLAY, 95.0),
                (INSTANT_REPLAY, 100.0),
            ]
        );
        let marks = store.marks(400_000, seconds);
        let at: Vec<f32> = marks.iter().map(|mark| mark.seconds).collect();
        // The lap at 90 s is within 20 s of the end; the first instant only.
        assert_eq!(at, vec![0.0, 30.0, 60.0, 95.0]);
        assert_eq!(opening_mark(&marks, false), Some(3));
        assert_eq!(opening_mark(&marks, true), Some(0));
        assert_eq!(opening_mark(&[], false), None);
        assert_eq!(marks[3].snapshot, 4);
        // Five laps and two instants at the most, never more than the
        // eight allocated with THE_PRESENT.
        assert!(most < ALLOCATED, "{most}");
        // One world each 5 s, the laps' frames all instants' too.
        assert_eq!(taken, 21);
        // Skip back from 95 s goes to 60, forward from 30 to 60.
        assert_eq!(skip(&marks, 95.0, false), Some(2));
        assert_eq!(skip(&marks, 30.0, true), Some(2));
        assert_eq!(skip(&marks, 96.0, true), None);
    }

    /// `n50_ui_spec.json`'s seek request: the band (`0x4A4C55`) only with
    /// none pending, outside the first seek and the exit's; the request's
    /// time kept and the streamer to ask again.
    #[test]
    fn a_seek_request_holds_the_replay() {
        for (pending, initial, exiting, loading) in [
            (false, false, false, true),
            (false, true, false, false),
            (true, false, false, false),
            (false, false, true, false),
        ] {
            let mut seek = Seek::new(true);
            seek.pending = pending.then_some(Target::Snapshot(9));
            seek.initial = initial;
            seek.exiting = exiting;
            seek.streaming = true;
            assert_eq!(seek.request(Target::Snapshot(2), 1.0), loading);
            assert_eq!(seek.band, loading);
            assert_eq!(seek.pending, Some(Target::Snapshot(2)));
            assert!(!seek.streaming && seek.holding());
            assert_eq!(seek.requested_at, 1.0);
        }
    }

    /// The band from a seek's request to its restore (`0x4A4C55`,
    /// `0x4C1185`): kept over a second request while the first waits and
    /// over an exit asked meanwhile, whose restore's `0x4A50E0` hides it;
    /// none for the screen's first seek nor the exit's own.
    #[test]
    fn the_band_stands_from_a_seek_to_its_restore() {
        let restore = |seek: &mut Seek, at: f32| {
            seek.pump(at, false, &mut || true);
            seek.pump(at + 1.0, false, &mut || true)
        };
        let mut seek = Seek::new(true);
        seek.request(Target::Snapshot(1), 0.0);
        assert!(!seek.band, "the first seek");
        assert!(restore(&mut seek, 0.0).restore.is_some());
        assert!(!seek.band);
        assert!(seek.request(Target::Snapshot(2), 10.0));
        assert!(seek.band);
        assert!(!seek.request(Target::Snapshot(3), 10.1));
        assert!(seek.band, "kept over the second request");
        assert!(!seek.exit(true, 10.2));
        assert!(seek.band, "kept over the exit asked");
        let out = restore(&mut seek, 10.3);
        assert!(out.restore.is_some() && out.final_exit);
        assert!(!seek.band, "the restore hides it");
        let mut seek = Seek::new(true);
        seek.initial = false;
        assert!(!seek.exit(true, 0.0));
        assert!(!seek.band, "the exit's own seek");
    }

    /// The seek pump's vectors (requested at 1 s; real time in ticks of
    /// 1/4000 s): the first pump asks the streamer, then the restore waits
    /// for half a second and an idle streamer; leaving, it exits too.
    #[test]
    fn a_seek_restores_after_half_a_second() {
        for (streaming, ticks, busy, exiting, restored) in [
            (false, 4000, false, false, false),
            (true, 5999, false, false, false),
            (true, 6000, false, false, true),
            (true, 6001, false, false, true),
            (true, 8000, true, false, false),
            (true, 8000, false, true, true),
        ] {
            let mut seek = Seek::new(true);
            seek.pending = Some(Target::Snapshot(0));
            seek.streaming = streaming;
            seek.exiting = exiting;
            seek.requested_at = 1.0;
            let now = (f64::from(ticks) * f64::from(crate::replay::TICK)) as f32;
            let out = seek.pump(now, busy, &mut || true);
            assert_eq!(out.restore.is_some(), restored, "{ticks}");
            assert_eq!(out.load.is_some(), !streaming);
            assert_eq!(out.final_exit, restored && exiting);
            assert_eq!(seek.pending.is_some(), !restored);
            assert_eq!(seek.streaming, !restored);
            assert!(!out.capture_present);
        }
    }

    /// The screen's first pump takes `THE_PRESENT` before anything, once;
    /// a failed capture leaves. The exit seeks it, and its restore leaves.
    #[test]
    fn the_present_is_taken_first_and_sought_last() {
        let mut seek = Seek::new(false);
        seek.request(Target::Snapshot(3), 0.0);
        let out = seek.pump(0.0, false, &mut || true);
        assert!(out.capture_present);
        assert_eq!(out.load, Some(Target::Snapshot(3)));
        let out = seek.pump(0.6, false, &mut || panic!("taken twice"));
        assert_eq!(out.restore, Some(Target::Snapshot(3)));
        assert!(!out.final_exit && !seek.initial);
        // Leaving: the present sought, then restored and out.
        assert!(!seek.exit(true, 10.0));
        assert!(!seek.exit(true, 10.0) && seek.exiting);
        assert_eq!(seek.pending, Some(Target::Present));
        assert_eq!(
            seek.pump(10.1, false, &mut || true).load,
            Some(Target::Present)
        );
        assert_eq!(seek.pump(10.4, false, &mut || true).restore, None);
        let out = seek.pump(10.5, false, &mut || true);
        assert_eq!(out.restore, Some(Target::Present));
        assert!(out.final_exit);
        // No present: out at once, unless a seek is pending.
        assert!(Seek::new(true).exit(false, 0.0));
        let mut seek = Seek::new(true);
        seek.request(Target::Snapshot(0), 0.0);
        assert!(!seek.exit(false, 0.0));
        // A capture that fails leaves.
        let mut seek = Seek::new(false);
        let out = seek.pump(0.0, false, &mut || false);
        assert!(out.capture_present && out.final_exit);
    }

    /// The heap glibc has handed out (`mallinfo2`: the arenas' used
    /// chunks and the mapped ones).
    #[cfg(target_os = "linux")]
    fn heap() -> usize {
        #[repr(C)]
        struct Mallinfo2 {
            arena: usize,
            ordblks: usize,
            smblks: usize,
            hblks: usize,
            hblkhd: usize,
            usmblks: usize,
            fsmblks: usize,
            uordblks: usize,
            fordblks: usize,
            keepcost: usize,
        }
        extern "C" {
            fn mallinfo2() -> Mallinfo2;
        }
        let info = unsafe { mallinfo2() };
        info.uordblks + info.hblkhd
    }

    /// What a race's snapshot costs, R3's performance condition: the
    /// world a career race's snapshot holds at its largest, three racers on
    /// a Bayview circuit (4001) after 40 s of driving, Bayview's traffic
    /// after a minute, the player's car and the race's small state, taken
    /// (cloned out of the live race) and put back (cloned into it); the
    /// heap one holds and the microseconds, median of 200. `cargo +nightly
    /// test --release --bin pcdrive snapshot_cost -- --ignored --nocapture
    /// --test-threads=1`.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore]
    fn snapshot_cost() {
        use crate::ai_mellow::Ground;
        use crate::ai_test_race::{Opponent, Role};
        use crate::test_track::Mode;
        let read = |path: &str| std::fs::read(format!("../{path}")).ok();
        let (Some(globalb), Some(routes), Some(markers), Some(free), Some(paths)) = (
            read("nfsu2/GLOBAL/GLOBALB.BUN"),
            read("nfsu2/TRACKS/ROUTESL4RA/Routes4001F.bin"),
            read("nfsu2/TRACKS/ROUTESL4RA/TrackPosMarkersAll.bin"),
            read("nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin"),
            read("nfsu2/TRACKS/ROUTESL4RA/PathsFreeRoam.bin"),
        ) else {
            eprintln!("no game data; skipped");
            return;
        };
        struct Flat(f32);
        impl Ground for Flat {
            fn under(&self, _point: [f32; 3]) -> Option<(f32, [f32; 3])> {
                Some((self.0, [0.0, 0.0, 1.0]))
            }
        }
        let file = std::sync::Arc::new(crate::ai_route::parse_route_file(&routes).unwrap());
        let track = crate::test_track::Track::from_markers(
            &crate::test_track::parse_markers(&markers),
            4001,
        )
        .expect("4001's markers");
        let normalisers = crate::car_ratings::Normalisers::parse(&globalb).unwrap();
        let mut racers = Vec::new();
        for (slot, name) in ["240SX", "RX8", "MUSTANGGT"].iter().enumerate() {
            let at = crate::car_suspension::find_record(&globalb, name).unwrap();
            let record = &globalb[at..at + crate::car_suspension::RECORD_STRIDE];
            let grid = track.grid[slot + 1];
            let ground = Flat(grid.0[2]);
            let mut racer = Opponent::new(
                &globalb,
                record,
                slot,
                name,
                Mode::Circuit,
                std::sync::Arc::clone(&file),
                grid,
                [0.9, 2.2],
                &normalisers,
                None,
                0x1234_5678 + slot as u32,
                Role::default(),
                &ground,
            )
            .expect("the racer");
            let dt = 1.0 / 30.0;
            for frame in 0..(30 * 43) {
                let t = frame as f32 * dt;
                let (stage, countdown) = if t < 3.0 { (3, 3.0 - t) } else { (4, 3.0 - t) };
                racer.frame(dt, t, stage, countdown, &ground);
            }
            racers.push(racer);
        }
        let network = crate::traffic_lanes::Network::parse(&free).unwrap();
        let mut traffic = crate::traffic::Traffic::new(
            crate::traffic::models(&globalb),
            crate::traffic::free_roam_count(&globalb).unwrap(),
            crate::traffic::spacing(&globalb).unwrap(),
            crate::shops::parse_zones(&paths),
            7,
        );
        let route = network.route_index(101).unwrap();
        let mut me = network.place_at(route, 0, true, 4).unwrap();
        let mut chance = || 0.9;
        for _ in 0..(60 * 60) {
            let (position, travel) = network.locate(&me).unwrap();
            let player = crate::traffic::Player {
                position: [position[0], position[1]],
                height: position[2],
                velocity: [travel[0] * 20.0, travel[1] * 20.0],
                heading: travel[1].atan2(travel[0]),
                half: [2.3, 0.95],
            };
            traffic.update(
                &network,
                &player,
                1.0 / 60.0,
                &mut |_, _| None,
                &mut crate::traffic::NoWorld,
            );
            if !network.advance(&mut me, 20.0 / 60.0, &mut chance) {
                me = network.place_at(route, 0, true, 4).unwrap();
            }
        }
        let mut player = crate::vita_vehicle::VehicleState::at(0.0, 0.0, 900.0);
        player.longitudinal_speed = 30.0;
        // The race's small state stands in as a kilobyte of it.
        let mut race = vec![[0.0f32; 4]; 64];

        struct World {
            player: crate::vita_vehicle::VehicleState,
            racers: Vec<Opponent>,
            traffic: crate::traffic::Checkpoint,
            race: Vec<[f32; 4]>,
        }
        let capture = |player: &crate::vita_vehicle::VehicleState,
                       racers: &[Opponent],
                       traffic: &crate::traffic::Traffic,
                       race: &Vec<[f32; 4]>| World {
            player: player.clone(),
            racers: racers.to_vec(),
            traffic: traffic.checkpoint(),
            race: race.clone(),
        };
        let before = heap();
        let world = capture(&player, &racers, &traffic, &race);
        let held = heap() - before;
        let parts = [
            ("player", std::mem::size_of_val(&world.player)),
            ("race", world.race.len() * 16),
        ];
        let before = heap();
        let one = racers[0].clone();
        let racer_bytes = heap() - before;
        drop(one);
        let before = heap();
        let checkpoint = traffic.checkpoint();
        let traffic_bytes = heap() - before;
        drop(checkpoint);
        let median = |mut times: Vec<u128>| {
            times.sort_unstable();
            times[times.len() / 2]
        };
        let mut takes = Vec::new();
        let mut puts = Vec::new();
        for _ in 0..200 {
            let started = std::time::Instant::now();
            let taken = capture(&player, &racers, &traffic, &race);
            takes.push(started.elapsed().as_nanos());
            let started = std::time::Instant::now();
            player = taken.player.clone();
            racers.clone_from_slice(&taken.racers);
            traffic.restore(&taken.traffic);
            race.clone_from(&taken.race);
            puts.push(started.elapsed().as_nanos());
            std::hint::black_box(&taken);
        }
        let (take, put) = (median(takes), median(puts));
        println!(
            "snapshot: {held} bytes on the heap ({racer_bytes} a racer, {traffic_bytes} the traffic's {} cars, {:?} inline); taken in {:.1} us, put back in {:.1} us; eight held {} KiB; the Vita at 8 to 12 times: {:.2} to {:.2} ms taken, {:.2} to {:.2} ms put back",
            traffic.cars.len(),
            parts,
            take as f64 / 1000.0,
            put as f64 / 1000.0,
            8 * held / 1024,
            take as f64 * 8.0 / 1.0e6,
            take as f64 * 12.0 / 1.0e6,
            put as f64 * 8.0 / 1.0e6,
            put as f64 * 12.0 / 1.0e6,
        );
        assert!(held < 1 << 20, "{held}");
    }

    /// A minute and a half recorded with its snapshots: a seek to each one
    /// (its world the frame it was taken at) plays every frame from there
    /// as recorded, the controls' base and the reader's place its own, and
    /// pauses at the end.
    #[test]
    fn a_seek_plays_on_from_its_snapshot() {
        use crate::replay::{duration_seconds, Playback, Recording, Step, STREAM_BYTES};
        let mut recording = Recording::new(STREAM_BYTES);
        let mut store = Store::<u32>::new();
        let mut frames = Vec::new();
        for i in 0..5400u32 {
            let controls = Controls {
                steer: (i * 7 % 256) as u8,
                throttle: i % 50 < 30,
                brake: i % 90 > 80,
                handbrake: i % 200 == 3,
                nitrous: i % 120 > 100,
                look_back: false,
                hydraulics: [i % 150 > 130, false],
                lean: if i % 150 > 130 { (i % 256) as u8 } else { 0x80 },
                shift: [0, 1, 0, 2][(i % 4) as usize] * u8::from(i % 37 == 0),
                reset: 0,
            };
            let duration = 29 + (i % 3) as u8;
            let moment = Moment::next_of(&recording);
            let due = store.due(&moment);
            let (instant, lap) = store.step(&moment, &mut || Some(Rc::new(i)));
            assert_eq!(due, instant || lap, "frame {i}");
            assert!(recording.record(&controls, duration));
            frames.push((controls, duration));
        }
        assert!(store.list().len() >= 5, "{}", store.list().len());
        let start = Playback::start(&mut recording);
        for snapshot in store.list() {
            assert_eq!(*snapshot.world, snapshot.frame);
            let mut playback = start.at(
                &mut recording,
                snapshot.frame,
                snapshot.tick,
                &snapshot.reader,
                snapshot.controls,
            );
            assert_eq!(playback.seconds, recording.seconds_at(snapshot.tick));
            for &(controls, duration) in &frames[snapshot.frame as usize..] {
                match playback.step(&mut recording) {
                    Step::Play {
                        controls: got,
                        seconds,
                    } => {
                        assert_eq!(got, controls, "from frame {}", snapshot.frame);
                        assert_eq!(seconds, duration_seconds(duration));
                    }
                    Step::Hold => panic!("held"),
                }
            }
            assert!(playback.transport.pause);
            assert!(!recording.stream.exhausted);
        }
    }

    /// `THE_PRESENT` is no mark and is deleted on the way out.
    #[test]
    fn the_present_is_apart_from_the_marks() {
        let mut store = Store::<u32>::new();
        store.step(&moment(0, 0, 0), &mut || Some(Rc::new(1)));
        store.capture_present(&moment(50, 200_000, 3000), Rc::new(2));
        assert_eq!(store.marks(200_000, |tick| tick as f32).len(), 2);
        assert_eq!(store.get(Target::Present).map(|s| *s.world), Some(2));
        assert_eq!(
            store.get(Target::Present).map(|s| s.kind),
            Some(Kind::Present)
        );
        assert_eq!(store.worlds(), 2);
        store.delete_present();
        assert!(store.get(Target::Present).is_none());
    }
}
