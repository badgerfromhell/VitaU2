//! The outrun's HUD (item 160's S13; `tools/research-races/RACES.md` R3
//! "outrun and showcase HUD", read again here at `0x4DABD0`, `0x4C9780`,
//! `0x5F82D0`, `0x4C67E0` and `0x4A9D60`): `HUD_SingleRace.fng`'s group
//! `0x8CA76279` (its backing, `Getaway_Distance_Bar`, `Distance_Number`,
//! `Distance_Text`) at the HUD's top left, and `Out_Run_Message`, as the
//! HUD's feature `0x40` (`0x4F87E0`) runs them in race kind 7.
//!
//! - **Its start** (`0x4C9780`): a state (`+0x44`) a step a frame from 0;
//!   at 3 the message "Lose Them" for the race's leader (`+0x0A` 1), "Catch
//!   Them" otherwise (`0x783202B0`, `0x18B97380`), shown with `ZoomIn`; at
//!   4, every frame, the group `Active` and shown. Outside an outrun the
//!   group `InActive` and the state 0.
//! - **The gap** (`0x4C9450`): from minus the threshold (300 m, 304.9 with
//!   MPH, `0x5EEEA0`), each other participant's gap against the player's
//!   (`0x5F82D0`: their `+0x24`s' difference times 4000, rounded, 0 for one
//!   finished) as metres again (`x -0.00025`): a positive one larger than
//!   it taken, a negative one taken while it is under 0 and above it, 0
//!   passed over.
//! - **Ahead** (the gap at or under 0): the number's `Ahead` started unless
//!   it runs, the bar green (`0xFF30CF30`); from a gap over 0 while the
//!   race runs, "You have the Lead" (`0xBFD1936F`) with `ZoomIn`.
//!   **Behind**: `Behind`, red (`0xFF950000`); from a gap under 0, "You Lost
//!   the Lead" (`0x9B2AF3C7`). The bar's own scripts are never started.
//! - **The number**: minus the gap, times 3.28 (`0x790AE4`) in feet with
//!   MPH (`0x83AA1A` 0) and "Feet" (`0x001578C3`), else metres and
//!   "Meters" (`0x6BB2D6AF`); `%$d` of its truncation, so behind it is
//!   negative.
//! - **The bar**: `|gap|` over the threshold, unclamped, crops it from its
//!   right (`0x4C67E0` over `0x4A9D60`): its texture's right edge at 99
//!   pixels at 0, at all but one at 1 and past; its left edge kept.
//! - **The challenge's prompt** (`0x500D20` into `0x4DB890`): while a car
//!   is offered, the HUD's notification of type 9 (`0x4C9170(9, 0)`, every
//!   frame: an entry already in its state 4 armed again at 2), drawn by the
//!   notifications' general handler (`0x4C8B80`, the same in its states 2
//!   to 4) on the SMS envelope's widget (`0x4F83D0`'s bindings): the
//!   button on its new texture (`0x6FFF0767`) with `Pulse`, `0x0A729B1B`
//!   with `pulse`, the backing on type 9's icon (`0x4ABE50(9)`,
//!   `0x33B5791A`) with `Blink`. Taken away with the offer (`0x4DAB80`).

use crate::feng::{feng_hash, Changes, Package};
use crate::language::Strings;

/// The group, its bar, number and units, and the message.
pub const GROUP: u32 = 0x8CA7_6279;
pub const BAR: u32 = 0xACBA_F9EF;
pub const NUMBER: u32 = 0x92CD_C512;
pub const UNITS: u32 = 0xBCEA_10CE;
pub const MESSAGE: u32 = 0x4079_19AF;

/// The messages' and the units' strings.
pub const LOSE_THEM: u32 = 0x7832_02B0;
pub const CATCH_THEM: u32 = 0x18B9_7380;
pub const HAVE_THE_LEAD: u32 = 0xBFD1_936F;
pub const LOST_THE_LEAD: u32 = 0x9B2A_F3C7;
pub const FEET: u32 = 0x0015_78C3;
pub const METERS: u32 = 0x6BB2_D6AF;

/// The bar's colours, ARGB.
pub const GREEN: u32 = 0xFF30_CF30;
pub const RED: u32 = 0xFF95_0000;

/// `0x790AE4`: metres to feet.
pub const FEET_PER_METRE: f32 = 3.28;

/// `0x4C67E0`'s margins: the texture's pixels at no gap (99) and short of
/// its right edge at the threshold (1).
pub const CROP_EMPTY: f32 = 99.0;
pub const CROP_FULL: f32 = 1.0;

/// The HUD's notification widget (`0x4F83D0`): its group, the button
/// (`+0x20`), `+0x2C`, the backing (`+0x34`); the button's new texture and
/// type 9's icon (`0x4ABE50`); the scripts' length, one loop.
pub mod notice {
    pub const GROUP: u32 = 0x3345_911D;
    pub const BUTTON: u32 = 0x5091_0822;
    pub const GLOW: u32 = 0x0A72_9B1B;
    pub const BACKING: u32 = 0x3B1B_624A;
    /// `+0x28`, the D-pad's right highlight: hidden but by the SMS's handler.
    pub const BOARD: u32 = 0xA206_A0B4;
    pub const BUTTON_NEW: u32 = 0x6FFF_0767;
    /// The button's texture at rest.
    pub const BUTTON_STATIC: u32 = 0xEA57_0722;
    pub const OUTRUN_ICON: u32 = 0x33B5_791A;
    pub const LOOP_MS: f32 = 800.0;

