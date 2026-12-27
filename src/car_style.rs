//! Style points, and the nitrous they earn (item 129, research note N47:
//! `tools/research-next/n47_*_spec.json`; the node is R5's, in
//! `drift_score`; the bottle's refill R4's, `car_nitrous::Bottle::refill_by`).
//!
//! **The nodes** (`0x56EBE0`): the style table's 39 records (`GLOBALB.BUN`
//! chunk `0x34A07`), each kept when its race mask (`+0x07`) has the mode's
//! bit (`0x56EC10`: drift 4, drag 2, a sprint 8, `0x89E7E5`'s mode 0x20,
//! Street X 16, else 64 with `0x89E7E1` and 1 without). Free roam and a
//! circuit take 1: power slides, hang time, drafting, driving backwards,
//! the 360, the J-turn, burnouts, the purge's spray show, traffic's hits,
//! shortcuts and the race's own (places gained, clean laps, best laps).
//!
//! **The measurements** (`0x6016A0`'s Misc, once a frame, before the nodes
//! update): a power slide (`0x56F4C0`) feeds node 34 the speed times the
//! slip angle over 20, at most 1, past 5 degrees and 40 mph on all four
//! wheels with the body clear; a contact under 0.1 s old over 5 loses it.
//! Hang time (`0x56F020`): node 35, no wheel down, the car's underside more
//! than 0.75 m over the ground, and to begin one 0.8 s in the air and no
//! contact for 0.3 s. Drafting (`0x56F720`) node 36 with the draft over 0.25
//! past 20 m/s; backwards past 40 mph node 37, a contact under 0.3 s old
//! over 3 losing it. The 360 (`0x56F620`): spinning over 2 rad/s it takes the
//! heading, and each turn of 170 degrees or more from the last one taken,
//! while still over 1 rad/s, counts; the third triggers node 22. The J-turn
//! (`0x56FA60`): backwards at 30 mph arms it, then forwards past 20 mph
//! triggers node 25, under 20 mph in between disarms it. A burnout
//! (`0x5F770B`): in a race's first 5 s the driven wheels' mean slip over 0.5
//! arms it, and its end under 0.5 triggers node 26 with the distance it
//! covered. The purge accepted triggers node 15; a hit on traffic node 16
//! at `min(size / 40, 1)` (a penalty: past 0.6 it banks negative). The
//! hydraulics (`0x56F9B0`, `car_hydraulics`): two corners or more pushed by
//! the bounce this frame (`+0x408..0x40B`) trigger node 33, "Bounce", at
//! most 20 times; corners rising or falling (`0x5ED470` 2 or 3) feed node
//! 38, "Hydros", a quarter each, while no bounce is asked for (`0x5ED290`),
//! which keeps a hopping car from hang time as well (`0x56F020`).
//!
//! **The refill** (`0x6016A0`): the banks' sum taken after the measurements
//! and before the nodes update; while the refill is on (`0x89E7E7`, on in
//! free roam, `0x53FC20`) the bottle moves by the sum's change over 15,
//! times 0.01 (`0x78425C`): 1,500 points fill an empty bottle, a penalty
//! takes charge back.
//!
//! Ours: a contact's size is the speed into what was struck, as the drift's
//! (`drift_score`); the car's underside is its origin's height over the
//! ground less its height at rest. A shortcut (20) is the path file's zone
//! of kind 11, paid the first time it is entered ([`Shortcuts`]); a best lap
//! (23) when the lap board shows one (`0x4AA497`). The head start
//! (24) and the places gained (29 to 32) read the race's clock and place
//! (`0x56F720`).
//!
//! **Near misses** (`0x56F170`, [`NearMiss`]): traffic's cars paired with
//! the player's by `car_contact`'s reach, the hulls' gap the pair's
//! `+0x10`; a near miss (21) at a gap under 1.5 m and a closing speed over
//! 80 mph, a leapfrog (27) over a car from the air, each paid once the pair
//! parts untouched; the racers' pairs as traffic's.

use crate::drift_score::{Node, State, Style};

/// Node indices, the style table's order.
pub const SPRAY_SHOW: usize = 15;
pub const TRAFFIC_HIT: usize = 16;
pub const LEAD_LAP: usize = 17;
pub const CLEAN_SECTION: usize = 18;
pub const CLEAN_LAP: usize = 19;
pub const SHORTCUT: usize = 20;
pub const BEST_LAP: usize = 23;
pub const NEAR_MISS: usize = 21;
pub const SPIN: usize = 22;
pub const HEAD_START: usize = 24;
pub const J_TURN: usize = 25;
pub const BURNOUT: usize = 26;
pub const LEAPFROG: usize = 27;
/// "Bounce" and "Hydros" (`0x56F9B0`).
pub const BOUNCE: usize = 33;
pub const HYDROS: usize = 38;
pub const POWER_SLIDE: usize = 34;
pub const HANG_TIME: usize = 35;
pub const DRAFTING: usize = 36;
pub const REVERSE: usize = 37;

/// `0x79DB34` x `0x784244`: a power slide's least slip angle, radians.
pub fn slide_angle() -> f32 {
    5.0f32 * f32::from_bits(0x3C8E_FA35)
}
/// `0x79DB38`: 40 mph, m/s.
pub const SLIDE_SPEED: f32 = f32::from_bits(0x418F_0C79);
/// `0x79DB3C`.
pub const SLIDE_SCALE: f32 = 20.0;
/// `0x79DB20`, `0x79DB30`: a contact that loses a power slide.
pub const SLIDE_CONTACT_AGE: f32 = 0.1;
pub const SLIDE_CONTACT_SIZE: f32 = 5.0;
/// `0x79DB40`: hang time's least height of the underside.
pub const HANG_HEIGHT: f32 = 0.75;
/// `0x7850EC`, `0x79DB24`: to begin a hang time, the air time and the
/// contact's age.
pub const HANG_AIR: f32 = 0.8;
pub const HANG_CONTACT_AGE: f32 = 0.3;
/// `0x79DB1C`: a hit over this (the capture `0x56FB20` admits one of 3 or
/// more, `0x79DB2C`, under 0.1 s old) clears the clean flags.
pub const CLEAN_HIT: f32 = 10.0;
/// `0x56F720`: drafting's speed and least draft.
pub const DRAFT_SPEED: f32 = 20.0;
pub const DRAFT_LEAST: f32 = 0.25;
/// `0x79DB74`: backwards past 40 mph.
pub const REVERSE_SPEED: f32 = f32::from_bits(0x418F_0C79);
/// A contact that loses a backwards run: under 0.3 s, over 3.
pub const REVERSE_CONTACT_AGE: f32 = 0.3;
pub const REVERSE_CONTACT_SIZE: f32 = 3.0;
/// The 360: the yaw rate that starts and holds it, the turn each step.
pub const SPIN_START: f32 = 2.0;
pub const SPIN_HOLD: f32 = 1.0;
/// `0x79DC34`.
pub const SPIN_STEP: f32 = 170.0;
/// `0x784248`: a heading word's degrees.
pub const WORD_DEGREES: f32 = f32::from_bits(0x3BB4_0000);
/// `0x79DB78`, `0x79DB7C`: the J-turn's 30 mph backwards and 20 mph.
pub const J_BACK: f32 = f32::from_bits(0x4156_92B6);
pub const J_FORWARD: f32 = f32::from_bits(0x410F_0C79);
/// The J-turn's contact age.
pub const J_CONTACT_AGE: f32 = 0.1;
/// A burnout's slip, and the race seconds it may start in.
pub const BURNOUT_SLIP: f32 = 0.5;
pub const BURNOUT_WINDOW: f32 = 5.0;
/// `0x79DB68`, `0x79DB6C`: the head start's window in a race's clock, and
/// from its end the places gained count; `0x79DB64`, its least speed (5
/// mph).
pub const HEAD_START_FROM: f32 = 1.0;
pub const HEAD_START_TO: f32 = 1.5;
pub const HEAD_START_SPEED: f32 = 2.235_136_3;
/// The least corners pushed for a bounce, and a moving corner's share of
/// the hydraulics' input (`0x784D28`).
pub const BOUNCE_CORNERS: u8 = 2;
pub const HYDROS_SHARE: f32 = 0.25;
/// A place gained to 4th or better: node 33 less the place (32 for the
/// lead, 29 for 4th; the authored 28, 5th, is never reached).
pub const PLACE_GAINED: usize = 33;
/// `0x79DB28`: a traffic hit's size to its input.
pub const TRAFFIC_SCALE: f32 = 40.0;
/// `0x6016A0`: points to a share of the bottle, `/ 15 x 0x78425C`.
pub const REFILL_POINTS: f32 = 15.0;
pub const REFILL_SCALE: f32 = f32::from_bits(0x3C23_D70A);

