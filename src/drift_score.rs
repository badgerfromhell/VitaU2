//! A drift race's points (item 80's drift HUD; `tools/research-races/
//! RACES.md` R5 "drift", read in research and checked here against
//! `SPEED2.EXE`).
//!
//! **The drift each frame** (`0x56ED40`, the race's drift manager). Its
//! base is `(speed / 8.33)^2 x angle` (`0x56C940`), the angle the car's
//! heading against its travel in radians, counted only past 5 degrees and
//! over a speed gate by the car's class: the higher gate (`0x79DA50`) to
//! start a drift or while countersteering, the lower (`0x79DA60`) to hold
//! one; none while the player goes the wrong way (the player's `+0x248`,
//! `0x600710`, `race_route`) or the car backs up (`0x56DEE0`: a window
//! that starts again every 4 s; RACES.md R5 called it the handbrake's, but
//! `+0x248` of the car's `+0x18` is the player's wrong-way flag, which
//! `0x602650` writes each frame, and the handbrake counts for nothing
//! here); and none while the race's progress (`C.ptr1C+0x14`, the lap and
//! the share, `race_route::Progress`) is behind the most it has reached;
//! and none while the car's body holds a wall's record (`C.ptr3C+0x120`,
//! [`Car::wall`]): a car against a wall scores nothing, its drift banking
//! 0.3 s later. The base is multiplied by the wheels off the road (`0x56CA80`:
//! one or none counts 1, more count up to their number by the speed over a
//! quarter of the car's top), the traffic near (`0x56E0A0`, 1 without), a
//! partner's closeness (1 without) and the difficulty (1 for the player),
//! and handed to the style accumulator's drift node.
//!
//! **Off the road** is the car's `+0x394..+0x3A0`, each wheel's surface as
//! the physics copies it (`0x5A5540`, from the wheel's `+0x114`) and the
//! surface query found it under the wheel (`0x59D250`, `0x5E72E0`), not
//! road (1). A drift race keeps the polygon's own: `0x59D250` forces road
//! in a drag only. The drift track's kerbs and the patches inside its
//! corners are road drift (3), 2,377 m2 of Region G (`driftzones`), so two
//! wheels on them at speed double a drift's points and four quadruple them.
//! While either factor is over 1 the drift's points are drawn orange
//! (`0x4C7EA0`, [`BONUS`]); walls are not a bonus: a hit loses the drift.
//!
//! **The multiplier** (`0x56CB50`): 1 to 5, gained one at a time while the
//! drift's score passes the class's need (`0x79DA88`: 350, 1,400, 4,200,
//! 11,200 points for class 0) at speed, lost one at a time, at most one in
//! 1.5 s, while too slow for it, going the wrong way or backing up; the
//! HUD's warnings say which. The wrong way does not reset it at once.
//!
//! **The drift node** (`GLOBALB.BUN` chunk `0x34A07`, node 0, `0x56C740`,
//! `0x56E920`): fed each frame, it integrates `120 x input x multiplier` a
//! second into the drift's score; a drift counts once it has lasted 0.1 s
//! and made 50 points without the multiplier, and banks into the race's
//! total when nothing has fed it for 0.3 s. A hit on a wall or traffic
//! (`0x56FB20`, `0x56DCA0`) loses the drift not yet banked and the
//! multiplier; a prop's only while the car is off its wheels or leaning
//! ([`other_admitted`]). The finish banks what runs (`0x56D710`). The
//! race's score is the bank. The grades (`0x56CCD0`) put a comment up as a drift passes
//! 1,000, 3,000, 7,000, 15,000, 20,000, 50,000 and 100,000 points (nodes 8
//! to 14's first float); they score nothing.
//!
//! The accumulator integrates the frame before's input before this frame's
//! is made (`0x6016A0`): [`Drift::frame`] does both in that order.
//!
//! **A hit's size** is its record's impulse (`+0x60`, `0x5A9620`): the
//! response's length before the body's scale, tonne metres a second
//! (`wall_contact::Outcome::strength`, `chassis_contact`'s
//! `wall_strength`), so a car up to 1.85 t, which the response takes at
//! 1.85 t (`0x593A00`), loses its drift head on into a wall from about
//! 1.5 m/s. Ours: the frame's largest, where the record sums its first
//! 0.1 s of events; a prop's the car's mass times the change it made.
//! Until 2026-12-10 the size was the speed into a wall, so 3 m/s.

/// `0x79DA50`, `0x79DA60`: the speed gates by class, m/s.
pub const GATE_START: [f32; 4] = [13.888_889_3, 12.5, 11.111_111_6, 8.333_333_97];
pub const GATE_HOLD: [f32; 4] = [11.111_111_6, 9.722_222_3, 8.333_333_97, 6.944_444_66];
/// `0x79DA5C`.
pub const BASE_SPEED: f32 = 8.333_333_97;
/// `0x79DA70`, `0x79DA74`: the multiplier's speeds and their margin.
pub const MARGIN: f32 = 1.388_888_96;
pub const SPEEDS: [f32; 5] = [0.0, 8.333_333_97, 11.111_111_6, 13.888_889_3, 16.666_667_9];
/// `0x79DA88`: the points a drift needs for the next multiplier, by class.
pub const NEEDS: [[i32; 4]; 4] = [
    [350, 1400, 4200, 11200],
    [300, 1200, 3600, 9600],
    [250, 1000, 3000, 8000],
    [200, 800, 2400, 6400],
];
/// `0x79DAC8`: the grade nodes.
pub const GRADE_NODES: [usize; 7] = [8, 9, 10, 11, 12, 13, 14];
/// `0x79DAE4`.
pub const SCALE: f32 = 1.0;
/// `0x79DAE8`: an AI racer's points by the race's difficulty (`0x89E7F4`:
/// easy, normal, hard), its manager's `+0x38` (`0x56C8F0`, descriptor type
/// 2); every other car's is 1.
pub const AI_DIFFICULTY: [f32; 3] = [1.0, 1.25, 1.5];
/// `0x79DAF4 x 0x784244`: 5 degrees.
pub const MIN_ANGLE: f32 = 5.0 * 0.017_453_292;
/// `0x79DAF8`: the steering past which a turn against the slide counts.
pub const COUNTERSTEER: f32 = 0.100_000_001;
/// `0x79DAFC`: a hit past this loses the drift.
pub const CRASH: f32 = 0.200_000_003;
/// `0x79DB04`, `0x79DB08`.
pub const PULSE_SECONDS: f32 = 0.5;
pub const COOLDOWN: f32 = 1.5;
/// `0x79DB0C`.
pub const SURFACE_SPEED: f32 = 0.25;
/// `0x79DB10`, `0x79DB14`: the reverse window, its delay and its length.
pub const REVERSE_DELAY: f32 = 1.0;
pub const REVERSE_WINDOW: f32 = 3.0;
/// `0x79DB18 x 0x78D898`: a turn the other way this far renews the peak.
pub const PEAK_TURN: f32 = 0.400_000_006 * 0.666_666_7;
/// `0x79DB2C`, `0x79DB20`: a contact's least size and how fresh.
pub const CONTACT_LEAST: f32 = 3.0;
pub const CONTACT_FRESH: f32 = 0.100_000_001;
/// `0x79DA44`: the score carried, scaled.
const CARRY: f32 = 1.0;
/// `0x7FA70C`, `0x7FA710`: traffic counts from a metre, nearest, to 20 m.
pub const TRAFFIC_NEAR: f32 = 1.0;
pub const TRAFFIC_FAR: f32 = 20.0;
/// `0x7FA714`, `0x7FA718`: the car's own speeds its bonus grows over, m/s
/// (10 and 160 km/h).
pub const TRAFFIC_SLOW: f32 = 2.777_777_9;
pub const TRAFFIC_FAST: f32 = 44.444_447;
/// `0x7FA71C`, `0x7FA720`: the bonus at those speeds.
pub const TRAFFIC_LEAST: f32 = 0.0;
pub const TRAFFIC_MOST: f32 = 1.0;

