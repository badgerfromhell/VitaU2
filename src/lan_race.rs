//! A LAN race's rules on a console (item 203), apart from the sockets
//! (`net_session`) and the drawing: what this player's car sends, what a
//! remote racer's channels give its car, whose results and losses the race
//! has not been told yet, who meets whom, and the results page.
//!
//! The original's side is read in `tools/research-lan/REPORT.md`; what it
//! has no part in is marked ours.
//!
//! **Who says what.** A console judges its own player's race alone: a
//! remote racer's finish is its DRIVERFINISH, its points its SCORE, its loss
//! the server's result `0xC`. [`Referee`] hands each to the race once.
//!
//! **Contact** (`0x6097D0`, `0x593980`, `0x606CB0`). With the game's
//! collisions on, each console settles a hit between two cars on its own two
//! bodies; the remote one keeps what the hit left until its snapshots blend
//! it back ([`Racer::ended`]). With them off no two cars meet, though each still
//! meets the world. [`meets`] is the body's flag (`+0x190`).
//!
//! **An outrun's pages** (`0x4C0050`, `0x4C00C0`): the race's
//! (`UI_PostRace_TournResults.fng`, `0x4EA490`: each racer's place, the
//! place's points and its time in the lead), then on ACCEPT the series'
//! (`UI_PostRace_TournStandings.fng`, `0x4EA570`: the points held, a tie
//! the same place, `OverTime` shown for one at the points to win, `NEXT`
//! "Next Race" while another outrun follows, else "Quit").

use crate::ai_test_race::{Pose, RemoteInput, RemotePlace};
use crate::chassis_contact::PortBody;
use crate::feng::Changes;
use crate::lan_bridge::{axes_of_quat, quat_of_axes};
use crate::lan_outrun;
use crate::lan_screens::{self, text, PreRacePlayer, ResultsAsk, ResultsLine, ResultsView, Status};
use crate::language::Strings;
use crate::net_remote_car;
use crate::net_session::{
    self, client_state, host_state, Carry, GameView, OwnCar, Phase, Session, MODE_DRIFT,
    MODE_OUTRUN, MODE_STREET_X, RESULT_BLOWN, RESULT_FINISHED, RESULT_NONE, RESULT_TOTALED,
};
use crate::net_wire::{flags, ResultRow, RoomState};
use crate::race_results;
use crate::race_results::Column;
use crate::test_panel::{printf, Arg};

/// The race's ticks in a millisecond.
const TICKS_PER_MS: u32 = 4;
/// "%s disconnected" (`0x4EC4A0`).
pub const DISCONNECTED: u32 = 0x44AB_AC78;
/// The change of velocity a hit leaves on a remote car, m/s, past which its
/// snapshots start again from it (`0x5F8D40`).
pub const HIT_SPEED: f32 = 1.0;

/// This player's car as it stands this frame.
#[derive(Clone, Copy, Debug)]
pub struct Own {
    /// Its drawn origin, angles and rates, and the origin's velocity.
    pub body: PortBody,
    /// Its acceleration, m/s/s, smoothed (`0x5EF640`).
    pub acceleration: [f32; 3],
    /// The nitrous firing, and the bottle's seconds.
    pub nitrous: bool,
    pub charge: f32,
    /// Its reset's ghost running.
    pub ghost: bool,
    /// [`meets`].
    pub meets: bool,
    /// `C+0x434`: 0 reverse, 1 neutral, 2 first.
    pub gear: u8,
    /// The hydraulics' pressure.
    pub pressure: [f32; 4],
    /// The front wheels' angle, radians, left positive.
    pub steering: f32,
    /// The driver's pedals as the car takes them, 0 to 1.
    pub gas: f32,
    pub brake: f32,
    pub handbrake: f32,
    pub rpm: f32,
}

/// The car as CARSPAM takes it (`0x5EF640`'s sample): its drawn origin's
/// place and velocity (ours: the original sends the centre of gravity's; a
/// console knows the centre from the car, not another's fitted parts), its
/// spin about the world's axes, the steering word as a share of half a turn.
pub fn own_car(own: &Own) -> OwnCar {
    let state = own.body.car_state([0.0; 3]);
    let r = &state.rotation;
    let axes = [[r[0], r[1], r[2]], [r[4], r[5], r[6]], [r[8], r[9], r[10]]];
    let mut set = 0;
    for (on, flag) in [
        (own.nitrous, flags::NITROUS),
        (own.ghost, flags::GHOST),
        (own.meets, flags::COLLISION),
    ] {
        if on {
            set |= flag;
        }
    }
    OwnCar {
        position: state.position,
        rotation: quat_of_axes(axes),
        acceleration: own.acceleration,
        nitrous: own.charge,
        flags: set,
        drag_control: 0.0,
        velocity: state.velocity,
        angular_velocity: state.omega,
        gear: own.gear.min(7),
        hydraulics: own.pressure,
        steering: (own.steering / std::f32::consts::PI).clamp(-1.0, 1.0),
        gas: own.gas.clamp(0.0, 1.0),
        brake: own.brake.clamp(0.0, 1.0),
        handbrake: own.handbrake.clamp(0.0, 1.0),
        rpm: own.rpm,
    }
}

/// A steering share back as the driver's word (`D+0x1E0`).
fn steering_word(share: f32) -> u16 {
    if share.is_finite() {
        (share.clamp(-1.0, 1.0) * 32768.0) as i32 as u16
    } else {
        0
    }
}

/// What a remote racer's channels give its car at `now_ms`
/// (`Opponent::remote_frame`); no place once its snapshots are too old.
pub fn remote_input(session: &mut Session, slot: u8, now_ms: f64) -> RemoteInput {
    let place = session
        .remote_live(slot, now_ms)
        .then(|| session.remote_pose(slot, now_ms))
        .flatten()
        .map(|pose| RemotePlace {
            pose: Pose {
                origin: pose.position,
                axes: axes_of_quat(pose.rotation),
            },
            velocity: pose.velocity,
            spin: pose.angular_velocity,
        });
    let Some(remote) = session.remote(slot) else {
        return RemoteInput::default();
    };
    let controls = remote.controls.unwrap_or_default();
    let pose = remote.pose.unwrap_or_default();
    RemoteInput {
        place,
        steering_word: steering_word(controls.steering),
        gas: controls.gas,
        brake: controls.brake,
        handbrake: controls.handbrake,
        gear: remote.motion.map_or(1, |motion| motion.gear),
        rpm: controls.rpm,
        hydraulics: remote.hydraulics.unwrap_or_default(),
        nitrous: pose.flags & flags::NITROUS != 0,
        charge: pose.nitrous,
        ghost: pose.flags & flags::GHOST != 0,
    }
}

/// Another player's side of a LAN race, kept with its racer.
#[derive(Clone, Copy, Debug, Default)]
pub struct Racer {
    /// Its network slot.
    pub slot: u8,
    /// What its channels gave its car this frame.
    pub input: RemoteInput,
    /// A drift's points, as its SCORE or its result has them.
    pub points: f64,
    /// [`meets`], as its console last said (`flags::COLLISION`).
    pub meets: bool,
    /// Struck by another car this frame.
    pub struck: bool,
    /// Its result in.
    pub done: bool,
}

impl Racer {
    pub fn new(slot: u8) -> Racer {
        Racer {
            slot,
            ..Racer::default()
        }
    }

    /// Its frame from the session. `collisions` is the game's option, until
    /// its first snapshot says.
    pub fn take(&mut self, session: &mut Session, now_ms: f64, collisions: bool) {
        self.input = remote_input(session, self.slot, now_ms);
        self.struck = false;
        self.meets = session
            .remote(self.slot)
            .and_then(|remote| remote.pose)
            .map_or(collisions, |pose| pose.flags & flags::COLLISION != 0);
        if let Some(score) = session.remote_score(self.slot).filter(|_| !self.done) {
            self.points = f64::from(score.points);
        }
    }

