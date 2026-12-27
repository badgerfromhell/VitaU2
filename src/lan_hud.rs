//! The original's online HUD over a LAN race (item 203): `0x4F80E0` makes
//! it, `0x4EBEC0` runs it, in a network race alone. Its messages' line
//! (`Online_DATA_01`) is `lan_race::Messages`'.
//!
//! - **The names over the cars** (`ONLINE_PLAYER_1` to `6`): with Options >
//!   LAN Options > Show Player Names (`0x8500C9`, On by default;
//!   `pause_menu::Key::ShowPlayerNames`), from the race's start until
//!   every result is in, and not under a screen over the game: every other
//!   racer still in, its car not a ghost past its result, in front of the
//!   camera and within 100 m of it; its name centred on a point 1.7 m up
//!   its car, at 25 m / distance of the text's size, never under half nor
//!   over the whole.
//! - **The seconds left** (`Online_DATA_02`): once a racer has finished,
//!   what is left of the 30 s the others get (`race_hurry::Hurry`), for
//!   everyone, the finishers too. At each even second "Hurry!" joins the
//!   messages for a player still racing.
//! - **The next race's** (`Online_Timer`): "Starting next race in %d
//!   seconds" under a screen over the game (the pause) while the results
//!   are in and another player remains; the results page has its own.
//!
//! The names cost a projected point and a copy of their glyphs' corners a
//! car: the text is laid out once ([`Tags::place`]).

use crate::feng::{feng_hash, Changes, Quad};
use crate::lan_screens::text;
use crate::language::Strings;
use crate::net_session::Phase;
use crate::net_wire::RoomState;
use crate::race_hurry;
use crate::test_panel::{printf, Arg};

/// The six names' first object: they differ in nothing but their hash, so
/// every name is laid out in this one's.
pub const TAG: &str = "ONLINE_PLAYER_1";
pub const CLOCK: &str = "ONLINE_DATA_02";
pub const TIMER: &str = "ONLINE_TIMER";

/// `0x797D5C`: the name's point above its car's origin, along its up axis.
pub const TAG_LIFT: f32 = 1.7;
/// The farthest car named, m (the original's 10000 m squared).
pub const TAG_FAR: f32 = 100.0;
/// The distance its text is whole at, and its least size.
pub const TAG_FULL: f32 = 25.0;
pub const TAG_LEAST: f32 = 0.5;

/// The view the names are placed in.
#[derive(Clone, Copy, Debug)]
pub struct Eye {
    /// The world's clip space, column major, w the depth.
    pub matrix: [f32; 16],
    pub at: [f32; 3],
    pub forward: [f32; 3],
    /// The screen, pixels.
    pub screen: [f32; 2],
}

/// A name's centre on the screen, pixels, and its text's size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub at: [f32; 2],
    pub scale: f32,
}

/// Where the name of a car at `origin`, `up` its up axis, stands
/// (`0x4EBEC0`); `None` out of view or range.
pub fn tag_place(eye: &Eye, origin: [f32; 3], up: [f32; 3]) -> Option<Place> {
    let away: [f32; 3] = std::array::from_fn(|k| origin[k] - eye.at[k]);
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let distance = dot(away, away);
    if dot(away, eye.forward) < 0.0 || !(distance > 0.0 && distance < TAG_FAR * TAG_FAR) {
        return None;
    }
    let p: [f32; 3] = std::array::from_fn(|k| origin[k] + up[k] * TAG_LIFT);
    let m = &eye.matrix;
    let clip = |row: usize| m[row] * p[0] + m[4 + row] * p[1] + m[8 + row] * p[2] + m[12 + row];
    let depth = clip(3);
    if depth <= 0.0 {
        return None;
    }
    let x = (clip(0) / depth + 1.0) * 0.5;
    let y = (1.0 - clip(1) / depth) * 0.5;
    if !((0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)) {
        return None;
    }
    Some(Place {
        at: [x * eye.screen[0], y * eye.screen[1]],
        scale: (TAG_FULL / distance.sqrt()).clamp(TAG_LEAST, 1.0),
    })
}

/// The names' glyphs: each laid out once, placed every frame.
#[derive(Debug, Default)]
pub struct Tags {
    /// By slot: the name, its quads about the canvas's centre at size 1.
    kept: Vec<(u8, String, Vec<Quad>)>,
    /// This frame's, for the canvas against the screen's left edge and its
    /// right ([`side`]).
    pub left: Vec<Quad>,
    pub right: Vec<Quad>,
}