    /// The outrun's challenge, `0x4C9170(9, 0)`.
    pub const OUTRUN: u8 = 9;
    /// `0x4CA020`'s third key, a photographer's zone: `ICON_SHOWCASE`.
    pub const SHOWCASE: u8 = 0x11;
    /// `0x4CA020`'s fourth, a magazine's meeting zone:
    /// `MODE_ICON_WORLD_CHALLENGE`.
    pub const WORLD_CHALLENGE: u8 = 0x12;

    /// `0x4ABE50`: a notification's icon by its type, 0 for none. 1 to 8
    /// the races (`0x4ABF70`), 9 and 10 the outrun, 0x0B to 0x10 the shops
    /// (`0x4ABFE0`), 0x11 and 0x12 `0x4CA020`'s other two, 0x13 the SMS.
    /// Every one is a texture of `GLOBALB.BUN`'s, named by its hash:
    /// `MODE_ICON_CIRCUIT`, `_DRAG`, `_DRIFT`, `_SPRINT`, `_SHORT_TRACK`,
    /// `_U_RACING_LEAGUE`, `_SUV`, `ICON_RANDOM_ENCOUNTER`, `SHOP_ICON_CAR_LOT`,
    /// `_CRIB`, `_BODY`, `_PERFORMANCE`, `_GRAPHIC`, `_INTERIORS`,
    /// `ICON_SHOWCASE`, `MODE_ICON_WORLD_CHALLENGE`; 0x13's name is not in
    /// the file's strings.
    pub fn icon(kind: u8) -> u32 {
        match kind {
            1 => 0xE963_8D3E,
            2 => 0xAAAB_31E9,
            3 => 0x0011_9144,
            4 => 0x2521_E5EB,
            5 | 6 => 0x9170_3AEF,
            7 => 0x3F64_95C5,
            8 => 0xBF5A_C5A9,
            9 | 10 => OUTRUN_ICON,
            0x0B => 0x8244_F164,
            0x0C => 0xB803_8AC0,
            0x0D => 0xB802_F10E,
            0x0E => 0xC56D_3032,
            0x0F => 0xDC99_AAFE,
            0x10 => 0x3F40_E75F,
            0x11 => 0xD1D9_D8A4,
            0x12 => 0xB0C0_DCB5,
            0x13 => 0xF95D_D41E,
            _ => 0,
        }
    }

    /// `0x4ABFE0`: a shop's notification by its record's type (`+0x50`,
    /// `shops::ShopKind`): the Garage 0x0C, Graphics 0x0F, Body 0x0D,
    /// Performance 0x0E, the Car Lot 0x0B, Car Specialties 0x10; any other
    /// (the Unique Parts' 6) 1, the circuit's.
    pub fn shop_kind(record_type: u8) -> u8 {
        match record_type {
            0 => 0x0C,
            1 => 0x0F,
            2 => 0x0D,
            3 => 0x0E,
            4 => 0x0B,
            5 => 0x10,
            _ => 1,
        }
    }

    /// `0x4ABF70`: a race's notification by its event's type (`+0x0F`):
    /// circuit (0, and 3) 1, sprint 4, drag 2, drift 3, Street X and any
    /// other 5; a U.R.L. race (`+0x34` 2) 7 before anything else; then an
    /// SUV race (`+0x0D` 1) 8.
    pub fn race_kind(race_type: u8, category: u8, suv: bool) -> u8 {
        if category == 2 {
            return 7;
        }
        if suv {
            return 8;
        }
        match race_type {
            0 | 3 => 1,
            1 => 4,
            4 => 2,
            5 => 3,
            _ => 5,
        }
    }

    /// Every icon a notification can take, for the texture load; not the
    /// SMS's, which no pack holds and its own handler never draws.
    pub fn icons() -> Vec<u32> {
        let mut icons: Vec<u32> = (1..SMS).map(icon).filter(|&h| h != 0).collect();
        icons.sort_unstable();
        icons.dedup();
        icons
    }

    /// The SMS envelope's type (`0x4ABAF0`'s, `0x4C9030`).
    pub const SMS: u8 = 0x13;
    /// The one type with no sounds and a time of its own (`+0x10`).
    pub const SILENT: u8 = 0x14;

    /// `0x78E07C`: a notification's state 2 lasts a second (its stamp
    /// `+4` against the game's ticks, `0x86518C` times `0x784268`'s
    /// 0.00025), then 3 (`0x4C8AC0`).
    pub const FOCUS_SECONDS: f32 = 1.0;