/// `0x56E0A0`: the traffic near a drift, 1 with none, and while the drift
/// node is counting (state 0) 1 more for each car of the traffic at
/// `distances` (full 3D, `0x43CE10`): its closeness, 1 at a metre to 0 at
/// 20, times the bonus by the car's own `speed`. Every car near adds; it is
/// not the nearest's.
pub fn traffic_factor(counting: bool, speed: f32, distances: &[f32]) -> f32 {
    if !counting {
        return 1.0;
    }
    let bonus = TRAFFIC_LEAST
        + (TRAFFIC_MOST - TRAFFIC_LEAST)
            * ((speed.clamp(TRAFFIC_SLOW, TRAFFIC_FAST) - TRAFFIC_SLOW)
                / (TRAFFIC_FAST - TRAFFIC_SLOW));
    distances.iter().fold(1.0, |total, &distance| {
        let closeness = 1.0
            - (distance.clamp(TRAFFIC_NEAR, TRAFFIC_FAR) - TRAFFIC_NEAR)
                / (TRAFFIC_FAR - TRAFFIC_NEAR);
        total + closeness * bonus
    })
}

/// One record of the style table (`0x56C4C0`): 48 bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// `+0x00`, the text's hash.
    pub hash: u32,
    /// `+0x06`.
    pub continuous: bool,
    /// `+0x07`: the races it is on in (4 drift).
    pub races: u8,
    /// `+0x08`: how long a moment must run; a grade's threshold.
    pub duration: f32,
    /// `+0x0C`: how long without input before it banks.
    pub idle: f32,
    /// `+0x10`: the raw score a moment must make.
    pub least: f32,
    /// `+0x14`: a cap, 0 none.
    pub cap: f32,
    /// `+0x18`, `+0x1C`.
    pub multiplier_limit: f32,
    pub multiplier_step: f32,
    /// `+0x28`.
    pub rate: f32,
    /// `+0x2C`: -1 unlimited.
    pub moments: i8,
}

const STYLE_CHUNK: u32 = 0x0003_4A07;
const STYLE_BYTES: usize = 48;

/// The style table out of an uncompressed `GLOBALB.BUN`: chunk `0x34A07`,
/// its records from the payload's next 16 bytes (`0x512A70`).
pub fn styles(globalb: &[u8]) -> Option<Vec<Style>> {
    let u32_at = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(
            globalb.get(at..at + 4)?.try_into().ok()?,
        ))
    };
    let f32_at = |at: usize| -> Option<f32> { Some(f32::from_bits(u32_at(at)?)) };
    let mut at = 0usize;
    while at + 8 <= globalb.len() {
        let id = u32_at(at)?;
        let size = u32_at(at + 4)? as usize;
        let payload = at + 8;
        let end = payload.checked_add(size)?;
        if end > globalb.len() {
            return None;
        }
        if id == STYLE_CHUNK {
            let start = (payload + 15) & !15;
            let count = end.saturating_sub(start) / STYLE_BYTES;
            return (0..count)
                .map(|index| {
                    let r = start + index * STYLE_BYTES;
                    Some(Style {
                        hash: u32_at(r)?,
                        continuous: *globalb.get(r + 6)? != 0,
                        races: *globalb.get(r + 7)?,
                        duration: f32_at(r + 0x08)?,
                        idle: f32_at(r + 0x0C)?,
                        least: f32_at(r + 0x10)?,
                        cap: f32_at(r + 0x14)?,
                        multiplier_limit: f32_at(r + 0x18)?,
                        multiplier_step: f32_at(r + 0x1C)?,
                        rate: f32_at(r + 0x28)?,
                        moments: *globalb.get(r + 0x2C)? as i8,
                    })
                })
                .collect();
        }
        at = end;
    }
    None
}

/// A node's states (`+0x14`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// 0: counting.
    Active,
    /// 1: begun, not yet counted.
    Provisional,
    /// 2.
    Idle,
    /// 3: banked, shown a frame.
    Banked,
    /// 4: lost, shown a frame.
    Aborted,
}

/// One accumulator node (58 bytes in the original).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    pub style: Style,
    pub state: State,
    /// `+0x24`, the moment's score.
    pub current: f32,
    /// `+0x3C`, its raw score, without the multiplier.
    pub raw: f32,
    /// `+0x2C`, the banked total.
    pub bank: f32,
    /// `+0x28`.
    pub input: f32,
    /// `+0x1C`.
    pub multiplier: f32,
    /// `+0x20`.
    pub moments: i32,
    /// `+0x30`: shown one frame more.
    pub hold: bool,
    /// `+0x44`: the best moment banked.
    pub best: f32,
    /// `+0x40`: the longest moment banked, seconds from its start to its
    /// banking (`0x56D500`; N78's Longest Drift).
    pub longest: f32,
    /// `+0x34`, `+0x38`: the last input's and the moment's start's clocks.
    fed_at: Option<f32>,
    started: f32,
    /// The clock the node was last stepped at, for `0x56D500`'s reading of
    /// the game's ticks (`0x86518C`) when a moment banks.
    clock: f32,
}

impl Node {
    pub fn new(style: Style) -> Self {
        Node {
            style,
            state: State::Idle,
            current: 0.0,
            raw: 0.0,
            bank: 0.0,
            input: 1.0,
            multiplier: 1.0,
            moments: 0,
            hold: false,
            best: 0.0,
            longest: 0.0,
            fed_at: None,
            started: 0.0,
            clock: 0.0,
        }
    }

    /// `0x56D500`: a state change's bookkeeping.
    fn enter(&mut self, state: State) {
        if self.state == State::Banked && state != State::Banked {
            self.moments += 1;
            if self.multiplier < self.style.multiplier_limit {
                self.multiplier += self.style.multiplier_step;
            }
        }
        if state == State::Banked && self.state != State::Banked {
            self.longest = self.longest.max(self.clock - self.started);
            self.best = self.best.max(self.current);
        }
        self.state = state;
    }

    /// `0x56D620`.
    fn bank_in(&mut self, hold: bool) {
        self.bank += self.current.trunc();
        self.hold = hold;
        self.enter(State::Banked);
    }

    /// `0x56D5C0`: a moment lost.
    pub fn abort(&mut self, hold: bool) {
        if self.state == State::Provisional {
            self.current = 0.0;
            self.raw = 0.0;
            self.hold = false;
            self.state = State::Idle;
        } else {
            self.hold = hold;
            self.enter(State::Aborted);
        }
    }

    /// `0x56D6C0`.
    fn clear(&mut self) {
        if self.hold {
            self.hold = false;
            return;
        }
        self.current = 0.0;
        self.raw = 0.0;
        self.started = 0.0;
        self.enter(State::Idle);
    }

    /// `0x56EAB0`, continuous: this frame's input.
    pub fn feed(&mut self, input: f32, now: f32) {
        self.clock = now;
        if self.style.moments >= 0 && self.moments >= i32::from(self.style.moments) {
            return;
        }
        if matches!(self.state, State::Banked | State::Aborted) {
            return;
        }
        self.input = input;
        self.fed_at = Some(now);
        if self.style.continuous && self.state == State::Idle {
            self.started = now;
            self.state = State::Provisional;
        }
    }