/// The modes' bits (`0x56EC10`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    FreeRoam,
    Circuit,
    Sprint,
    Drag,
    Drift,
    StreetX,
}

impl Mode {
    pub fn mask(self) -> u8 {
        match self {
            Mode::Drift => 4,
            Mode::Drag => 2,
            Mode::Sprint => 8,
            Mode::StreetX => 16,
            Mode::FreeRoam | Mode::Circuit => 1,
        }
    }
}

/// Another car whose pair with the player's stands this frame (the
/// physics' pair list `0x86B490`, which the port's `car_contact::near`
/// stands for).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Neighbour {
    /// Which car, kept across frames.
    pub id: usize,
    /// The pair's `+0x10`: the hulls' gap, metres.
    pub gap: f32,
    /// The pair touches (`+0x244`).
    pub touching: bool,
    /// The two bodies' velocities' difference, m/s (`0x4011B0`,
    /// `0x440F70`).
    pub relative_speed: f32,
    /// The centres' distance across the ground (`0x401150` on `+0x60`).
    pub flat_distance: f32,
    /// The player's centre over the other's (`+0x68`).
    pub above: f32,
}

/// `0x56F170`'s state (`Misc +0x1D`, `+0x1E`, `+0x20` to `+0x28`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NearMiss {
    stage: u8,
    leap: bool,
    other: Option<usize>,
}

/// `0x79DB4C`, `0x79DB50`: a leapfrog's reach across and least height.
const LEAP_REACH: f32 = 3.0;
const LEAP_HEIGHT: f32 = 1.0;
/// `0x79DB54`: the gap that takes a pair; times `0x7862E8`'s 1.25, the gap
/// that lets it go.
const NEAR_GAP: f32 = 1.5;
const NEAR_RELEASE: f32 = 1.25;
/// `0x79DB58`: the least closing speed, 80 mph.
const NEAR_SPEED: f32 = 35.762_18;
/// `0x79DB5C`, `0x79DB60`: the player's least speed (30 mph) and the
/// least time since a hit.
const NEAR_OWN_SPEED: f32 = 13.410_818;
const NEAR_HIT_AGE: f32 = 0.2;

impl NearMiss {
    /// `0x56F170`: over 30 mph and clear of any hit for 0.2 s, the first
    /// pair with the player's car is taken: in the air, a car under 3 m
    /// across and more than 1 m below (a leapfrog, node 27); on the ground,
    /// a gap under 1.5 m at a closing speed over 80 mph (a near miss, node
    /// 21). The next frames: the pair gone, or its gap past 1.875 m, the
    /// node is fed once; the pair touching, nothing. The node to feed.
    /// The caller offers no pair whose other car's reset ghost runs
    /// (`0x5EBFA0`), whose race is over (`0x5EC060`, `+0x998`) or that is
    /// off (`+0x550`); the player's own ghost clears it ([`Input::ghost`]).
    /// The pair's `+0x14` and the bodies' `+0x11` are not read.
    pub fn step(
        &mut self,
        speed: f32,
        hit_age: Option<f32>,
        airborne: bool,
        neighbours: &[Neighbour],
    ) -> Option<usize> {
        let clear = hit_age.map_or(true, |age| age > NEAR_HIT_AGE);
        if speed <= NEAR_OWN_SPEED || !clear {
            *self = NearMiss::default();
            return None;
        }
        match self.stage {
            0 => {
                self.leap = false;
                self.other = None;
                for n in neighbours {
                    if airborne {
                        if n.flat_distance < LEAP_REACH && n.above > LEAP_HEIGHT {
                            self.leap = true;
                            self.other = Some(n.id);
                            break;
                        }
                    } else if n.gap < NEAR_GAP && n.relative_speed > NEAR_SPEED {
                        self.other = Some(n.id);
                        break;
                    }
                }
                if self.other.is_some() {
                    self.stage = 1;
                }
            }
            1 => match neighbours.iter().find(|n| Some(n.id) == self.other) {
                None => self.stage = 2,
                Some(n) if n.touching => self.stage = 0,
                Some(n) => {
                    if n.gap > NEAR_GAP * NEAR_RELEASE {
                        self.stage = 2;
                    }
                }
            },
            _ => {}
        }
        if self.stage != 2 {
            return None;
        }
        let node = if self.leap { LEAPFROG } else { NEAR_MISS };
        *self = NearMiss::default();
        Some(node)
    }
}

/// The path file's shortcut zones (`0x56F960`: `0x5D9BF0` with kind 11)
/// and whether each has been taken (its `+0x1A`).
#[derive(Clone, Debug, Default)]
pub struct Shortcuts {
    zones: Vec<crate::rain_precip::Cover>,
    taken: Vec<bool>,
}

/// `0x56F960`'s zone kind.
pub const SHORTCUT_ZONE: u32 = 11;

impl Shortcuts {
    pub fn new(zones: &[crate::shops::Zone]) -> Self {
        let zones: Vec<_> = zones
            .iter()
            .filter(|zone| zone.kind == SHORTCUT_ZONE)
            .map(|zone| crate::rain_precip::Cover {
                kind: zone.kind,
                height: zone.height,
                min: zone.box_min,
                max: zone.box_max,
                polygon: zone.polygon.clone(),
            })
            .collect();
        Shortcuts {
            taken: vec![false; zones.len()],
            zones,
        }
    }

    pub fn len(&self) -> usize {
        self.zones.len()
    }

    /// The first shortcut holding `point`; true the first time it is
    /// entered, which marks it (before the node's own test, so a mode
    /// without node 20 takes it all the same).
    pub fn enter(&mut self, point: [f32; 2]) -> bool {
        let at = [f64::from(point[0]), f64::from(point[1])];
        let Some(index) = crate::rain_precip::query(&self.zones, at, 1 << SHORTCUT_ZONE, None)
        else {
            return false;
        };
        !std::mem::replace(&mut self.taken[index], true)
    }
}