    /// A notification's sound as it enters `state` (`0x4AB9F0`, through
    /// `0x51DE30(11, ..)`, FOCUS on the engage controls): shown, state 2,
    /// the envelope's FOCUS on ENGAGE_SMS (15) and every other type's on
    /// ENGAGE_PHONE (13), as `0x4DA9A0` shows a waiting one and as
    /// `0x4C9170` arms one again from 4; a second on, state 3, ENGAGE_DPAD
    /// (14) for every type (`0x4C8AC0`); none at 4, and none ever for type
    /// 0x14 (every site tests it).
    pub fn state_sound(
        kind: u8,
        state: u8,
    ) -> Option<(crate::fe_sounds::Action, crate::fe_sounds::Control)> {
        use crate::fe_sounds::{Action, Control};
        if kind == SILENT {
            return None;
        }
        match state {
            2 if kind == SMS => Some((Action::Focus, Control::EngageSms)),
            2 => Some((Action::Focus, Control::EngagePhone)),
            3 => Some((Action::Focus, Control::EngageDpad)),
            _ => None,
        }
    }

    /// The challenge's prompt's post time `at` (seconds on the encounter's
    /// clock) after a frame at `now`, `held` while a notification of a
    /// higher priority is up (an engage's 4 over the outrun's 3,
    /// `0x4ABF20`). That one took the widget by removing the prompt
    /// (`0x4DA9A0`: a shown entry pre-empted goes to 6 and is cleared,
    /// the envelope's alone kept at 4), and the outrun posts it again every
    /// update (`0x500D20` into `0x4DB890`, `0x4C9170(9, 0)`), a new entry
    /// waiting in state 1. So when the other leaves, the prompt is shown
    /// fresh, state 2 with ENGAGE_PHONE, and ENGAGE_DPAD a second after:
    /// its time starts again while it is held.
    pub fn re_post(at: Option<f32>, held: bool, now: f32) -> Option<f32> {
        at.map(|at| if held { now } else { at })
    }

    /// The widget's notification as the port shows it, the engage's or the
    /// outrun's (the envelope keeps states of its own, `sms_screen`), and
    /// its states 2 and 3 for their sounds (`0x4C8AC0`; the handler puts 4
    /// back to 3, `0x4C8B80`, so neither comes again while it stays up).
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct Sounds {
        /// The type shown, whether it reached state 3, and the seconds it
        /// had been up last frame.
        shown: Option<(u8, bool, f32)>,
    }

    impl Sounds {
        /// One frame of the widget: the type it shows and the seconds since
        /// that was posted (a smaller one than last frame's a new post), or
        /// none; the sound the frame plays.
        pub fn update(
            &mut self,
            shown: Option<(u8, f32)>,
        ) -> Option<(crate::fe_sounds::Action, crate::fe_sounds::Control)> {
            let Some((kind, seconds)) = shown else {
                self.shown = None;
                return None;
            };
            match self.shown {
                Some((was, focused, last)) if was == kind && seconds >= last => {
                    let focus = !focused && seconds > FOCUS_SECONDS;
                    self.shown = Some((kind, focused || focus, seconds));
                    if focus {
                        state_sound(kind, 3)
                    } else {
                        None
                    }
                }
                _ => {
                    self.shown = Some((kind, false, seconds));
                    state_sound(kind, 2)
                }
            }
        }
    }
}

/// The textures the notifications draw that no package names: every
/// type's icon (`0x4ABE50`), the outrun's among them.
pub fn textures() -> Vec<u32> {
    notice::icons()
}

/// The challenge's prompt `ms` after it was asked (`0x4C8B80`'s states 2
/// to 4), at the HUD's top left.
pub fn prompt_changes(ms: f32) -> Changes {
    notice_changes(notice::OUTRUN, ms)
}

/// A notification of `kind` `ms` after it was asked, as the general
/// handler draws it (`0x4C8B80`, called by `0x4C9030` for every type but
/// 0x11, 0x13 and 0x14): in its states 2 to 4 the button on its new
/// texture with `Pulse`, the glow with `pulse`, the backing on the type's
/// icon (`0x4ABE50`) with `Blink`, each started once and left running; a
/// state 4 put back to 3, so it runs on for as long as the entry lives.
/// The HUD's top left.
pub fn notice_changes(kind: u8, ms: f32) -> Changes {
    let mut changes = rest_changes();
    let looped = ms.rem_euclid(notice::LOOP_MS);
    let button = changes.by_hash.entry(notice::BUTTON).or_default();
    button.texture = Some(notice::BUTTON_NEW);
    button.script = Some((feng_hash("Pulse"), looped));
    let glow = changes.by_hash.entry(notice::GLOW).or_default();
    glow.hidden = Some(false);
    glow.script = Some((feng_hash("pulse"), looped));
    let backing = changes.by_hash.entry(notice::BACKING).or_default();
    backing.hidden = Some(false);
    backing.texture = Some(notice::icon(kind));
    backing.script = Some((feng_hash("Blink"), looped));
    changes.only = Some([notice::GROUP].into_iter().collect());
    changes
}