    /// Its car ended the frame at `at`: with no snapshot carrying it, or
    /// struck by a car to another velocity ([`HIT_SPEED`]), its snapshots
    /// blend from there (`0x5F8D40`). Whether they do. The world's own
    /// touches leave the snapshots be (ours: a car carried past its last one
    /// into a wall would start again from the wall every frame).
    pub fn ended(&self, session: &mut Session, now_ms: f64, at: &RemotePlace) -> bool {
        let blend = self.input.place.is_none_or(|place| {
            let d: [f32; 3] = std::array::from_fn(|k| at.velocity[k] - place.velocity[k]);
            self.struck && d[0] * d[0] + d[1] * d[1] + d[2] * d[2] >= HIT_SPEED * HIT_SPEED
        });
        if blend {
            session.remote_moved(
                self.slot,
                now_ms,
                &net_remote_car::Pose {
                    position: at.pose.origin,
                    rotation: quat_of_axes(at.pose.axes),
                    velocity: at.velocity,
                    angular_velocity: at.spin,
                },
            );
        }
        blend
    }
}

/// Whether a car meets the other cars (the body's `+0x190`): the game's
/// collisions (COLLON, `0x6097D0`), until its result in a drift or Street X,
/// or a drag's blown engine or totaled car (`0x606CB0`), makes it a ghost.
pub fn meets(collisions: bool, mode: u8, result: u8) -> bool {
    collisions
        && !(result != RESULT_NONE
            && (matches!(mode, MODE_DRIFT | MODE_STREET_X)
                || matches!(result, RESULT_BLOWN | RESULT_TOTALED)))
}

/// This player's own result: none while its race runs (`over` once it does
/// not), its race's code where it has one (a blown engine's 8, a totaled
/// car's 9, the time up's 0xB), else a finish.
pub fn own_result(finished: bool, code: Option<u8>, over: bool) -> u8 {
    match (code, finished, over) {
        (Some(code), ..) => code,
        (None, true, _) => RESULT_FINISHED,
        (None, false, true) => net_session::RESULT_UNFINISHED,
        (None, false, false) => RESULT_NONE,
    }
}

/// An outrun's winner of the race before, on the pole of the next
/// (`lan_outrun::grid`): none before a series' first, when no one holds a
/// point.
pub fn outrun_pole(room: &RoomState) -> Option<u8> {
    let raced = room.results.iter().any(|row| row.points > 0);
    raced.then_some(room.leader)
}

/// The pre-race page (`UI_OLPreRaceStart.fng`, `0x4BC300`): the race's
/// players by slot, from this console's car on the grid until the host is
/// Ready (`0x4BC539`: its session state 5).
#[derive(Clone, Debug, Default)]
pub struct Grid {
    slots: Vec<u8>,
    rows: Vec<PreRacePlayer>,
}

impl Grid {
    /// The race's `players`, each its slot, name and car's text.
    pub fn new(mut players: Vec<(u8, String, String)>) -> Grid {
        players.sort_by_key(|&(slot, ..)| slot);
        Grid {
            slots: players.iter().map(|&(slot, ..)| slot).collect(),
            rows: players
                .into_iter()
                .map(|(_, name, car)| PreRacePlayer {
                    name,
                    car,
                    status: Status::default(),
                })
                .collect(),
        }
    }

    /// Each player as `room` has it now (`0x4A0360`). Whether the page is
    /// up.
    pub fn look(&mut self, room: &RoomState) -> bool {
        for (&slot, row) in self.slots.iter().zip(&mut self.rows) {
            row.status = grid_status(room, slot);
        }
        (host_state::STARTING..host_state::READY).contains(&room.host_state)
    }

    pub fn changes(&self, strings: &Strings) -> Changes {
        lan_screens::pre_race_changes(&self.rows, strings)
    }
}

/// A player's word on the pre-race page. The host's page tells each
/// console's own state (`0x4A0250`); a client's its own and the host's
/// (`0x4A02D0`), the other clients Waiting until the start is given, though
/// the port's room names theirs too.
fn grid_status(room: &RoomState, slot: u8) -> Status {
    const HOST: u8 = 0;
    let Some(member) = room.members.iter().find(|member| member.slot == slot) else {
        return Status::Disconnected;
    };
    let ready = if room.you == HOST || slot == HOST {
        member.state >= client_state::READY
    } else {
        room.start_ms.is_some()
    };
    if slot == room.you || ready {
        Status::Ready
    } else if room.you == HOST || slot == HOST {
        Status::Loading
    } else {
        Status::Waiting
    }
}

/// What the race has not been told yet.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// A remote racer's result in.
    Result(ResultRow),
    /// A racer out of the game: its car leaves the track.
    Gone(u8),
}

/// The remote racers' results and losses, each told once.
#[derive(Clone, Copy, Debug, Default)]
pub struct Referee {
    results: u32,
    gone: u32,
}

impl Referee {
    /// The room's news since the last look, the results in the order they
    /// came. Allocates only when there is some.
    pub fn look(&mut self, room: &RoomState) -> Vec<News> {
        let bit = |slot: u8| 1u32.checked_shl(u32::from(slot)).unwrap_or(0);
        let fresh = |results: u32, row: &ResultRow| {
            row.slot != room.you && row.result != RESULT_NONE && results & bit(row.slot) == 0
        };
        let left = |gone: u32, row: &ResultRow| {
            row.slot != room.you
                && gone & bit(row.slot) == 0
                && !room.members.iter().any(|member| member.slot == row.slot)
        };
        let mut news = Vec::new();
        if room.results.iter().any(|row| fresh(self.results, row)) {
            let mut rows: Vec<ResultRow> = room
                .results
                .iter()
                .filter(|row| fresh(self.results, row))
                .cloned()
                .collect();
            rows.sort_by_key(|row| row.order);
            for row in rows {
                self.results |= bit(row.slot);
                news.push(News::Result(row));
            }
        }
        for row in &room.results {
            if left(self.gone, row) {
                self.gone |= bit(row.slot);
                news.push(News::Gone(row.slot));
            }
        }
        news
    }
}

/// A result's time on the race's clock, ticks.
pub fn ticks(row: &ResultRow) -> u32 {
    row.race_ms.saturating_mul(TICKS_PER_MS)
}

/// How late another console's finish is heard at most, ticks: 5 s.
const HEARD_LATE: u32 = 20_000;

/// A time another console gives, `ms` from the go, on this one's race clock
/// at tick `now`, for what this player's race or save takes from it: never
/// after now nor further back than word of it may take (ours: any player may
/// say it finished at the go, which would leave the others none of their
/// 30 s, and a server that an outrun won took no time at all).
pub fn heard_ticks(ms: u32, now: u32) -> u32 {
    let ticks = ms.saturating_mul(TICKS_PER_MS);
    ticks.clamp(now.saturating_sub(HEARD_LATE), now).max(1)
}

/// "%s disconnected" for a racer lost.
pub fn disconnected_text(name: &str, strings: &Strings) -> String {
    printf(
        strings.resolve(DISCONNECTED),
        &[Arg::Text(name.to_string())],
    )
}