/// The car this frame, as the measurements read it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input<'a> {
    /// Seconds, the accumulator's clock.
    pub now: f32,
    pub dt: f32,
    /// `+0x430`, `+0x42C`: the speed and the forward speed, m/s.
    pub speed: f32,
    pub forward_speed: f32,
    /// `0x59FA10`: the slip angle, radians.
    pub slip_angle: f32,
    /// `+0x424`: wheels down.
    pub wheels_down: u8,
    /// The body touching anything (`+0x3C -> +0x18`).
    pub body_contact: bool,
    /// The underside's height over the ground.
    pub clearance: f32,
    /// `+0xB8`: seconds in the air.
    pub air_time: f32,
    /// `+0x40C`: the heading word.
    pub heading: u16,
    /// `+0x118`: the yaw rate, rad/s.
    pub yaw_rate: f32,
    /// The last contact: its age, seconds, and size.
    pub contact: Option<(f32, f32)>,
    /// A hit on traffic this frame, its size.
    pub traffic_hit: f32,
    /// A press of the nitrous button engaged the bottle this frame while
    /// `0x5ECDB0` reads purging (`0x602BD0`'s `0xA3`).
    pub purge: bool,
    /// The draft (`+0x4DC`).
    pub draft: f32,
    /// The corners the hydraulics' bounce pushed this frame
    /// (`+0x408..0x40B`), and those rising or falling (`0x5ED470` 2 or 3).
    pub pushed: u8,
    pub lifting: u8,
    /// A bounce is asked for (`0x5ED290`).
    pub bouncing: bool,
    /// The driven wheels' mean longitudinal slip, m/s.
    pub driven_slip: f32,
    /// Metres travelled, for a burnout's distance.
    pub travel: f32,
    /// A race's seconds, `None` in free roam.
    pub race_clock: Option<f32>,
    /// The other cars paired with the player's (`0x56F170`).
    pub neighbours: &'a [Neighbour],
    /// The player's reset ghost runs (`0x5EBFA0`): no near miss.
    pub ghost: bool,
    /// In a race of more than one: the player's place and the racers.
    pub place: Option<(u32, u32)>,
    /// A shortcut entered for the first time (`0x56F960`).
    pub shortcut: bool,
    /// The lap board's best lap this frame (`0x4AA497`).
    pub best_lap: bool,
    /// The largest hit this frame (`0x56FB20`'s capture), its size.
    pub hit: f32,
    /// A section reached for the first time this frame (the participant's
    /// `+0x0E`, `0x5F7C30`: a split or the line past the furthest yet).
    pub section: bool,
    /// A lap made for the first time this frame (`+0x0D`: the lap count
    /// past the most yet, a sprint's finish too).
    pub lap: bool,
    /// The player in front at that lap (`+0x0A` 1; `0x56DD90` in a network
    /// or two-player race, which the port has none of).
    pub leading: bool,
}

/// How many corners are set.
pub fn corners(set: [bool; 4]) -> u8 {
    set.iter().map(|&on| u8::from(on)).sum()
}

/// A moment on the HUD's queue (`0x4C7E20`'s 44 bytes, `0x4C88E0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Message {
    /// `+0x1C`: the style's text.
    pub hash: u32,
    /// `+0x0C`.
    pub score: f32,
    /// `+0x10`: the multiplier, rounded.
    pub count: i32,
    /// `+0x28`: the node was lost (state 4).
    pub crash: bool,
    /// `+0x14`: the node's index, which later frames' updates match.
    pub index: usize,
    /// `+0x08`: the style is continuous (`+0x06`); such a message waits
    /// behind the others and does not fade while its moment runs.
    pub held: bool,
    /// `+0x18`: when it was first drawn, `None` for 0 (each update clears
    /// it; drawing stamps it again).
    pub stamp: Option<f32>,
    /// `+0x20`: drawn once.
    pub begun: bool,
    /// `+0x24`: the node's state as last sent (0 counting, 3 banked, 4
    /// lost), 5 once it fades.
    pub state: u8,
}

/// `SP_Trick_Point` and `SP_Trick_Type` (`HUD_SingleRace`, the style
/// feature's `+0x34` and `+0x38`, R3).
pub const TRICK_POINT: u32 = 0x15D0_E247;
pub const TRICK_TYPE: u32 = 0x2775_4C7F;
/// Their scripts: `animate` (`0x790A9C`), `fadeout` (`0x790AA4`),
/// `fadeoutCrash` (`0x790A8C`).
pub const ANIMATE: u32 = 0x5A8E_4EBE;
pub const FADEOUT: u32 = 0xBCBF_CC87;
pub const FADEOUT_CRASH: u32 = 0xA852_3938;
/// `Tach_NOS_Gamebreaker` (the feature's `+0x48`), the "N2O" over the
/// nitrous's arc, in `HUD_SingleRace` alone; its two scripts, a gain's and a
/// loss's.
pub const GLOW_OBJECT: u32 = 0xFE24_67E3;
pub const GLOW: u32 = 0x0016_2438;
pub const GLOW_2: u32 = 0x5E30_1EA9;
/// The style feature's colours (`0x4F7F19`): `+0x60` (and `+0x64`) the
/// package's green for a gain, `+0x68` red for a loss (`0x4AB87B`).
pub const GAIN: [u8; 4] = [0xCA, 0xF4, 0x8A, 0xFF];
pub const LOSS: [u8; 4] = [0xCF, 0x30, 0x30, 0xFF];
/// The drift's own style (R3's special hash): its points are never divided
/// by the count nor followed by it.
const DRIFT_STYLE: u32 = 0xA46A_AEA8;

/// A script an object runs and the clock it began at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Script {
    pub hash: u32,
    pub at: f32,
}

/// The two texts as the style feature leaves them (`0x4DA710`,
/// `0x4AB780`), in ordinary play: free roam and every race but a drift.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrickHud {
    pub point: Option<Script>,
    pub kind: Option<Script>,
    pub point_text: String,
    /// The style's text, by its language hash.
    pub kind_hash: u32,
    pub colour: [u8; 4],
    pub point_shown: bool,
    pub kind_shown: bool,
    /// The glow and the moment it began: as the points' fade ends it sends
    /// the message that runs `GLOW`, a loss's `GLOW_2`.
    pub glow: Option<Script>,
}

impl TrickHud {
    /// `0x51D040`: `script` is the object's own and has not passed its end.
    fn running(
        script: Option<Script>,
        object: u32,
        hash: u32,
        now: f32,
        length: &dyn Fn(u32, u32) -> f32,
    ) -> bool {
        script.is_some_and(|s| s.hash == hash && now - s.at <= length(object, hash))
    }

    /// `0x4DA710`, once a frame: the first message not held, else the
    /// head, is drawn unless the type's `fadeout` still runs; it leaves
    /// once more than 1 s has passed since it was stamped (0.5 s with
    /// others waiting), at once if it never was; an empty queue hides both
    /// texts once neither `animate` nor `fadeout` runs on the type.
    /// While the glow runs no message is drawn and both texts are hidden.
    /// `length` gives an object's script's length in seconds, from the
    /// package. `points` is the feature's `+0x79`, a car whose bottle the
    /// moments refill: without it the name alone is drawn, with no fade of
    /// the points and so no glow.
    pub fn step(
        &mut self,
        queue: &mut Vec<Message>,
        now: f32,
        length: &dyn Fn(u32, u32) -> f32,
        points: bool,
    ) {
        if let Some(point) = self.point {
            let script = match point.hash {
                FADEOUT => GLOW,
                FADEOUT_CRASH => GLOW_2,
                _ => 0,
            };
            let at = point.at + length(TRICK_POINT, point.hash);
            if script != 0
                && now >= at
                && length(GLOW_OBJECT, script) > 0.0
                && self.glow.is_none_or(|glow| glow.at != at)
            {
                self.glow = Some(Script { hash: script, at });
            }
        }
        self.messages(queue, now, length, points);
        if self.glows(now, length).is_some() {
            self.point_shown = false;
            self.kind_shown = false;
        }
    }

    /// The glow while it runs.
    pub fn glows(&self, now: f32, length: &dyn Fn(u32, u32) -> f32) -> Option<Script> {
        self.glow
            .filter(|glow| Self::running(self.glow, GLOW_OBJECT, glow.hash, now, length))
    }