/// The widget with no notification up, as `0x4DA9A0` leaves it every frame
/// before a handler draws: the D-pad on its static texture, the right
/// highlight (`+0x28`), the glow (`+0x2C`) and the backing (`+0x34`)
/// hidden (and `+0x38`, `+0x3C`, which are outside the group); the two
/// backings behind the D-pad (`0x99F665F4`, `0xB996A84C`, registered by
/// `0x4F83D0` and never hidden) as the package has them. The element's
/// mask, `EVENT_INDICATOR` (bit 33), is on whenever no race runs
/// (`0x5EA8E0`: the race kind `0x89E7B0` 0), so free roam shows it.
pub fn rest_changes() -> Changes {
    let mut changes = Changes::default();
    changes.by_hash.entry(notice::GROUP).or_default().hidden = Some(false);
    changes.by_hash.entry(notice::BUTTON).or_default().texture = Some(notice::BUTTON_STATIC);
    for hash in [notice::BOARD, notice::GLOW, notice::BACKING] {
        changes.by_hash.entry(hash).or_default().hidden = Some(true);
    }
    changes.only = Some([notice::GROUP].into_iter().collect());
    changes
}

/// `0x78E080`: a notification's state 3 ends four seconds past its stamp,
/// state 4 (`0x4C8AC0`).
pub const NOTICE_REST_SECONDS: f32 = 4.0;

/// The first night's D-pad pulse, `seconds` after the tutorial's state 1
/// posted it (`0x4CA670(2)`: `0x4C9170(0x14, 2)`, `length` its `+0x10`),
/// as its handler draws it (`0x4ABA30`, called by `0x4C9030` after the
/// timers `0x4C8AC0`): the widget at rest (`0x4DA9A0`'s reset) with the
/// button alone changed, nothing else of the widget shown and no sound at
/// any state. State 2, to `length` seconds (a later state only once the
/// seconds are over it): the button on its new texture (`0x6FFF0767`)
/// with `Pulse`, once started and left to loop. State 3, to four seconds:
/// the new texture with `Init`. State 4 on: `Init` on the reset's static
/// texture, the widget's rest, so none here.
pub fn pulse_changes(seconds: f32, length: f32) -> Option<Changes> {
    if !(0.0..=NOTICE_REST_SECONDS).contains(&seconds) {
        return None;
    }
    let mut changes = rest_changes();
    let button = changes.by_hash.entry(notice::BUTTON).or_default();
    button.texture = Some(notice::BUTTON_NEW);
    button.script = Some(if seconds <= length {
        (
            feng_hash("Pulse"),
            (seconds * 1000.0).rem_euclid(notice::LOOP_MS),
        )
    } else {
        (feng_hash("Init"), (seconds - length) * 1000.0)
    });
    Some(changes)
}

/// Whether the pulse leaves the list when another notification takes the
/// widget (`0x4DA9A0`): every type is over its priority, 1 (`0x4ABF20`),
/// and a shown entry other than the SMS's (states 2 and 3) is put to 6 and
/// cleared; at 4 it is no longer shown and stays.
pub fn pulse_pre_empted(seconds: f32) -> bool {
    seconds <= NOTICE_REST_SECONDS
}

/// `0x4C9450`: the gap the HUD shows, metres, positive behind.
pub fn selection(player_gap: f32, others: &[Option<f32>], threshold: f32) -> f32 {
    let mut selected = -threshold;
    for other in others {
        // `0x5F82D0`: rounded ticks, 0 for one finished.
        let ticks = other.map_or(0, |gap| {
            ((f64::from(gap) - f64::from(player_gap)) * 4000.0 + 0.5) as i32
        });
        let candidate = (f64::from(ticks) * -0.000_250_000_011_874_362_8) as f32;
        if candidate > 0.0 {
            if candidate > selected {
                selected = candidate;
            }
        } else if candidate < 0.0 && selected < 0.0 && candidate > selected {
            selected = candidate;
        }
    }
    selected
}

/// `0x4A9D60`: `low` below `start`, `high` from `end`, else the line
/// between them.
fn ramp(start: f32, end: f32, low: f32, high: f32, t: f32) -> f32 {
    if start < t && t < end {
        return ((f64::from(high) - f64::from(low))
            * ((f64::from(t) - f64::from(start)) / (f64::from(end) - f64::from(start)))
            + f64::from(low)) as f32;
    }
    if t >= start && end <= t {
        return high;
    }
    low
}

/// `0x4C67E0`'s crop for a texture `width` pixels wide at `fraction`: the
/// right edge's texture coordinate, and the share of the image's width
/// shown.
pub fn crop(fraction: f32, width: f32) -> f32 {
    let width = width.max(1.0);
    let step = 1.0 / width;
    1.0 - ramp(
        0.0,
        1.0,
        (width - CROP_EMPTY) * step,
        CROP_FULL * step,
        fraction,
    )
}

/// What a frame of the outrun gives the HUD.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// The HUD's clock, seconds.
    pub now: f32,
    /// The player's gap (`+0x24`) and the others', `None` for one finished.
    pub player_gap: f32,
    pub others: Vec<Option<f32>>,
    /// The player leads (`+0x0A` 1), and the race runs (stage 4).
    pub leader: bool,
    pub racing: bool,
    /// MPH (`0x83AA1A` 0): feet and 304.9 m.
    pub feet: bool,
}

