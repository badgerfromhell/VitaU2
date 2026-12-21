//! The intros' event tracks (item 157, research note O7: `o7_events.py`,
//! `o7_events_spec.json`): `NIS\Scene_<name>_EvtTrk.txt`, the rows the
//! original reads (`0x432C00`, `0x432D00`), expands, sorts and ticks
//! (`0x4395F0`, `0x4392E0`).
//!
//! A row is `EVENT: <frame> <NAME> <arguments>`, a comment after `//`. A
//! record is seven 32-bit words: the kind, the frame (as a float), the car
//! or an argument, a subtype or tag, an integer parameter and two floats.
//! The three sequence rows (`SEQ_CAR_NITRO`, `SEQ_CAR_BURNOUT`,
//! `SEQ_CAR_TORQUE`) expand into several records from templates in the
//! executable's data (`0x7EA240` to `0x7EA4DF`).
//!
//! The records are sorted by frame with the original's heapsort
//! (`0x5D40F0`), which is not stable, and played by a clock: a record is
//! due when its frame over 30 is below the clock, strictly. The dispatcher
//! (`0x4392E0`) is the car runtime's and the world's: what each record asks
//! of them is returned as an [`Action`] for the caller to apply or to
//! leave, and a positive persistent effect is asked again every tick.
//!
//! Ours applies none of them: the intro plays the camera and the cars'
//! tracks, and the actions are counted into the run log.

use std::collections::BTreeMap;

use crate::world_anim::bstring_hash;

/// The records an event track holds (`0x432A70`).
pub const CAPACITY: usize = 100;

/// `0x786460`: a frame in seconds, the float 1 / 30.
const FRAME_SECONDS: f64 = 0.033_333_335_071_802_14;

/// The event names (`0x785E00` to `0x785EF4`), kind 1 to 14.
pub const KINDS: [&str; 14] = [
    "CAR_TRIGGER_EFFECT",
    "CAR_HYDRAULIC_BOUNCE",
    "CAR_HYDRAULIC_EXTEND",
    "CAR_BRAKE_LOCK",
    "CAR_BURNOUT_ADDITIVE",
    "CAR_ENGINE_TORQUE",
    "SEQ_CAR_NITRO",
    "SEQ_CAR_BURNOUT",
    "SEQ_CAR_TORQUE",
    "SCREEN_FLASH",
    "WORLD_ANIM_EVENT",
    "WORLD_MESSAGE",
    "CAR_AUDIO_PATTERN",
    "CAR_AUDIO_REV",
];
/// The effects (`0x785F08` to `0x785F48`), values 10 to 13.
pub const EFFECTS: [&str; 4] = [
    "CARFX_NITRO",
    "CARFX_EXHAUST_SMOKE",
    "CARFX_EXHAUST_BLOWOFF",
    "CARFX_NOS_BLOWOFF",
];
/// The world messages (`0x785F54`, `0x785F64`), values 1 and 2.
pub const MESSAGES: [&str; 2] = ["DOOR_POSITION", "ANIM_POSITION"];
/// The wheels (`0x785F74` to `0x785FA4`), values 0 to 3.
pub const WHEELS: [&str; 4] = [
    "CAR_WHEEL_FL",
    "CAR_WHEEL_FR",
    "CAR_WHEEL_RR",
    "CAR_WHEEL_RL",
];