    fn messages(
        &mut self,
        queue: &mut Vec<Message>,
        now: f32,
        length: &dyn Fn(u32, u32) -> f32,
        points: bool,
    ) {
        if queue.is_empty() {
            if !Self::running(self.kind, TRICK_TYPE, ANIMATE, now, length)
                && !Self::running(self.kind, TRICK_TYPE, FADEOUT, now, length)
            {
                self.point_shown = false;
                self.kind_shown = false;
            }
            return;
        }
        let chosen = queue.iter().position(|m| !m.held).unwrap_or(0);
        if !Self::running(self.kind, TRICK_TYPE, FADEOUT, now, length)
            && self.glows(now, length).is_none()
        {
            self.draw(&mut queue[chosen], now, length, points);
        }
        let limit = if queue.len() > 1 { 0.5 } else { 1.0 };
        if queue[chosen]
            .stamp
            .map_or(true, |stamp| now - stamp > limit)
        {
            queue.remove(chosen);
        }
    }

    /// `0x4AB780`: the texts and their colour, then `animate` on the first
    /// drawing and `fadeout` once the moment banked (or, not held, at
    /// once); the stamp.
    fn draw(&mut self, m: &mut Message, now: f32, length: &dyn Fn(u32, u32) -> f32, points: bool) {
        let gain = !m.crash && m.score >= 0.0;
        self.colour = if gain { GAIN } else { LOSS };
        self.point_text = message_points(m);
        self.kind_hash = m.hash;
        if !m.begun {
            if !Self::running(self.point, TRICK_POINT, FADEOUT, now, length) {
                self.point = Some(Script {
                    hash: ANIMATE,
                    at: now,
                });
                self.point_shown = points;
            }
            if !Self::running(self.kind, TRICK_TYPE, FADEOUT, now, length) {
                self.kind = Some(Script {
                    hash: ANIMATE,
                    at: now,
                });
                self.kind_shown = true;
            }
        } else if m.state == 3 || (!m.held && m.state != 5) {
            self.kind = Some(Script {
                hash: FADEOUT,
                at: now,
            });
            if points {
                let fade = if m.score < 0.0 {
                    FADEOUT_CRASH
                } else {
                    FADEOUT
                };
                self.point = Some(Script {
                    hash: fade,
                    at: now,
                });
            }
            m.state = 5;
        }
        if m.stamp.is_none() {
            m.begun = true;
            m.stamp = Some(now);
        }
    }
}

/// The player's accumulator and its measurements' memory (`Misc`).
#[derive(Clone, Debug, Default)]
pub struct Accumulator {
    nodes: Vec<Option<Node>>,
    /// `+0x194`: the banks' sum the bottle was last paid from.
    paid: f32,
    spin: (i8, f32),
    j_turn: u8,
    /// `-1` waiting, `0` running, else done; and the travel it began at.
    burnout: (i32, f32),
    near: NearMiss,
    /// `Misc +0x10`: the place the gains count from, 0 before a race's
    /// first 1.5 s.
    place: u32,
    /// `Misc +8`, `+9`, `+0xA`: clean since the last section, the last lap
    /// and (read by nothing in the style module) the race; set by
    /// `0x56CDF0`, cleared by a hit over [`CLEAN_HIT`].
    clean: [bool; 3],
    messages: Vec<Message>,
    /// The HUD's style feature is on (Options > Score, `0x5EA8C0`): without
    /// it nothing is queued (`0x4DA6F0`).
    pub queue_messages: bool,
}

impl Accumulator {
    /// `0x56EBE0`: the nodes the mode's mask keeps.
    pub fn new(styles: &[Style], mode: Mode) -> Self {
        let mask = mode.mask();
        Accumulator {
            nodes: styles
                .iter()
                .map(|style| (style.races & mask != 0).then(|| Node::new(*style)))
                .collect(),
            burnout: (-1, 0.0),
            queue_messages: true,
            clean: [true; 3],
            ..Accumulator::default()
        }
    }

    /// A race begun: the Misc's clean flags as `0x56CDF0` makes them (ours:
    /// the port keeps one accumulator through a scene's races).
    pub fn race_started(&mut self) {
        self.clean = [true; 3];
    }

    /// `+0x1C`: a node's multiplier back to 1.
    fn rebase(&mut self, index: usize) {
        if let Some(node) = self.node(index) {
            node.multiplier = 1.0;
        }
    }

    /// `0x56EEE0`: a new section pays a clean section if nothing struck the
    /// car since the last (else it starts clean again from here, the
    /// node's multiplier back to 1); a new lap a clean lap the same way, and
    /// a lead lap if the player is in front (else that node's multiplier
    /// back to 1).
    fn edges(&mut self, f: &Input) {
        let now = f.now;
        if f.section {
            if self.clean[0] {
                self.act(CLEAN_SECTION, 1.0, now);
            } else {
                self.clean[0] = true;
                self.rebase(CLEAN_SECTION);
            }
        }
        if f.lap {
            if self.clean[1] {
                self.act(CLEAN_LAP, 1.0, now);
            } else {
                self.clean[1] = true;
                self.rebase(CLEAN_LAP);
            }
            if f.leading {
                self.act(LEAD_LAP, 1.0, now);
            } else {
                self.rebase(LEAD_LAP);
            }
        }
    }

    fn node(&mut self, index: usize) -> Option<&mut Node> {
        self.nodes.get_mut(index).and_then(Option::as_mut)
    }

    pub fn enabled(&self, index: usize) -> bool {
        self.nodes.get(index).is_some_and(Option::is_some)
    }

    fn feed(&mut self, index: usize, input: f32, now: f32) {
        if let Some(node) = self.node(index) {
            node.feed(input, now);
        }
    }

    fn trigger(&mut self, index: usize, input: f32, now: f32) {
        if let Some(node) = self.node(index) {
            node.trigger(input, now);
        }
    }

    /// `0x56EAB0`: a continuous node fed, a discrete one triggered.
    fn act(&mut self, index: usize, input: f32, now: f32) {
        if let Some(node) = self.node(index) {
            if node.style.continuous {
                node.feed(input, now);
            } else {
                node.trigger(input, now);
            }
        }
    }

    fn abort(&mut self, index: usize) {
        if let Some(node) = self.node(index) {
            if matches!(node.state, State::Active | State::Provisional) {
                node.abort(true);
            }
        }
    }

    /// The banks' sum (`0x56C7D0`).
    pub fn total(&self) -> f32 {
        self.nodes.iter().flatten().map(|node| node.bank).sum()
    }

    /// The moments the HUD shows, oldest first.
    pub fn messages(&self) -> &[Message] {
        &self.messages
    }

    /// The HUD's frame (`0x4DA710`) over the queue; `points` as
    /// [`TrickHud::step`]'s.
    pub fn show(
        &mut self,
        hud: &mut TrickHud,
        now: f32,
        length: &dyn Fn(u32, u32) -> f32,
        points: bool,
    ) {
        hud.step(&mut self.messages, now, length, points);
    }

    /// One frame (`0x6016A0`): the measurements, the sum, the HUD's queue
    /// (`0x56FD10`), the nodes' update; the share of the bottle the sum's
    /// change pays when `refill`.
    pub fn frame(&mut self, input: &Input, refill: bool) -> f32 {
        self.measure(input);
        let total = self.total();
        // What banked or was lost shows before the update clears it.
        if self.queue_messages {
            self.queue();
        } else {
            self.messages.clear();
        }
        for node in self.nodes.iter_mut().flatten() {
            node.update(input.now, input.dt);
        }
        if !refill {
            return 0.0;
        }
        let delta = total - self.paid;
        self.paid = total;
        delta / REFILL_POINTS * REFILL_SCALE
    }