/// The feature's own state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hud {
    /// `+0x44`.
    pub state: u16,
    /// `+0x24`: the last gap shown.
    pub previous: f32,
    /// The message shown and when, the number's script and when.
    pub message: Option<(u32, f32)>,
    pub number: Option<(u32, f32)>,
    /// When the group went `Active`.
    pub active_at: Option<f32>,
    /// The last frame's gap, number and crop, for the draw.
    pub shown: f32,
}

/// What the HUD draws this frame.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub active: Option<f32>,
    pub ahead: bool,
    pub number: i32,
    pub units: u32,
    pub fraction: f32,
    pub message: Option<(u32, f32)>,
    pub number_script: Option<(u32, f32)>,
}

impl Hud {
    /// The threshold (`0x5EEEA0`, as the loss's `0x607DC4`): 300 m, plus
    /// 4.9 (`0x7A5F48`) with MPH.
    pub fn threshold(feet: bool) -> f32 {
        (300.0 + if feet { f64::from(4.9f32) } else { 0.0 }) as f32
    }

    /// One frame of the feature (`0x4DABD0`).
    pub fn step(&mut self, f: &Frame) -> View {
        // `0x4C9780`.
        if self.state == 4 && self.active_at.is_none() {
            self.active_at = Some(f.now);
        }
        if self.state == 3 {
            self.message = Some((if f.leader { LOSE_THEM } else { CATCH_THEM }, f.now));
        }
        if self.state < 4 {
            self.state += 1;
        }
        let threshold = Self::threshold(f.feet);
        let selected = selection(f.player_gap, &f.others, threshold);
        let ahead = selected <= 0.0;
        let script = feng_hash(if ahead { "Ahead" } else { "Behind" });
        if self.number.is_none_or(|(running, _)| running != script) {
            self.number = Some((script, f.now));
        }
        if f.racing {
            if ahead && self.previous > 0.0 {
                self.message = Some((HAVE_THE_LEAD, f.now));
            } else if !ahead && self.previous < 0.0 {
                self.message = Some((LOST_THE_LEAD, f.now));
            }
        }
        self.previous = selected;
        self.shown = selected;
        let fraction = (selected.abs() / threshold).max(0.0);
        let shown = -selected;
        let (number, units) = if f.feet {
            ((shown * FEET_PER_METRE) as i32, FEET)
        } else {
            (shown as i32, METERS)
        };
        View {
            active: self.active_at.map(|at| (f.now - at) * 1000.0),
            ahead,
            number,
            units,
            fraction,
            message: self.message.map(|(key, at)| (key, (f.now - at) * 1000.0)),
            number_script: self
                .number
                .map(|(script, at)| (script, (f.now - at) * 1000.0)),
        }
    }
}

/// The view as the package's changes: the group `Active` or `InActive`,
/// the number, the units, the bar's colour and crop on its texture
/// `bar_width` pixels wide (the group at the canvas's left, -246), and the
/// message (centred, 0): the two parts.
pub fn changes(
    view: &View,
    package: &Package,
    bar_width: f32,
    strings: &Strings,
) -> (Changes, Changes) {
    let mut changes = Changes::default();
    let group = changes.by_hash.entry(GROUP).or_default();
    match view.active {
        Some(ms) => {
            group.hidden = Some(false);
            group.script = Some((feng_hash("Active"), ms));
        }
        None => group.script = Some((feng_hash("InActive"), 0.0)),
    }
    let number = changes.by_hash.entry(NUMBER).or_default();
    number.text = Some(format!("{}", view.number));
    number.script = view.number_script;
    // The units through `0x4FFA80` (`0x4DAD8A`, `0x4DAEAA`): the default
    // string where a file lacks them.
    changes.by_hash.entry(UNITS).or_default().text = Some(strings.resolve(view.units).to_string());
    let argb = if view.ahead { GREEN } else { RED };
    let bar_init = package
        .objects
        .iter()
        .find(|object| object.hash == BAR)
        .map(|object| object.init_state());
    let bar = changes.by_hash.entry(BAR).or_default();
    bar.colour = Some([
        (argb >> 16) as u8,
        (argb >> 8) as u8,
        argb as u8,
        (argb >> 24) as u8,
    ]);
    if let Some(words) = bar_init {
        let float = |k: usize| f32::from_bits(words.get(k).copied().unwrap_or(0));
        let right = crop(view.fraction, bar_width);
        let width = right * bar_width.max(1.0);
        let (x, y, size_x, size_y) = (float(7), float(8), float(14), float(15));
        bar.uv = Some([float(17), float(18), right, float(20)]);
        bar.size = Some([width, size_y]);
        bar.position = Some([x - (size_x - width) * 0.5, y]);
    }
    changes.only = Some([GROUP].into_iter().collect());
    let mut centre = Changes::default();
    let message = centre.by_hash.entry(MESSAGE).or_default();
    match view.message {
        Some((key, ms)) => {
            message.hidden = Some(false);
            // A label (`0x50C900`, `0x4C983B`, `0x4DACFB`, `0x4DAE8C`): a
            // file lacking it leaves the package's own text.
            message.text = strings.get(key).map(str::to_string);
            message.script = Some((feng_hash("ZoomIn"), ms));
        }
        None => message.hidden = Some(true),
    }
    centre.only = Some([MESSAGE].into_iter().collect());
    (changes, centre)
}