/// The results page's rows from the session's results, in the order shown
/// (`net_session::ranked`): `racer` gives a slot's place in the race's list
/// and its car's name in the language. An outrun's time is its time in the
/// lead.
pub fn result_rows(game: &GameView, racer: impl Fn(u8) -> (usize, String)) -> Vec<Shown> {
    let drift = game.settings.mode == MODE_DRIFT;
    let outrun = game.settings.mode == MODE_OUTRUN;
    game.results
        .iter()
        .enumerate()
        .map(|(at, row)| {
            let (racer, car) = racer(row.slot);
            Shown {
                result: row.result,
                held: if outrun { points_held(row) } else { 0 },
                row: race_results::Row {
                    rank: at as u32 + 1,
                    name: row.name.clone(),
                    car,
                    ticks: if outrun {
                        i64::from(row.best_lap_ms.saturating_mul(TICKS_PER_MS))
                    } else {
                        i64::from(ticks(row))
                    },
                    points: drift.then(|| f64::from(row.points)),
                    local: row.slot == game.you,
                    racer,
                },
            }
        })
        .collect()
}

/// A results row and its racer's result.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub row: race_results::Row,
    pub result: u8,
    /// Its points in an outrun's series.
    pub held: u8,
}

/// A row's points in an outrun's series.
fn points_held(row: &ResultRow) -> u8 {
    row.points.clamp(0, i32::from(u8::MAX)) as u8
}

/// "Lead Time" (`0x4EA490`), the race's page's time column.
const LEAD_TIME: u32 = 0xA405_18E9;
/// "Next Race" and "Quit" (`0x4EA570`).
const NEXT_RACE: u32 = 0x23F3_59B8;
const QUIT: u32 = 0x2249_36F4;

/// Where an outrun's series stands on its pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Series {
    /// The page shown is the standings, not the race's results.
    pub standings: bool,
    /// Another outrun follows.
    pub goes_on: bool,
    /// It goes on for a tie at the points to win.
    pub overtime: bool,
}

/// An outrun's page over the online parts ([`results_changes`]'s).
pub fn outrun_changes(
    rows: &[Shown],
    series: Series,
    view: &ResultsView,
    strings: &Strings,
) -> Changes {
    let mut changes = Changes::default();
    if series.standings {
        let mut order: Vec<&Shown> = rows.iter().collect();
        order.sort_by_key(|shown| std::cmp::Reverse(shown.held));
        let listed: Vec<(u32, &race_results::Row)> = order
            .iter()
            .map(|shown| {
                let above = rows.iter().filter(|other| other.held > shown.held).count();
                (above as u32 + 1, &shown.row)
            })
            .collect();
        race_results::write_rows_with(&mut changes, &listed, &[Column::Points], &|at| {
            order.get(at).map_or(0, |shown| u32::from(shown.held))
        });
        changes.object("OVERTIME").hidden = Some(!series.overtime);
    } else {
        let listed: Vec<(u32, &race_results::Row)> = rows
            .iter()
            .map(|shown| (shown.row.rank, &shown.row))
            .collect();
        let columns = [Column::Time, Column::Points];
        race_results::write_rows_with(&mut changes, &listed, &columns, &|at| {
            u32::from(lan_outrun::points(at as u8 + 1))
        });
        // A racer still in it has neither yet.
        for (at, _) in rows
            .iter()
            .enumerate()
            .filter(|(_, shown)| shown.result == RESULT_NONE)
        {
            for name in ["Time_Data", "PLAYER_POINT_DATA"] {
                changes.object(&format!("{name}_{}", at + 1)).text = Some(String::new());
            }
        }
        changes.object("HEADER_TEXT_3").text = strings.get(LEAD_TIME).map(str::to_string);
    }
    lay_online(&mut changes, view, strings);
    if series.standings {
        let next = if series.goes_on { NEXT_RACE } else { QUIT };
        changes.object("NEXT").text = strings.get(next).map(str::to_string);
    }
    changes
}

/// The time column's text where it is not the row's own time or points
/// (ours: the original writes its table's time for every racer, 0 for one
/// with none): the result's word as the race's board has it
/// (`race_board::result_key`), nothing for a racer still racing.
fn cell(shown: &Shown, strings: &Strings) -> Option<String> {
    match shown.result {
        RESULT_FINISHED => None,
        RESULT_NONE => Some(String::new()),
        // A drift not finished keeps its points.
        net_session::RESULT_UNFINISHED if shown.row.points.is_some() => None,
        result => Some(
            strings
                .get(crate::race_board::result_key(result))
                .unwrap_or_default()
                .to_string(),
        ),
    }
}

/// `UIOnlinePostRaceResults`: the offline results' rows, each time column as
/// [`cell`] has it, under the online parts (`lan_screens::results_changes`).
pub fn results_changes(rows: &[Shown], view: &ResultsView, strings: &Strings) -> Changes {
    let plain: Vec<race_results::Row> = rows.iter().map(|shown| shown.row.clone()).collect();
    let mut changes = race_results::results_changes(&plain, strings);
    for (at, shown) in rows.iter().take(race_results::ROWS).enumerate() {
        if let Some(text) = cell(shown, strings) {
            changes.object(&format!("Time_Data_{}", at + 1)).text = Some(text);
        }
    }
    lay_online(&mut changes, view, strings);
    changes
}

/// The online parts of a results page (`lan_screens::results_changes`) over
/// `changes`.
fn lay_online(changes: &mut Changes, view: &ResultsView, strings: &Strings) {
    let online = lan_screens::results_changes(view, strings);
    for (hash, object) in online.by_hash {
        let into = changes.by_hash.entry(hash).or_default();
        if object.text.is_some() {
            into.text = object.text;
        }
        if object.script.is_some() {
            into.script = object.script;
        }
    }
}

/// The HUD's messages' object (`0x4F8080`'s first, at the top left of the
/// race's HUD: its own text there is "... DISCONNECTED").
pub const HUD_LINE: &str = "ONLINE_DATA_01";

/// The queued messages of a line, each shown for its time.
#[derive(Clone, Debug)]
pub struct Messages {
    queue: std::collections::VecDeque<String>,
    /// The most that wait, and each one's time, ms.
    most: usize,
    each_ms: f64,
    /// When the first one goes; 0 not yet shown.
    until: f64,
}

impl Messages {
    /// The HUD's: four, 1.5 s each (`0x4F8080`).
    pub fn hud() -> Messages {
        Messages::new(4, 1500.0)
    }

    /// The results page's: five, 2 s each (`0x4F3EA0`).
    pub fn page() -> Messages {
        Messages::new(5, 2000.0)
    }

    fn new(most: usize, each_ms: f64) -> Messages {
        Messages {
            queue: std::collections::VecDeque::new(),
            most,
            each_ms,
            until: 0.0,
        }
    }

    /// One more (`0x4EC4A0`, `0x4E9470`): with the queue full the one shown
    /// makes way.
    pub fn push(&mut self, text: String) {
        if self.queue.len() > self.most {
            self.queue.pop_front();
            self.until = 0.0;
        }
        self.queue.push_back(text);
    }

    /// The one shown at `now_ms`.
    pub fn shown(&mut self, now_ms: f64) -> Option<&str> {
        if self.until != 0.0 && now_ms >= self.until {
            self.queue.pop_front();
            self.until = 0.0;
        }
        if self.until == 0.0 && !self.queue.is_empty() {
            self.until = now_ms + self.each_ms;
        }
        self.queue.front().map(String::as_str)
    }
}
/// Whether the restart asked of this client at `asked` has gone unanswered
/// for its 15 s (`0x5FE4A6`), which leaves the game as its No does
/// (`0x4E9A20`, `0x609750`).
pub fn restart_unanswered(asked: f64, now_ms: f64) -> bool {
    now_ms - asked >= crate::net_session::RESTART_ANSWER_MS
}

/// How long a console that must start itself again waits for the others to
/// have its last word, ms (ours: the original loads with its network alive).
pub const DEPART_MS: f64 = 1_000.0;