    /// `0x56C740`: the moment's score after `dt`.
    fn integrate(&mut self, dt: f32) {
        let rate = self.style.rate * self.input;
        let mut result = rate * self.multiplier * dt + CARRY * self.current;
        if self.style.cap > 0.0 {
            result = result.min(self.style.cap);
        } else if self.style.cap < 0.0 {
            result = result.max(self.style.cap);
        }
        self.raw += result.min(rate * dt);
        self.current = result;
    }

    /// `0x56FD10`'s cleanup and `0x56E920`: once a frame, before the
    /// frame's input.
    pub fn update(&mut self, now: f32, dt: f32) {
        self.clock = now;
        if matches!(self.state, State::Banked | State::Aborted) {
            self.clear();
        }
        let age = self.fed_at.map_or(f32::MAX, |at| now - at);
        if age > self.style.idle {
            match self.state {
                State::Active => self.bank_in(false),
                State::Provisional => self.clear(),
                _ => {}
            }
        }
        if matches!(self.state, State::Active | State::Provisional) && age < 2.0 * dt {
            self.integrate(dt);
        }
        if self.state == State::Provisional && now - self.started > self.style.duration {
            let passed = if self.style.rate < 0.0 {
                self.raw < self.style.least
            } else {
                self.raw > self.style.least
            };
            if passed {
                self.moments += 1;
                self.state = State::Active;
            }
        }
    }

    /// `0x56EAB0`, discrete (`+0x06` clear): one moment of `input`, scored
    /// at once as a second of its rate (`0x56C740` with a step of 1) and
    /// banked (`0x56D620`) when its raw score passes the record's least,
    /// below it for a negative rate. True when it banked.
    pub fn trigger(&mut self, input: f32, now: f32) -> bool {
        self.clock = now;
        if self.style.moments >= 0 && self.moments >= i32::from(self.style.moments) {
            return false;
        }
        if matches!(self.state, State::Banked | State::Aborted) {
            return false;
        }
        self.input = input;
        self.fed_at = Some(now);
        self.integrate(1.0);
        let passed = if self.style.rate < 0.0 {
            self.raw < self.style.least
        } else {
            self.raw > self.style.least
        };
        if passed {
            self.state = State::Active;
            self.bank_in(false);
        } else {
            self.current = 0.0;
            self.raw = 0.0;
        }
        passed
    }

    /// `0x56D710`: the finish banks what counts and drops what does not.
    pub fn finish(&mut self) {
        match self.state {
            State::Active => self.bank_in(true),
            State::Provisional => self.abort(true),
            _ => {}
        }
    }
}

/// What struck the car this frame (`0x56FB20`): the size and whether it was
/// a car of the race (which does not lose a drift) or traffic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub size: f32,
    pub racer: bool,
    pub traffic: bool,
}

/// The car this frame, as `0x56ED40` reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Car {
    /// The heading against the travel, radians, signed (`0x59FA10`).
    pub angle: f32,
    /// `+0x430`, m/s.
    pub speed: f32,
    /// `+0x42C`: along the car, negative backing up.
    pub forward: f32,
    /// `+0x118`, the steering, -1 to 1.
    pub steering: f32,
    /// The player's wrong-way flag (`+0x18`'s `+0x248`, `0x600710`).
    pub wrong_way: bool,
    /// The race's progress, the lap and the share since the start
    /// (`C.ptr1C+0x14`, `0x5F7C30`).
    pub progress: f32,
    /// Wheels on a surface other than road.
    pub off_road: u8,
    /// `0x5B5930`, m/s.
    pub top_speed: f32,
    /// The car's body holds a wall's record (`C.ptr3C+0x120` over 0): a
    /// contact with an upright face (`0x5A0160`, the normal's height under
    /// 0.1) counted from its first event (`0x5A9430`) until 0.3 s pass
    /// without another (`0x592BD0`, `0x5FFA50`, `0x5A9570`). While it does
    /// the drift's base is 0 (`0x56C940`): a car on a wall scores nothing,
    /// and its drift banks once 0.3 s pass unfed.
    pub wall: bool,
}

/// `0x7FBEE0`: a contact's record lives while its last event is younger
/// (`0x592BD0`), the player's wall record's here ([`Drift::wall_record`]).
pub const WALL_RECORD_LIFE: f32 = 0.3;

/// `0x7850F0`: the height of the car's up axis (`C+0xB8`) at or under
/// which a contact that is neither a wall nor two cars counts as a hit
/// ([`other_admitted`]).
pub const UPRIGHT: f32 = 0.899_999_98;

/// `0x56FB20`'s admission of a contact that is neither a wall (`0x5A0160`)
/// nor two cars (`0x592C60`), a prop: only while the car has no wheel down
/// (`C+0x424` under 1) or leans with its up axis's height at or under
/// [`UPRIGHT`] (`C+0xB8`). On its wheels and upright, a prop struck does
/// not lose the drift (RACES.md R5: "do not collapse all contacts to wall
/// hit"). Until 2026-12-10 every prop struck over 3 m/s lost it.
pub fn other_admitted(wheels_down: usize, up: f32) -> bool {
    wheels_down < 1 || up <= UPRIGHT
}

/// The drift manager and its node (`0x56C8F0`).
#[derive(Clone, Debug, PartialEq)]
pub struct Drift {
    pub node: Node,
    /// The grade nodes' thresholds and texts.
    grades: Vec<(f32, u32)>,
    class: usize,
    /// `+0x1C`, `+0x20`.
    pub multiplier: i32,
    pub need: i32,
    /// `+0x16`, `+0x17`.
    pub losing: bool,
    pub too_slow: bool,
    /// `+0x18`, `+0x3C`.
    pub surface: f32,
    pub proximity: f32,
    /// `+0x40`, `+0x44`.
    pub grade: usize,
    peak: f32,
    /// `+0x24`, `+0x28`: the cooldown's and the reverse window's clocks.
    cooldown: Option<f32>,
    reverse: Option<f32>,
    /// `+0x2C`.
    pub remaining: f32,
    /// `+0x30`: the most progress reached.
    pub progress_most: f32,
    /// The contact's pulse (the misc manager's `+0x2C..+0x38`, `+0x15`).
    contact: Option<(f32, f32, bool)>,
    latched: bool,
    /// `+0x38`: the difficulty's factor on the input, 1 but for an AI racer
    /// ([`AI_DIFFICULTY`]).
    pub difficulty: f32,
    /// The player's wall record's last event, on the drift's clock
    /// ([`Drift::wall_record`]); kept here so a replay's snapshot of the
    /// manager carries it.
    wall_last: Option<f32>,
}

/// What a frame brought, for the HUD and the log.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    /// A grade passed: its text's hash (`0x4AC120`).
    pub comment: Option<u32>,
    /// The drift lost to a hit.
    pub crashed: bool,
    /// The input fed, 0 when none.
    pub input: f32,
}

impl Drift {
    /// Out of the style table, for a car of `class` (0 to 3); `None`
    /// without the drift node.
    pub fn new(styles: &[Style], class: usize) -> Option<Self> {
        let node = Node::new(*styles.first()?);
        let grades = GRADE_NODES
            .iter()
            .filter_map(|&index| styles.get(index).map(|style| (style.duration, style.hash)))
            .collect();
        let class = class.min(3);
        Some(Drift {
            node,
            grades,
            class,
            multiplier: 1,
            need: NEEDS[class][0],
            losing: false,
            too_slow: false,
            surface: 1.0,
            proximity: 1.0,
            grade: 0,
            peak: 0.0,
            cooldown: None,
            reverse: None,
            remaining: -1.0,
            progress_most: 0.0,
            contact: None,
            latched: false,
            difficulty: 1.0,
            wall_last: None,
        })
    }