#[cfg(test)]
mod tests {

    /// The notices' sounds as `0x4AB9F0` plays them: FOCUS on ENGAGE_PHONE
    /// (the envelope ENGAGE_SMS) as one shows, ENGAGE_DPAD a second later,
    /// none again while it stays; a new type or post starting over.
    #[test]
    fn the_notices_play_focus_as_they_show_and_a_second_on() {
        use super::notice::{state_sound, Sounds, OUTRUN, SILENT, SMS};
        use crate::fe_sounds::{sample, Action, Control};
        let phone = Some((Action::Focus, Control::EngagePhone));
        let dpad = Some((Action::Focus, Control::EngageDpad));
        assert_eq!(
            state_sound(SMS, 2),
            Some((Action::Focus, Control::EngageSms))
        );
        assert_eq!(state_sound(SMS, 3), dpad);
        assert_eq!(state_sound(0x0B, 4), None);
        assert_eq!(state_sound(SILENT, 2), None);
        // The table's samples (`0x50CF40`: FOCUS's row on 13, 14, 15).
        let id = |state| {
            let (action, control) = state_sound(1, state).unwrap();
            sample(action, control).unwrap().2
        };
        assert_eq!((id(2), id(3)), (14, 15));
        let (action, control) = state_sound(SMS, 2).unwrap();
        assert_eq!(sample(action, control).unwrap().2, 16);

        let mut sounds = Sounds::default();
        assert_eq!(sounds.update(None), None);
        assert_eq!(sounds.update(Some((0x0B, 0.0))), phone);
        assert_eq!(sounds.update(Some((0x0B, 0.5))), None);
        assert_eq!(sounds.update(Some((0x0B, 1.0))), None, "past a second");
        assert_eq!(sounds.update(Some((0x0B, 1.02))), dpad);
        assert_eq!(sounds.update(Some((0x0B, 30.0))), None, "never again");
        // The outrun's prompt over a door's notice gone; posted afresh.
        assert_eq!(sounds.update(Some((OUTRUN, 0.0))), phone);
        assert_eq!(sounds.update(Some((OUTRUN, 0.2))), None);
        assert_eq!(sounds.update(Some((OUTRUN, 0.0))), phone, "a new post");
        assert_eq!(sounds.update(None), None);
        assert_eq!(sounds.update(Some((OUTRUN, 3.0))), phone);
    }

    /// The outrun's prompt held under an engage's notice, then shown fresh
    /// as it leaves (`notice::re_post`): ENGAGE_PHONE as the engage goes,
    /// ENGAGE_DPAD a second after, not on the next frame.
    #[test]
    fn the_outrun_prompt_comes_back_fresh_after_an_engage() {
        use super::notice::{re_post, Sounds, OUTRUN};
        use crate::fe_sounds::{Action, Control};
        const DOOR: u8 = 0x0B;
        let phone = Some((Action::Focus, Control::EngagePhone));
        let dpad = Some((Action::Focus, Control::EngageDpad));
        let frame = 1.0 / 60.0;
        let mut sounds = Sounds::default();
        // The prompt posted at 0.5 s; a door's notice up from 0 s to 3 s.
        let mut at = None::<f32>;
        let mut heard = Vec::new();
        let mut first = None;
        for step in 0..360 {
            let now = step as f32 * frame;
            if now >= 0.5 {
                at.get_or_insert(now);
            }
            let engage = now < 3.0;
            if !engage {
                first.get_or_insert(step);
            }
            at = re_post(at, engage, now);
            let shown = if engage {
                Some((DOOR, now))
            } else {
                at.map(|at| (OUTRUN, now - at))
            };
            if let Some(sound) = sounds.update(shown) {
                heard.push((step, sound));
            }
        }
        let first = first.unwrap();
        assert_eq!(heard[0], (0, phone.unwrap()));
        assert_eq!(heard[1].1, dpad.unwrap(), "the door's D-pad");
        assert_eq!(heard[2], (first, phone.unwrap()), "the prompt, fresh");
        let gap = (heard[3].0 - heard[2].0) as f32 * frame;
        assert_eq!(heard[3].1, dpad.unwrap());
        assert!((1.0..1.1).contains(&gap), "a second on: {gap}");
        assert_eq!(heard.len(), 4);
        // Unheld, the time stands; with no prompt there is none.
        assert_eq!(re_post(Some(2.0), false, 9.0), Some(2.0));
        assert_eq!(re_post(None, true, 9.0), None);
    }

    use super::*;