/// The canvas is 640 by 480 at the screen's height, so narrower than the
/// Vita's: a place in the screen's left half is given on the canvas against
/// its left edge, one in the right half on that against its right, so no
/// name is cut at the 4:3 picture's sides (ours, for the wide screen).
fn side(at: [f32; 2], screen: [f32; 2]) -> (bool, [f32; 2]) {
    let scale = crate::feng::canvas::scale(screen);
    let right = at[0] > screen[0] * 0.5;
    let from = if right {
        screen[0] - 640.0 * scale
    } else {
        0.0
    };
    (right, [(at[0] - from) / scale, at[1] / scale])
}

/// What lays a name out ([`Tags::place`]'s `build`): the tag's object alone
/// at the canvas's centre, size 1, white (`0x4EBEC0`'s other colour is the
/// ranked games').
pub fn tag_changes(name: &str) -> Changes {
    let mut changes = Changes {
        only: Some([feng_hash(TAG)].into()),
        ..Changes::default()
    };
    let tag = changes.object(TAG);
    tag.text = Some(name.to_string());
    tag.hidden = Some(false);
    tag.position = Some([0.0, 0.0]);
    tag.size = Some([1.0, 1.0]);
    tag.colour = Some([255; 4]);
    changes
}

impl Tags {
    /// A frame's start: none placed.
    pub fn clear(&mut self) {
        self.left.clear();
        self.right.clear();
    }

    /// The racer in `slot`'s name at `place` on a `screen`; `build` lays
    /// its [`tag_changes`] out the first time.
    pub fn place(
        &mut self,
        slot: u8,
        name: &str,
        place: Place,
        screen: [f32; 2],
        build: impl FnOnce(&Changes) -> Vec<Quad>,
    ) {
        let index = match self
            .kept
            .iter()
            .position(|(at, kept, _)| *at == slot && kept == name)
        {
            Some(index) => index,
            None => {
                self.kept.retain(|(at, ..)| *at != slot);
                self.kept
                    .push((slot, name.to_string(), build(&tag_changes(name))));
                self.kept.len() - 1
            }
        };
        let (right, at) = side(place.at, screen);
        let out = if right {
            &mut self.right
        } else {
            &mut self.left
        };
        out.extend(self.kept[index].2.iter().map(|quad| Quad {
            corners: quad.corners.map(|[x, y]| {
                [
                    (x - 320.0) * place.scale + at[0],
                    (y - 240.0) * place.scale + at[1],
                ]
            }),
            ..*quad
        }));
    }
}

/// The session as the HUD takes it, kept from the frame's pump.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// The race on: the names show.
    pub racing: bool,
    /// The results in and another player there: the next race's seconds.
    pub next_race: Option<f32>,
}

impl Look {
    pub fn of(room: &RoomState, host_ms: Option<f64>) -> Look {
        Look {
            racing: room.phase == Phase::Racing as u8,
            next_race: (room.phase == Phase::Results as u8 && room.members.len() >= 2)
                .then_some(room.deadline_ms)
                .flatten()
                .zip(host_ms)
                .map(|(at, now)| ((f64::from(at) - now) / 1000.0) as f32),
        }
    }

    /// `Online_Timer`'s line, shown to its last whole second.
    pub fn timer(&self, strings: &Strings) -> Option<Changes> {
        let left = self.next_race.filter(|&left| left >= 1.0)?;
        Some(line(
            TIMER,
            printf(
                strings.resolve(text::NEXT_RACE_IN),
                &[Arg::Int(left as i64)],
            ),
        ))
    }
}

/// `Online_DATA_02`: the seconds left at race tick `now` while there are
/// any.
pub fn clock(hurry: &race_hurry::Hurry, now: u32) -> Option<Changes> {
    let left = hurry.running().then(|| hurry.remaining(now))?;
    (left >= 0.0).then(|| {
        line(
            CLOCK,
            crate::race_hud::time_text(race_hurry::display_ticks(left), 0),
        )
    })
}

/// Whether "Hurry!" joins the messages this frame of `frame_dt` seconds.
pub fn hurries(hurry: &race_hurry::Hurry, now: u32, frame_dt: f32) -> bool {
    hurry.running() && {
        let left = hurry.remaining(now);
        left >= 0.0 && race_hurry::notice(left, frame_dt)
    }
}