/// The sequence templates (`0x7EA240` to `0x7EA4DF`, 28 bytes each): the
/// nitro sequence's four, the burnout sequence's sixteen (ten at its base
/// frame, six at its second base), the torque sequence's start, two
/// alternating and end.
pub const TEMPLATES: [[u32; 7]; 24] = [
    [
        0x0000_0006,
        0x0000_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x3F00_0000,
        0x3F00_0000,
    ],
    [
        0x0000_0001,
        0x4000_0000,
        0x0000_0001,
        0x0000_000A,
        0x0000_0003,
        0x4000_0000,
        0x0000_0000,
    ],
    [
        0x0000_0001,
        0x40A0_0000,
        0x0000_0001,
        0x0000_000A,
        0x0000_0003,
        0x0000_0000,
        0x0000_0000,
    ],
    [
        0x0000_0006,
        0x4120_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x0000_0000,
        0x0000_0000,
    ],
    [
        0x0000_0005,
        0x0000_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x40A0_0000,
        0x0000_0000,
    ],
    [
        0x0000_0006,
        0x0000_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x3DCC_CCCD,
        0xC000_0000,
    ],
    [
        0x0000_0005,
        0x4040_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x4120_0000,
        0x0000_0000,
    ],
    [
        0x0000_0006,
        0x4040_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x0000_0000,
        0xC000_0000,
    ],
    [
        0x0000_0006,
        0x4100_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x0000_0000,
        0x4000_0000,
    ],
    [
        0x0000_0006,
        0x4140_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x0000_0000,
        0xBF80_0000,
    ],
    [
        0x0000_0006,
        0x4188_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x0000_0000,
        0x3F80_0000,
    ],
    [
        0x0000_0006,
        0x41B0_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x0000_0000,
        0xBF00_0000,
    ],
    [
        0x0000_0006,
        0x41D8_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x0000_0000,
        0x3F00_0000,
    ],
    [
        0x0000_0006,
        0x4200_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x0000_0000,
        0x3F80_0000,
    ],
    [
        0x0000_0005,
        0xC1A0_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x4120_0000,
        0x0000_0000,
    ],
    [
        0x0000_0005,
        0xC170_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x4100_0000,
        0x0000_0000,
    ],
    [
        0x0000_0005,
        0xC120_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x40C0_0000,
        0x0000_0000,
    ],
    [
        0x0000_0006,
        0xC120_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x0000_0000,
        0x0000_0000,
    ],
    [
        0x0000_0005,
        0xC0A0_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x4040_0000,
        0x0000_0000,
    ],
    [
        0x0000_0005,
        0x0000_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x0000_0000,
        0x0000_0000,
    ],
    [
        0x0000_0006,
        0x0000_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x3F00_0000,
        0x3F00_0000,
    ],
    [
        0x0000_0006,
        0x0000_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0xBF00_0000,
        0x3F00_0000,
    ],
    [
        0x0000_0006,
        0x0000_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x3F00_0000,
        0xBF00_0000,
    ],
    [
        0x0000_0006,
        0x0000_0000,
        0x0000_0001,
        0x0000_0000,
        0x0000_0000,
        0x0000_0000,
        0x0000_0000,
    ],
];

fn f(x: f64) -> f32 {
    x as f32
}

fn bits(x: f64) -> u32 {
    f(x).to_bits()
}

fn value(word: u32) -> f64 {
    f64::from(f32::from_bits(word))
}

/// One event record (28 bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub words: [u32; 7],
}

impl Event {
    pub fn kind(&self) -> u32 {
        self.words[0]
    }
    /// The frame, as a float.
    pub fn frame(&self) -> f32 {
        f32::from_bits(self.words[1])
    }
    /// The car (1 based; -1 for none) or the record's first argument.
    pub fn car(&self) -> i32 {
        self.words[2] as i32
    }
    pub fn subtype(&self) -> i32 {
        self.words[3] as i32
    }
    pub fn parameter(&self) -> i32 {
        self.words[4] as i32
    }
    pub fn value1(&self) -> f32 {
        f32::from_bits(self.words[5])
    }
    pub fn value2(&self) -> f32 {
        f32::from_bits(self.words[6])
    }
}

/// A row of the text file.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub line: usize,
    pub authored_time: f64,
    pub event: String,
    pub arguments: Vec<String>,
}

/// `0x432C00`: the rows of a sidecar's text. Everything after `//` is
/// dropped; a row starts `EVENT:`; its first token is the frame.
pub fn rows(text: &str) -> Vec<Row> {
    text.lines()
        .enumerate()
        .filter_map(|(at, line)| {
            let content = line.split("//").next()?.trim();
            let rest = content.strip_prefix("EVENT:")?;
            let mut tokens = rest.split_whitespace();
            let time = tokens
                .next()?
                .trim_end_matches(['f', 'F'])
                .parse::<f64>()
                .ok()?;
            let event = tokens.next()?.to_string();
            Some(Row {
                line: at + 1,
                authored_time: time,
                event,
                arguments: tokens.map(str::to_string).collect(),
            })
        })
        .collect()
}

fn number(text: &str) -> Option<f64> {
    Some(f64::from(
        text.trim_end_matches(['f', 'F']).parse::<f64>().ok()? as f32,
    ))
}

fn integer(text: &str) -> Option<i64> {
    text.parse::<i64>().ok()
}