    /// `0x4ABE50`, `0x4ABFE0` and `0x4ABF70`'s tables, and the outrun's
    /// prompt as the general handler's type 9.
    #[test]
    fn a_notification_takes_its_types_icon() {
        assert_eq!(notice::icon(9), notice::OUTRUN_ICON);
        assert_eq!(notice::icon(5), notice::icon(6));
        assert_eq!(notice::icon(0), 0);
        assert_eq!(notice::icon(0x14), 0);
        assert_eq!(notice::icons().len(), 16);
        assert!(!notice::icons().contains(&notice::icon(notice::SMS)));
        assert_eq!(notice::icon(notice::SHOWCASE), 0xD1D9_D8A4);
        assert_eq!(notice::icon(notice::WORLD_CHALLENGE), 0xB0C0_DCB5);
        let shops: Vec<u8> = (0..=6).map(notice::shop_kind).collect();
        assert_eq!(shops, [0x0C, 0x0F, 0x0D, 0x0E, 0x0B, 0x10, 1]);
        let races: Vec<u8> = [0, 1, 2, 3, 4, 5, 6]
            .into_iter()
            .map(|race_type| notice::race_kind(race_type, 3, false))
            .collect();
        assert_eq!(races, [1, 4, 5, 1, 2, 3, 5]);
        assert_eq!(notice::race_kind(0, 2, false), 7);
        assert_eq!(notice::race_kind(4, 2, true), 7);
        assert_eq!(notice::race_kind(4, 3, true), 8);
        let outrun = prompt_changes(300.0);
        assert_eq!(
            outrun.by_hash[&notice::BACKING].texture,
            Some(notice::OUTRUN_ICON)
        );
        let lot = notice_changes(notice::shop_kind(4), 900.0);
        let backing = &lot.by_hash[&notice::BACKING];
        assert_eq!(backing.texture, Some(0x8244_F164));
        assert_eq!(backing.script, Some((feng_hash("Blink"), 100.0)));
        assert_eq!(backing.hidden, Some(false));
        assert_eq!(lot.by_hash[&notice::BOARD].hidden, Some(true));
        assert_eq!(
            lot.by_hash[&notice::BUTTON].texture,
            Some(notice::BUTTON_NEW)
        );
        // At rest: the D-pad alone, static.
        let rest = rest_changes();
        assert_eq!(
            rest.by_hash[&notice::BUTTON].texture,
            Some(notice::BUTTON_STATIC)
        );
        for hash in [notice::BOARD, notice::GLOW, notice::BACKING] {
            assert_eq!(rest.by_hash[&hash].hidden, Some(true));
        }
    }

    fn frame(now: f32, player: f32, other: f32) -> Frame {
        Frame {
            now,
            player_gap: player,
            others: vec![Some(other)],
            leader: player <= other,
            racing: true,
            feet: false,
        }
    }

    /// `0x4C9450` on one other: behind, its distance; ahead within the
    /// threshold, minus it; level, or a finished other, minus the
    /// threshold. The ticks are `ftol`'s truncation after the half
    /// (`0x75BED4`), so a gap behind comes back a tick short.
    #[test]
    fn the_gap_is_the_originals() {
        let behind = selection(120.0, &[Some(0.0)], 300.0);
        assert!((behind - 119.999_75).abs() < 1e-4, "{behind}");
        let ahead = selection(0.0, &[Some(80.5)], 300.0);
        assert!((ahead + 80.5).abs() < 1e-4, "{ahead}");
        assert_eq!(selection(0.0, &[Some(320.0)], 300.0), -300.0);
        assert_eq!(selection(5.0, &[Some(5.0)], 300.0), -300.0);
        assert_eq!(selection(5.0, &[None], 300.0), -300.0);
        // The ticks round: 0.0001 m is no gap.
        assert_eq!(selection(0.0, &[Some(0.0001)], 300.0), -300.0);
    }

    /// The bar's crop (`0x4C67E0`): 99 pixels at none, all but one at the
    /// threshold and past it.
    #[test]
    fn the_bar_crops_from_its_right() {
        assert!((crop(0.0, 128.0) * 128.0 - 99.0).abs() < 1e-3);
        assert!((crop(1.0, 128.0) * 128.0 - 127.0).abs() < 1e-3);
        assert!((crop(2.5, 128.0) * 128.0 - 127.0).abs() < 1e-3);
        assert!((crop(0.5, 128.0) * 128.0 - 113.0).abs() < 1e-3);
    }

    /// The start's message on the fourth frame and `Active` from the
    /// fifth; the lead taken and lost; the number's sign and units.
    #[test]
    fn the_hud_runs_as_the_original() {
        let mut hud = Hud::default();
        let mut views = Vec::new();
        for k in 0..6 {
            views.push(hud.step(&frame(k as f32 * 0.1, 50.0, 0.0)));
        }
        assert!(views[3].message.is_some_and(|(key, _)| key == CATCH_THEM));
        assert!(views[3].active.is_none() && views[4].active.is_some());
        assert!(!views[5].ahead);
        // 49.99975 m behind, its truncation.
        assert_eq!(views[5].number, -49);
        assert_eq!(views[5].units, METERS);
        // The player takes the lead.
        let view = hud.step(&frame(1.0, 0.0, 30.0));
        assert!(view.ahead && view.message.is_some_and(|(key, _)| key == HAVE_THE_LEAD));
        assert_eq!(view.number, 30);
        // And loses it.
        let view = hud.step(&frame(1.1, 12.0, 0.0));
        assert!(view
            .message
            .is_some_and(|(key, ms)| key == LOST_THE_LEAD && ms == 0.0));
        // In feet with MPH.
        let mut hud = Hud::default();
        let view = hud.step(&Frame {
            feet: true,
            ..frame(0.0, 10.0, 0.0)
        });
        assert_eq!((view.number, view.units), (-32, FEET));
        // Ahead, the gap exact: 30 m.
        let mut hud = Hud::default();
        assert_eq!(hud.step(&frame(0.0, 0.0, 30.0)).number, 30);
    }

