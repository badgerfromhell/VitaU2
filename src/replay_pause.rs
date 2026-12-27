//! The replay from a race's pause (item 175): `UI_Pause`'s Replay row
//! mid-race, the original's instant replay, on the port's replay
//! (`replay`, `replay_snapshots`).
//!
//! **The row** (`race_pause`): `0x4C2BD0` builds it outside session 4,
//! greyed by `0x4C2640` and refused by its handler `0x4C26B0` unless the
//! recorder (`[0x8650B8]`) is running (`+0x50EC`), holds an
//! `INSTANT_REPLAY` (`+0xB8` above 0: one is taken at the recording's
//! first frame, `0x5806B0`) and the streamer has no load in flight
//! (`0x88F1A8`, the count raised at `0x5E89C7` and `0x5E8A18` and lowered
//! at `0x5E962A` and `0x5E9641`). The
//! post-race menu's row (`0x4BEE10`) reads `+0xBC`, the lap snapshots, and
//! is left out rather than greyed.
//!
//! **Opening** (`0x4C26B0`): `ui_ReplayControl.fng` (`0x7954F8`) replaces
//! the pause (`0x537980`), the pause's screen kept as the one to return to
//! (`0x8363E4`; the post-race row's `0x4BED90` keeps its own through
//! `0x4A4B50`). The screen's set-up `0x4C0AA0` reads the race flow's
//! `+0x40` (`0x430560`), the post-race manager `0x60AAA0` makes at the
//! race's end just before the flow's state 7 (`0x4F4190`): **0 mid-race**,
//! so the screen tells the flow `0x5F4240(5)` (message 8, 5: the paused
//! state 6 stays, `0x606730`, its sound let run, `0x481210(5)`), marks
//! `THE_PRESENT` to be taken (`+0xD0`) and seeks its **last** mark: the
//! older of the two instants, five to ten seconds back, or a lap
//! snapshot before them.
//!
//! **The flow under it** ([`Flow`]): a seek (`0x4A4BF0`) with none pending
//! sends `0x5F43B0(3)` (`+8` 3, message 4), the paused state 6 going to
//! the loading state 1 (`0x606730` case 4); its restore (`0x4C10B0`) sends
//! `0x5F43D0(5)`, state 1 going to 5 (`0x6038E0`'s message 5), the replay
//! playing. The controls, cameras and marks are the post-race replay's
//! (`replay`).
//!
//! **Leaving** (`0x4C1220`): `THE_PRESENT` is sought, so the race is put
//! back exactly as the pause left it; its restore ends in `0x4A50E0`,
//! which mid-race sends `0x5F43D0(6)` (state 1 to the paused state 6,
//! `UI_Pause` again under `0x606730`'s entry, the replay's screen gone),
//! clears the recorder's hold (`+0x14` 0), deletes `THE_PRESENT`, puts the
//! cameras back (`0x5FFDD0`), pauses the sound as the pause does
//! (`0x4810F0(-1, 0)`) and returns to `[0x8363E4]`, the pause. Resume then
//! runs the race on from the frame it was paused at, recording as before:
//! the replay's own frames are never recorded (`0x581050` records only a
//! live race).
//!
//! **After the finish** `+0x40` is set: `0x4C0AA0` takes no `THE_PRESENT`
//! and opens on the **first** mark, and `0x4A50E0` returns to the flow's
//! state 7 (message 5, 7 from state 1, else `0x5F41E0(0xC)` and state 5's
//! `+0x40` branch), the recorder held (`+0x14` 1). The port's post-race
//! replay opens on the last mark and puts `THE_PRESENT` back (R3 and R4,
//! the Author's rulings of 2026-10-11, made on `+0x40` read as a mode the
//! port never enters); [`Origin::PostRace`] says the canon, which waits on
//! the Author.

use crate::replay_snapshots::{opening_mark, Mark, Seek};

/// Where the replay screen was opened from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// `UI_Pause`'s Replay row, mid-race (`0x4C26B0`).
    Pause,
    /// The post-race menu's (`0x4BED90`).
    PostRace,
}

impl Origin {
    /// `0x430560`: the race flow's `+0x40`, set once the race is over.
    pub fn race_over(self) -> bool {
        self == Origin::PostRace
    }