/// A car argument: 8 and above mean none.
fn car_argument(text: &str) -> Option<i32> {
    let car = integer(text)? as i32;
    Some(if car >= 8 { -1 } else { car })
}

fn named(table: &[&str], first: u32, name: &str) -> u32 {
    table
        .iter()
        .position(|&n| n == name)
        .map_or(u32::MAX, |i| first + i as u32)
}

/// `0x430DC0`, `0x430EA0`, `0x431130`: a sequence row's records.
fn expand(kind: u32, frame: f64, car: i32, args: &[f64]) -> Option<Vec<Event>> {
    let frame = f64::from(f(frame));
    let mut out = Vec::new();
    let mut emit = |template: usize, clock: f64, scale: Option<f64>, add_template: bool| {
        let mut words = TEMPLATES[template];
        let at = if add_template {
            clock + value(words[1])
        } else {
            clock
        };
        words[1] = bits(at);
        words[2] = car as u32;
        if let Some(scale) = scale {
            words[5] = bits(scale * value(words[5]));
        }
        out.push(Event { words });
    };
    match kind {
        7 => {
            for template in 0..4 {
                emit(template, frame, Some(*args.first()?), true);
            }
        }
        8 => {
            for template in 4..20 {
                let clock = if template - 4 < 10 {
                    frame
                } else {
                    frame + *args.first()?
                };
                emit(template, clock, None, true);
            }
        }
        9 => {
            let (duration, scale, spacing) = (*args.first()?, *args.get(1)?, *args.get(2)?);
            // The original has no guard on a positive duration with a
            // spacing at or below 0: it would not stop. Ours drops the row.
            if duration > 0.0 && spacing <= 0.0 {
                return None;
            }
            let mut accumulated = 0.0f64;
            emit(20, frame, Some(scale), false);
            let mut flip = false;
            if duration > 0.0 {
                loop {
                    accumulated += spacing;
                    emit(
                        if flip { 22 } else { 21 },
                        frame + accumulated,
                        Some(scale),
                        false,
                    );
                    flip = !flip;
                    if accumulated >= duration {
                        break;
                    }
                }
            }
            accumulated += spacing;
            emit(23, frame + accumulated, Some(scale), false);
        }
        _ => return None,
    }
    Some(out)
}

/// `0x432D00`: a row's records. `stale` is the record's old words, which a
/// row that does not set a field leaves; `busy` is the world gate for a
/// `WORLD_ANIM_EVENT` row (`0x86501C` or `0x827ADC` set drops it).
pub fn parse(row: &Row, stale: Option<[u32; 7]>, busy: bool, ordinal: u32) -> Vec<Event> {
    parse_inner(row, stale, busy, ordinal).unwrap_or_default()
}

fn parse_inner(row: &Row, stale: Option<[u32; 7]>, busy: bool, ordinal: u32) -> Option<Vec<Event>> {
    let kind = named(&KINDS, 1, &row.event);
    if kind == u32::MAX {
        return None;
    }
    let mut w = stale.unwrap_or([0; 7]);
    w[0] = kind;
    w[1] = bits(row.authored_time);
    let args = &row.arguments;
    let mut next = args.iter();
    let mut take = || next.next().map(String::as_str);
    match kind {
        7..=9 => {
            let car = car_argument(take()?)?;
            let numbers: Option<Vec<f64>> = std::iter::from_fn(&mut take).map(number).collect();
            return expand(kind, f64::from(f32::from_bits(w[1])), car, &numbers?);
        }
        1 => {
            w[2] = car_argument(take()?)? as u32;
            w[3] = named(&EFFECTS, 10, take()?);
            w[5] = bits(number(take()?)?);
            w[4] = integer(take()?)? as u32;
        }
        2 | 3 => {
            w[2] = car_argument(take()?)? as u32;
            w[3] = named(&WHEELS, 0, take()?);
            w[5] = bits(number(take()?)?);
        }
        4..=6 | 13 | 14 => {
            w[2] = car_argument(take()?)? as u32;
            if kind == 13 {
                w[3] = integer(take()?)? as u32;
            }
            w[5] = bits(number(take()?)?);
            if kind == 6 || kind == 14 {
                w[6] = bits(number(take()?)?);
            }
        }
        10 => {
            w[2] = integer(take()?)? as u32;
            w[5] = bits(number(take()?)?);
        }
        12 => {
            w[2] = named(&MESSAGES, 1, take()?);
            w[5] = bits(number(take()?)?);
            w[6] = bits(number(take()?)?);
            if args.len() > 3 {
                w[3] = integer(take()?)? as u32;
            }
        }
        11 => {
            if args.is_empty() || busy {
                return None;
            }
            w[2] = ordinal;
            w[3] = bstring_hash(&args[0]);
            w[4] = 0;
            w[5] = 0;
            w[6] = 0;
        }
        _ => return None,
    }
    Some(vec![Event { words: w }])
}