    /// An AI racer's manager (`0x5F7A00` with `0x802228` set, 1 in the
    /// executable: every racer of a drift scores its own driving), its
    /// points times the race's difficulty's factor.
    pub fn racer(styles: &[Style], class: usize, difficulty: usize) -> Option<Self> {
        let mut drift = Self::new(styles, class)?;
        drift.difficulty = AI_DIFFICULTY[difficulty.min(2)];
        Some(drift)
    }

    /// The player's wall record (`C.ptr3C+0x120`, [`Car::wall`]): `touched`
    /// a wall this frame (an event on an upright face, `0x5A0160`), the
    /// record kept while its last event is under [`WALL_RECORD_LIFE`] old
    /// (`0x592BD0`). True while it lives. A racer's is its own
    /// (`wall_touch`, the same rule).
    pub fn wall_record(&mut self, touched: bool, now: f32) -> bool {
        if touched {
            self.wall_last = Some(now);
        }
        if self
            .wall_last
            .is_some_and(|at| now - at >= WALL_RECORD_LIFE)
        {
            self.wall_last = None;
        }
        self.wall_last.is_some()
    }

    /// The race's score.
    pub fn total(&self) -> f32 {
        self.node.bank
    }

    /// `0x56FB20`: a hit, at `now`.
    pub fn struck(&mut self, contact: Contact, now: f32) {
        if contact.size < CONTACT_LEAST || contact.racer && !contact.traffic {
            if contact.size >= CONTACT_LEAST {
                // A racer: a pulse that does not latch.
                self.contact = Some((now, contact.size, false));
            }
            return;
        }
        self.contact = Some((now, contact.size, true));
    }

    /// `0x56DCA0`: the hit's size once, while fresh.
    fn pulse(&mut self, now: f32) -> f32 {
        let Some((at, size, latching)) = self.contact else {
            self.latched = false;
            return 0.0;
        };
        if now - at >= PULSE_SECONDS {
            self.latched = false;
            return 0.0;
        }
        if self.latched {
            return 0.0;
        }
        if latching {
            self.latched = true;
        }
        size
    }

    /// `0x56CCD0`.
    fn grades(&mut self, angle: f32) -> Option<u32> {
        if self.node.state != State::Active {
            self.peak = 0.0;
            self.grade = 0;
            return None;
        }
        let mut comment = None;
        if let Some(&(threshold, hash)) = self.grades.get(self.grade) {
            if self.node.current > threshold {
                self.grade += 1;
                comment = Some(hash);
            }
        }
        if self.peak == 0.0 || (angle * self.peak > 0.0 && angle.abs() > self.peak.abs()) {
            self.peak = angle;
        }
        comment
    }

    /// `0x56DEE0`.
    fn reverse_window(&mut self, car: &Car, now: f32) {
        self.remaining = -1.0;
        if !(car.wrong_way || car.forward < 0.0) {
            self.reverse = None;
            return;
        }
        let at = *self.reverse.get_or_insert(now);
        let elapsed = now - at;
        if elapsed > REVERSE_DELAY + REVERSE_WINDOW {
            self.reverse = None;
        }
        if elapsed > REVERSE_DELAY {
            self.remaining = REVERSE_DELAY + REVERSE_WINDOW - elapsed;
        }
    }

    /// `0x56C940`: nothing while the car holds a wall's record, the most
    /// progress left as it was; otherwise counted only while the progress
    /// has not gone back from the most reached, which it then keeps.
    fn base(&mut self, car: &Car) -> f32 {
        if car.wall {
            return 0.0;
        }
        let mut base = 0.0;
        if car.progress >= self.progress_most {
            let angle = car.angle.abs();
            let countersteer = car.steering.abs() > COUNTERSTEER && car.angle * car.steering < 0.0;
            let gate = if self.node.state != State::Active || countersteer {
                GATE_START[self.class]
            } else {
                GATE_HOLD[self.class]
            };
            if self.reverse.is_none() && angle > MIN_ANGLE && car.speed > gate {
                base = (car.speed / BASE_SPEED).powi(2) * angle;
            }
        }
        self.progress_most = self.progress_most.max(car.progress);
        base
    }

    /// `0x56CB50`: the multiplier this frame, the warnings and the need set.
    fn multiplier(&mut self, car: &Car, now: f32) -> i32 {
        self.losing = false;
        self.too_slow = false;
        let mut m = self.multiplier;
        let cooled = |at: Option<f32>| at.is_none_or(|at| now - at > COOLDOWN);
        if m > 1 && (self.reverse.is_some() || car.speed < MARGIN + SPEEDS[(m - 1) as usize]) {
            self.losing = true;
            if cooled(self.cooldown) {
                m -= 1;
                self.cooldown = Some(now);
            }
        } else if let Some(at) = self.cooldown {
            self.too_slow = true;
            if now - at > COOLDOWN {
                self.cooldown = None;
            }
        } else if m < 4 && car.speed < SPEEDS[m as usize] - MARGIN {
            self.too_slow = true;
        } else if self.node.state == State::Active && m < 5 && self.node.current > self.need as f32
        {
            m += 1;
        }
        self.need = if m < 5 {
            (NEEDS[self.class][(m - 1) as usize] as f32 * SCALE + 0.5) as i32
        } else {
            0
        };
        m
    }

    /// `0x56CA80`.
    fn surface_factor(car: &Car) -> f32 {
        if car.off_road <= 1 {
            return 1.0;
        }
        let ratio = (car.speed / (car.top_speed * SURFACE_SPEED)).clamp(0.0, 1.0);
        f32::from(car.off_road) * ratio
    }

    /// One frame at `now` of `dt`, the traffic's cars at `traffic` metres
    /// (none on the test tracks): the node integrates the frame before's
    /// input (`0x56FD10`), then the frame's own (`0x56ED40`).
    pub fn frame(&mut self, car: &Car, traffic: &[f32], now: f32, dt: f32) -> Frame {
        self.node.update(now, dt);
        let mut out = Frame {
            comment: self.grades(car.angle),
            ..Frame::default()
        };
        self.reverse_window(car, now);
        let base = self.base(car);
        let m = self.multiplier(car, now);
        self.surface = Self::surface_factor(car);
        let severity = self.pulse(now);
        self.proximity = traffic_factor(self.node.state == State::Active, car.speed, traffic);
        if severity > CRASH && self.latched {
            if matches!(self.node.state, State::Active | State::Provisional) {
                self.node.abort(true);
            }
            self.multiplier = 1;
            out.crashed = true;
            return out;
        }
        let input = self.surface * self.proximity * self.difficulty * SCALE * base;
        if input > 0.0 {
            self.node.multiplier = m as f32;
            self.node.feed(input, now);
            out.input = input;
            if self.node.state == State::Active
                && car.angle * self.peak < 0.0
                && car.angle.abs() > PEAK_TURN
            {
                self.peak = car.angle;
            }
        }
        self.multiplier = m;
        out
    }

    /// The finish (`0x56D710`).
    pub fn finish(&mut self) {
        self.node.finish();
    }
}

/// The lap scores' view of the manager (`race_stats::settle`): its bank
/// the finish (`0x56D710`), its total the bank (`+0x2C`).
impl crate::race_stats::LapScorer for Drift {
    fn bank(&mut self) {
        self.finish();
    }
    fn total(&self) -> f32 {
        self.node.bank
    }
}

/// The drift HUD's warnings (`0x4AB420`): `SlowMessage`'s two scripts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warning {
    /// `LosingMult`, the manager's `+0x16`.
    Losing,
    /// `TooSlowToGain`, `+0x17`.
    TooSlow,
}