    /// The measurements (`0x6016A0`'s Misc routines and the outside
    /// sources).
    fn measure(&mut self, f: &Input) {
        let now = f.now;
        // The collision's capture (`0x56FB20`) runs before the Misc update.
        if f.hit > CLEAN_HIT {
            self.clean = [false; 3];
        }
        // A power slide (`0x56F4C0`).
        if f.slip_angle.abs() > slide_angle()
            && f.speed > SLIDE_SPEED
            && f.wheels_down == 4
            && !f.body_contact
        {
            if f.contact
                .is_some_and(|(age, size)| age < SLIDE_CONTACT_AGE && size > SLIDE_CONTACT_SIZE)
            {
                self.abort(POWER_SLIDE);
            } else {
                let input = (f.speed * f.slip_angle.abs() / SLIDE_SCALE).min(1.0);
                self.feed(POWER_SLIDE, input, now);
            }
        }
        // Hang time (`0x56F020`).
        if f.wheels_down == 0 && !f.body_contact && !f.bouncing && f.clearance > HANG_HEIGHT {
            let running = self
                .nodes
                .get(HANG_TIME)
                .and_then(Option::as_ref)
                .is_some_and(|node| node.state == State::Active);
            let begins =
                f.air_time > HANG_AIR && f.contact.is_none_or(|(age, _)| age > HANG_CONTACT_AGE);
            if running || begins {
                self.feed(HANG_TIME, 1.0, now);
            }
        }
        // Drafting and driving backwards (`0x56F720`).
        if f.speed > DRAFT_SPEED && f.draft > DRAFT_LEAST {
            self.feed(DRAFTING, f.draft, now);
        }
        if f.forward_speed < -REVERSE_SPEED {
            if f.contact
                .is_some_and(|(age, size)| age < REVERSE_CONTACT_AGE && size > REVERSE_CONTACT_SIZE)
            {
                self.abort(REVERSE);
            } else {
                self.feed(REVERSE, 1.0, now);
            }
        }
        // The 360 (`0x56F620`).
        if f.wheels_down == 4 {
            if let Some(index) = spin_step(&mut self.spin, f.yaw_rate, f.heading) {
                self.trigger(index, 1.0, now);
            }
        }
        // The hydraulics (`0x56F9B0`).
        if f.pushed >= BOUNCE_CORNERS {
            self.act(BOUNCE, 1.0, now);
        }
        if f.lifting > 0 && !f.bouncing {
            self.act(HYDROS, f32::from(f.lifting) * HYDROS_SHARE, now);
        }
        // The J-turn (`0x56FA60`).
        if f.wheels_down == 4 && f.contact.is_none_or(|(age, _)| age > J_CONTACT_AGE) {
            if let Some(index) = j_turn_step(&mut self.j_turn, f.forward_speed, f.speed) {
                self.trigger(index, 1.0, now);
            }
        }
        // A burnout (`0x5F770B`), in a race's first seconds.
        if let Some(clock) = f.race_clock {
            match self.burnout.0 {
                -1 if clock < BURNOUT_WINDOW && f.driven_slip > BURNOUT_SLIP => {
                    self.burnout = (0, f.travel);
                }
                0 if f.driven_slip < BURNOUT_SLIP => {
                    let distance = (f.travel - self.burnout.1).max(0.0);
                    self.burnout = (1, distance);
                    self.trigger(BURNOUT, distance, now);
                }
                _ => {}
            }
        }
        // The head start and the places gained (`0x56F720`): leading at
        // over 5 mph in the race's second second; then each gain to 4th or
        // better on the place last paid.
        if let (Some(clock), Some((place, racers))) = (f.race_clock, f.place) {
            if racers > 1
                && place == 1
                && (HEAD_START_FROM..HEAD_START_TO).contains(&clock)
                && f.speed > HEAD_START_SPEED
            {
                self.trigger(HEAD_START, 1.0, now);
            }
            if clock >= HEAD_START_TO {
                if self.place == 0 {
                    self.place = place;
                }
                if self.place > 1 && place < self.place && place < 5 {
                    self.trigger(PLACE_GAINED - place as usize, 1.0, now);
                    self.place = place;
                }
            }
        }
        // A near miss or a leapfrog (`0x56F170`), fed once the pair parts;
        // none while the player's ghost runs.
        if f.ghost {
            self.near = NearMiss::default();
        } else if let Some(index) = self.near.step(
            f.speed,
            f.contact.map(|(age, _)| age),
            f.wheels_down == 0,
            f.neighbours,
        ) {
            self.act(index, 1.0, now);
        }
        if f.shortcut {
            self.trigger(SHORTCUT, 1.0, now);
        }
        if f.best_lap {
            self.trigger(BEST_LAP, 1.0, now);
        }
        if f.purge {
            self.trigger(SPRAY_SHOW, 1.0, now);
        }
        if f.traffic_hit > 0.0 {
            self.trigger(TRAFFIC_HIT, (f.traffic_hit / TRAFFIC_SCALE).min(1.0), now);
        }
        self.edges(f);
    }

    /// `0x56FD10`'s list and `0x4C88E0`: each node counting, banked or
    /// lost and not held a frame, with a score, updates its message (the
    /// state, the score, the crash, the count unless banked, the stamp
    /// cleared) or makes one (`0x4C7E20`): a loss at the head, a gain at
    /// the tail. Ours: a new message takes the node's state, which
    /// `0x4C7E20` leaves to the pool.
    fn queue(&mut self) {
        for (index, node) in self.nodes.iter().enumerate() {
            let Some(node) = node else { continue };
            let state = match node.state {
                State::Active => 0,
                State::Banked => 3,
                State::Aborted => 4,
                _ => continue,
            };
            if node.hold || node.current == 0.0 {
                continue;
            }
            let count = (node.multiplier + 0.5).trunc() as i32;
            if let Some(m) = self.messages.iter_mut().find(|m| m.index == index) {
                m.crash = state == 4;
                m.state = state;
                m.score = node.current;
                if state != 3 {
                    m.count = count;
                }
                m.stamp = None;
                continue;
            }
            let message = Message {
                hash: node.style.hash,
                score: node.current,
                count,
                crash: state == 4,
                index,
                held: node.style.continuous,
                stamp: None,
                begun: false,
                state,
            };
            if message.score < 0.0 {
                self.messages.insert(0, message);
            } else {
                self.messages.push(message);
            }
        }
    }
}

/// `0x56F620`'s step: the state and the heading taken (degrees); the node
/// to trigger.
pub fn spin_step(spin: &mut (i8, f32), yaw_rate: f32, heading: u16) -> Option<usize> {
    let degrees = f32::from(heading) * WORD_DEGREES;
    let rate = yaw_rate.abs();
    if spin.0 == 0 {
        if rate > SPIN_START {
            *spin = (1, degrees);
        }
        return None;
    }
    if rate <= SPIN_HOLD {
        *spin = (0, 0.0);
        return None;
    }
    let apart = (degrees - spin.1).abs();
    let apart = apart.min(360.0 - apart);
    if apart >= SPIN_STEP {
        *spin = (spin.0 + 1, degrees);
    }
    if spin.0 >= 3 {
        *spin = (0, 0.0);
        return Some(SPIN);
    }
    None
}

/// `0x56FA60`'s step on the forward speed and the speed.
pub fn j_turn_step(state: &mut u8, forward_speed: f32, speed: f32) -> Option<usize> {
    match *state {
        0 => {
            if forward_speed <= -J_BACK {
                *state = 1;
            }
        }
        1 => {
            if speed < J_FORWARD {
                *state = 0;
            } else if forward_speed > J_FORWARD {
                *state = 2;
            }
        }
        _ => {}
    }
    if *state >= 2 {
        *state = 0;
        return Some(J_TURN);
    }
    None
}