/// One of the HUD's text objects alone, saying `text`.
pub fn line(object: &str, text: String) -> Changes {
    let mut changes = Changes {
        only: Some([feng_hash(object)].into()),
        ..Changes::default()
    };
    let line = changes.object(object);
    line.text = Some(text);
    line.hidden = Some(false);
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feng;
    use crate::net_wire::{GameSettings, RoomMember};

    /// A camera at `at` looking along +y, 90 degrees high, on the Vita's
    /// screen: x right, z up.
    fn eye(at: [f32; 3]) -> Eye {
        let aspect = 960.0 / 544.0;
        let mut matrix = [0.0f32; 16];
        matrix[0] = 1.0 / aspect;
        matrix[9] = 1.0;
        matrix[7] = 1.0;
        matrix[12] = -at[0] / aspect;
        matrix[13] = -at[2];
        matrix[15] = -at[1];
        Eye {
            matrix,
            at,
            forward: [0.0, 1.0, 0.0],
            screen: [960.0, 544.0],
        }
    }

    const UP: [f32; 3] = [0.0, 0.0, 1.0];

    #[test]
    fn a_name_stands_over_its_car_by_its_distance() {
        let eye = eye([5.0, 0.0, 1.7]);
        // Straight ahead: the point 1.7 m up its origin is the centre.
        let near = tag_place(&eye, [5.0, 10.0, 0.0], UP).unwrap();
        assert!((near.at[0] - 480.0).abs() < 1e-3 && (near.at[1] - 272.0).abs() < 1e-3);
        assert_eq!(near.scale, 1.0);
        // To the right and higher: right of and above the centre.
        let far = tag_place(&eye, [15.0, 40.0, 4.0], UP).unwrap();
        assert!(far.at[0] > 480.0 && far.at[1] < 272.0);
        let distance = (100.0f32 + 1600.0 + 2.3 * 2.3).sqrt();
        assert!((far.scale - 25.0 / distance).abs() < 1e-4);
        assert_eq!(
            tag_place(&eye, [5.0, 90.0, 0.0], UP).unwrap().scale,
            TAG_LEAST
        );
        // Behind, too far, and off the screen's side.
        assert_eq!(tag_place(&eye, [5.0, -3.0, 0.0], UP), None);
        assert_eq!(tag_place(&eye, [5.0, 100.0, 0.0], UP), None);
        assert_eq!(tag_place(&eye, [60.0, 20.0, 0.0], UP), None);
        // The car overturned: its up axis is down.
        let over = tag_place(&eye, [5.0, 10.0, 0.0], [0.0, 0.0, -1.0]).unwrap();
        assert!(over.at[1] > near.at[1]);
    }

    /// A quad of the canvas's centre is placed where the screen's place is,
    /// at either side, and its text laid out once.
    #[test]
    fn a_name_is_laid_out_once_and_lands_where_it_is_placed() {
        let screen = [960.0, 544.0];
        let quad = Quad {
            corners: [
                [310.0, 230.0],
                [330.0, 230.0],
                [330.0, 250.0],
                [310.0, 250.0],
            ],
            uv: [0.0; 4],
            colours: [[255; 4]; 4],
            texture: Some(1),
            object: 0,
            glyph: true,
        };
        let mut tags = Tags::default();
        let mut built = 0;
        for frame in 0..3 {
            tags.clear();
            for (slot, name, x) in [(1u8, "A", 30.0), (2, "B", 930.0)] {
                let place = Place {
                    at: [x + frame as f32, 100.0],
                    scale: 0.5,
                };
                tags.place(slot, name, place, screen, |changes| {
                    built += 1;
                    assert_eq!(changes.by_hash[&feng_hash(TAG)].text.as_deref(), Some(name));
                    vec![quad]
                });
            }
        }
        assert_eq!(built, 2);
        for (quads, anchor, x) in [
            (&tags.left, feng::canvas::Anchor::Left, 32.0),
            (&tags.right, feng::canvas::Anchor::Right, 932.0),
        ] {
            assert_eq!(quads.len(), 1);
            assert!(feng::canvas::on_canvas(&quads[0].corners));
            let corners = quads[0]
                .corners
                .map(|point| feng::canvas::to_screen(point, screen, anchor));
            let centre = [
                (corners[0][0] + corners[2][0]) * 0.5,
                (corners[0][1] + corners[2][1]) * 0.5,
            ];
            assert!((centre[0] - x).abs() < 1e-2 && (centre[1] - 100.0).abs() < 1e-2);
            // 20 of the canvas at half size: 10 at the canvas's scale.
            let width = corners[1][0] - corners[0][0];
            assert!((width - 10.0 * 544.0 / 480.0).abs() < 1e-2);
        }
        // Another player in the slot: its own name.
        let place = Place {
            at: [30.0, 100.0],
            scale: 1.0,
        };
        tags.place(1, "C", place, screen, |_| {
            built += 1;
            Vec::new()
        });
        assert_eq!((built, tags.kept.len()), (3, 2));
    }

    fn room(phase: Phase, deadline_ms: Option<u32>, members: usize) -> RoomState {
        RoomState {
            id: 1,
            settings: GameSettings::default(),
            locked: false,
            seed: 0,
            you: 0,
            host_state: 6,
            phase: phase as u8,
            countdown_ms: None,
            start_ms: Some(0),
            deadline_ms,
            results: Vec::new(),
            leader: crate::net_wire::NO_LEADER,
            members: (0..members)
                .map(|slot| RoomMember {
                    slot: slot as u8,
                    name: String::new(),
                    ready: true,
                    state: 7,
                    ping_ms: 0,
                    car: true,
                })
                .collect(),
        }
    }

    #[test]
    fn the_next_races_seconds_show_with_the_results_in_and_a_player_there() {
        let racing = Look::of(&room(Phase::Racing, None, 2), Some(1000.0));
        assert!(racing.racing && racing.next_race.is_none());
        let results = room(Phase::Results, Some(16_000), 2);
        let look = Look::of(&results, Some(3_500.0));
        assert!(!look.racing);
        assert_eq!(look.next_race, Some(12.5));
        assert_eq!(Look::of(&results, None).next_race, None);
        let alone = room(Phase::Results, Some(16_000), 1);
        assert_eq!(Look::of(&alone, Some(0.0)).next_race, None);
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            eprintln!("skipped: no language file");
            return;
        };
        let strings = Strings::parse(&english);
        let said = |look: Look| {
            look.timer(&strings)
                .and_then(|changes| changes.by_hash[&feng_hash(TIMER)].text.clone())
        };
        assert_eq!(
            said(look).as_deref(),
            Some("Starting next race in 12 seconds")
        );
        assert_eq!(said(Look::of(&results, Some(15_100.0))), None);
    }

    #[test]
    fn the_clock_runs_from_the_first_finish_to_nothing() {
        let mut hurry = race_hurry::Hurry::default();
        assert!(clock(&hurry, 400_000).is_none());
        assert!(hurry.network_finish(1, 1, 400_000));
        // A later finisher does not start it again.
        assert!(!hurry.network_finish(1, 2, 404_000));
        let said = |now: u32| {
            clock(&hurry, now).and_then(|changes| changes.by_hash[&feng_hash(CLOCK)].text.clone())
        };
        assert_eq!(said(400_000).as_deref().map(str::trim), Some("30.00"));
        assert_eq!(said(440_000).as_deref().map(str::trim), Some("20.00"));
        assert_eq!(said(520_400), None);
        // "Hurry!" at the even seconds.
        assert!(hurries(&hurry, 439_950, 1.0 / 30.0));
        assert!(!hurries(&hurry, 440_010, 1.0 / 30.0));
        assert!(!hurries(&hurry, 443_950, 1.0 / 30.0));
        assert!(!hurries(&hurry, 520_400, 1.0 / 30.0));
        assert!(!hurry.expired(519_990) && hurry.expired(520_010));
    }

    /// The objects are in every race HUD, the six names alike but for their
    /// place, and a name laid out is centred on the canvas's middle.
    #[test]
    fn the_objects_are_the_packages_and_a_name_is_centred() {
        for (bundle, package) in [
            ("InGameRace.bun", "HUD_SingleRace.fng"),
            ("InGameDrag.bun", "HUD_Drag.fng"),
            ("InGameDrift.bun", "HUD_Drift.fng"),
        ] {
            let Ok(bytes) = std::fs::read(format!("../nfsu2/GLOBAL/{bundle}")) else {
                eprintln!("skipped: no {bundle}");
                return;
            };
            let packages = feng::packages(&bytes);
            let (_, body) = packages
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(package))
                .expect(package);
            let hud = feng::Package::parse(body);
            let object = |name: &str| {
                hud.objects
                    .iter()
                    .find(|object| object.hash == feng_hash(name))
                    .unwrap_or_else(|| panic!("{package} {name}"))
            };
            let tag = object(TAG);
            for slot in 2..=6 {
                let other = object(&format!("ONLINE_PLAYER_{slot}"));
                assert_eq!(
                    (other.resource, other.justification, other.max_width),
                    (tag.resource, tag.justification, tag.max_width)
                );
            }
            for name in [CLOCK, TIMER, crate::lan_race::HUD_LINE] {
                object(name);
            }
        }
    }
}