/// `0x5D40F0`: the records sorted by frame with the original's heapsort (a
/// 1-based max-heap; equal frames are not kept in order).
pub fn heapsort<T: Clone>(records: &[T], frame: impl Fn(&T) -> f32) -> Vec<T> {
    let mut a = records.to_vec();
    let n = a.len();
    if n < 2 {
        return a;
    }
    let mut left = n / 2 + 1;
    let mut right = n;
    loop {
        let temp;
        if left > 1 {
            left -= 1;
            temp = a[left - 1].clone();
        } else {
            temp = a[right - 1].clone();
            a[right - 1] = a[0].clone();
            right -= 1;
            if right == 1 {
                a[0] = temp;
                return a;
            }
        }
        let mut i = left;
        let mut j = left * 2;
        while j <= right {
            if j < right && f64::from(frame(&a[j - 1])) - f64::from(frame(&a[j])) < 0.0 {
                j += 1;
            }
            if f64::from(frame(&temp)) - f64::from(frame(&a[j - 1])) >= 0.0 {
                break;
            }
            a[i - 1] = a[j - 1].clone();
            i = j;
            j *= 2;
        }
        a[i - 1] = temp;
    }
}

/// The scene's expanded and sorted records out of a sidecar's text.
pub fn load(text: &str) -> Vec<Event> {
    let mut records = Vec::new();
    for row in rows(text) {
        records.extend(parse(&row, None, false, records.len() as u32));
    }
    heapsort(&records, Event::frame)
}