/// Whether a console told to load at `since` goes now: once everything sent
/// is acked (`Session::settled`), or the wait is over.
pub fn departs(since: f64, now_ms: f64, settled: bool) -> bool {
    settled || now_ms - since >= DEPART_MS
}

/// A console told to start itself again, for the race or back to the room
/// ([`departs`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct Leaving(Option<f64>);

impl Leaving {
    /// Told at `now_ms`; told again, it waits no longer for it.
    pub fn told(&mut self, now_ms: f64) {
        self.0.get_or_insert(now_ms);
    }

    pub fn waits(&self) -> bool {
        self.0.is_some()
    }

    /// The session it goes with, once it goes, as it is by then
    /// ([`to_race`]); none if it has left the game meanwhile.
    pub fn goes(&mut self, now_ms: f64, session: &Session) -> Option<Carry> {
        if !departs(self.0?, now_ms, session.settled()) {
            return None;
        }
        self.0 = None;
        session.carry()
    }
}

/// Whether a console leaving with `carry` goes to its race, else to its
/// room: a race called may be called off while the console waits to go, its
/// last other player gone.
pub fn to_race(carry: &Carry) -> bool {
    carry.room.phase != Phase::Room as u8
}

/// The seconds a LAN race's clock takes this frame: up to the time since the
/// go on the session's shared clock, `since_start` seconds into the count of
/// `count` seconds. A long frame, whose time the world drops past 50 ms,
/// and a world held still cost the race no time, so every console's finish
/// is on one clock (ours: the original's clock is the machine's own time).
pub fn clock_step(clock: Option<f32>, since_start: f64, count: f32) -> f32 {
    clock.map_or(0.0, |clock| {
        (since_start - f64::from(count) - f64::from(clock)).max(0.0) as f32
    })
}

/// The Jump Camera's option in a race, `set` the player's: none over a
/// network, neither a jump's nor a hard hit's (`0x5F1EE0`), as its slowed
/// time would run on this console alone.
pub fn jump_camera(set: f32, networked: bool) -> f32 {
    if networked {
        0.0
    } else {
        set
    }
}

/// The results page while it is up.
#[derive(Clone, Debug)]
pub struct Page {
    pub messages: Messages,
    /// What it draws, made again every [`REFRESH_MS`] and at each event.
    pub rows: Vec<Shown>,
    pub view: ResultsView,
    /// An outrun's, none in any other race.
    pub series: Option<Series>,
    fresh_until: f64,
}

/// How often the page reads the session again, ms.
const REFRESH_MS: f64 = 200.0;

impl Default for Page {
    fn default() -> Page {
        Page {
            messages: Messages::page(),
            rows: Vec::new(),
            view: ResultsView::default(),
            series: None,
            fresh_until: 0.0,
        }
    }
}

impl Page {
    /// Whether the rows and the line are to be made again now.
    pub fn stale(&self, now_ms: f64) -> bool {
        now_ms >= self.fresh_until
    }

    /// The rows and the line made again from the session's game; `asked` the
    /// host's restart waiting for this client's answer, `racer` as
    /// [`result_rows`] takes it.
    pub fn refresh(
        &mut self,
        game: &GameView,
        now_ms: f64,
        asked: bool,
        racer: impl Fn(u8) -> (usize, String),
    ) {
        self.fresh_until = now_ms + REFRESH_MS;
        // The next race's start clears the game's results: the page keeps
        // its rows until this console goes.
        if !game.results.is_empty() || self.rows.is_empty() {
            self.rows = result_rows(game, racer);
            if game.settings.mode == MODE_OUTRUN {
                let held = self.rows.iter().map(|shown| shown.held);
                let setting = game.settings.outrun_points;
                let series = self.series.get_or_insert_with(Series::default);
                series.goes_on =
                    game.members.len() >= 2 && !lan_outrun::series_over(held.clone(), setting);
                series.overtime = lan_outrun::overtime(held, setting);
            }
        }
        self.view = self.look(game, now_ms, asked);
    }

    /// The page at `now_ms`: the queued messages first, then "Waiting for
    /// final server results" while a racer races, then the next race's
    /// seconds (`0x4E9210`).
    fn look(&mut self, game: &GameView, now_ms: f64, asked: bool) -> ResultsView {
        let line = match (self.messages.shown(now_ms), game.phase, game.deadline_ms) {
            (Some(text), ..) => ResultsLine::Message(text.to_string()),
            (None, Phase::Results, Some(at)) => {
                let left = ((at - now_ms) / 1000.0).max(0.0);
                // `0x4E9210`: nothing in the last second.
                if left <= 1.0 {
                    ResultsLine::None
                } else {
                    ResultsLine::NextRace(left as u32)
                }
            }
            (None, Phase::Racing, _) => ResultsLine::WaitingFinal,
            _ => ResultsLine::None,
        };
        ResultsView {
            // The host restarts once every result is in (`0x5FE500`; the
            // session's rule).
            host: game.is_host && game.phase == Phase::Results && game.members.len() >= 2,
            outrun: game.settings.mode == MODE_OUTRUN,
            line,
            restart_asked: asked && !game.is_host,
        }
    }

    /// A press on the page. An outrun's ACCEPT turns to the standings, BACK
    /// from them, and theirs leaves once the series is over; while it goes
    /// on the next race comes by itself (ours: `0x5F41E0`'s event 9 has
    /// nothing to do before it).
    pub fn press(&mut self, input: crate::front_end_menu::Input) -> Option<ResultsAsk> {
        use crate::front_end_menu::Input;
        let Some(series) = self.series.as_mut() else {
            return lan_screens::results_input(&self.view, input);
        };
        match input {
            Input::Accept if !series.standings => series.standings = true,
            Input::Accept if !series.goes_on => return Some(ResultsAsk::Quit),
            Input::Back => series.standings = false,
            _ => {}
        }
        None
    }

    /// What the help bar shows on it beside the package's Continue: the
    /// host's Restart (`0x4E9640`, `0x1000000`), a client none.
    pub fn help_bits(&self) -> u32 {
        if self.view.host && !self.view.outrun {
            0x100_0000
        } else {
            0
        }
    }

    /// The package it is drawn on.
    pub fn page(&self) -> race_results::Page {
        match self.series {
            None => race_results::Page::Results,
            Some(series) if series.standings => race_results::Page::TournStandings,
            Some(_) => race_results::Page::TournResults,
        }
    }

    /// What it draws there.
    pub fn changes(&self, strings: &Strings) -> Changes {
        match self.series {
            None => results_changes(&self.rows, &self.view, strings),
            Some(series) => outrun_changes(&self.rows, series, &self.view, strings),
        }
    }
}