/// `0xFFAA8000` and `0xFFCAF48A`, as red, green, blue, alpha.
pub const AMBER: [u8; 4] = [0xAA, 0x80, 0x00, 0xFF];
pub const LIT: [u8; 4] = [0xCA, 0xF4, 0x8A, 0xFF];
/// The style feature's `+0x70`: the need's blink by how far short.
pub const BLINK: f32 = 0.050_000_001;
/// `0x784260`: the blink's longest period.
pub const BLINK_LONGEST: f32 = 0.5;
/// `0x7844C0`: a grade's comment, seconds.
pub const COMMENT_SECONDS: f32 = 2.0;
/// `0x78E078`: a lost drift's points, seconds after they are first drawn
/// red (strictly more and they go).
pub const POINTS_SECONDS: f32 = 1.0;
/// The style feature's `+0x68` (`0x4F7F19`): `0xFFCF3030`, a lost drift's
/// points and title.
pub const LOST: [u8; 4] = [0xCF, 0x30, 0x30, 0xFF];
/// `0xFFFF8020`: the drift's own colour, the style feature's `+0x64`, while
/// the surface or the traffic multiplies its points (`0x4C7EA0`, called by
/// the drift feature's update `0x4DA590` with the manager's `+0x18` and
/// `+0x3C` each frame); `0xFFCAF48A`, the package's own green, otherwise.
pub const BONUS: [u8; 4] = [0xFF, 0x80, 0x20, 0xFF];

/// What the drift HUD shows this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shown {
    /// `BestDrift`: the best moment banked.
    pub best: i32,
    /// `SP_DRIFT_TOTAL`, and seconds since its `Highlight` began.
    pub total: i32,
    pub total_lit: Option<f32>,
    /// `drift_multiplier_text`, and its `Highlight`.
    pub multiplier: i32,
    pub multiplier_lit: Option<f32>,
    /// `SpeedTrap_Speed_DATA`: the need, `None` at the most ("----" and
    /// "MAX"), and its colour.
    pub need: Option<i32>,
    pub need_colour: [u8; 4],
    /// `SlowMessage`'s script and seconds since it began.
    pub warning: Option<(Warning, f32)>,
    /// `Comment_DATA`: a grade's text and seconds since.
    pub comment: Option<(u32, f32)>,
    /// `SP_Drift_Point`: the message's points, the running moment's or a
    /// lost one's; `SP_Drift_Title` shows with them.
    pub points: Option<i32>,
    /// The message is a drift lost to a hit: both texts in [`LOST`].
    pub lost: bool,
    /// The surface or the traffic multiplies the drift (`0x4C7EA0`): the
    /// drift's own colour is [`BONUS`].
    pub bonus: bool,
}

impl Shown {
    /// The points' and title's colour as `0x4AB780` picks it: a lost
    /// drift's `+0x68`, else the drift's own `+0x64`, [`BONUS`] while it
    /// is, else the package's own (`None`).
    pub fn points_colour(&self) -> Option<[u8; 4]> {
        if self.lost {
            Some(LOST)
        } else if self.bonus {
            Some(BONUS)
        } else {
            None
        }
    }
}

/// The drift HUD's state between frames (`0x4C85D0`, `0x4DA590`): the
/// multiplier last shown, the need's blink, the scripts' starts.
///
/// The points (`tools/research-run95/SOUNDS.md` B1 to B3): every frame the
/// dispatch lists the drift node in state 0, 3 or 4 with its hold clear
/// (`0x56FD10`), and `0x4C88E0` copies it into the drift feature as a
/// message, which `0x4C85D0` draws once: a running drift's points each
/// frame, a banked one's for its one frame. A lost one (state 4, the
/// feature's `+0x28`) keeps the points last drawn, hides `Comment_DATA` and
/// stays, red, until more than a second after its first draw, or until the
/// next message takes its place. No fade: `HUD_Drift` has no `fadeout`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hud {
    shown_multiplier: i32,
    blink_at: f32,
    blink_on: bool,
    need_colour: [u8; 4],
    multiplier_lit: Option<f32>,
    total: i32,
    total_lit: Option<f32>,
    was_banked: bool,
    warning: Option<(Warning, f32)>,
    comment: Option<(u32, f32)>,
    /// The points last drawn, which a lost drift keeps.
    drawn: i32,
    /// A lost drift's points and when they were first drawn.
    lost: Option<(i32, f32)>,
}

impl Default for Hud {
    fn default() -> Self {
        Hud {
            shown_multiplier: 1,
            blink_at: 0.0,
            blink_on: false,
            need_colour: AMBER,
            multiplier_lit: None,
            total: 0,
            total_lit: None,
            was_banked: false,
            warning: None,
            comment: None,
            drawn: 0,
            lost: None,
        }
    }
}