/// What the dispatcher is told of the race (`0x4392E0`).
#[derive(Clone, Debug, PartialEq)]
pub struct Env {
    /// Slot to vehicle, -1 for none (`0x827BA8`).
    pub mapping: [i32; 8],
    pub vehicles: [VehicleEnv; 8],
    /// The players with a live screen.
    pub players: [bool; 2],
    pub animation_enabled: bool,
    pub globals: [i32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VehicleEnv {
    pub present: bool,
    pub sound: bool,
    /// The car's kind (`+0x28`), 5 the scripted one.
    pub class: u32,
}

impl Env {
    /// Eight scripted cars with sound, two players.
    pub fn standard() -> Env {
        Env {
            mapping: std::array::from_fn(|i| i as i32),
            vehicles: [VehicleEnv {
                present: true,
                sound: true,
                class: 5,
            }; 8],
            players: [true, true],
            animation_enabled: true,
            globals: [0, 0],
        }
    }
}

/// What a record asks of the runtime.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// The car index is outside 1 to 8 (the original reads outside its
    /// table).
    InvalidCar(i32),
    /// A hydraulic value to a wheel (`vehicle + 0x30`, `+0x1EC` or `+0x1FC`).
    Wheel {
        car: i32,
        wheel: i32,
        raw: u32,
        extend: bool,
    },
    /// `0x598ED0`, `0x598EE0` or `0x5A4080` on a scripted car.
    Vehicle {
        call: u32,
        car: i32,
        args: [f32; 2],
        count: usize,
    },
    /// The car's sound: pattern (`kind 13`) or rev (`kind 14`).
    Audio { car: i32, args: [i32; 3] },
    /// `0x5DBD70` for a player.
    ScreenFlash { player: usize },
    /// `0x438CA0` for a door (`event_global` 1) or an animation (2).
    World { car: i32, tag: i32, args: [f32; 2] },
}

/// A persistent effect triple: effect, intensity, parameter.
pub type Persistent = BTreeMap<(i32, i32), (i32, f32, i32)>;

/// `0x4392E0`: one record's actions; an effect record sets its persistent
/// triple.
pub fn dispatch(event: &Event, env: &Env, persistent: &mut Persistent) -> Vec<Action> {
    let (kind, car) = (event.kind(), event.car());
    let mut out = Vec::new();
    match kind {
        1..=6 | 13 | 14 => {
            if !(1..=8).contains(&car) {
                return vec![Action::InvalidCar(car - 1)];
            }
            if env.mapping[car as usize - 1] < 0 {
                return out;
            }
            let vehicle = env.vehicles[car as usize - 1];
            let (subtype, value1, value2) = (event.subtype(), event.value1(), event.value2());
            match kind {
                1 => {
                    if (10..=13).contains(&subtype) {
                        persistent.insert((car, subtype), (subtype, value1, event.parameter()));
                    }
                }
                2 | 3 => out.push(Action::Wheel {
                    car,
                    wheel: subtype,
                    raw: event.words[5],
                    extend: kind == 3,
                }),
                4..=6 => {
                    if vehicle.class == 5 {
                        out.push(Action::Vehicle {
                            call: kind,
                            car,
                            args: [value1, value2],
                            count: if kind == 6 { 2 } else { 1 },
                        });
                    }
                }
                _ => {
                    if vehicle.present && vehicle.sound {
                        out.push(Action::Audio {
                            car,
                            args: if kind == 13 {
                                [7, subtype, value1 as i32]
                            } else {
                                [8, value1 as i32, value2 as i32]
                            },
                        });
                    }
                }
            }
        }
        10 => {
            for (index, &active) in env.players.iter().enumerate() {
                if active {
                    out.push(Action::ScreenFlash { player: index + 1 });
                }
            }
        }
        12 => {
            if (car == 1 || car == 2) && env.animation_enabled && env.globals == [0, 0] {
                out.push(Action::World {
                    car,
                    tag: if car == 1 { 0 } else { event.subtype() },
                    args: [event.value1(), event.value2()],
                });
            }
        }
        _ => {}
    }
    out
}

/// A scene's event clock (`+0x0C`, `+0x10` of the event track).
#[derive(Clone, Debug)]
pub struct Track {
    pub records: Vec<Event>,
    pub clock: f32,
    pub index: usize,
    pub persistent: Persistent,
}

/// What a tick did.
#[derive(Clone, Debug, PartialEq)]
pub struct Ticked {
    /// The records that came due, by place in the sorted list.
    pub due: std::ops::Range<usize>,
    pub actions: Vec<Action>,
    /// The persistent effects asked again this tick: car, effect, intensity,
    /// parameter.
    pub reissued: Vec<(i32, i32, f32, i32)>,
    /// The loop read a record past the count before testing it.
    pub lookahead_past_count: bool,
}

impl Track {
    pub fn new(records: Vec<Event>) -> Track {
        Track {
            records,
            clock: 0.0,
            index: 0,
            persistent: Persistent::new(),
        }
    }

    /// `0x4395F0`: the clock on by `dt`. The first test uses the wide sum,
    /// the following ones the stored clock; the comparison is strict.
    pub fn tick(&mut self, dt: f32, env: &Env) -> Ticked {
        let wide = f64::from(self.clock) + f64::from(dt);
        let stored = wide as f32;
        self.clock = stored;
        let old = self.index;
        let n = self.records.len();
        let due = |frame: f32, limit: f64| f64::from(frame) * FRAME_SECONDS < limit;
        if self.index != n && due(self.records[self.index].frame(), wide) {
            while self.index < n {
                self.index += 1;
                if self.index == n || !due(self.records[self.index].frame(), f64::from(stored)) {
                    break;
                }
            }
        }
        let range = old..self.index;
        let mut actions = Vec::new();
        for event in self.records[range.clone()].to_vec() {
            actions.extend(dispatch(&event, env, &mut self.persistent));
        }
        let mut reissued = Vec::new();
        for car in 1..=8 {
            if env.mapping[car as usize - 1] < 0 {
                continue;
            }
            for effect in 10..=13 {
                if let Some(&(kind, intensity, parameter)) = self.persistent.get(&(car, effect)) {
                    if intensity > 0.0 {
                        reissued.push((car, kind, intensity, parameter));
                    }
                }
            }
        }
        Ticked {
            lookahead_past_count: old < self.index && self.index == n,
            due: range,
            actions,
            reissued,
        }
    }

    /// `0x43AF80`'s event side: the clock and the index back to 0, then a
    /// tick of `seconds`, which replays the records before it without
    /// clearing the persistent triples.
    pub fn seek(&mut self, seconds: f32, env: &Env) -> Ticked {
        self.clock = 0.0;
        self.index = 0;
        self.tick(seconds, env)
    }
}