/// R3's line for a message (`0x4AB780`): `+%$d`, or `+%$dx%$d` with a count
/// over 1 (the score per count); a loss without the plus. The drift's own
/// style shows its whole score, no count.
pub fn message_points(message: &Message) -> String {
    let positive = message.score >= 0.0 && !message.crash;
    let count = if message.hash == DRIFT_STYLE {
        1
    } else {
        message.count.max(1)
    };
    let each = (message.score / count as f32).trunc() as i64;
    let digits = crate::feng::money(each.unsigned_abs() as u32);
    let number = if each < 0 {
        format!("-{digits}")
    } else {
        digits
    };
    let body = if count > 1 {
        format!("{number}x{count}")
    } else {
        number
    };
    if positive {
        format!("+{body}")
    } else {
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Option<Vec<Style>> {
        let raw = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()?;
        let globalb = if raw.starts_with(b"JDLZ") {
            gizmo_nfs::compression::decompress(&raw).ok()?
        } else {
            raw
        };
        crate::drift_score::styles(&globalb)
    }

    /// A hopping car banks 25 points a push, at most twenty, and nothing on
    /// Street X or a drag strip; two corners rising for a second make 12
    /// points, and a moment under the record's least of 10 makes none.
    #[test]
    fn the_hydraulics_pay_the_bottle() {
        let Some(styles) = table() else {
            return;
        };
        let dt = 1.0 / 30.0;
        let run = |mode: Mode, seconds: f32, make: &dyn Fn(usize) -> (u8, u8, bool)| {
            let mut a = Accumulator::new(&styles, mode);
            let mut paid = 0.0;
            let frames = (seconds / dt).round() as usize;
            for k in 0..frames + 30 {
                let (pushed, lifting, bouncing) = if k < frames { make(k) } else { (0, 0, false) };
                let input = Input {
                    now: 1.0 + k as f32 * dt,
                    dt,
                    wheels_down: 4,
                    pushed,
                    lifting,
                    bouncing,
                    ..Input::default()
                };
                paid += a.frame(&input, true);
            }
            (a.total(), paid)
        };
        // A push every third frame, three of them.
        let hop = |k: usize| (if k % 3 == 0 { 2 } else { 0 }, 2, true);
        let (total, paid) = run(Mode::FreeRoam, 0.3, &hop);
        assert_eq!(total, 75.0);
        assert!((paid - 75.0 / REFILL_POINTS * REFILL_SCALE).abs() < 1e-5);
        // Held to 20 moments.
        assert_eq!(run(Mode::FreeRoam, 10.0, &hop).0, 500.0);
        // One corner's push is no bounce; a drag keeps Hydros alone; Street
        // X neither.
        assert_eq!(run(Mode::FreeRoam, 1.0, &|_| (1, 0, true)).0, 0.0);
        assert_eq!(run(Mode::Drag, 1.0, &hop).0, 0.0);
        assert_eq!(run(Mode::StreetX, 1.0, &hop).0, 0.0);
        let rise = |_: usize| (0, 2, false);
        for mode in [Mode::FreeRoam, Mode::Sprint, Mode::Drag] {
            let (total, _) = run(mode, 1.0, &rise);
            assert!((12.0..=13.0).contains(&total), "{mode:?} {total}");
        }
        // The slew's 0.4 s to the top on two corners: under 10 points.
        assert_eq!(run(Mode::FreeRoam, 0.4, &rise).0, 0.0);
        // All four over it.
        assert!(run(Mode::FreeRoam, 0.6, &|_| (0, 4, false)).0 >= 10.0);
    }

    /// A discrete moment banks at once; the banks' growth pays the bottle
    /// a hundredth of a fill each 15 points; a traffic hit past 0.6 takes
    /// it back.
    #[test]
    fn style_points_pay_the_bottle() {
        let Some(styles) = table() else {
            return;
        };
        let mut a = Accumulator::new(&styles, Mode::FreeRoam);
        let frame = |a: &mut Accumulator, now: f32, f: Input| {
            a.frame(
                &Input {
                    now,
                    dt: 1.0 / 30.0,
                    ..f
                },
                true,
            )
        };
        // The purge's spray show: 100 points, once.
        let paid = frame(
            &mut a,
            1.0,
            Input {
                purge: true,
                ..Input::default()
            },
        );
        assert_eq!(a.total(), 100.0);
        assert!((paid - 100.0 / 15.0 * 0.01).abs() < 1e-6);
        assert_eq!(a.messages().len(), 1);
        assert_eq!(message_points(&a.messages()[0]), "+100");
        let paid = frame(
            &mut a,
            1.1,
            Input {
                purge: true,
                ..Input::default()
            },
        );
        assert_eq!(paid, 0.0, "the spray show counts once");
        // A traffic hit at 0.5 is no penalty, at 1 it is -50.
        frame(
            &mut a,
            2.0,
            Input {
                traffic_hit: 20.0,
                ..Input::default()
            },
        );
        assert_eq!(a.total(), 100.0);
        let paid = frame(
            &mut a,
            3.0,
            Input {
                traffic_hit: 60.0,
                ..Input::default()
            },
        );
        assert_eq!(a.total(), 50.0);
        assert!(paid < 0.0);
    }

    #[test]
    fn the_points_print_as_r3s() {
        let message = |score: f32, count: i32, crash: bool| Message {
            hash: 0,
            score,
            count,
            crash,
            index: 0,
            held: false,
            stamp: None,
            begun: false,
            state: 3,
        };
        assert_eq!(message_points(&message(1500.0, 1, false)), "+1,500");
        assert_eq!(message_points(&message(1500.0, 3, false)), "+500x3");
        assert_eq!(message_points(&message(-50.0, 1, false)), "-50");
        assert_eq!(message_points(&message(120.0, 1, true)), "120");
        let drift = Message {
            hash: DRIFT_STYLE,
            ..message(1500.0, 3, false)
        };
        assert_eq!(message_points(&drift), "+1,500");
    }

    /// The package's scripts: `animate` 600 ms, the fades 900 ms, the
    /// glows 800 ms.
    fn lengths(_object: u32, script: u32) -> f32 {
        match script {
            ANIMATE => 0.6,
            GLOW | GLOW_2 => 0.8,
            _ => 0.9,
        }
    }

    fn moment(index: usize, score: f32, held: bool, state: u8) -> Message {
        Message {
            hash: 0x1000 + index as u32,
            score,
            count: 1,
            crash: state == 4,
            index,
            held,
            stamp: None,
            begun: false,
            state,
        }
    }

    #[test]
    fn a_banked_moment_animates_fades_and_leaves_after_a_second() {
        let mut hud = TrickHud::default();
        let mut queue = vec![moment(15, 100.0, false, 3)];
        hud.step(&mut queue, 10.0, &lengths, true);
        assert!(hud.kind_shown && hud.point_shown);
        assert_eq!(hud.kind.unwrap().hash, ANIMATE);
        assert_eq!(hud.point_text, "+100");
        assert_eq!(hud.colour, GAIN);
        assert_eq!(queue[0].stamp, Some(10.0));
        // The next frame it banked: the fade on both.
        hud.step(&mut queue, 10.05, &lengths, true);
        assert_eq!(hud.kind.unwrap().hash, FADEOUT);
        assert_eq!(hud.point.unwrap().hash, FADEOUT);
        assert_eq!(queue[0].state, 5);
        // Kept to 1 s from the stamp, strictly over it gone.
        hud.step(&mut queue, 11.0, &lengths, true);
        assert_eq!(queue.len(), 1);
        hud.step(&mut queue, 11.01, &lengths, true);
        assert!(queue.is_empty());
        // The fade has ended: hidden.
        hud.step(&mut queue, 11.01, &lengths, true);
        assert!(!hud.kind_shown && !hud.point_shown);
    }

    #[test]
    fn a_loss_is_red_and_fades_as_a_crash() {
        let mut hud = TrickHud::default();
        let mut queue = vec![moment(16, -50.0, false, 4)];
        hud.step(&mut queue, 1.0, &lengths, true);
        assert_eq!(hud.colour, LOSS);
        assert_eq!(hud.point_text, "-50");
        hud.step(&mut queue, 1.05, &lengths, true);
        assert_eq!(hud.point.unwrap().hash, FADEOUT_CRASH);
        assert_eq!(hud.kind.unwrap().hash, FADEOUT);
    }

    #[test]
    fn a_running_moment_stays_until_it_banks_and_waits_behind_a_discrete_one() {
        let mut hud = TrickHud::default();
        // A power slide counting: held, updated each frame (the stamp
        // cleared), never faded while it runs.
        let mut queue = vec![moment(34, 40.0, true, 0)];
        for frame in 0..60 {
            let now = frame as f32 / 30.0;
            queue[0].stamp = None;
            queue[0].state = 0;
            hud.step(&mut queue, now, &lengths, true);
            assert_eq!(queue.len(), 1);
            assert_eq!(hud.kind.unwrap().hash, ANIMATE);
        }
        // A J-turn banks meanwhile: drawn first, the slide waits.
        queue.push(moment(25, 300.0, false, 3));
        hud.step(&mut queue, 2.0, &lengths, true);
        assert_eq!(hud.kind_hash, 0x1000 + 25);
    }

    #[test]
    fn a_moment_that_arrives_during_a_fade_is_dropped() {
        let mut hud = TrickHud::default();
        let mut queue = vec![moment(15, 100.0, false, 3)];
        hud.step(&mut queue, 0.0, &lengths, true);
        hud.step(&mut queue, 0.05, &lengths, true);
        assert_eq!(hud.kind.unwrap().hash, FADEOUT);
        queue.clear();
        // Never drawn while the fade runs, so never stamped: it leaves.
        queue.push(moment(25, 300.0, false, 3));
        hud.step(&mut queue, 0.5, &lengths, true);
        assert!(queue.is_empty());
        assert_eq!(hud.point_text, "+100");
    }

    /// The points' fade ends in the glow, 0.9 s on, green for a gain and
    /// the loss's own for a loss; while it runs nothing else is drawn and a
    /// message that arrives leaves. A car whose bottle nothing refills shows
    /// the name alone and never glows.
    #[test]
    fn the_points_end_in_the_glow() {
        for (score, glow) in [(100.0, GLOW), (-50.0, GLOW_2)] {
            let mut hud = TrickHud::default();
            let mut queue = vec![moment(15, score, false, 3)];
            for now in [0.0, 0.05, 0.9] {
                hud.step(&mut queue, now, &lengths, true);
                assert_eq!(hud.glows(now, &lengths), None, "{now}");
            }
            hud.step(&mut queue, 1.0, &lengths, true);
            let running = hud.glows(1.0, &lengths).unwrap();
            assert_eq!((running.hash, running.at), (glow, 0.05 + 0.9));
            queue.clear();
            queue.push(moment(25, 300.0, false, 3));
            hud.step(&mut queue, 1.1, &lengths, true);
            assert!(!hud.kind_shown && !hud.point_shown && queue.is_empty());
            // Once, whatever comes after.
            hud.step(&mut queue, 1.8, &lengths, true);
            assert_eq!(hud.glows(1.8, &lengths), None);
            hud.step(&mut queue, 5.0, &lengths, true);
            assert_eq!(hud.glows(5.0, &lengths), None);
        }
        let mut hud = TrickHud::default();
        let mut queue = vec![moment(15, 100.0, false, 3)];
        hud.step(&mut queue, 0.0, &lengths, false);
        assert!(hud.kind_shown && !hud.point_shown);
        for frame in 1..60 {
            let now = frame as f32 / 20.0;
            hud.step(&mut queue, now, &lengths, false);
            assert!(!hud.point_shown && hud.glows(now, &lengths).is_none());
        }
    }

    /// The scripts and the glow's in the package.
    #[test]
    fn the_glow_is_the_packages() {
        let Some(package) =
            crate::feng::rest_check::package("GLOBAL/InGameFreeRoam.bun", "HUD_SingleRace.fng")
        else {
            return;
        };
        let object = |hash: u32| {
            package
                .objects
                .iter()
                .find(|object| object.hash == hash)
                .unwrap()
        };
        for script in [GLOW, GLOW_2] {
            let length = object(GLOW_OBJECT).script(script).unwrap().length;
            assert_eq!((length, lengths(GLOW_OBJECT, script)), (800, 0.8));
        }
        for (script, message) in [(FADEOUT, 0x033B_7534), (FADEOUT_CRASH, 0xBFED_9EA5)] {
            let script = object(TRICK_POINT).script(script).unwrap();
            assert_eq!(script.length, 900);
            assert!(script
                .events
                .iter()
                .any(|event| event.message == message && event.time == 900));
        }
    }

    fn neighbour(gap: f32, relative_speed: f32) -> Neighbour {
        Neighbour {
            id: 7,
            gap,
            touching: false,
            relative_speed,
            flat_distance: 4.0,
            above: 0.0,
        }
    }

    /// N47's `near_miss`, `near_distance` and `leapfrog` fixtures: taken at
    /// a gap strictly under 1.5 m and a closing speed strictly over
    /// `0x79DB58`; paid when the pair goes.
    #[test]
    fn a_near_miss_is_paid_once_the_pair_parts() {
        let mut near = NearMiss::default();
        let close = [neighbour(1.0, 36.0)];
        assert_eq!(near.step(20.0, None, false, &close), None);
        assert_eq!(near.stage, 1);
        assert_eq!(near.step(20.0, None, false, &[]), Some(NEAR_MISS));
        assert_eq!(near.stage, 0);
        // At the speed itself, or the gap itself, nothing is taken.
        for n in [neighbour(1.0, NEAR_SPEED), neighbour(NEAR_GAP, 40.0)] {
            let mut near = NearMiss::default();
            near.step(20.0, None, false, &[n]);
            assert_eq!(near.stage, 0);
        }
        // Past 1.875 m apart it is paid with the pair still standing.
        let mut near = NearMiss::default();
        near.step(20.0, None, false, &close);
        assert_eq!(near.step(20.0, None, false, &[neighbour(1.8, 36.0)]), None);
        assert_eq!(
            near.step(20.0, None, false, &[neighbour(1.9, 36.0)]),
            Some(NEAR_MISS)
        );
        // Touching takes it back.
        let mut near = NearMiss::default();
        near.step(20.0, None, false, &close);
        let touched = Neighbour {
            touching: true,
            ..close[0]
        };
        assert_eq!(near.step(20.0, None, false, &[touched]), None);
        assert_eq!(near.stage, 0);
        // Under 30 mph, or within 0.2 s of a hit, nothing.
        let mut near = NearMiss::default();
        near.step(13.0, None, false, &close);
        assert_eq!(near.stage, 0);
        near.step(20.0, Some(0.1), false, &close);
        assert_eq!(near.stage, 0);
    }

    #[test]
    fn a_leapfrog_is_a_car_cleared_from_the_air() {
        let mut near = NearMiss::default();
        let under = Neighbour {
            flat_distance: 2.0,
            above: 1.5,
            ..neighbour(5.0, 0.0)
        };
        near.step(20.0, None, true, &[under]);
        assert_eq!(near.stage, 1);
        assert_eq!(near.step(20.0, None, true, &[]), Some(LEAPFROG));
        // On the ground the same car is no leapfrog.
        let mut near = NearMiss::default();
        near.step(20.0, None, false, &[under]);
        assert_eq!(near.stage, 0);
    }

    /// N47's `head_start` and `position_gain` fixtures: the window
    /// [1.0, 1.5) s; prior 6, a gain to 1st to 4th pays 32 to 29, 5th none.
    #[test]
    fn the_head_start_and_places_gained_follow_the_race() {
        let Some(styles) = table() else {
            return;
        };
        for (clock, paid) in [(0.99, false), (1.0, true), (1.49, true), (1.5, false)] {
            let mut a = Accumulator::new(&styles, Mode::Circuit);
            a.frame(
                &Input {
                    now: 1.0,
                    dt: 1.0 / 30.0,
                    speed: 30.0 / 2.237,
                    race_clock: Some(clock),
                    place: Some((1, 4)),
                    ..Input::default()
                },
                true,
            );
            assert_eq!(
                a.messages().iter().any(|m| m.index == HEAD_START),
                paid,
                "{clock}"
            );
        }
        for (rank, node) in [
            (1, Some(32)),
            (2, Some(31)),
            (3, Some(30)),
            (4, Some(29)),
            (5, None),
        ] {
            let mut a = Accumulator::new(&styles, Mode::Circuit);
            let mut at = |a: &mut Accumulator, place: u32, now: f32| {
                a.frame(
                    &Input {
                        now,
                        dt: 1.0 / 30.0,
                        race_clock: Some(now),
                        place: Some((place, 6)),
                        ..Input::default()
                    },
                    true,
                );
            };
            at(&mut a, 6, 2.0);
            at(&mut a, rank, 3.0);
            assert_eq!(a.messages().last().map(|m| m.index), node, "{rank}");
            assert_eq!(a.place, if rank < 5 { rank } else { 6 });
        }
    }

    /// `0x56EEE0`: sections and laps pay while clean; a hit over 10 makes
    /// the next one start clean again instead; a lap pays a lead lap only
    /// in front.
    #[test]
    fn clean_sections_and_laps_pay_until_a_hard_hit() {
        let Some(styles) = table() else {
            return;
        };
        let mut a = Accumulator::new(&styles, Mode::Circuit);
        for k in [LEAD_LAP, CLEAN_SECTION, CLEAN_LAP] {
            assert!(a.enabled(k), "{k}");
        }
        let mut now = 1.0f32;
        let mut step = |a: &mut Accumulator, input: Input| {
            now += 1.0;
            a.frame(
                &Input {
                    now,
                    dt: 1.0 / 30.0,
                    race_clock: Some(now),
                    ..input
                },
                true,
            );
            a.messages().last().map(|m| m.index)
        };
        let section = Input {
            section: true,
            ..Input::default()
        };
        // Clean from the start: the first section pays.
        assert_eq!(step(&mut a, section), Some(CLEAN_SECTION));
        // A light knock keeps it clean.
        a.messages.clear();
        step(
            &mut a,
            Input {
                hit: 9.0,
                ..Input::default()
            },
        );
        assert_eq!(step(&mut a, section), Some(CLEAN_SECTION));
        // A hard hit: the next section only starts clean again, its
        // multiplier back to 1; the one after pays.
        a.messages.clear();
        step(
            &mut a,
            Input {
                hit: 12.0,
                ..Input::default()
            },
        );
        let before = a.total();
        assert_eq!(step(&mut a, section), None);
        assert_eq!(a.total(), before);
        assert_eq!(a.nodes[CLEAN_SECTION].as_ref().unwrap().multiplier, 1.0);
        assert_eq!(step(&mut a, section), Some(CLEAN_SECTION));
        // The hard hit cleared the lap's flag too: the first lap in front
        // pays only a lead lap and starts the lap clean again; the next
        // pays both.
        let lead = Input {
            lap: true,
            leading: true,
            ..Input::default()
        };
        a.messages.clear();
        step(&mut a, lead);
        let paid: Vec<usize> = a.messages().iter().map(|m| m.index).collect();
        assert_eq!(paid, vec![LEAD_LAP]);
        a.messages.clear();
        step(&mut a, lead);
        let paid: Vec<usize> = a.messages().iter().map(|m| m.index).collect();
        assert!(
            paid.contains(&CLEAN_LAP) && paid.contains(&LEAD_LAP),
            "{paid:?}"
        );
        // Behind, after a hard hit: neither.
        a.messages.clear();
        step(
            &mut a,
            Input {
                hit: 20.0,
                ..Input::default()
            },
        );
        step(
            &mut a,
            Input {
                lap: true,
                ..Input::default()
            },
        );
        assert!(a.messages().is_empty(), "{:?}", a.messages());
        assert_eq!(a.nodes[LEAD_LAP].as_ref().unwrap().multiplier, 1.0);
        // A new race starts clean.
        a.clean = [false; 3];
        a.race_started();
        assert_eq!(a.clean, [true; 3]);
    }

    #[test]
    fn a_shortcut_pays_once() {
        let zone = crate::shops::Zone {
            kind: SHORTCUT_ZONE,
            centre: [5.0, 5.0],
            direction: [1.0, 0.0],
            height: 0.0,
            box_min: [0.0, 0.0],
            box_max: [10.0, 10.0],
            name_hash: 0,
            words: [0; 3],
            polygon: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
        };
        let other = crate::shops::Zone {
            kind: 5,
            ..zone.clone()
        };
        let mut shortcuts = Shortcuts::new(&[other, zone]);
        assert_eq!(shortcuts.len(), 1);
        assert!(!shortcuts.enter([20.0, 5.0]));
        assert!(shortcuts.enter([5.0, 5.0]));
        assert!(!shortcuts.enter([5.0, 6.0]));
    }

    /// Bayview's free roam holds shortcut zones of its own.
    #[test]
    fn bayview_has_shortcuts() {
        let Ok(bytes) = std::fs::read("../nfsu2/TRACKS/ROUTESL4RA/PathsFreeRoam.bin") else {
            return;
        };
        let shortcuts = Shortcuts::new(&crate::shops::parse_zones(&bytes));
        eprintln!("free roam shortcuts: {}", shortcuts.len());
        assert!(shortcuts.len() > 0);
    }

    #[test]
    fn the_queue_updates_a_nodes_message_and_puts_losses_first() {
        let Some(styles) = table() else {
            return;
        };
        let mut a = Accumulator::new(&styles, Mode::FreeRoam);
        a.frame(
            &Input {
                now: 1.0,
                dt: 1.0 / 30.0,
                purge: true,
                ..Input::default()
            },
            true,
        );
        assert_eq!(a.messages().len(), 1);
        assert_eq!(a.messages()[0].index, SPRAY_SHOW);
        assert!(!a.messages()[0].held);
        a.frame(
            &Input {
                now: 2.0,
                dt: 1.0 / 30.0,
                traffic_hit: 60.0,
                ..Input::default()
            },
            true,
        );
        assert_eq!(a.messages()[0].index, TRAFFIC_HIT);
        assert!(a.messages()[0].crash || a.messages()[0].score < 0.0);
        // Off (Options > Score): nothing queued.
        a.queue_messages = false;
        a.frame(
            &Input {
                now: 3.0,
                dt: 1.0 / 30.0,
                ..Input::default()
            },
            true,
        );
        assert!(a.messages().is_empty());
    }
}