    /// The package carries the group, its bar, number and units and the
    /// message, the bar an image under the group.
    #[test]
    fn the_package_holds_the_outrun_objects() {
        let Ok(raw) = std::fs::read("../nfsu2/GLOBAL/InGameFreeRoam.bun") else {
            return;
        };
        let bytes = if raw.starts_with(b"JDLZ") {
            gizmo_nfs::compression::decompress(&raw).unwrap()
        } else {
            raw
        };
        let package = crate::feng::packages(&bytes)
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("HUD_SingleRace.fng"))
            .map(|(_, body)| Package::parse(&body))
            .expect("the HUD");
        for hash in [GROUP, BAR, NUMBER, UNITS, MESSAGE] {
            let object = package
                .objects
                .iter()
                .find(|object| object.hash == hash)
                .unwrap_or_else(|| panic!("{hash:08X}"));
            let words = object.init_state();
            let float = |k: usize| f32::from_bits(words.get(k).copied().unwrap_or(0));
            println!(
                "{hash:08X} kind {} at {:.1} {:.1} size {:.1} {:.1} uv {:.3} {:.3} {:.3} {:.3} resource {:?}",
                object.kind,
                float(7),
                float(8),
                float(14),
                float(15),
                float(17),
                float(18),
                float(19),
                float(20),
                object.resource.and_then(|r| package.font_hashes.get(r)).map(|h| format!("{h:08X}"))
            );
        }
        let bar = package.objects.iter().find(|o| o.hash == BAR).unwrap();
        assert_eq!(bar.kind, 1);
        let group = package.objects.iter().find(|o| o.hash == GROUP).unwrap();
        assert_eq!(bar.parent, Some(group.guid));
        assert!(bar.script(feng_hash("Ahead")).is_some());
        let message = package.objects.iter().find(|o| o.hash == MESSAGE).unwrap();
        assert!(message.script(feng_hash("ZoomIn")).is_some());
        // The prompt's widget: its objects under the group, each script one
        // 800 ms loop.
        let widget = package
            .objects
            .iter()
            .find(|o| o.hash == notice::GROUP)
            .unwrap();
        for (hash, script) in [
            (notice::BUTTON, "Pulse"),
            (notice::GLOW, "pulse"),
            (notice::BACKING, "Blink"),
        ] {
            let object = package.objects.iter().find(|o| o.hash == hash).unwrap();
            assert_eq!(object.parent, Some(widget.guid), "{hash:08X}");
            assert_eq!(
                object.script(feng_hash(script)).map(|s| s.length),
                Some(notice::LOOP_MS as u32),
                "{hash:08X}"
            );
        }
    }

    /// Before and after the screens drew the rest (`feng::rest_check`):
    /// the bar's group `Active` and `InActive`, its message zooming in and
    /// the prompt draw differently on the free-roam HUD only where the rest
    /// moves or hides as the PC's and the code does not show; the group
    /// `Active` and the message are seen.
    #[test]
    fn the_hud_draws_the_rest() {
        use crate::feng::rest_check::{fonts_and_strings, package, unexplained};
        let (Some((fonts, strings)), Some(package)) = (
            fonts_and_strings(),
            package("GLOBAL/InGameFreeRoam.bun", "HUD_SingleRace.fng"),
        ) else {
            return;
        };
        let mut failures = Vec::new();
        for (active, message) in [(Some(2_000.0), Some((LOSE_THEM, 1_000.0))), (None, None)] {
            let view = View {
                active,
                ahead: true,
                number: 120,
                units: METERS,
                fraction: 0.5,
                message,
                number_script: None,
            };
            let (group, centre) = changes(&view, &package, 256.0, &strings);
            for (changes, hash) in [(group, NUMBER), (centre, MESSAGE)] {
                failures.extend(unexplained(&package, &changes, &fonts, &strings, &[]));
                let at = package
                    .objects
                    .iter()
                    .position(|object| object.hash == hash)
                    .unwrap();
                let seen = crate::feng::quads(&package, &changes, &fonts, &strings)
                    .iter()
                    .any(|quad| quad.object == at && quad.colours[0][3] > 0);
                assert_eq!(seen, active.is_some(), "{hash:08X} {active:?}");
            }
        }
        failures.extend(unexplained(
            &package,
            &prompt_changes(300.0),
            &fonts,
            &strings,
            &[],
        ));
        assert!(failures.is_empty(), "{failures:#?}");
    }
}