    /// `0x4C0AA0`'s seek: `THE_PRESENT` to take unless the race is over.
    pub fn seek(self) -> Seek {
        Seek::new(self.race_over())
    }

    /// `0x4C0AA0`'s first mark: the last, the first once the race is over.
    pub fn opening(self, marks: &[Mark]) -> Option<usize> {
        opening_mark(marks, self.race_over())
    }

    /// `0x4A50E0`: the race flow's state after the replay, and whether the
    /// recorder holds the world (`[0x8650B8]+0x14`).
    pub fn leaves_to(self) -> (FlowState, bool) {
        if self.race_over() {
            (FlowState::PostRace, true)
        } else {
            (FlowState::Paused, false)
        }
    }
}

/// The race flow's states the replay passes through (`[0x8900D8]`, its
/// handlers at `0x80214C`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlowState {
    /// 1, `0x6038E0`: loading, `+8` the reason (3 a replay's seek).
    Loading,
    /// 5, `0x603E20`: a replay playing.
    Replaying,
    /// 6, `0x606730`: the pause.
    Paused,
    /// 7, `0x603EB0`: after the finish.
    PostRace,
}

impl FlowState {
    pub fn number(self) -> u32 {
        match self {
            FlowState::Loading => 1,
            FlowState::Replaying => 5,
            FlowState::Paused => 6,
            FlowState::PostRace => 7,
        }
    }

    fn of(number: u32) -> Option<FlowState> {
        Some(match number {
            1 => FlowState::Loading,
            5 => FlowState::Replaying,
            6 => FlowState::Paused,
            7 => FlowState::PostRace,
            _ => return None,
        })
    }
}

/// The race flow as the replay drives it: its state, `+8` and `+0x40`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flow {
    pub state: FlowState,
    /// `+8`: the loading state's reason.
    pub reason: u32,
    /// `+0x40` not 0.
    pub race_over: bool,
}

impl Flow {
    /// A message (`0x5F41E0(code, argument)`) in the replay's states:
    /// `0x606730` (6), `0x6038E0` (1) and `0x603E20` (5), the post-race's
    /// `0x603EB0` (7) for code 4 alone; anything else stays.
    pub fn message(&mut self, code: u32, argument: u32) {
        let to = match (self.state, code) {
            // Case 4: `0x603630(1)`.
            (FlowState::Paused | FlowState::Replaying | FlowState::PostRace, 4) => Some(1),
            // State 1's message 5: `0x603630(argument)` unless `+8` is 5.
            (FlowState::Loading, 5) if self.reason != 5 => Some(argument),
            // State 5's 0xC: `+0x40` 7, else 6.
            (FlowState::Replaying, 0xC) => Some(if self.race_over { 7 } else { 6 }),
            _ => None,
        };
        if let Some(state) = to.and_then(FlowState::of) {
            self.state = state;
        }
    }

    /// `0x4C0AA0` outside the post-race: `0x5F4240(5)`, message 8, 5.
    pub fn opened(&mut self) {
        if !self.race_over {
            self.message(8, 5);
        }
    }

    /// `0x4A4BF0` with no seek pending: `0x5F43B0(3)`.
    pub fn seek(&mut self) {
        self.reason = 3;
        self.message(4, 0);
    }

    /// `0x4C10B0`'s restore when not leaving: `0x5F43D0(5)`.
    pub fn restored(&mut self) {
        self.message(5, 5);
    }