/// The host's restart asked of a client (`0x4E97E0`'s dialog,
/// `OL_RESTART_REQUESTED`): the in-game dialog's words and buttons, OK
/// focused. Its changes are `race_results::dialog_changes`' with this body.
pub fn restart_dialog(pulse_ms: f32, strings: &Strings) -> Changes {
    let mut changes =
        race_results::dialog_changes(race_results::Ask::Restart, true, pulse_ms, strings);
    changes
        .by_hash
        .entry(crate::photo_shoot::question::BODY)
        .or_default()
        .text = Some(strings.resolve(text::RESTART_REQUESTED).to_string());
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feng::feng_hash;
    use crate::front_end_menu::Input;
    use crate::net_session::{MODE_CIRCUIT, MODE_DRAG, RESULT_DISCONNECTED, RESULT_UNFINISHED};
    use crate::net_wire::{GameSettings, RoomMember};

    fn row(slot: u8, result: u8, order: u8) -> ResultRow {
        ResultRow {
            slot,
            name: format!("P{slot}"),
            result,
            race_ms: 60_000 + u32::from(slot),
            best_lap_ms: 0,
            points: 100 * i32::from(slot),
            order,
        }
    }

    fn member(slot: u8) -> RoomMember {
        RoomMember {
            slot,
            name: format!("P{slot}"),
            ready: true,
            state: 7,
            ping_ms: 20,
            car: true,
        }
    }

    fn room(rows: Vec<ResultRow>, members: &[u8]) -> RoomState {
        RoomState {
            id: 1,
            settings: GameSettings::default(),
            locked: false,
            seed: 0,
            you: 0,
            host_state: 6,
            phase: 0,
            countdown_ms: None,
            start_ms: Some(0),
            deadline_ms: None,
            results: rows,
            leader: crate::net_wire::NO_LEADER,
            members: members.iter().map(|&slot| member(slot)).collect(),
        }
    }

    fn game(mode: u8, phase: Phase, host: bool, results: Vec<ResultRow>) -> GameView {
        GameView {
            id: 1,
            settings: GameSettings {
                mode,
                ..Default::default()
            },
            locked: false,
            seed: 0,
            you: 0,
            is_host: host,
            phase,
            host_state: 6,
            own_state: 7,
            countdown: None,
            start_ms: None,
            deadline_ms: None,
            can_start: false,
            members: vec![member(0), member(1)],
            results,
        }
    }

    #[test]
    fn each_result_and_loss_is_told_once_in_the_order_they_came() {
        let mut referee = Referee::default();
        let none = |slot| row(slot, RESULT_NONE, 0);
        assert!(referee
            .look(&room(vec![none(0), none(1), none(2)], &[0, 1, 2]))
            .is_empty());
        // Slot 2 finishes, then slot 1 is lost: its result and its car.
        let rows = vec![
            row(0, RESULT_FINISHED, 1),
            row(1, RESULT_DISCONNECTED, 3),
            row(2, RESULT_FINISHED, 2),
        ];
        let news = referee.look(&room(rows.clone(), &[0, 2]));
        assert_eq!(
            news,
            vec![
                News::Result(rows[2].clone()),
                News::Result(rows[1].clone()),
                News::Gone(1)
            ]
        );
        assert!(referee.look(&room(rows.clone(), &[0, 2])).is_empty());
        // A finished racer leaving keeps its result, its car gone.
        assert_eq!(referee.look(&room(rows, &[0])), vec![News::Gone(2)]);
    }

    #[test]
    fn a_full_line_drops_the_message_shown() {
        let mut line = Messages::hud();
        assert_eq!(line.shown(0.0), None);
        for text in ["a", "b", "c", "d", "e"] {
            line.push(text.into());
        }
        assert_eq!(line.shown(10.0), Some("a"));
        line.push("f".into());
        assert_eq!(line.shown(20.0), Some("b"));
        assert_eq!(line.shown(1519.0), Some("b"));
        assert_eq!(line.shown(1520.0), Some("c"));
    }

    #[test]
    fn collisions_stop_at_a_drifts_result_and_a_drags_end() {
        assert!(!meets(false, MODE_CIRCUIT, RESULT_NONE));
        assert!(meets(true, MODE_CIRCUIT, RESULT_FINISHED));
        assert!(meets(true, MODE_DRIFT, RESULT_NONE));
        assert!(!meets(true, MODE_DRIFT, RESULT_FINISHED));
        assert!(!meets(true, MODE_STREET_X, RESULT_UNFINISHED));
        assert!(meets(true, MODE_DRAG, RESULT_FINISHED));
        assert!(!meets(true, MODE_DRAG, RESULT_BLOWN));
        assert!(!meets(true, MODE_DRAG, RESULT_TOTALED));
    }

    #[test]
    fn the_car_sent_is_the_drawn_origin_and_its_steering_comes_back() {
        let own = Own {
            body: PortBody {
                origin: [10.0, 20.0, 3.0],
                heading: 1.0,
                pitch: 0.1,
                roll: -0.05,
                yaw_rate: 0.4,
                pitch_rate: 0.0,
                roll_rate: 0.0,
                origin_velocity: [12.0, 5.0, -1.0],
                wheels_in_contact: 4,
                previous_contacts: 4,
            },
            acceleration: [1.0, 2.0, 3.0],
            nitrous: true,
            charge: 2.5,
            ghost: false,
            meets: true,
            gear: 3,
            pressure: [0.0, 1.0, 0.0, 0.5],
            steering: -0.6,
            gas: 0.8,
            brake: 1.4,
            handbrake: 0.0,
            rpm: 6500.0,
        };
        let car = own_car(&own);
        assert_eq!(car.position, own.body.origin);
        for (sent, own) in car.velocity.iter().zip(own.body.origin_velocity) {
            assert!((sent - own).abs() < 1e-4);
        }
        assert_eq!(car.flags, flags::NITROUS | flags::COLLISION);
        assert_eq!((car.gear, car.brake), (3, 1.0));
        // The car's axes as the body's angles have them.
        let axes = axes_of_quat(car.rotation);
        let turned = crate::chassis_contact::rotation_matrix(1.0, 0.1, -0.05);
        for (row, axis) in axes.iter().enumerate() {
            for (k, value) in axis.iter().enumerate() {
                assert!((value - turned[row * 4 + k]).abs() < 1e-4, "{row} {k}");
            }
        }
        // The word: a right turn, the radians again within a word.
        let word = steering_word(car.steering);
        let back = crate::ai_racer::steering_radians(word);
        assert!((back - own.steering).abs() < 2e-4, "{back}");
        assert_eq!(steering_word(f32::NAN), 0);
    }

    #[test]
    fn the_line_says_its_messages_then_the_wait_then_the_next_race() {
        let mut page = Page::default();
        let racer = |slot: u8| (usize::from(slot), String::new());
        let racing = game(MODE_CIRCUIT, Phase::Racing, true, Vec::new());
        page.messages.push("P1 disconnected".into());
        page.messages.push("P2 disconnected".into());
        assert!(page.stale(1000.0));
        page.refresh(&racing, 1000.0, false, racer);
        assert!(!page.stale(1100.0));
        let message = |text: &str| ResultsLine::Message(text.into());
        assert_eq!(page.view.line, message("P1 disconnected"));
        assert!(!page.view.host, "no restart until every result is in");
        page.refresh(&racing, 3000.0, false, racer);
        assert_eq!(page.view.line, message("P2 disconnected"));
        page.refresh(&racing, 5000.0, false, racer);
        assert_eq!(page.view.line, ResultsLine::WaitingFinal);
        let mut done = game(MODE_CIRCUIT, Phase::Results, true, Vec::new());
        done.deadline_ms = Some(20_000.0);
        page.refresh(&done, 7_500.0, false, racer);
        assert_eq!(page.view.line, ResultsLine::NextRace(12));
        assert_eq!(page.press(Input::Reset), Some(ResultsAsk::Restart));
        assert_eq!(page.press(Input::Accept), Some(ResultsAsk::Quit));
        page.refresh(&done, 19_500.0, false, racer);
        assert_eq!(page.view.line, ResultsLine::None);
        // A host alone has nobody to restart with.
        done.members.pop();
        page.refresh(&done, 8_000.0, false, racer);
        assert!(!page.view.host);
        // The restart asked of a client, its No the page's Back; unanswered
        // for 15 s it leaves the game.
        done.is_host = false;
        done.results = vec![row(0, 1, 1), row(1, 1, 2)];
        page.refresh(&done, 8_500.0, false, racer);
        done.results.clear();
        page.refresh(&done, 9_000.0, true, racer);
        assert_eq!(page.rows.len(), 2, "the finished race's rows stay");
        assert_eq!(
            page.press(Input::Back),
            Some(ResultsAsk::RestartAnswer(false))
        );
        assert_eq!(
            page.press(Input::Accept),
            Some(ResultsAsk::RestartAnswer(true))
        );
        assert!(!restart_unanswered(8_000.0, 22_999.0));
        assert!(restart_unanswered(8_000.0, 23_000.0));
    }

    #[test]
    fn the_host_s_bar_says_restart() {
        let racer = |slot: u8| (usize::from(slot), String::new());
        let mut page = Page::default();
        let mut done = game(MODE_CIRCUIT, Phase::Results, true, Vec::new());
        page.refresh(&done, 0.0, false, racer);
        assert_eq!(page.help_bits(), 0x100_0000);
        done.is_host = false;
        page.refresh(&done, 0.0, false, racer);
        assert_eq!(page.help_bits(), 0);
        let mut page = Page::default();
        let series = game(MODE_OUTRUN, Phase::Results, true, Vec::new());
        page.refresh(&series, 0.0, false, racer);
        assert_eq!(page.help_bits(), 0, "an outrun has no Restart");
    }

    #[test]
    fn a_console_goes_once_the_others_have_heard() {
        assert!(departs(500.0, 500.0, true));
        assert!(!departs(500.0, 1_499.0, false));
        assert!(
            departs(500.0, 1_500.0, false),
            "a console gone holds nobody"
        );
    }

    /// The race's clock through a 0.4 s frame and a second held still: on
    /// the shared clock again at the next step, and never back.
    #[test]
    fn the_race_s_clock_is_the_shared_one() {
        let count = crate::race_hud::Countdown::new().length();
        assert!((count - 2.7).abs() < 1e-6);
        assert_eq!(clock_step(None, 9.0, count), 0.0, "not before the go");
        let mut clock = 0.0f32;
        for at in [2.71, 2.744, 3.144, 3.178, 4.178, 4.2] {
            clock += clock_step(Some(clock), at, count);
            assert!(
                (f64::from(clock) - (at - 2.7)).abs() < 1e-5,
                "{at}: {clock}"
            );
        }
        assert_eq!(clock_step(Some(5.0), 4.2, count), 0.0);
    }

    #[test]
    fn no_jump_camera_over_a_network() {
        assert_eq!(jump_camera(1.0, true), 0.0);
        assert_eq!(jump_camera(1.0, false), 1.0);
        assert_eq!(jump_camera(0.0, false), 0.0);
    }

    #[test]
    fn a_blown_engine_is_told_as_one() {
        // The race's own code first: a race lost has a time at its end too.
        assert_eq!(own_result(true, Some(RESULT_BLOWN), true), RESULT_BLOWN);
        assert_eq!(own_result(true, None, true), RESULT_FINISHED);
        assert_eq!(own_result(false, None, true), RESULT_UNFINISHED);
        assert_eq!(own_result(false, None, false), RESULT_NONE);
    }

    #[test]
    fn an_outrun_s_pages_are_the_race_then_the_series() {
        use crate::net_session::{RESULT_LOST, RESULT_WON};
        let out = |slot: u8, result: u8, place: u8, points: i32| ResultRow {
            points,
            best_lap_ms: 1000 * u32::from(slot),
            ..row(slot, result, place)
        };
        let mut done = game(MODE_OUTRUN, Phase::Results, true, Vec::new());
        done.settings.outrun_points = 1;
        done.results = vec![
            out(1, RESULT_WON, 1, 20),
            out(0, RESULT_LOST, 2, 12),
            out(2, RESULT_LOST, 3, 20),
        ];
        let racer = |slot: u8| (usize::from(slot), "350Z".to_string());
        let mut page = Page::default();
        page.refresh(&done, 1_000.0, false, racer);
        assert_eq!(page.page(), race_results::Page::TournResults);
        assert_eq!(page.press(Input::Reset), None, "no Restart in an outrun");
        let on_first = page.clone();
        assert_eq!(page.press(Input::Accept), None);
        assert_eq!(page.page(), race_results::Page::TournStandings);
        // Two at the points to win: on, in overtime.
        let tied = page.series.unwrap();
        assert!(tied.goes_on && tied.overtime);
        assert_eq!(
            page.press(Input::Accept),
            None,
            "the next one comes by itself"
        );
        let on_second = page.clone();
        // The next one's start clears the results: the page keeps its.
        done.results.clear();
        page.refresh(&done, 2_000.0, false, racer);
        assert_eq!(page.rows.len(), 3);
        // One alone at the points: over, and ACCEPT leaves.
        done.results = vec![out(1, RESULT_WON, 1, 30), out(0, RESULT_LOST, 2, 18)];
        page.refresh(&done, 3_000.0, false, racer);
        assert!(!page.series.unwrap().goes_on);
        assert_eq!(page.press(Input::Accept), Some(ResultsAsk::Quit));
        assert_eq!(page.press(Input::Back), None);
        assert_eq!(page.page(), race_results::Page::TournResults);

        use crate::feng::rest_check::{fonts_and_strings, package};
        let Some((_, strings)) = fonts_and_strings() else {
            return;
        };
        let text = |changes: &Changes, name: &str| {
            changes
                .by_hash
                .get(&feng_hash(name))
                .and_then(|change| change.text.clone())
                .unwrap_or_default()
        };
        let race = on_first.changes(&strings);
        assert_eq!(text(&race, "HEADER_TEXT_3"), "Lead Time");
        assert_eq!(text(&race, "PLAYER_DATA_1"), "P1");
        assert_eq!(text(&race, "Time_Data_1").trim(), "1.00");
        assert_eq!(text(&race, "PLAYER_POINT_DATA_2"), "6");
        let series = on_second.changes(&strings);
        let ranks = [1, 2, 3].map(|n| text(&series, &format!("RANKING_DATA_{n}")));
        assert_eq!(ranks, ["1", "1", "3"]);
        assert_eq!(text(&series, "PLAYER_POINT_DATA_3"), "12");
        assert_eq!(text(&series, "NEXT"), "Next Race");
        assert_eq!(
            text(&page_of(&page, true).changes(&strings), "NEXT"),
            "Quit"
        );
        // The packages hold what the pages write.
        let holds = |name: &str, hash: u32| {
            package(race_results::BUNDLE, name)
                .is_some_and(|p| p.objects.iter().any(|object| object.hash == hash))
        };
        if package(race_results::BUNDLE, race_results::TOURN_RESULTS).is_some() {
            for name in ["HEADER_TEXT_3", "OL_COUNTDOWN_TIMER", "Time_Data_1"] {
                assert!(
                    holds(race_results::TOURN_RESULTS, feng_hash(name)),
                    "{name}"
                );
            }
            for name in [
                "OVERTIME",
                "NEXT",
                "OL_COUNTDOWN_TIMER",
                "PLAYER_POINT_DATA_1",
            ] {
                assert!(
                    holds(race_results::TOURN_STANDINGS, feng_hash(name)),
                    "{name}"
                );
            }
        }
    }

    /// The pre-race page as the host's console and a client's have it, up
    /// until the host is Ready, every row in its place on the package.
    #[test]
    fn the_players_waited_for_stand_on_the_pre_race_page() {
        use Status::*;
        let words = |grid: &Grid| grid.rows.iter().map(|row| row.status).collect::<Vec<_>>();
        let players = [2u8, 0, 1]
            .map(|slot| (slot, format!("P{slot}"), format!("Car {slot}")))
            .to_vec();
        let mut grid = Grid::new(players);
        let mut room = room(Vec::new(), &[0, 1, 2]);
        room.start_ms = None;
        room.host_state = host_state::WAITING;
        for (member, state) in room.members.iter_mut().zip([
            client_state::READY,
            client_state::LOADING,
            client_state::READY,
        ]) {
            member.state = state;
        }
        assert!(grid.look(&room));
        assert_eq!(words(&grid), [Ready, Loading, Ready], "the host's");
        room.you = 2;
        room.members[0].state = client_state::LOADING;
        assert!(grid.look(&room));
        assert_eq!(words(&grid), [Loading, Waiting, Ready], "a client's");
        room.members.remove(1);
        room.members[0].state = client_state::READY;
        assert!(grid.look(&room));
        assert_eq!(words(&grid), [Ready, Disconnected, Ready]);
        let Some((fonts, strings)) = crate::feng::rest_check::fonts_and_strings() else {
            return;
        };
        let package =
            crate::feng::rest_check::package(lan_screens::IN_GAME_BUNDLE, lan_screens::PRE_RACE)
                .expect("the page");
        let quads = crate::feng::quads(&package, &grid.changes(&strings), &fonts, &strings);
        let drawn = |name: String| {
            let hash = feng_hash(&name);
            let at = package.objects.iter().position(|each| each.hash == hash);
            crate::fe_touch::object_rect(&quads, at.expect("the object")).is_some()
        };
        for n in 1..=6 {
            for name in ["Player_Data", "Car_Data", "Time_Data"] {
                assert_eq!(drawn(format!("{name}_{n}")), n <= 3, "{name}_{n}");
            }
        }
        room.host_state = host_state::READY;
        assert!(!grid.look(&room), "down once the host is Ready");
    }

    #[test]
    fn the_first_outrun_has_no_winner_for_its_pole() {
        let mut first = room(vec![row(0, RESULT_NONE, 0)], &[0, 1]);
        first.leader = 1;
        assert_eq!(outrun_pole(&first), None, "slot 0 holds none");
        first.results.push(row(1, RESULT_NONE, 0));
        assert_eq!(outrun_pole(&first), Some(1));
    }

    /// `page` with its standings shown or not.
    fn page_of(page: &Page, standings: bool) -> Page {
        let mut page = page.clone();
        page.series.as_mut().unwrap().standings = standings;
        page
    }

    #[test]
    fn a_lost_player_reads_disconnected_and_a_drift_shows_points() {
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            eprintln!("skipped: no language file");
            return;
        };
        let strings = Strings::parse(&english);
        let results = vec![
            row(0, RESULT_FINISHED, 1),
            row(2, RESULT_NONE, 0),
            row(1, RESULT_DISCONNECTED, 2),
        ];
        let racer = |slot: u8| (usize::from(slot), "350Z".to_string());
        let view = ResultsView::default();
        let shown = result_rows(
            &game(MODE_CIRCUIT, Phase::Racing, false, results.clone()),
            racer,
        );
        assert_eq!(shown[0].row.ticks, 240_000);
        assert!(shown[0].row.local && !shown[1].row.local);
        let changes = results_changes(&shown, &view, &strings);
        let text = |changes: &Changes, name: &str| {
            changes
                .by_hash
                .get(&feng_hash(name))
                .and_then(|change| change.text.clone())
                .unwrap_or_default()
        };
        assert_eq!(text(&changes, "Time_Data_1").trim(), "1:00.00");
        assert_eq!(text(&changes, "Time_Data_2"), "");
        assert_eq!(text(&changes, "Time_Data_3"), "Disconnected");
        assert_eq!(text(&changes, "PLAYER_DATA_3"), "P1");
        let mut points = results;
        points[1] = row(2, RESULT_UNFINISHED, 3);
        let shown = result_rows(&game(MODE_DRIFT, Phase::Results, false, points), racer);
        let changes = results_changes(&shown, &view, &strings);
        assert_eq!(text(&changes, "Time_Data_2"), "200");
        assert_eq!(text(&changes, "Time_Data_3"), "Disconnected");
        assert_eq!(disconnected_text("P1", &strings), "P1 disconnected");
    }

    /// A finish claimed at the go, minutes into the race, still leaves the
    /// others about their 30 s; so does one claimed in the future. One
    /// heard a little late counts from its own tick.
    #[test]
    fn a_false_finish_ends_no_one_s_race() {
        use crate::race_hurry::Hurry;
        let now = 3 * 60 * 4000;
        for ms in [0, 1, 5000, now / 4 + 60_000, u32::MAX] {
            let mut hurry = Hurry::default();
            assert!(hurry.network_finish(1, 1, heard_ticks(ms, now)));
            let left = hurry.remaining(now);
            assert!(
                hurry.running() && (25.0..=30.0).contains(&left),
                "{ms}: {left}"
            );
        }
        assert_eq!(heard_ticks(now / 4 - 800, now), now - 3200);
        assert_eq!(heard_ticks(500, 2000), 2000);
    }

    /// Two consoles in a room of `them`, the race called; and their clock.
    fn called(them: u8) -> (Vec<Session>, f64) {
        use crate::net_node::Identity;
        use std::net::{Ipv4Addr, SocketAddrV4};
        let me = |name: &str| Identity {
            name: name.into(),
            build: 1,
            content: 1,
        };
        let at = |last: u8| SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, last), 9900);
        let timing = crate::net_session::Timing {
            countdown_step_ms: 20.0,
            ..crate::net_session::Timing::CANON
        };
        let mut all = vec![Session::host(me("P0"), "S", 9900, [1; 16], timing, 0.0)];
        for i in 1..them {
            all.push(Session::join(me("P"), at(0), u32::from(i), timing, 0.0));
        }
        all[0].create_game(GameSettings {
            name: "G".into(),
            max_players: them,
            laps: 1,
            ..Default::default()
        });
        let mut now = 0.0;
        while !all.iter().all(|s| s.room().is_some_and(|r| r.phase >= 2)) {
            step(&mut all, &mut now);
            assert!(now < 20_000.0);
            for i in 1..all.len() {
                match all[i].room() {
                    None if now as u32 % 400 == 0 => all[i].join_game(1, ""),
                    Some(_) if now as u32 % 400 == 200 => all[i].set_ready(true),
                    _ => {}
                }
            }
            all[0].start_race();
        }
        (all, now)
    }

    /// 10 ms of every console's, the datagrams there at once.
    fn step(all: &mut [Session], now: &mut f64) {
        use std::net::{Ipv4Addr, SocketAddrV4};
        *now += 10.0;
        let at = |i: usize| SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, i as u8), 9900);
        let mut sent: Vec<(usize, crate::net_node::Outgoing)> = Vec::new();
        for (i, session) in all.iter_mut().enumerate() {
            sent.extend(session.poll(*now).into_iter().map(|out| (i, out)));
        }
        while let Some((from, out)) = sent.pop() {
            let to = usize::from(out.to.ip().octets()[3]);
            let answers = all[to].on_datagram(at(from), &out.bytes, *now);
            sent.extend(answers.into_iter().map(|out| (to, out)));
        }
    }

    /// The race called off while its host waits to start itself again: the
    /// last other player left, so it goes back to the room and not to a
    /// race that will never start.
    #[test]
    fn a_race_called_off_in_the_wait_is_the_room_again() {
        let (mut all, mut now) = called(2);
        let mut leaving = Leaving::default();
        let told = |all: &mut Vec<Session>, leaving: &mut Leaving, now: f64| {
            for event in all[0].take_events() {
                if matches!(
                    event,
                    net_session::SessionEvent::LoadRace { .. }
                        | net_session::SessionEvent::BackToRoom
                ) {
                    leaving.told(now);
                }
            }
        };
        told(&mut all, &mut leaving, now);
        assert!(leaving.waits());
        all[1].leave_game();
        let carry = loop {
            step(&mut all, &mut now);
            told(&mut all, &mut leaving, now);
            // The first look past the leave's word.
            if all[0].room().is_some_and(|room| room.phase == 0) {
                if let Some(carry) = leaving.goes(now, &all[0]) {
                    break carry;
                }
            }
            assert!(now < 30_000.0);
        };
        assert!(!to_race(&carry), "{:?}", carry.room.phase);

        let (all, now) = called(2);
        let mut leaving = Leaving::default();
        leaving.told(now);
        let carry = leaving.goes(now + DEPART_MS, &all[0]).unwrap();
        assert!(to_race(&carry) && !leaving.waits());
    }

    /// A server that acks nothing and calls the race again and again holds
    /// no console past its second.
    #[test]
    fn a_race_called_again_and_again_waits_once() {
        let (mut all, now) = called(2);
        // Something said that nobody will ack.
        all[1].set_ready(true);
        all[1].poll(now + 1.0);
        assert!(!all[1].settled());
        let mut leaving = Leaving::default();
        let gone = (0..50).find(|i| {
            let at = now + 100.0 * f64::from(*i);
            leaving.told(at);
            leaving.goes(at, &all[1]).is_some()
        });
        assert_eq!(gone, Some(10));
    }

    /// A server that says anything, as the race and the room read it
    /// (`net_fuzz`): each racer's frame finite, its contact flag and its
    /// points taken, a result and a loss told once a slot, the page and
    /// the room's view made of whatever rows came, an outrun's grid a place
    /// a car and its judge's word only about the cars it was given.
    #[test]
    fn a_lying_server_s_race_is_read_whole() {
        let strings = Strings::from_pairs(&[(DISCONNECTED, "%s disconnected")]);
        let (mut told, mut placed, mut shown) = (0, 0, 0);
        for seed in crate::net_fuzz::seeds(3) {
            let mut referee = Referee::default();
            let mut seen = 0u32;
            let mut racers: Vec<Racer> = (0..6).map(Racer::new).collect();
            let mut page = Page::default();
            let mut judge = lan_outrun::Judge::default();
            let mut leaving = Leaving::default();
            let mut waited = 0.0;
            crate::net_fuzz::lied_to(seed, |session, now, events| {
                for event in events {
                    use net_session::SessionEvent::{BackToRoom, LoadRace};
                    if matches!(event, LoadRace { .. } | BackToRoom) {
                        if !leaving.waits() {
                            waited = now;
                        }
                        leaving.told(now);
                    }
                }
                let _ = leaving.goes(now, session);
                assert!(!leaving.waits() || now - waited < DEPART_MS);
                for racer in &mut racers {
                    racer.take(session, now, true);
                    let input = racer.input;
                    let controls = [input.gas, input.brake, input.handbrake, input.rpm];
                    let all = controls
                        .iter()
                        .chain(&input.hydraulics)
                        .chain([&input.charge]);
                    assert!(all.into_iter().all(|v| v.is_finite()), "{input:?}");
                    assert!(input.gear <= 7 && input.gas.abs() <= 1.01, "{input:?}");
                    let Some(place) = input.place else { continue };
                    placed += 1;
                    let axes = place.pose.axes.iter().flatten();
                    assert!(axes.chain(&place.velocity).all(|v| v.is_finite()));
                    racer.struck = true;
                    let mut at = place;
                    at.velocity[0] += 30.0;
                    assert!(racer.ended(session, now, &at));
                }
                if let Some(room) = session.room() {
                    let mut slots = vec![room.you];
                    slots.extend(room.members.iter().map(|m| m.slot));
                    slots.sort_unstable();
                    slots.dedup();
                    let mut roles = lan_outrun::grid(room.seed, &slots, outrun_pole(room));
                    roles.sort_unstable();
                    roles.dedup();
                    assert_eq!(roles.len(), slots.len());
                    assert!(roles.iter().all(|role| (1..=6).contains(role)));
                    let cars: Vec<lan_outrun::Car> = slots
                        .iter()
                        .filter_map(|&slot| {
                            let place = racers[usize::from(slot)].input.place?;
                            Some(lan_outrun::Car {
                                slot,
                                position: place.pose.origin,
                                forward: place.velocity[0],
                                velocity: place.velocity,
                                heading: [place.pose.axes[0][0], place.pose.axes[0][1]],
                            })
                        })
                        .collect();
                    let road = cars.first().map(|car| lan_outrun::Road {
                        point: car.position,
                        way: [1.0, 0.0],
                    });
                    for said in judge.step(now as u32, room.leader, &cars, road, None, 300.0) {
                        let (lan_outrun::Verdict::Leads(slot) | lan_outrun::Verdict::Lost(slot)) =
                            said;
                        assert!(slots.contains(&slot));
                    }
                    let look = crate::lan_hud::Look::of(room, session.host_ms(now));
                    let _ = look.timer(&strings);
                    for news in referee.look(room) {
                        let bit = match &news {
                            News::Result(row) => 1 << row.slot,
                            News::Gone(slot) => 0x100 << slot,
                        };
                        assert_eq!(seen & bit, 0, "{news:?} told twice");
                        seen |= bit;
                        told += 1;
                        page.messages.push(disconnected_text("P", &strings));
                    }
                }
                let Some(game) = session.snapshot(now).game else {
                    return;
                };
                page.refresh(&game, now, false, |slot| (usize::from(slot), String::new()));
                page.press(Input::Accept);
                // A game with no results yet keeps the last one's rows.
                assert!(game.results.is_empty() || page.rows.len() == game.results.len());
                shown += page.changes(&strings).by_hash.len();
                let car = |slot| {
                    let text = session.car_description(slot)?;
                    let look = crate::lan_bridge::save_of_text(&String::from_utf8_lossy(text))?;
                    Some(crate::lan_bridge::RoomCar {
                        name: look.model,
                        class: Some(slot),
                        ..Default::default()
                    })
                };
                let view = crate::lan_bridge::room_view(&game, car, None);
                assert_eq!(view.players.len(), game.members.len());
            });
        }
        assert!(
            told > 0 && placed > 0 && shown > 0,
            "{told} {placed} {shown}"
        );
    }

    /// Another console's car, any text at all: a car of known slots, or
    /// none.
    #[test]
    fn any_car_text_is_a_car_or_none() {
        use crate::net_fuzz::{below, seeds, text};
        let mut cars = 0;
        for seed in seeds(3) {
            let rng = &mut crate::net_link::tests::Rng(seed);
            for _ in 0..3000 {
                let mut line = |name: &str, most: u64| {
                    let values: Vec<String> = (0..below(rng, most))
                        .map(|_| match below(rng, 6) {
                            0 => text(rng, 9),
                            1 => (rng.next() as u32).to_string(),
                            2 => format!("{:X}", rng.next() as u32),
                            3 => "-1".into(),
                            n => n.to_string(),
                        })
                        .collect();
                    format!("{name}={}\n", values.join(","))
                };
                let sent = [
                    line("model", 2),
                    line("parts", 400),
                    line("perf", 12),
                    line("fitted", 90),
                ]
                .concat();
                let Some(car) = crate::lan_bridge::save_of_text(&sent) else {
                    continue;
                };
                cars += 1;
                assert!(car.custom.iter().all(|&(slot, _)| slot < 170));
                assert!(car.performance.iter().all(|&level| level <= 3));
                let again = crate::lan_bridge::save_of_text(&crate::lan_bridge::save_text(&car));
                assert!(again.is_some());
            }
        }
        assert!(cars > 100, "{cars}");
    }
}