impl Hud {
    /// The frame at `now`, with a grade's comment if the frame made one.
    pub fn step(&mut self, drift: &Drift, comment: Option<u32>, now: f32) -> Shown {
        let node = &drift.node;
        let banked = node.state == State::Banked;
        if banked && !self.was_banked {
            self.total = node.bank.trunc() as i32;
            self.total_lit = Some(now);
        }
        self.was_banked = banked;
        let m = drift.multiplier;
        if m > self.shown_multiplier {
            self.multiplier_lit = Some(now);
        }
        self.shown_multiplier = m;
        let current = node.current.trunc() as i32;
        let need = drift.need;
        if need < 1 || need <= current {
            self.need_colour = AMBER;
        } else {
            let period = if current <= 0 {
                BLINK_LONGEST
            } else {
                (need as f32 / current as f32 * BLINK).min(BLINK_LONGEST)
            };
            if now - self.blink_at > period {
                self.blink_on = !self.blink_on;
                self.blink_at = now;
                self.need_colour = if self.blink_on { LIT } else { AMBER };
            }
        }
        let warning = if drift.losing {
            Some(Warning::Losing)
        } else if drift.too_slow {
            Some(Warning::TooSlow)
        } else {
            None
        };
        self.warning = match (warning, self.warning) {
            (Some(kind), Some((running, at))) if kind == running => Some((kind, at)),
            (Some(kind), _) => Some((kind, now)),
            (None, _) => None,
        };
        if let Some(hash) = comment {
            self.comment = Some((hash, now));
        }
        if self
            .comment
            .is_some_and(|(_, at)| now - at > COMMENT_SECONDS)
        {
            self.comment = None;
        }
        let mut points = None;
        if !node.hold {
            match node.state {
                State::Active | State::Banked => {
                    self.lost = None;
                    self.drawn = current;
                    points = Some(current);
                }
                State::Aborted => {
                    self.lost = Some((self.drawn, now));
                    self.comment = None;
                }
                State::Provisional | State::Idle => {}
            }
        }
        if self.lost.is_some_and(|(_, at)| now - at > POINTS_SECONDS) {
            self.lost = None;
        }
        if let Some((drawn, _)) = self.lost {
            points = Some(drawn);
        }
        Shown {
            best: node.best.trunc() as i32,
            total: self.total,
            total_lit: self.total_lit.map(|at| now - at),
            multiplier: m,
            multiplier_lit: self.multiplier_lit.map(|at| now - at),
            need: (need >= 1).then_some(need),
            need_colour: self.need_colour,
            warning: self.warning.map(|(kind, at)| (kind, now - at)),
            comment: self.comment.map(|(hash, at)| (hash, now - at)),
            points,
            lost: self.lost.is_some(),
            bonus: drift.surface > 1.0 || drift.proximity > 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundle() -> Option<Vec<u8>> {
        std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()
    }

    /// Node 0 as `r5_style_data.json` decodes it.
    fn drift_style() -> Style {
        Style {
            hash: 0xA46A_AEA8,
            continuous: true,
            races: 4,
            duration: 0.100_000_01,
            idle: 0.300_000_04,
            least: 50.0,
            cap: 0.0,
            multiplier_limit: 5.0,
            multiplier_step: 0.0,
            rate: 120.0,
            moments: -1,
        }
    }

    fn styles_for_test() -> Vec<Style> {
        let mut styles = vec![drift_style(); 15];
        for (index, threshold) in [1000.0, 3000.0, 7000.0, 15000.0, 20000.0, 50000.0, 100000.0]
            .into_iter()
            .enumerate()
        {
            styles[8 + index] = Style {
                hash: 0x100 + index as u32,
                continuous: false,
                duration: threshold,
                ..drift_style()
            };
        }
        styles
    }

    /// The table out of the install: 39 records, node 0 the drift's, the
    /// grades' thresholds.
    #[test]
    fn the_style_table_is_the_bundles() {
        let Some(globalb) = bundle() else {
            return;
        };
        let styles = styles(&globalb).expect("chunk 0x34A07");
        assert_eq!(styles.len(), 39);
        assert_eq!(styles[0], drift_style());
        let thresholds: Vec<f32> = GRADE_NODES.iter().map(|&i| styles[i].duration).collect();
        assert_eq!(
            thresholds,
            [1000.0, 3000.0, 7000.0, 15000.0, 20000.0, 50000.0, 100000.0]
        );
        assert_eq!(styles[8].hash, 0x1D10_73F0);
    }

    fn sliding(speed: f32, angle: f32) -> Car {
        Car {
            angle,
            speed,
            forward: speed,
            steering: 0.0,
            wrong_way: false,
            progress: 0.0,
            off_road: 0,
            top_speed: 60.0,
            wall: false,
        }
    }

    /// A steady slide: counted after 0.1 s and 50 raw points, the score
    /// `120 x base x m` a second, banked 0.3 s after it stops.
    #[test]
    fn a_slide_counts_and_banks() {
        let styles = styles_for_test();
        let mut drift = Drift::new(&styles, 0).unwrap();
        let dt = 1.0 / 60.0;
        let car = sliding(20.0, 0.5);
        let base = (20.0f32 / BASE_SPEED).powi(2) * 0.5;
        let mut now = 0.0;
        for _ in 0..30 {
            now += dt;
            drift.frame(&car, &[], now, dt);
        }
        assert_eq!(drift.node.state, State::Active);
        assert!(drift.node.current > 0.0);
        // The rate: 120 x base x m a second, m 1 or more.
        let before = drift.node.current;
        now += dt;
        drift.frame(&car, &[], now, dt);
        let gained = drift.node.current - before;
        let m = drift.node.multiplier;
        assert!(
            (gained - 120.0 * base * m * dt).abs() < 0.05,
            "{gained} {m}"
        );
        // Stopped: banked after 0.3 s, shown a frame, then idle.
        let still = sliding(20.0, 0.0);
        let mut banked_at = None;
        for frame in 0..40 {
            now += dt;
            drift.frame(&still, &[], now, dt);
            if drift.node.state == State::Banked && banked_at.is_none() {
                banked_at = Some(frame);
            }
        }
        let banked_at = banked_at.expect("banked");
        assert!((17..=19).contains(&banked_at), "{banked_at}");
        assert_eq!(drift.node.state, State::Idle);
        assert!(drift.total() > 0.0);
        assert_eq!(drift.total(), drift.total().trunc());
        assert_eq!(drift.node.best, drift.total().max(drift.node.best));
    }

    /// `0x56C940`: a car on a wall scores nothing and keeps its most
    /// progress; the drift running banks 0.3 s after its last input
    /// (`0x56E920`), and scores again once the wall's record is gone.
    #[test]
    fn a_wall_stops_the_drift_and_banks_it() {
        let styles = styles_for_test();
        let mut drift = Drift::new(&styles, 0).unwrap();
        let dt = 1.0 / 60.0;
        let mut now = 0.0;
        let car = Car {
            progress: 0.4,
            ..sliding(20.0, 0.5)
        };
        for _ in 0..30 {
            now += dt;
            drift.frame(&car, &[], now, dt);
        }
        assert_eq!(drift.node.state, State::Active);
        let on_wall = Car {
            wall: true,
            progress: 0.6,
            ..car
        };
        let mut banked = false;
        for _ in 0..30 {
            now += dt;
            assert_eq!(drift.frame(&on_wall, &[], now, dt).input, 0.0);
            banked |= drift.node.state == State::Banked;
        }
        assert!(banked, "the drift banks, it is not lost");
        assert!(drift.total() > 0.0);
        assert_eq!(drift.progress_most, 0.4, "the most progress kept");
        now += dt;
        assert!(drift.frame(&car, &[], now, dt).input > 0.0, "off the wall");
    }

    /// The player's wall record: from the frame's touch until 0.3 s pass
    /// without another (`0x592BD0`).
    #[test]
    fn the_wall_record_lives_three_tenths_past_its_last_touch() {
        let mut drift = Drift::new(&styles_for_test(), 0).unwrap();
        assert!(!drift.wall_record(false, 1.0));
        assert!(drift.wall_record(true, 1.0));
        assert!(drift.wall_record(false, 1.29));
        assert!(drift.wall_record(true, 1.29), "touched again");
        assert!(drift.wall_record(false, 1.5));
        assert!(!drift.wall_record(false, 1.6));
        assert!(!drift.wall_record(false, 1.61));
    }

    /// `0x56FB20`: a prop counts as a hit only with no wheel down or the
    /// car leaning to an up axis 0.9 high or less.
    #[test]
    fn a_prop_loses_the_drift_only_off_the_wheels_or_leaning() {
        assert!(!other_admitted(4, 1.0));
        assert!(!other_admitted(1, 0.95));
        assert!(other_admitted(0, 1.0), "no wheel down");
        assert!(other_admitted(4, UPRIGHT), "leaning");
        assert!(other_admitted(4, -1.0), "on its roof");
    }

    /// Too slow or too little angle: nothing; the wrong way: nothing while
    /// it lasts.
    #[test]
    fn the_gates_hold() {
        let styles = styles_for_test();
        let dt = 1.0 / 60.0;
        for car in [
            sliding(13.0, 0.5),
            sliding(20.0, 0.08),
            Car {
                wrong_way: true,
                ..sliding(20.0, 0.5)
            },
        ] {
            let mut drift = Drift::new(&styles, 0).unwrap();
            let mut now = 0.0;
            for _ in 0..60 {
                now += dt;
                drift.frame(&car, &[], now, dt);
            }
            assert_eq!(drift.node.state, State::Idle, "{car:?}");
            assert_eq!(drift.node.current, 0.0);
        }
    }

    /// The multiplier climbs past its needs at speed, one at a time, and a
    /// wall loses the drift and the multiplier.
    #[test]
    fn the_multiplier_climbs_and_a_wall_takes_it() {
        let styles = styles_for_test();
        let mut drift = Drift::new(&styles, 0).unwrap();
        let dt = 1.0 / 60.0;
        let car = sliding(25.0, 0.6);
        let mut now = 0.0;
        let mut seen = vec![1];
        for _ in 0..600 {
            now += dt;
            drift.frame(&car, &[], now, dt);
            if *seen.last().unwrap() != drift.multiplier {
                seen.push(drift.multiplier);
            }
        }
        assert_eq!(seen, [1, 2, 3, 4, 5]);
        assert_eq!(drift.need, 0, "at 5 none");
        let running = drift.node.current;
        assert!(running > 11200.0);
        drift.struck(
            Contact {
                size: 6.0,
                racer: false,
                traffic: false,
            },
            now,
        );
        now += dt;
        let frame = drift.frame(&car, &[], now, dt);
        assert!(frame.crashed);
        assert_eq!(drift.multiplier, 1);
        assert_eq!(drift.node.state, State::Aborted);
        assert_eq!(drift.total(), 0.0, "the running drift is lost");
        // The pulse is once: the next frames count again.
        for _ in 0..60 {
            now += dt;
            drift.frame(&car, &[], now, dt);
        }
        assert!(matches!(
            drift.node.state,
            State::Active | State::Provisional
        ));
        // A racer's touch does not lose it.
        let current = drift.node.current;
        drift.struck(
            Contact {
                size: 6.0,
                racer: true,
                traffic: false,
            },
            now,
        );
        now += dt;
        assert!(!drift.frame(&car, &[], now, dt).crashed);
        assert!(drift.node.current >= current);
    }

    /// Too slow for the next multiplier warns; slowing under the held one
    /// loses one at most every 1.5 s.
    #[test]
    fn too_slow_warns_and_loses_slowly() {
        let styles = styles_for_test();
        let mut drift = Drift::new(&styles, 0).unwrap();
        let dt = 1.0 / 60.0;
        let mut now = 0.0;
        for _ in 0..600 {
            now += dt;
            drift.frame(&sliding(25.0, 0.6), &[], now, dt);
        }
        assert_eq!(drift.multiplier, 5);
        // 9 m/s is under every multiplier's speed past 1.
        let slow = sliding(9.0, 0.6);
        let mut lost = vec![];
        for frame in 0..400 {
            now += dt;
            drift.frame(&slow, &[], now, dt);
            if lost.last().copied().unwrap_or(5) != drift.multiplier {
                lost.push(drift.multiplier);
                assert!(drift.losing);
            }
            let _ = frame;
        }
        assert_eq!(lost, [4, 3, 2, 1]);
        // Fresh at 1, slow: told it is too slow to gain.
        let mut fresh = Drift::new(&styles, 0).unwrap();
        fresh.frame(&sliding(5.0, 0.6), &[], 0.1, dt);
        assert!(fresh.too_slow);
    }

    /// A grade's comment as the drift passes its threshold, once.
    #[test]
    fn the_grades_comment_once() {
        let styles = styles_for_test();
        let mut drift = Drift::new(&styles, 0).unwrap();
        let dt = 1.0 / 60.0;
        let mut now = 0.0;
        let mut comments = vec![];
        for _ in 0..600 {
            now += dt;
            if let Some(hash) = drift.frame(&sliding(25.0, 0.6), &[], now, dt).comment {
                comments.push(hash);
            }
        }
        assert_eq!(comments[..3], [0x100, 0x101, 0x102]);
        assert!(drift.grade >= 3);
    }

    /// The finish banks a running drift and drops a provisional one.
    #[test]
    fn the_finish_banks() {
        let styles = styles_for_test();
        let mut drift = Drift::new(&styles, 0).unwrap();
        let dt = 1.0 / 60.0;
        let mut now = 0.0;
        for _ in 0..60 {
            now += dt;
            drift.frame(&sliding(20.0, 0.5), &[], now, dt);
        }
        let running = drift.node.current.trunc();
        drift.finish();
        assert_eq!(drift.node.state, State::Banked);
        assert_eq!(drift.total(), running);
        let mut fresh = Drift::new(&styles, 0).unwrap();
        fresh.frame(&sliding(20.0, 0.5), &[], dt, dt);
        fresh.finish();
        assert_eq!(fresh.total(), 0.0);
        assert_eq!(fresh.node.state, State::Idle);
    }

    /// A result's frame is scored before its bank (`0x6016A0`'s `0x56FD10`
    /// before `0x606CB0`'s `0x56D710`): a slide's last frame and then the
    /// finish bank more than the finish alone, through the lap scores'
    /// own view (`race_stats::settle`).
    #[test]
    fn a_finishing_frame_scores_before_the_bank() {
        use crate::race_stats::{settle, DriftLapDue, LapScorer, Tally};
        let styles = styles_for_test();
        let mut drift = Drift::new(&styles, 0).unwrap();
        let dt = 1.0 / 60.0;
        let mut now = 0.0;
        for _ in 0..60 {
            now += dt;
            drift.frame(&sliding(20.0, 0.5), &[], now, dt);
        }
        let mut alone = drift.clone();
        LapScorer::bank(&mut alone);
        // The finishing frame, still sliding.
        drift.frame(&sliding(20.0, 0.5), &[], now + dt, dt);
        assert_eq!(drift.node.state, State::Active);
        let due = DriftLapDue {
            participant: 0,
            laps: 3,
            made: true,
            bank: true,
            race_laps: 3,
        };
        let mut tally = Tally::default();
        settle(&due, &mut drift, &mut tally);
        assert!(
            drift.total() > alone.total(),
            "{} {}",
            drift.total(),
            alone.total()
        );
        assert_eq!(LapScorer::total(&drift), drift.total());
        assert_eq!(tally.lap_points[3], drift.total());
        assert_eq!(drift.node.state, State::Banked);
    }

    /// The HUD: the total lit when it banks, the multiplier lit when it
    /// climbs, the need blinking, MAX at the most.
    #[test]
    fn the_hud_follows_the_drift() {
        let styles = styles_for_test();
        let mut drift = Drift::new(&styles, 0).unwrap();
        let mut hud = Hud::default();
        let dt = 1.0 / 60.0;
        let mut now = 0.0;
        let mut lit_multiplier = 0;
        let mut colours = std::collections::HashSet::new();
        for _ in 0..600 {
            now += dt;
            let frame = drift.frame(&sliding(25.0, 0.6), &[], now, dt);
            let shown = hud.step(&drift, frame.comment, now);
            if shown.multiplier_lit == Some(0.0) {
                lit_multiplier += 1;
            }
            colours.insert(shown.need_colour);
        }
        assert_eq!(lit_multiplier, 4, "lit at 2, 3, 4 and 5");
        assert!(colours.contains(&LIT) && colours.contains(&AMBER));
        let shown = hud.step(&drift, None, now);
        assert_eq!(shown.need, None, "MAX");
        assert!(shown.points.is_some_and(|points| points > 11200));
        // Stop: banked, the total lit, the points drawn on the bank's frame
        // and gone the next.
        let mut banked = None;
        let mut after = Vec::new();
        for _ in 0..120 {
            now += dt;
            let frame = drift.frame(&sliding(25.0, 0.0), &[], now, dt);
            let shown = hud.step(&drift, frame.comment, now);
            if shown.total_lit == Some(0.0) {
                banked = Some(shown.total);
                assert!(shown.points.is_some_and(|points| points > 11200));
            } else if banked.is_some() {
                after.push(shown.points);
            }
            assert!(!shown.lost);
        }
        assert_eq!(banked, Some(drift.total() as i32));
        assert!(after.iter().all(Option::is_none), "{after:?}");
    }

    /// A drift lost to a wall (`SOUNDS.md` B): a frame of nothing while the
    /// node holds, then the points last drawn in red with the comment gone,
    /// for a second and no more; a new drift's points take their place.
    #[test]
    fn a_lost_drift_shows_red_for_a_second() {
        let styles = styles_for_test();
        let mut drift = Drift::new(&styles, 0).unwrap();
        let mut hud = Hud::default();
        let dt = 1.0 / 60.0;
        let car = sliding(25.0, 0.6);
        let mut now = 0.0;
        let mut last = None;
        for _ in 0..300 {
            now += dt;
            let frame = drift.frame(&car, &[], now, dt);
            last = hud.step(&drift, frame.comment, now).points;
        }
        let last = last.expect("a running drift's points");
        hud.comment = Some((0x1234, now));
        drift.struck(
            Contact {
                size: 6.0,
                racer: false,
                traffic: false,
            },
            now,
        );
        now += dt;
        let frame = drift.frame(&car, &[], now, dt);
        assert!(frame.crashed);
        let held = hud.step(&drift, frame.comment, now);
        assert_eq!((held.points, held.lost), (None, false), "held a frame");
        // The car stops sliding: nothing new is listed.
        let still = sliding(25.0, 0.0);
        now += dt;
        let frame = drift.frame(&still, &[], now, dt);
        let shown = hud.step(&drift, frame.comment, now);
        assert_eq!((shown.points, shown.lost), (Some(last), true));
        assert_eq!(shown.comment, None, "Comment_DATA hidden");
        let first = now;
        let mut until = first;
        for _ in 0..120 {
            now += dt;
            let frame = drift.frame(&still, &[], now, dt);
            let shown = hud.step(&drift, frame.comment, now);
            if shown.lost {
                assert_eq!(shown.points, Some(last));
                until = now;
            } else {
                assert_eq!(shown.points, None);
            }
        }
        assert!(until - first <= POINTS_SECONDS && until - first > POINTS_SECONDS - 2.0 * dt);
        // Lost again, then a new drift counts: its points replace the red.
        let mut drift = Drift::new(&styles, 0).unwrap();
        let mut hud = Hud::default();
        for _ in 0..300 {
            now += dt;
            let frame = drift.frame(&car, &[], now, dt);
            hud.step(&drift, frame.comment, now);
        }
        drift.struck(
            Contact {
                size: 6.0,
                racer: false,
                traffic: false,
            },
            now,
        );
        let mut red = false;
        let mut replaced = false;
        for _ in 0..50 {
            now += dt;
            let frame = drift.frame(&car, &[], now, dt);
            let shown = hud.step(&drift, frame.comment, now);
            red |= shown.lost;
            if red && !shown.lost && shown.points.is_some() {
                replaced = true;
                break;
            }
        }
        assert!(red && replaced, "a new drift within the second takes over");
    }

    /// More than one wheel off the road multiplies by their number at speed.
    #[test]
    fn wheels_off_the_road_count() {
        let car = Car {
            off_road: 3,
            ..sliding(20.0, 0.5)
        };
        assert_eq!(Drift::surface_factor(&car), 3.0);
        let slow = Car {
            off_road: 2,
            ..sliding(7.5, 0.5)
        };
        assert_eq!(Drift::surface_factor(&slow), 1.0);
        assert_eq!(
            Drift::surface_factor(&Car {
                off_road: 1,
                ..sliding(20.0, 0.5)
            }),
            1.0
        );
    }

    /// Two wheels on the drift track's kerbs at speed double the drift's
    /// input and turn its points orange; a lost drift stays red.
    #[test]
    fn a_drift_on_the_kerbs_scores_double_in_orange() {
        let styles = styles_for_test();
        let dt = 1.0 / 60.0;
        let run = |off_road: u8| {
            let mut drift = Drift::new(&styles, 0).unwrap();
            let mut hud = Hud::default();
            let car = Car {
                off_road,
                ..sliding(20.0, 0.5)
            };
            let mut now = 0.0;
            let mut last = (Frame::default(), None);
            for _ in 0..30 {
                now += dt;
                let frame = drift.frame(&car, &[], now, dt);
                let shown = hud.step(&drift, frame.comment, now);
                last = (frame, shown.points_colour());
            }
            last
        };
        let (road, road_colour) = run(0);
        let (kerbs, kerbs_colour) = run(2);
        assert!(
            (kerbs.input - 2.0 * road.input).abs() < 1e-4,
            "{kerbs:?} {road:?}"
        );
        assert_eq!(road_colour, None);
        assert_eq!(kerbs_colour, Some(BONUS));
        let shown = Shown {
            lost: true,
            bonus: true,
            ..Shown::default()
        };
        assert_eq!(shown.points_colour(), Some(LOST));
    }

    /// An AI racer's drift (`0x802228`, its manager's `+0x38`): the same
    /// drift fed through its manager scores the player's input times 1,
    /// 1.25 and 1.5 by the race's difficulty, and banks it.
    #[test]
    fn a_racers_drift_scores_by_the_difficulty() {
        let styles = styles_for_test();
        let dt = 1.0 / 60.0;
        let run = |drift: &mut Drift| {
            let car = sliding(20.0, 0.5);
            let mut now = 0.0;
            let mut input = 0.0;
            for _ in 0..60 {
                now += dt;
                input = drift.frame(&car, &[], now, dt).input;
            }
            // Straight, nothing fed: the drift banks 0.3 s later.
            let straight = Car { angle: 0.0, ..car };
            for _ in 0..30 {
                now += dt;
                drift.frame(&straight, &[], now, dt);
            }
            input
        };
        let player = run(&mut Drift::new(&styles, 0).unwrap());
        for (difficulty, factor) in AI_DIFFICULTY.iter().enumerate() {
            let mut racer = Drift::racer(&styles, 0, difficulty).unwrap();
            let input = run(&mut racer);
            assert!(
                (input - player * factor).abs() < 1e-3,
                "{difficulty}: {input} {player}"
            );
            assert!(racer.total() > 0.0, "{difficulty}: nothing banked");
        }
        assert_eq!(Drift::racer(&styles, 0, 9).unwrap().difficulty, 1.5);
    }

    /// Going back along the route scores nothing until the car is past
    /// the most it had reached again (`0x56C940`); the handbrake scores.
    #[test]
    fn progress_backward_scores_nothing() {
        let styles = styles_for_test();
        let dt = 1.0 / 60.0;
        let mut drift = Drift::new(&styles, 0).unwrap();
        let mut now = 0.0;
        let at = |progress: f32| Car {
            progress,
            ..sliding(20.0, 0.5)
        };
        drift.frame(&at(0.5), &[], dt, dt);
        assert!(drift.progress_most == 0.5);
        now += dt;
        assert_eq!(drift.frame(&at(0.49), &[], now, dt).input, 0.0, "behind");
        assert_eq!(drift.progress_most, 0.5);
        now += dt;
        assert!(
            drift.frame(&at(0.5), &[], now, dt).input > 0.0,
            "back at the most"
        );
        // No handbrake in the original's gate.
        let mut drift = Drift::new(&styles, 0).unwrap();
        assert!(drift.frame(&sliding(20.0, 0.5), &[], dt, dt).input > 0.0);
    }

    /// The wrong way takes the multiplier one step each 1.5 s (`0x56CB50`)
    /// with the losing warning; it does not reset it at once.
    #[test]
    fn the_wrong_way_takes_the_multiplier_a_step_at_a_time() {
        let styles = styles_for_test();
        let mut drift = Drift::new(&styles, 0).unwrap();
        let dt = 1.0 / 60.0;
        let mut now = 0.0;
        while drift.multiplier < 4 {
            now += dt;
            drift.frame(&sliding(25.0, 0.6), &[], now, dt);
        }
        let wrong = Car {
            wrong_way: true,
            ..sliding(25.0, 0.6)
        };
        now += dt;
        let frame = drift.frame(&wrong, &[], now, dt);
        assert_eq!(frame.input, 0.0);
        assert!(drift.losing);
        assert_eq!(drift.multiplier, 3, "one step at once");
        for _ in 0..60 {
            now += dt;
            drift.frame(&wrong, &[], now, dt);
        }
        assert_eq!(drift.multiplier, 3, "the next after 1.5 s");
        for _ in 0..40 {
            now += dt;
            drift.frame(&wrong, &[], now, dt);
        }
        assert_eq!(drift.multiplier, 2);
    }
}