    /// `0x4A50E0`.
    pub fn left(&mut self) {
        if !self.race_over {
            self.message(5, 6);
        } else if self.state == FlowState::Loading {
            self.message(5, 7);
        } else {
            self.message(0xC, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay::{duration_byte, duration_seconds, Controls, Playback, Recording, Step};
    use crate::replay_snapshots::{Moment, Store, Target};
    use std::rc::Rc;

    /// The flow under a mid-race replay: the pause, a seek's loading, the
    /// replay, a skip's loading, the replay, the exit's loading, the pause;
    /// after the finish, back to state 7 by either road.
    #[test]
    fn the_flow_runs_from_the_pause_back_to_it() {
        let mut flow = Flow {
            state: FlowState::Paused,
            reason: 0,
            race_over: Origin::Pause.race_over(),
        };
        let mut states = vec![flow.state];
        flow.opened();
        states.push(flow.state);
        for _ in 0..2 {
            flow.seek();
            states.push(flow.state);
            flow.restored();
            states.push(flow.state);
        }
        flow.seek();
        states.push(flow.state);
        flow.left();
        states.push(flow.state);
        let numbers: Vec<u32> = states.iter().map(|s| s.number()).collect();
        assert_eq!(numbers, [6, 6, 1, 5, 1, 5, 1, 6]);
        assert_eq!(flow.state, Origin::Pause.leaves_to().0);
        assert!(!Origin::Pause.leaves_to().1);
        // After the finish: no THE_PRESENT, so the exit's seek is none and
        // `0x5F41E0(0xC)` takes state 5 back to 7; with a seek pending
        // (state 1), message 5, 7.
        for pending in [false, true] {
            let mut flow = Flow {
                state: FlowState::PostRace,
                reason: 0,
                race_over: Origin::PostRace.race_over(),
            };
            flow.opened();
            assert_eq!(flow.state, FlowState::PostRace);
            flow.seek();
            flow.restored();
            assert_eq!(flow.state, FlowState::Replaying);
            if pending {
                flow.seek();
            }
            flow.left();
            assert_eq!(flow.state, FlowState::PostRace, "{pending}");
        }
        assert_eq!(Origin::PostRace.leaves_to(), (FlowState::PostRace, true));
        // The seeks: THE_PRESENT taken mid-race only; the marks.
        assert!(Origin::Pause.seek().capture_present);
        assert!(!Origin::PostRace.seek().capture_present);
        let marks = [
            Mark {
                seconds: 0.0,
                snapshot: 0,
            },
            Mark {
                seconds: 35.0,
                snapshot: 3,
            },
        ];
        assert_eq!(Origin::Pause.opening(&marks), Some(1));
        assert_eq!(Origin::PostRace.opening(&marks), Some(0));
    }

    // ---- A host race ----

    use crate::ai_mellow::Ground;
    use crate::ai_test_race::{Opponent, Role};
    use crate::test_track::Mode;
    use crate::vita_vehicle::{self, DriveInput, VehicleConfig, VehicleState};

    struct Flat(f32);
    impl Ground for Flat {
        fn under(&self, _point: [f32; 3]) -> Option<(f32, [f32; 3])> {
            Some((self.0, [0.0, 0.0, 1.0]))
        }
    }

    /// A race on the host: the player's car on the port's vehicle step,
    /// driven by the recorded controls, three racers on Bayview circuit
    /// 4001 (the port's racers, `ai_test_race`), and Bayview's traffic
    /// about the player; flat ground. Its world is everything a frame
    /// changes.
    struct HostRace {
        config: VehicleConfig,
        ground: Flat,
        network: crate::traffic_lanes::Network,
        traffic: crate::traffic::Traffic,
        world: HostWorld,
        /// The racers' steps on helpers, as the runtime's (item 62).
        pool: Option<crate::fork_join::ForkJoin>,
    }

    #[derive(Clone)]
    struct HostWorld {
        car: VehicleState,
        position: [f32; 2],
        racers: Vec<Opponent>,
        traffic: Option<crate::traffic::Checkpoint>,
        seconds: f32,
        frame: u32,
    }

    impl HostWorld {
        /// Every number a frame leaves, bit for bit.
        fn digest(&self, traffic: &crate::traffic::Traffic) -> Vec<u32> {
            let mut out = vec![
                self.frame,
                self.seconds.to_bits(),
                self.position[0].to_bits(),
                self.position[1].to_bits(),
                self.car.heading.to_bits(),
                self.car.longitudinal_speed.to_bits(),
                self.car.lateral_speed.to_bits(),
                self.car.yaw_rate.to_bits(),
                self.car.engine_rpm.to_bits(),
            ];
            for racer in &self.racers {
                out.extend(racer.position().map(f32::to_bits));
                out.extend(racer.velocity().map(f32::to_bits));
                let pose = racer.pose();
                out.extend(pose.axes.iter().flatten().map(|v| v.to_bits()));
            }
            for car in &traffic.cars {
                out.extend(format!("{:?}", car.position).bytes().map(u32::from));
            }
            out
        }
    }

    impl HostRace {
        fn new() -> Option<HostRace> {
            let read = |path: &str| std::fs::read(format!("../{path}")).ok();
            let globalb = read("nfsu2/GLOBAL/GLOBALB.BUN")?;
            let routes = read("nfsu2/TRACKS/ROUTESL4RA/Routes4001F.bin")?;
            let markers = read("nfsu2/TRACKS/ROUTESL4RA/TrackPosMarkersAll.bin")?;
            let free = read("nfsu2/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin")?;
            let paths = read("nfsu2/TRACKS/ROUTESL4RA/PathsFreeRoam.bin")?;
            let file = std::sync::Arc::new(crate::ai_route::parse_route_file(&routes).ok()?);
            let track = crate::test_track::Track::from_markers(
                &crate::test_track::parse_markers(&markers),
                4001,
            )?;
            let normalisers = crate::car_ratings::Normalisers::parse(&globalb)?;
            let mut racers = Vec::new();
            for (slot, name) in ["240SX", "RX8", "MUSTANGGT"].iter().enumerate() {
                let at = crate::car_suspension::find_record(&globalb, name)?;
                let record = &globalb[at..at + crate::car_suspension::RECORD_STRIDE];
                let grid = track.grid[slot + 1];
                racers.push(Opponent::new(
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
                    &Flat(grid.0[2]),
                )?);
            }
            let ground = Flat(track.grid[1].0[2]);
            let network = crate::traffic_lanes::Network::parse(&free).ok()?;
            let traffic = crate::traffic::Traffic::new(
                crate::traffic::models(&globalb),
                crate::traffic::free_roam_count(&globalb)?,
                crate::traffic::spacing(&globalb)?,
                crate::shops::parse_zones(&paths),
                7,
            );
            let config = crate::vita_vehicle::tests::canon_config();
            let (pole, heading) = track.grid[0];
            let car = VehicleState::at(0.0, heading, config.idle_rpm);
            Some(HostRace {
                config,
                ground,
                network,
                traffic,
                world: HostWorld {
                    car,
                    position: [pole[0], pole[1]],
                    racers,
                    traffic: None,
                    seconds: 0.0,
                    frame: 0,
                },
                pool: None,
            })
        }

        fn capture(&self) -> HostWorld {
            HostWorld {
                traffic: Some(self.traffic.checkpoint()),
                ..self.world.clone()
            }
        }

        fn restore(&mut self, world: &HostWorld) {
            self.world.clone_from(world);
            self.world.traffic = None;
            if let Some(traffic) = world.traffic.as_ref() {
                self.traffic.restore(traffic);
            }
        }

        /// One frame of `seconds` on `controls`.
        fn frame(&mut self, controls: &Controls, seconds: f32) {
            let world = &mut self.world;
            let steer = (f32::from(controls.steer) - 128.0) / 128.0;
            let input = DriveInput {
                throttle: if controls.throttle { 1.0 } else { 0.0 },
                brake_reverse: if controls.brake { 1.0 } else { 0.0 },
                handbrake: if controls.handbrake { 1.0 } else { 0.0 },
                steer: -steer,
                steer_angle: Some(-steer * 0.4),
                ..DriveInput::default()
            };
            for _ in 0..4 {
                vita_vehicle::step(
                    &mut world.car,
                    &self.config,
                    input,
                    [Some(-0.30); 4],
                    seconds / 4.0,
                );
                let [vx, vy] = world.car.world_velocity();
                world.position[0] += vx * seconds / 4.0;
                world.position[1] += vy * seconds / 4.0;
            }
            world.seconds += seconds;
            let t = world.seconds;
            let (stage, countdown) = if t < 3.0 { (3, 3.0 - t) } else { (4, 3.0 - t) };
            let ground = &self.ground;
            match &self.pool {
                Some(pool) => pool.each(&mut world.racers, &|_, racer| {
                    racer.frame(seconds, t, stage, countdown, ground)
                }),
                None => world
                    .racers
                    .iter_mut()
                    .for_each(|racer| racer.frame(seconds, t, stage, countdown, ground)),
            }
            let [vx, vy] = world.car.world_velocity();
            let player = crate::traffic::Player {
                position: world.position,
                height: self.ground.0,
                velocity: [vx, vy],
                heading: world.car.heading,
                half: [2.3, 0.95],
            };
            self.traffic.update(
                &self.network,
                &player,
                seconds,
                &mut |_, _| None,
                &mut crate::traffic::NoWorld,
            );
            world.frame += 1;
        }

        fn digest(&self) -> Vec<u32> {
            self.world.digest(&self.traffic)
        }
    }

    /// The race's controls and real frame time at a frame: the steering
    /// swept, the throttle mostly on, a brake now and then, the frame
    /// between 1/40 and 1/25 s.
    fn live_input(frame: u32) -> (Controls, f32) {
        let controls = Controls {
            steer: (128.0 + 90.0 * (frame as f32 * 0.05).sin()) as u8,
            throttle: frame % 97 < 80,
            brake: frame % 97 > 88,
            handbrake: frame % 251 == 7,
            ..Controls::default()
        };
        (controls, 0.025 + 0.015 * ((frame * 7 % 11) as f32 / 10.0))
    }

    /// A live frame as `main.rs` runs one: the snapshot's world made at
    /// its start when due, the frame on the quantised duration, then the
    /// snapshots and the record (`0x581050`).
    fn live_frame(
        race: &mut HostRace,
        recording: &mut Recording,
        store: &mut Store<HostWorld>,
        frame: u32,
    ) {
        let moment = Moment::next_of(recording);
        let mut pending = store.due(&moment).then(|| Rc::new(race.capture()));
        let (controls, real) = live_input(frame);
        let duration = duration_byte(real);
        race.frame(&controls, duration_seconds(duration));
        store.step(&moment, &mut || pending.take());
        assert!(recording.record(&controls, duration));
    }

    /// One replay session from the pause, as `main.rs` runs it: the screen
    /// opened (`Origin::Pause`), THE_PRESENT taken, the last mark sought;
    /// `play` frames played, a skip back and `play` again, then the exit:
    /// THE_PRESENT put back. Each frame played is checked against what the
    /// race had at that frame (`expected`, by frame).
    fn replay_from_pause(
        race: &mut HostRace,
        recording: &mut Recording,
        store: &mut Store<HostWorld>,
        expected: &[Vec<u32>],
        play: u32,
    ) -> (u32, Vec<u32>) {
        let origin = Origin::Pause;
        let marks = store.marks(recording.end_tick, |tick| recording.seconds_at(tick));
        let mut seek = origin.seek();
        let opening = origin.opening(&marks).expect("a mark");
        let mut now = 100.0f32;
        seek.request(Target::Snapshot(marks[opening].snapshot), now);
        let mut playback = Playback::start(recording);
        let mut played = 0;
        let mut skipped = false;
        let mut left = false;
        let mut away = Vec::new();
        for _ in 0..10_000 {
            now += 1.0 / 30.0;
            if seek.capture_present && store.present().is_none() {
                let world = Rc::new(race.capture());
                store.capture_present(&Moment::next_of(recording), world);
            }
            let pump = seek.pump(now, false, &mut || store.present().is_some());
            if let Some(snapshot) = pump.restore.and_then(|target| store.get(target)) {
                let world = Rc::clone(&snapshot.world);
                race.restore(&world);
                playback = playback.at(
                    recording,
                    snapshot.frame,
                    snapshot.tick,
                    &snapshot.reader,
                    snapshot.controls,
                );
                playback.transport.pause = false;
            }
            if pump.final_exit {
                left = true;
                break;
            }
            if seek.holding() {
                continue;
            }
            match playback.step(recording) {
                Step::Play { controls, seconds } => {
                    race.frame(&controls, seconds);
                    let frame = race.world.frame as usize;
                    assert_eq!(race.digest(), expected[frame], "the replay's frame {frame}");
                    played += 1;
                }
                Step::Hold => {}
            }
            if played == play && !skipped {
                skipped = true;
                let marks = store.marks(recording.end_tick, |tick| recording.seconds_at(tick));
                let index = crate::replay_snapshots::skip(&marks, playback.seconds, false)
                    .expect("a mark back");
                seek.request(Target::Snapshot(marks[index].snapshot), now);
            } else if (played >= 2 * play || playback.transport.pause) && !seek.exiting {
                away = race.digest();
                seek.exit(store.present().is_some(), now);
            }
        }
        assert!(left, "the replay left");
        assert_eq!(origin.leaves_to(), (FlowState::Paused, false));
        store.delete_present();
        (played, away)
    }

    /// A race paused at 40 s for a replay from the pause runs on, frame for
    /// frame, as one never paused: the player's car, the racers, the
    /// traffic and the clocks bit for bit, the recording's bytes and its
    /// snapshots the same; and the replay's frames are the race's. The one
    /// paused, live and in its replays, has its racers on helpers, the one
    /// it is held to in their order (item 62).
    #[test]
    fn a_race_resumed_after_a_replay_is_the_race_never_paused() {
        let Some(mut never) = HostRace::new() else {
            eprintln!("no game data; skipped");
            return;
        };
        let mut paused = HostRace::new().unwrap();
        paused.pool = Some(crate::fork_join::ForkJoin::new(
            2,
            crate::fork_join::HELPER_STACK,
            std::sync::Arc::new(|_| {}),
        ));
        const FRAMES: u32 = 30 * 70;
        let pause_at = 30 * 40;
        // The race never paused, every frame's digest kept.
        let mut recording = Recording::new(crate::replay::STREAM_BYTES);
        let mut store = Store::<HostWorld>::new();
        let mut expected = vec![never.digest()];
        for frame in 0..FRAMES {
            live_frame(&mut never, &mut recording, &mut store, frame);
            expected.push(never.digest());
        }
        // The same race, paused at 40 s and replayed from the pause, twice.
        let mut again = Recording::new(crate::replay::STREAM_BYTES);
        let mut store_again = Store::<HostWorld>::new();
        for frame in 0..FRAMES {
            if frame == pause_at || frame == pause_at + 300 {
                // The pause holds the world (no frame), the row is live.
                assert!(crate::race_pause::replay_live(
                    true,
                    store_again.instant_count(),
                    false
                ));
                let (played, away) =
                    replay_from_pause(&mut paused, &mut again, &mut store_again, &expected, 60);
                assert!(played >= 60, "{played}");
                // The replay left the world elsewhere: THE_PRESENT put it
                // back.
                assert_ne!(away, expected[frame as usize]);
                // Back in the pause: the world as it was.
                assert_eq!(paused.digest(), expected[frame as usize], "at {frame}");
            }
            live_frame(&mut paused, &mut again, &mut store_again, frame);
            assert_eq!(
                paused.digest(),
                expected[frame as usize + 1],
                "frame {} after the pause",
                frame + 1
            );
        }
        // The writer's bytes and place; the reader's is the replay's.
        assert_eq!(again.stream.written(), recording.stream.written());
        assert_eq!(again.stream.checkpoint(), recording.stream.checkpoint());
        assert_eq!(again.last, recording.last);
        assert_eq!(
            (again.end, again.end_tick),
            (recording.end, recording.end_tick)
        );
        let frames = |store: &Store<HostWorld>| -> Vec<(u32, i32)> {
            store.list().iter().map(|s| (s.frame, s.tick)).collect()
        };
        assert_eq!(frames(&store_again), frames(&store));
        assert!(store_again.present().is_none());
        // A race worth the name: traffic about, the racers and the car gone
        // round the lap.
        assert!(!paused.traffic.cars.is_empty());
        let start = HostRace::new().unwrap();
        for (racer, grid) in paused.world.racers.iter().zip(&start.world.racers) {
            let [x0, y0, _] = grid.position();
            let [x1, y1, _] = racer.position();
            assert!((x1 - x0).hypot(y1 - y0) > 100.0);
        }
        // The player's car weaves on its swept steering, still at speed.
        assert!(paused.world.car.longitudinal_speed > 5.0);
    }
}
