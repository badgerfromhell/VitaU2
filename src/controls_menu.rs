//! The Controls screen (ours, the Author's request of 2026-12-11: an
//! authored menu, not the original's, whose PC controller screen
//! `0x4DBA50` lists keys): a picture of the Vita ([`controls_figure`]) with
//! a callout on each control naming what it does in the mode the left bar
//! shows (Driving, Drag Racing, Menus & Map), the two sticks'
//! calibration pages and Reset to Default below them.
//!
//! - **Moving**: the D-pad or the left stick from callout to callout by
//!   where they sit, into the bar on the left and the rows underneath; a
//!   front touch on anything shown is that thing pressed (item 197).
//! - **Changing**: CROSS on a callout waits [`CAPTURE_SECONDS`] for the
//!   button its function moves to, the time shown as a number and a bar;
//!   a button held first waits for a second one (a chord, `SELECT+SQUARE`)
//!   or its release (the button alone), the time stopped while it is held.
//!   The button's function, if it had one, takes the old button
//!   ([`Bindings::bind`]'s swap; an action that had none leaves the other
//!   unbound). No press in the time, or START, changes nothing.
//! - **Clearing**: SQUARE unbinds the selected function, which then waits
//!   in the Unassigned row under the figure, where CROSS binds it again.
//!   The menus' are never unbound.
//! - **Reset to Default**: TRIANGLE, or the bar's entry, asks first, then
//!   puts the shown mode back at the PS2 layout's (`pad_bindings`), the
//!   other modes as they are.
//! - **Rows** under the figure: the chords (a function on two buttons),
//!   the unassigned functions, and an external controller's own L2, R2,
//!   L3 and R3 while one is connected (item 220). The figure stays the
//!   Vita's.
//! - **The right stick**: CROSS on its callout turns it between the PS2's
//!   pedals (up accelerates, down brakes) and the look round; SQUARE puts
//!   it back on the look round.
//! - **Names**: the original's own words for a function it has, in the
//!   language shown ([`action_key`]): the consoles' controller screens'
//!   labels (the table at `0x7F95D8`, whose English the authored names
//!   were), the PC's `PC_KEYS_*` where those have none (Enter Race / Shop,
//!   the hydraulics); plain words of the port's own for what the original
//!   has no function or no word for (`fe_text::PORT_OWN`: the port's
//!   switches, the right stick's two uses, the modes, the menus' buttons).
//! - **The rear touchpad** (the Author's request of 2026-12-13): two
//!   callouts, its zones' (`rear_zones`), left and right of the rear, and
//!   the bar's Rear Touch page in the figure's place: a picture of the pad
//!   with both zones and the fingers on it now, a zone or an edge dragged
//!   by a front touch, or CROSS on a zone's entry to move it with the D-pad
//!   or the left stick (SQUARE between moving and sizing, CROSS done,
//!   CIRCLE back as it was); Reset to Default puts the halves back.
//! - **Legible** (the Author's mark after v87, run 0362: "in general text
//!   has to be looked at as to not be too small"): every word at [`SCALE`],
//!   the font's own pixels (vita2d's atlas samples a glyph with a point
//!   filter going down, so a scale under 1.0 drops texel rows; `dev_list`);
//!   a label too wide for its column wrapped at its spaces and slashes, a
//!   column's labels stacked about their leaders' ways in
//!   ([`controls_figure`]'s doc), the rows wrapped where they used to
//!   shrink.
//!
//! The module holds the screen's state and lays out what is shown
//! ([`Screen::shown`]); `main.rs` draws the list and the figure's lines and
//! feeds it the pad ([`Screen::update`]).

use crate::controls_figure::{self as figure, Place, Spot};
use crate::language::Strings;
use crate::pad_bindings::{
    Action, Bindings, Chord, Input, MenuAction, PadState, RightStick, Scheme, Target, CTRL_CIRCLE,
    CTRL_CROSS, CTRL_DOWN, CTRL_LEFT, CTRL_LTRIGGER, CTRL_RIGHT, CTRL_RTRIGGER, CTRL_SQUARE,
    CTRL_START, CTRL_TRIANGLE, CTRL_UP,
};
use crate::rear_zones::{self, Zone};

/// How long a change waits for its button, seconds.
pub const CAPTURE_SECONDS: f32 = 5.0;
/// Every word's scale: the font's own pixels.
pub const SCALE: f32 = 1.0;
/// One line to the next, and the ink over and under a baseline, at
/// [`SCALE`].
pub const LINE: f32 = 22.0;
pub const ASCENT: f32 = 15.0;
pub const DESCENT: f32 = 4.0;
/// Between two labels of a column, and two entries of a row.
const LABEL_GAP: f32 = 7.0;
const ENTRY_GAP: f32 = 26.0;
/// A row's widest line, centred on the figure.
const ROW_WIDTH: f32 = figure::SCREEN[0] - figure::BAR - 24.0;
/// The help's baseline at the foot, the prompt's over it and the change's
/// time bar between them.
pub const HELP_Y: f32 = 535.0;
pub const PROMPT_Y: f32 = 503.0;
pub const TIME_BAR_Y: f32 = 511.0;
/// The Rear Touch page's picture of the pad (left, top, right, bottom),
/// the shape of the rear panel's active area, 1920 by 782.
pub const PICTURE: [f32; 4] = [216.0, 64.0, 920.0, 351.0];
/// How near a zone's edge a finger takes the edge, pixels.
const EDGE_REACH: f32 = 22.0;
/// The left stick's travel that moves the selection, and its repeat.
const STICK_MOVE: f32 = 0.6;
const STICK_FIRST: f32 = 0.35;
const STICK_REPEAT: f32 = 0.16;

/// The left bar's three modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Driving,
    Drag,
    Menus,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Driving, Mode::Drag, Mode::Menus];

    pub fn scheme(self) -> Option<Scheme> {
        match self {
            Mode::Driving => Some(Scheme::Driving),
            Mode::Drag => Some(Scheme::Drag),
            Mode::Menus => None,
        }
    }

    fn log(self) -> &'static str {
        match self {
            Mode::Driving => "driving",
            Mode::Drag => "drag",
            Mode::Menus => "menus",
        }
    }
}

/// The two sticks' calibration pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StickPage {
    Left,
    Right,
}

/// The help line's buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpKey {
    Change,
    Clear,
    Reset,
    Back,
}

/// Everything shown that can be selected or touched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Mode(Mode),
    Stick(StickPage),
    Reset,
    Spot(Spot),
    /// A function on two buttons, in the chords' row.
    Chord(Target),
    /// A function on no button, in the Unassigned row.
    Unassigned(Target),
    /// An external controller's own button, in its row.
    Pad(Input),
    /// The bar's Rear Touch entry: the page of the rear pad's zones.
    RearTouch,
    /// That page's split: two zones or four.
    RearSplit,
    /// A rear zone's entry on that page, 0 to 3.
    Zone(usize),
    Help(HelpKey),
    /// The reset question's Yes (`true`) or No.
    Answer(bool),
    /// Words that are only read: a row's heading, the prompt, the question.
    Note,
}

/// One thing on the screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub item: Item,
    /// Its words; `None` a control with no function, drawn as a dash.
    pub text: Option<String>,
    /// Its words as drawn, each line at its left end on its baseline, at
    /// [`SCALE`].
    pub lines: Vec<([f32; 2], String)>,
    /// Its box (x, y, width, height): the focus frame and the touch.
    pub rect: [f32; 4],
    /// A callout's leader, from its label to the control; empty for none.
    pub leader: Vec<[f32; 2]>,
    /// Where the selection measures from: a callout's end nearest the
    /// figure, so a column reads as one; a box's centre otherwise.
    pub point: [f32; 2],
    pub focused: bool,
    /// The bar's mode shown now.
    pub active: bool,
    pub selectable: bool,
    /// Off its default.
    pub tuned: bool,
}

/// What a frame's input did, for the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    None,
    Back,
    OpenStick(StickPage),
    /// The bindings changed: the runlog's line, and the file wants writing.
    Changed(String),
    /// A change given up: its runlog line.
    Cancelled(String),
}

/// A frame's input.
pub struct Frame<'a> {
    /// The menus' buttons pressed this frame (`Bindings::pressed_menu`).
    pub pressed: u32,
    pub now: &'a PadState,
    pub before: &'a PadState,
    /// The left stick, -1 to 1 each way (up and left negative).
    pub stick: [f32; 2],
    /// A front touch's press this frame, in screen pixels.
    pub tap: Option<[f32; 2]>,
    /// The front touch held now, in screen pixels: a drag on the Rear
    /// Touch page's picture.
    pub touch: Option<[f32; 2]>,
    /// The fingers on the rear pad now, fractions of it.
    pub rear: &'a [[f32; 2]],
    pub dt: f32,
}

/// The rear pad as `main.rs` draws it: on the figure, its zones; on the
/// Rear Touch page, the picture, the zones, the one picked and the
/// fingers.
#[derive(Clone, Debug, PartialEq)]
pub struct RearPicture {
    /// The pad: left, top, right, bottom.
    pub pad: [f32; 4],
    /// Each zone in use, the same way round: two or four.
    pub zones: Vec<[f32; 4]>,
    /// Each zone with a finger in it.
    pub pressed: [bool; rear_zones::ZONES],
    /// The zone picked, moved or sized (the page's only).
    pub picked: Option<usize>,
    /// The rear's fingers on the screen (the page's only).
    pub fingers: Vec<[f32; 2]>,
    /// The Rear Touch page's, not the figure's.
    pub page: bool,
}

/// The words, in the language shown.
pub struct Words<'a> {
    pub strings: &'a Strings,
}

impl Words<'_> {
    /// An action's name: the original's word for it ([`action_key`],
    /// nothing where a file lacks it, which none does), the port's own
    /// for its own switches.
    pub fn action(&self, action: Action) -> &str {
        match action_key(action) {
            Some(key) => self.strings.get(key).unwrap_or_default(),
            None => action_name(action),
        }
    }

    pub fn menu(&self, action: MenuAction) -> &'static str {
        menu_name(action)
    }

    /// The original's Yes or No (`0xF770`, `0x061C`).
    fn answer(&self, yes: bool) -> &str {
        self.strings.resolve(if yes { 0xF770 } else { 0x061C })
    }
}

/// The consoles' controller screens' labels (the table at `0x7F95D8`,
/// each a language key; every file holds them): Steer and Pause for the
/// left stick and START.
pub const STEER: u32 = 0x63AA_639D;
pub const PAUSE: u32 = 0x6369_F4B8;

/// An action's word in the original: the consoles' controller screens'
/// label for the same function, or the PC's `PC_KEYS_*` where those have
/// none on one line (Engage's is "Enter Shop /^Challenge Opponent") or
/// none at all (the hydraulics, PC only); `None` for the port's own
/// switches, which the original does not have (`Action::canon`).
pub fn action_key(action: Action) -> Option<u32> {
    Some(match action {
        Action::Throttle => 0x619B_23B0,
        Action::BackReverse => 0x6AB8_0AFA,
        Action::ShiftUp => 0xDC1C_D97D,
        Action::ShiftDown => 0x56AF_E190,
        Action::Handbrake => 0xB70F_F4A4,
        Action::Nitrous => 0x5E5C_5F2E,
        Action::Camera => 0xD38D_F194,
        Action::LookBack => 0x1312_1940,
        // `PC_KEYS_ENGAGE`.
        Action::Engage => 0x4A13_41B3,
        Action::WorldMap => 0x6026_C91F,
        Action::ReadSms => 0x6EF0_9D0D,
        Action::CareerStats => 0x70A3_0056,
        Action::ResetCar => 0x1CED_C132,
        // `PC_KEYS_HYDRAULIC_PRESSURIZE`, `PC_KEYS_HYDRAULIC_BOUNCE`.
        Action::HydraulicPressure => 0xA081_F0CC,
        Action::HydraulicBounce => 0x6473_0AAC,
        Action::Headlights | Action::Mark | Action::Overlay | Action::DevView => return None,
    })
}

/// The port's own switches' names, which no original string says.
fn action_name(action: Action) -> &'static str {
    match action {
        Action::Headlights => "Headlights",
        Action::Mark => "Test mark",
        Action::Overlay => "Overlay",
        Action::DevView => "Developer view",
        _ => "",
    }
}

fn menu_name(action: MenuAction) -> &'static str {
    match action {
        MenuAction::Up => "Up",
        MenuAction::Down => "Down",
        MenuAction::Left => "Left",
        MenuAction::Right => "Right",
        MenuAction::Accept => "Accept",
        MenuAction::Back | MenuAction::BackToo => "Back",
        MenuAction::Option => "Option",
        MenuAction::Previous => "Previous",
        MenuAction::Next => "Next",
    }
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Driving => "Driving",
        Mode::Drag => "Drag Racing",
        Mode::Menus => "Menus & Map",
    }
}

fn stick_name(page: StickPage) -> &'static str {
    match page {
        StickPage::Left => "Left Stick",
        StickPage::Right => "Right Stick",
    }
}

fn help_word(key: HelpKey) -> &'static str {
    match key {
        HelpKey::Change => "Change",
        HelpKey::Clear => "Clear",
        HelpKey::Reset => "Reset to Default",
        HelpKey::Back => "Back",
    }
}

/// A bar entry's words.
fn bar_word(item: Item) -> &'static str {
    match item {
        Item::Mode(mode) => mode_name(mode),
        Item::Stick(page) => stick_name(page),
        Item::RearTouch => "Rear Touch",
        _ => help_word(HelpKey::Reset),
    }
}

/// A help button's entry: the menus' button and its word.
fn help_text(bindings: &Bindings, key: HelpKey) -> String {
    let action = match key {
        HelpKey::Change => MenuAction::Accept,
        HelpKey::Clear => MenuAction::Option,
        HelpKey::Reset => MenuAction::BackToo,
        HelpKey::Back => MenuAction::Back,
    };
    format!(
        "{} {}",
        bindings.label(bindings.menu_chord(action)),
        help_word(key)
    )
}

/// A stick's or START's words.
fn fixed_text(words: &Words, spot: Spot, mode: Mode, stick: Option<RightStick>) -> String {
    fixed_name(words, spot, mode, stick)
        .unwrap_or_default()
        .to_string()
}

/// A function off its default, marked as the binding pages marked it.
fn starred(text: String, tuned: bool) -> String {
    if tuned {
        format!("{text} *")
    } else {
        text
    }
}

/// A row's entry.
struct Entry {
    item: Item,
    text: Option<String>,
    tuned: bool,
}

/// What a stick or START does, by mode; `None` nothing. Steer and Pause
/// the consoles' labels; the right stick's two uses ours (the PS2's own
/// label, "Up: Accelerate^Down: Brake /^Reverse", is three lines).
fn fixed_name<'a>(
    words: &'a Words,
    spot: Spot,
    mode: Mode,
    stick: Option<RightStick>,
) -> Option<&'a str> {
    match (spot, mode) {
        (_, Mode::Menus) => None,
        (Spot::LeftStick, _) => Some(words.strings.get(STEER).unwrap_or_default()),
        (Spot::Start, _) => Some(words.strings.get(PAUSE).unwrap_or_default()),
        (Spot::RightStick, _) => Some(match stick {
            Some(RightStick::Pedals) => "Accelerate / Brake",
            _ => "Look Around",
        }),
        _ => None,
    }
}

fn target(scheme: Scheme, action: Action) -> Target {
    match scheme {
        Scheme::Driving => Target::Drive(action),
        Scheme::Drag => Target::Drag(action),
    }
}

/// The function on `chord` in `mode`.
fn function_on(bindings: &Bindings, mode: Mode, chord: Chord) -> Option<Target> {
    match mode.scheme() {
        Some(scheme) => crate::pad_bindings::OFFERED
            .iter()
            .copied()
            .find(|&action| bindings.chord(scheme, action) == Some(chord))
            .map(|action| target(scheme, action)),
        None => MenuAction::ALL
            .into_iter()
            .find(|&action| bindings.menu_chord(action) == chord)
            .map(Target::Menu),
    }
}

/// A change waiting for its button.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Capture {
    target: Target,
    first: Option<Input>,
    left: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// A zone moved or sized by the pad, and its shape before, to put back.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Edit {
    zone: usize,
    size: bool,
    before: Zone,
}

/// The screen's state.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    mode: Mode,
    focus: Item,
    capture: Option<Capture>,
    /// The reset question, open: Yes selected or No.
    question: Option<bool>,
    stick: Option<(Dir, f32)>,
    /// The last change's function and the one it took the button from,
    /// shown on the figure and in a line until the next change (runs 0326
    /// to 0333: a swap went unnoticed).
    swap: Option<(Target, Target)>,
    /// The Rear Touch page shown in the figure's place.
    rear: bool,
    edit: Option<Edit>,
    drag: Option<rear_zones::Grab>,
    /// The rear's fingers at the last frame, fractions of the pad.
    fingers: Vec<[f32; 2]>,
}

impl Default for Screen {
    fn default() -> Self {
        Self {
            mode: Mode::Driving,
            focus: Item::Spot(Spot::Cross),
            capture: None,
            question: None,
            stick: None,
            swap: None,
            rear: false,
            edit: None,
            drag: None,
            fingers: Vec::new(),
        }
    }
}

impl Screen {
    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn focus(&self) -> Item {
        self.focus
    }

    /// Whether a change waits for its button: the caller passes every
    /// input here then, START included.
    pub fn capturing(&self) -> bool {
        self.capture.is_some()
    }

    /// Whether the Rear Touch page is shown.
    pub fn rear_page(&self) -> bool {
        self.rear
    }

    /// Whether a zone is held, by the pad or a drag: START is the page's
    /// then, not the screen's way out.
    pub fn holding(&self) -> bool {
        self.edit.is_some() || self.drag.is_some()
    }

    /// The zone the page shows picked: the one held, else the focused
    /// entry's.
    fn picked(&self) -> Option<usize> {
        self.edit
            .map(|edit| edit.zone)
            .or(self.drag.map(|drag| drag.zone))
            .or(match self.focus {
                Item::Zone(index) => Some(index),
                _ => None,
            })
    }

    /// The rear pad to draw: the page's picture, or the figure's pad.
    pub fn picture(&self, bindings: &Bindings) -> RearPicture {
        let zones = bindings.rear_zones();
        let pad = if self.rear {
            PICTURE
        } else {
            figure::rear_pad()
        };
        let fingers: &[[f32; 2]] = if self.rear { &self.fingers } else { &[] };
        RearPicture {
            pad,
            zones: zones
                .iter()
                .map(|&zone| rear_zones::on(pad, zone))
                .collect(),
            pressed: bindings.rear_pressed(fingers),
            picked: self.picked().filter(|_| self.rear),
            fingers: fingers
                .iter()
                .map(|&[x, y]| {
                    [
                        pad[0] + x * (pad[2] - pad[0]),
                        pad[1] + y * (pad[3] - pad[1]),
                    ]
                })
                .collect(),
            page: self.rear,
        }
    }

    /// What is left of the change's time, 1 to 0.
    pub fn capture_left(&self) -> Option<f32> {
        self.capture
            .map(|capture| (capture.left / CAPTURE_SECONDS).clamp(0.0, 1.0))
    }

    fn target_name(&self, words: &Words, target: Target) -> String {
        match target {
            Target::Drive(action) | Target::Drag(action) => words.action(action).to_string(),
            Target::Menu(action) => words.menu(action).to_string(),
        }
    }

    /// A chord's entry: its two buttons and its function.
    fn chord_text(
        &self,
        bindings: &Bindings,
        words: &Words,
        chord: Chord,
        target: Target,
    ) -> String {
        format!(
            "{}: {}",
            bindings.label(chord),
            self.target_name(words, target)
        )
    }

    /// An external controller's button's entry.
    fn pad_text(
        &self,
        bindings: &Bindings,
        words: &Words,
        input: Input,
        function: Option<Target>,
    ) -> String {
        let name = match function {
            Some(target) => self.target_name(words, target),
            None => "-".to_string(),
        };
        format!("{}: {}", bindings.input_label(input), name)
    }

    /// Everything shown this frame, the figure's lines aside; `measure` a
    /// line's width at [`SCALE`].
    pub fn shown(
        &self,
        bindings: &Bindings,
        words: &Words,
        measure: &dyn Fn(&str, f32) -> f32,
    ) -> Vec<Shown> {
        let width = |text: &str| measure(text, SCALE);
        let mut out = Vec::new();
        // The bar.
        let bar_entries = [
            Item::Mode(Mode::Driving),
            Item::Mode(Mode::Drag),
            Item::Mode(Mode::Menus),
            Item::Stick(StickPage::Left),
            Item::Stick(StickPage::Right),
            Item::RearTouch,
        ];
        let bar_rect = |y: f32| {
            [
                10.0,
                y - ASCENT - 8.0,
                figure::BAR - 20.0,
                ASCENT + DESCENT + 16.0,
            ]
        };
        for (item, y) in bar_entries.into_iter().zip(figure::BAR_ENTRIES) {
            let rect = bar_rect(y);
            out.push(Shown {
                item,
                text: Some(bar_word(item).to_string()),
                lines: vec![([24.0, y], bar_word(item).to_string())],
                rect,
                leader: Vec::new(),
                point: [figure::BAR / 2.0, rect[1] + rect[3] / 2.0],
                focused: false,
                active: if self.rear {
                    item == Item::RearTouch
                } else {
                    item == Item::Mode(self.mode)
                },
                selectable: true,
                tuned: false,
            });
        }
        let reset = bar_word(Item::Reset);
        let rect = bar_rect(figure::BAR_RESET_Y);
        out.push(Shown {
            item: Item::Reset,
            text: Some(reset.to_string()),
            lines: vec![(
                [(figure::BAR - width(reset)) / 2.0, figure::BAR_RESET_Y],
                reset.to_string(),
            )],
            rect,
            leader: Vec::new(),
            point: [figure::BAR / 2.0, rect[1] + rect[3] / 2.0],
            focused: false,
            active: false,
            selectable: true,
            tuned: false,
        });
        if self.rear {
            self.rear_rows(bindings, words, &width, &mut out);
        } else {
            self.figure_rows(bindings, words, &width, &mut out);
        }
        self.foot(bindings, words, &width, &mut out);
        let focus = match (self.capture, self.question) {
            (_, Some(yes)) => Item::Answer(yes),
            _ => self.focus,
        };
        for shown in &mut out {
            shown.focused = shown.item == focus;
        }
        out
    }

    /// The Rear Touch page's rows under its picture: each zone's entry and
    /// what it does, driving and in a drag, then how the page works.
    fn rear_rows(
        &self,
        bindings: &Bindings,
        words: &Words,
        width: &dyn Fn(&str) -> f32,
        out: &mut Vec<Shown>,
    ) {
        let zones = bindings.rear_zones();
        let defaults = bindings.rear_split().defaults();
        // Over the picture, which way round it is.
        let title = Entry {
            item: Item::Note,
            text: Some("The rear touchpad, as seen from the front".to_string()),
            tuned: false,
        };
        flow(out, vec![title], Flow::Down(PICTURE[1] - 38.0), width);
        let split = Entry {
            item: Item::RearSplit,
            text: Some(match bindings.rear_split() {
                rear_zones::Split::Two => "Split: 2 zones".to_string(),
                rear_zones::Split::Four => "Split: 4 zones".to_string(),
            }),
            tuned: bindings.rear_split() != rear_zones::Split::Two,
        };
        let mut entries = vec![split];
        entries.extend(
            (0..zones.len())
                .filter_map(Input::of_rear_zone)
                .enumerate()
                .map(|(index, input)| {
                    let name = |mode: Mode| {
                        function_on(bindings, mode, Chord::plain(input))
                            .map(|target| self.target_name(words, target))
                    };
                    let driving = name(Mode::Driving).unwrap_or_else(|| "-".to_string());
                    let text = match name(Mode::Drag) {
                        Some(drag) => format!(
                            "{}: {driving}   {}: {drag}",
                            bindings.input_label(input),
                            mode_name(Mode::Drag)
                        ),
                        None => format!("{}: {driving}", bindings.input_label(input)),
                    };
                    Entry {
                        item: Item::Zone(index),
                        text: Some(text),
                        tuned: zones[index] != defaults[index],
                    }
                }),
        );
        let top = flow(out, entries, Flow::Down(PICTURE[3] + 14.0), width);
        let how = Entry {
            item: Item::Note,
            text: Some("Drag a zone or its edges on the picture.".to_string()),
            tuned: false,
        };
        let top = flow(out, vec![how], Flow::Down(top), width);
        let rest = Entry {
            item: Item::Note,
            text: Some("A finger on the rear outside every zone presses nothing.".to_string()),
            tuned: false,
        };
        flow(out, vec![rest], Flow::Down(top - 4.0), width);
    }

    /// The figure's callouts and the rows under it.
    fn figure_rows(
        &self,
        bindings: &Bindings,
        words: &Words,
        width: &dyn Fn(&str) -> f32,
        out: &mut Vec<Shown>,
    ) {
        // The callouts.
        let below = self.callouts(bindings, words, &width, out);
        // The rows under it all: the chords, the unassigned functions, an
        // external controller's own buttons, flowing down.
        let mut top = out
            .iter()
            .filter(|shown| matches!(shown.item, Item::Spot(_)))
            .map(|shown| shown.rect[1] + shown.rect[3])
            .chain([figure::front_body()[3], below])
            .fold(0.0, f32::max)
            + 8.0;
        let scheme = self.mode.scheme();
        let mut chords = Vec::new();
        match scheme {
            Some(scheme) => {
                for &action in crate::pad_bindings::OFFERED {
                    if let Some(chord) = bindings.chord(scheme, action) {
                        if chord.shift.is_some() {
                            let target = target(scheme, action);
                            chords.push(Entry {
                                item: Item::Chord(target),
                                text: Some(self.chord_text(bindings, words, chord, target)),
                                tuned: !is_default(bindings, target),
                            });
                        }
                    }
                }
            }
            None => {
                for action in MenuAction::ALL {
                    let chord = bindings.menu_chord(action);
                    if chord.shift.is_some() {
                        let target = Target::Menu(action);
                        chords.push(Entry {
                            item: Item::Chord(target),
                            text: Some(self.chord_text(bindings, words, chord, target)),
                            tuned: true,
                        });
                    }
                }
            }
        }
        top = flow(out, chords, Flow::Down(top), &width);
        // The unassigned functions.
        if let Some(scheme) = scheme {
            let unbound = bindings.unbound(scheme);
            if !unbound.is_empty() {
                let mut entries = vec![Entry {
                    item: Item::Note,
                    text: Some("Unassigned:".to_string()),
                    tuned: false,
                }];
                for action in unbound {
                    entries.push(Entry {
                        item: Item::Unassigned(target(scheme, action)),
                        text: Some(words.action(action).to_string()),
                        tuned: false,
                    });
                }
                top = flow(out, entries, Flow::Down(top), &width);
            }
        }
        // Split four ways, the rear's lower zones, which the figure has no
        // callout for.
        if bindings.rear_split() == rear_zones::Split::Four {
            let mut entries = vec![Entry {
                item: Item::Note,
                text: Some("Rear zones 3 and 4:".to_string()),
                tuned: false,
            }];
            for input in [Input::RearZone3, Input::RearZone4] {
                let function = function_on(bindings, self.mode, Chord::plain(input));
                entries.push(Entry {
                    item: Item::Pad(input),
                    text: Some(self.pad_text(bindings, words, input, function)),
                    tuned: function.is_some_and(|target| !is_default(bindings, target)),
                });
            }
            top = flow(out, entries, Flow::Down(top), &width);
        }
        // An external controller's own buttons.
        if bindings.controller().is_some() {
            let entries = [Input::L2, Input::R2, Input::L3, Input::R3]
                .into_iter()
                .map(|input| {
                    let function = function_on(bindings, self.mode, Chord::plain(input));
                    Entry {
                        item: Item::Pad(input),
                        text: Some(self.pad_text(bindings, words, input, function)),
                        tuned: function.is_some_and(|target| !is_default(bindings, target)),
                    }
                })
                .collect();
            flow(out, entries, Flow::Down(top), &width);
        }
    }

    /// The capture's prompt, a zone's keys while the pad holds it, the
    /// reset question, or the help line, up from the foot.
    fn foot(
        &self,
        bindings: &Bindings,
        words: &Words,
        width: &dyn Fn(&str) -> f32,
        out: &mut Vec<Shown>,
    ) {
        let width = |text: &str| width(text);
        let mut out = out;
        if let Some(edit) = self.edit {
            let key = |action: MenuAction| bindings.label(bindings.menu_chord(action));
            let other = if edit.size { "Move" } else { "Size" };
            let keys = Entry {
                item: Item::Note,
                text: Some(format!(
                    "{} {}   {} Done   {} Cancel",
                    key(MenuAction::Option),
                    other,
                    key(MenuAction::Accept),
                    key(MenuAction::Back)
                )),
                tuned: false,
            };
            let above = flow(&mut out, vec![keys], Flow::Up(HELP_Y), &width);
            let prompt = Entry {
                item: Item::Note,
                text: Some(if edit.size {
                    format!(
                        "Zone {}: the D-pad or the left stick sizes it",
                        edit.zone + 1
                    )
                } else {
                    format!(
                        "Zone {}: the D-pad or the left stick moves it",
                        edit.zone + 1
                    )
                }),
                tuned: false,
            };
            flow(
                &mut out,
                vec![prompt],
                Flow::Up(PROMPT_Y.min(above - DESCENT)),
                &width,
            );
        } else if let Some(capture) = self.capture {
            let name = self.target_name(words, capture.target);
            let prompt = match capture.first {
                Some(first) => Entry {
                    item: Item::Note,
                    text: Some(format!(
                        "{name}: {}+ ... or let go",
                        bindings.input_label(first)
                    )),
                    tuned: false,
                },
                None => Entry {
                    item: Item::Note,
                    text: Some(format!(
                        "{name}: press a button  {}",
                        capture.left.ceil() as u32
                    )),
                    tuned: false,
                },
            };
            let cancel = Entry {
                item: Item::Note,
                text: Some("START: Cancel".to_string()),
                tuned: false,
            };
            let above = flow(&mut out, vec![cancel], Flow::Up(HELP_Y), &width);
            let prompt_y = PROMPT_Y.min(above - DESCENT);
            flow(&mut out, vec![prompt], Flow::Up(prompt_y), &width);
        } else if self.question.is_some() {
            let answers = [true, false]
                .into_iter()
                .map(|yes| Entry {
                    item: Item::Answer(yes),
                    text: Some(words.answer(yes).to_string()),
                    tuned: false,
                })
                .collect();
            let above = flow(&mut out, answers, Flow::Up(HELP_Y), &width);
            let question = Entry {
                item: Item::Note,
                text: Some(format!(
                    "{}: Reset to Default?",
                    if self.rear {
                        bar_word(Item::RearTouch)
                    } else {
                        mode_name(self.mode)
                    }
                )),
                tuned: false,
            };
            let question_y = PROMPT_Y.min(above - DESCENT);
            flow(&mut out, vec![question], Flow::Up(question_y), &width);
        } else {
            let keys = [
                HelpKey::Change,
                HelpKey::Clear,
                HelpKey::Reset,
                HelpKey::Back,
            ]
            .into_iter()
            .filter(|&key| key != HelpKey::Clear || (self.mode != Mode::Menus && !self.rear))
            .map(|key| Entry {
                item: Item::Help(key),
                text: Some(help_text(bindings, key)),
                tuned: false,
            })
            .collect();
            let above = flow(&mut out, keys, Flow::Up(HELP_Y), &width);
            // The last change's swap over the help: both functions and where
            // each is now, the one left without a button Unassigned.
            if let Some((changed, other)) = self.swap {
                let word = |target: Target| chord_of(bindings, target).map(|c| bindings.label(c));
                let (name, button) = (
                    self.target_name(words, changed),
                    word(changed).unwrap_or_default(),
                );
                let other_name = self.target_name(words, other);
                let note = Entry {
                    item: Item::Note,
                    text: Some(match word(other) {
                        Some(its) => format!("{name}: {button}   {other_name}: {its}"),
                        None => format!("{name}: {button}   {other_name}: Unassigned"),
                    }),
                    tuned: false,
                };
                let note_y = PROMPT_Y.min(above - DESCENT);
                flow(&mut out, vec![note], Flow::Up(note_y), &width);
            }
        }
    }

    /// The sixteen callouts, each column's labels stacked about their
    /// leaders' ways in, SELECT's and START's under the body, the touch
    /// panels'; the bottom of what sits under the body.
    fn callouts(
        &self,
        bindings: &Bindings,
        words: &Words,
        width: &dyn Fn(&str) -> f32,
        out: &mut Vec<Shown>,
    ) -> f32 {
        let scheme = self.mode.scheme();
        let mut labels = Vec::new();
        for spot in Spot::ALL {
            let mut text = None;
            let (tuned, selectable) = match spot.input() {
                Some(input) => match function_on(bindings, self.mode, Chord::plain(input)) {
                    Some(target) => {
                        text = Some(self.target_name(words, target));
                        (!is_default(bindings, target), true)
                    }
                    None => (false, true),
                },
                None => {
                    let stick = scheme.map(|scheme| bindings.right_stick(scheme));
                    if fixed_name(words, spot, self.mode, stick).is_some() {
                        text = Some(fixed_text(words, spot, self.mode, stick));
                    }
                    let tuned = spot == Spot::RightStick
                        && stick.is_some_and(|stick| stick != RightStick::Pedals);
                    (tuned, text.is_some() && spot != Spot::Start)
                }
            };
            let text = text.map(|text| starred(text, tuned));
            // The last change's two functions marked where they now sit.
            let swapped = spot
                .input()
                .and_then(|input| function_on(bindings, self.mode, Chord::plain(input)))
                .is_some_and(|target| {
                    self.swap
                        .is_some_and(|(changed, other)| target == changed || target == other)
                });
            let max = match spot.place() {
                Place::Left => figure::left_text_right() - figure::LEFT_TEXT_LEFT,
                Place::Right => figure::RIGHT_TEXT_RIGHT - figure::right_text_left(),
                Place::Inside => {
                    let [x0, _, x1, _] = figure::front_screen();
                    x1 - x0 - 24.0
                }
                Place::Below => 170.0,
                Place::Rear => figure::RIGHT_TEXT_RIGHT - figure::rear_label_at()[0],
                Place::RearLeft => figure::rear_label_left_at()[0] - figure::BAR - 12.0,
            };
            let lines = wrap(text.as_deref().unwrap_or("-"), max, width);
            labels.push((spot, text, lines, tuned, selectable, swapped));
        }
        let height = |lines: &[String]| ASCENT + DESCENT + (lines.len().max(1) - 1) as f32 * LINE;
        let block_width =
            |lines: &[String]| lines.iter().map(|line| width(line)).fold(0.0, f32::max);
        let mut shown = |spot: Spot,
                         text: &Option<String>,
                         lines: Vec<([f32; 2], String)>,
                         leader: Vec<[f32; 2]>,
                         point: [f32; 2],
                         flags: (bool, bool, bool)| {
            let (tuned, selectable, active) = flags;
            let left = lines.iter().map(|(at, _)| at[0]).fold(f32::MAX, f32::min);
            let right = lines
                .iter()
                .map(|(at, line)| at[0] + width(line))
                .fold(f32::MIN, f32::max);
            let top = lines.first().map_or(0.0, |(at, _)| at[1]) - ASCENT;
            let bottom = lines.last().map_or(0.0, |(at, _)| at[1]) + DESCENT;
            out.push(Shown {
                item: Item::Spot(spot),
                text: text.clone(),
                lines,
                rect: [
                    left - 5.0,
                    top - 3.0,
                    right - left + 10.0,
                    bottom - top + 6.0,
                ],
                leader,
                point,
                focused: false,
                active,
                selectable,
                tuned,
            });
        };
        // The columns.
        let mut column_bottom = [0.0f32; 2];
        for (side, column) in [figure::LEFT_COLUMN, figure::RIGHT_COLUMN]
            .iter()
            .enumerate()
        {
            let entries: Vec<_> = column
                .iter()
                .map(|spot| labels.iter().find(|label| label.0 == *spot).unwrap())
                .collect();
            let heights: Vec<f32> = entries.iter().map(|label| height(&label.2)).collect();
            let ideal: Vec<f32> = entries
                .iter()
                .map(|label| label.0.route().first().map_or(0.0, |p| p[1]))
                .collect();
            let bottom = if side == 0 {
                figure::below_middle() + LINE
            } else {
                figure::below_middle() - ASCENT - 8.0
            };
            let tops = stack(&ideal, &heights, LABEL_GAP, figure::COLUMN_TOP, bottom);
            for ((label, top), h) in entries.iter().zip(&tops).zip(&heights) {
                let (spot, text, lines, tuned, selectable, swapped) = label;
                let middle = top + h / 2.0;
                let placed = lines
                    .iter()
                    .enumerate()
                    .map(|(k, line)| {
                        let x = if side == 0 {
                            figure::left_text_right() - width(line)
                        } else {
                            figure::right_text_left()
                        };
                        ([x, top + ASCENT + k as f32 * LINE], line.clone())
                    })
                    .collect();
                let port = if side == 0 {
                    [figure::left_text_right() + 6.0, middle]
                } else {
                    [figure::right_text_left() - 6.0, middle]
                };
                let mut leader = vec![port];
                leader.extend(spot.route());
                shown(
                    *spot,
                    text,
                    placed,
                    leader,
                    port,
                    (*tuned, *selectable, *swapped),
                );
                column_bottom[side] = column_bottom[side].max(top + h);
            }
        }
        // SELECT's and START's under the body, lower if the right column
        // runs past them.
        let below = figure::below_middle().max(column_bottom[1] + 8.0 + ASCENT);
        let mut below_bottom = below;
        for spot in [Spot::Select, Spot::Start] {
            let (_, text, lines, tuned, selectable, swapped) =
                labels.iter().find(|label| label.0 == spot).unwrap();
            let anchor = spot.anchor();
            let h = height(lines);
            let top = below - ASCENT / 2.0 - 2.0;
            let w = block_width(lines);
            let (x, port) = if spot == Spot::Select {
                let right = anchor[0] - 12.0;
                (right - w, [right + 5.0, below])
            } else {
                let left = anchor[0] + 12.0;
                (left, [left - 5.0, below])
            };
            let placed = lines
                .iter()
                .enumerate()
                .map(|(k, line)| ([x, top + ASCENT + k as f32 * LINE], line.clone()))
                .collect();
            let mut leader = vec![port, [anchor[0], below]];
            leader.extend(spot.route());
            shown(
                spot,
                text,
                placed,
                leader,
                port,
                (*tuned, *selectable, *swapped),
            );
            below_bottom = below_bottom.max(top + h);
        }
        // The front touch on the screen it names, the rear's zones either
        // side of the rear, each leader to its zone as it is shaped now.
        let zones = bindings.rear_zones();
        for spot in [Spot::FrontTouch, Spot::RearZone1, Spot::RearZone2] {
            let (_, text, lines, tuned, selectable, swapped) =
                labels.iter().find(|label| label.0 == spot).unwrap();
            let h = height(lines);
            let (placed, leader, point) = if spot == Spot::FrontTouch {
                let [x0, y0, x1, y1] = figure::front_screen();
                let middle = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
                let top = middle[1] - h / 2.0;
                let placed = lines
                    .iter()
                    .enumerate()
                    .map(|(k, line)| {
                        (
                            [
                                middle[0] - width(line) / 2.0,
                                top + ASCENT + k as f32 * LINE,
                            ],
                            line.clone(),
                        )
                    })
                    .collect();
                (placed, Vec::new(), middle)
            } else {
                let index = usize::from(spot == Spot::RearZone2);
                let middle = spot.anchor()[1];
                let top = middle - h / 2.0;
                let (x, port) = if index == 0 {
                    let [right, _] = figure::rear_label_left_at();
                    (Some(right), [right + 6.0, middle])
                } else {
                    let [left, _] = figure::rear_label_at();
                    (None, [left - 6.0, middle])
                };
                let placed = lines
                    .iter()
                    .enumerate()
                    .map(|(k, line)| {
                        let left = match x {
                            Some(right) => right - width(line),
                            None => port[0] + 6.0,
                        };
                        ([left, top + ASCENT + k as f32 * LINE], line.clone())
                    })
                    .collect();
                let leader = vec![port, figure::rear_zone_anchor(index, zones[index])];
                (placed, leader, port)
            };
            shown(
                spot,
                text,
                placed,
                leader,
                point,
                (*tuned, *selectable, *swapped),
            );
        }
        below_bottom
    }

    /// A frame's input; `shown` is this frame's [`Screen::shown`].
    pub fn update(&mut self, bindings: &mut Bindings, frame: &Frame, shown: &[Shown]) -> Event {
        if self.capture.is_some() {
            return self.step_capture(bindings, frame);
        }
        if self.rear {
            self.fingers = frame.rear.to_vec();
        }
        let dir = self.direction(frame);
        if self.rear && self.question.is_none() {
            if let Some(event) = self.rear_input(bindings, frame, dir) {
                return event;
            }
        }
        if let Some(yes) = self.question {
            if let Some(item) = frame.tap.and_then(|tap| hit(shown, tap)) {
                if let Item::Answer(yes) = item {
                    return self.answer(bindings, yes);
                }
                return Event::None;
            }
            if matches!(dir, Some(Dir::Left | Dir::Right)) {
                self.question = Some(!yes);
            } else if frame.pressed & CTRL_CROSS != 0 {
                return self.answer(bindings, yes);
            } else if frame.pressed & CTRL_CIRCLE != 0 {
                self.question = None;
            }
            return Event::None;
        }
        // A focus the last change took away goes back to the bar.
        if !shown
            .iter()
            .any(|shown| shown.selectable && shown.item == self.focus)
        {
            self.focus = if self.rear {
                Item::RearTouch
            } else {
                Item::Mode(self.mode)
            };
        }
        if let Some(item) = frame.tap.and_then(|tap| hit(shown, tap)) {
            if shown
                .iter()
                .any(|shown| shown.selectable && shown.item == item)
            {
                self.focus = item;
            }
            return self.activate(bindings, item);
        }
        if let Some(dir) = dir {
            if let Some(next) = neighbour(shown, self.focus, dir) {
                self.focus = next;
            }
            return Event::None;
        }
        let pressed = frame.pressed;
        if pressed & CTRL_CROSS != 0 {
            return self.activate(bindings, self.focus);
        }
        if pressed & CTRL_SQUARE != 0 {
            return self.clear(bindings);
        }
        if pressed & CTRL_TRIANGLE != 0 {
            self.question = Some(false);
            return Event::None;
        }
        if pressed & CTRL_CIRCLE != 0 {
            return Event::Back;
        }
        for (bit, step) in [(CTRL_LTRIGGER, 2), (CTRL_RTRIGGER, 1)] {
            if pressed & bit != 0 {
                let at = Mode::ALL.iter().position(|&m| m == self.mode).unwrap_or(0);
                self.set_mode(Mode::ALL[(at + step) % Mode::ALL.len()]);
                return Event::None;
            }
        }
        Event::None
    }

    /// The Rear Touch page's own input, before the screen's: a drag on the
    /// picture, then a zone the pad holds; `None` leaves the frame to the
    /// screen.
    fn rear_input(
        &mut self,
        bindings: &mut Bindings,
        frame: &Frame,
        dir: Option<Dir>,
    ) -> Option<Event> {
        let [x0, y0, x1, y1] = PICTURE;
        if let Some(grab) = self.drag {
            if let Some(touch) = frame.touch {
                bindings.set_rear_zone(grab.zone, grab.apply(rear_zones::off(PICTURE, touch)));
                return Some(Event::None);
            }
            self.drag = None;
            return Some(if bindings.rear_zones()[grab.zone] == grab.start() {
                Event::None
            } else {
                Event::Changed(bindings.rear_zone_line(grab.zone))
            });
        }
        if let Some(mut edit) = self.edit {
            let start =
                frame.now.buttons & CTRL_START != 0 && frame.before.buttons & CTRL_START == 0;
            let zones = bindings.rear_zones().to_vec();
            if frame.pressed & CTRL_CROSS != 0 || start {
                self.edit = None;
                return Some(if zones[edit.zone] == edit.before {
                    Event::None
                } else {
                    Event::Changed(bindings.rear_zone_line(edit.zone))
                });
            }
            if frame.pressed & CTRL_CIRCLE != 0 {
                bindings.set_rear_zone(edit.zone, edit.before);
                self.edit = None;
                return Some(Event::None);
            }
            if frame.pressed & CTRL_SQUARE != 0 {
                edit.size = !edit.size;
            }
            if let Some(dir) = dir {
                let step = i32::from(rear_zones::STEP);
                let (dx, dy) = match dir {
                    Dir::Left => (-step, 0),
                    Dir::Right => (step, 0),
                    Dir::Up => (0, -step),
                    Dir::Down => (0, step),
                };
                let zone = zones[edit.zone];
                let zone = if edit.size {
                    zone.resized(dx, dy)
                } else {
                    zone.moved(dx, dy)
                };
                bindings.set_rear_zone(edit.zone, zone);
            }
            self.edit = Some(edit);
            return Some(Event::None);
        }
        let tap = frame.tap?;
        let reach = [EDGE_REACH / (x1 - x0), EDGE_REACH / (y1 - y0)];
        let near = tap[0] >= x0 - EDGE_REACH
            && tap[0] <= x1 + EDGE_REACH
            && tap[1] >= y0 - EDGE_REACH
            && tap[1] <= y1 + EDGE_REACH;
        if !near {
            return None;
        }
        let first = self.picked().unwrap_or(0);
        let grab = rear_zones::grab(
            bindings.rear_zones(),
            first,
            rear_zones::off(PICTURE, tap),
            reach,
        )?;
        self.focus = Item::Zone(grab.zone);
        self.drag = Some(grab);
        Some(Event::None)
    }

    fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.swap = None;
        self.rear = false;
        self.edit = None;
        self.drag = None;
        if matches!(
            self.focus,
            Item::Chord(_) | Item::Unassigned(_) | Item::Mode(_)
        ) {
            self.focus = Item::Mode(mode);
        }
    }

    /// The D-pad's press, or the left stick's push with its repeat.
    fn direction(&mut self, frame: &Frame) -> Option<Dir> {
        for (bit, dir) in [
            (CTRL_UP, Dir::Up),
            (CTRL_DOWN, Dir::Down),
            (CTRL_LEFT, Dir::Left),
            (CTRL_RIGHT, Dir::Right),
        ] {
            if frame.pressed & bit != 0 {
                return Some(dir);
            }
        }
        let [x, y] = frame.stick;
        let held = if x.abs().max(y.abs()) < STICK_MOVE {
            None
        } else if x.abs() > y.abs() {
            Some(if x > 0.0 { Dir::Right } else { Dir::Left })
        } else {
            Some(if y > 0.0 { Dir::Down } else { Dir::Up })
        };
        match (held, self.stick) {
            (None, _) => {
                self.stick = None;
                None
            }
            (Some(dir), Some((was, wait))) if dir == was => {
                let wait = wait - frame.dt;
                if wait <= 0.0 {
                    self.stick = Some((dir, STICK_REPEAT));
                    Some(dir)
                } else {
                    self.stick = Some((dir, wait));
                    None
                }
            }
            (Some(dir), _) => {
                self.stick = Some((dir, STICK_FIRST));
                Some(dir)
            }
        }
    }

    fn activate(&mut self, bindings: &mut Bindings, item: Item) -> Event {
        match item {
            Item::Mode(mode) => {
                self.set_mode(mode);
                Event::None
            }
            Item::Stick(page) => Event::OpenStick(page),
            Item::RearTouch => {
                self.rear = true;
                self.swap = None;
                self.focus = Item::Zone(0);
                Event::None
            }
            Item::RearSplit => {
                bindings.set_rear_split(bindings.rear_split().other());
                self.drag = None;
                Event::Changed(bindings.rear_split_line())
            }
            Item::Zone(zone) => {
                self.edit = Some(Edit {
                    zone,
                    size: false,
                    before: bindings.rear_zones()[zone],
                });
                Event::None
            }
            Item::Reset | Item::Help(HelpKey::Reset) => {
                self.question = Some(false);
                Event::None
            }
            Item::Help(HelpKey::Change) => self.activate(bindings, self.focus),
            Item::Help(HelpKey::Clear) => self.clear(bindings),
            Item::Help(HelpKey::Back) => Event::Back,
            Item::Spot(Spot::LeftStick) if self.mode != Mode::Menus => {
                Event::OpenStick(StickPage::Left)
            }
            Item::Spot(Spot::RightStick) => match self.mode.scheme() {
                Some(scheme) => {
                    let next = match bindings.right_stick(scheme) {
                        RightStick::Pedals => RightStick::Look,
                        RightStick::Look => RightStick::Pedals,
                    };
                    bindings.set_right_stick(scheme, next);
                    Event::Changed(format!("{} right_stick {}", self.mode.log(), next.log()))
                }
                None => Event::None,
            },
            Item::Spot(spot) => match spot
                .input()
                .and_then(|input| function_on(bindings, self.mode, Chord::plain(input)))
            {
                Some(target) => self.start(target),
                None => Event::None,
            },
            Item::Pad(input) => match function_on(bindings, self.mode, Chord::plain(input)) {
                Some(target) => self.start(target),
                None => Event::None,
            },
            Item::Chord(target) | Item::Unassigned(target) => self.start(target),
            Item::Answer(yes) => self.answer(bindings, yes),
            Item::Note => Event::None,
        }
    }

    fn start(&mut self, target: Target) -> Event {
        self.swap = None;
        self.capture = Some(Capture {
            target,
            first: None,
            left: CAPTURE_SECONDS,
        });
        Event::None
    }

    /// The selected function unbound; the menus' never are.
    fn clear(&mut self, bindings: &mut Bindings) -> Event {
        let Some(scheme) = self.mode.scheme() else {
            return Event::None;
        };
        let target = match self.focus {
            Item::Spot(Spot::RightStick) => {
                if bindings.right_stick(scheme) == RightStick::Look {
                    return Event::None;
                }
                bindings.set_right_stick(scheme, RightStick::Look);
                return Event::Changed(format!("{} right_stick look", self.mode.log()));
            }
            Item::Spot(spot) => spot
                .input()
                .and_then(|input| function_on(bindings, self.mode, Chord::plain(input))),
            Item::Pad(input) => function_on(bindings, self.mode, Chord::plain(input)),
            Item::Chord(target) => Some(target),
            _ => None,
        };
        match target {
            Some(target @ (Target::Drive(action) | Target::Drag(action))) => {
                bindings.clear(scheme, action);
                self.swap = None;
                Event::Changed(format!("{} none", target.log()))
            }
            _ => Event::None,
        }
    }

    fn answer(&mut self, bindings: &mut Bindings, yes: bool) -> Event {
        self.question = None;
        if !yes {
            return Event::None;
        }
        self.swap = None;
        if self.rear {
            bindings.reset_rear_zones();
            return Event::Changed("reset rear_zones".to_string());
        }
        match self.mode.scheme() {
            Some(scheme) => bindings.reset(scheme),
            None => bindings.reset_menus(),
        }
        Event::Changed(format!("reset {}", self.mode.log()))
    }

    /// A change's frame: the first button, then a second (a chord) or its
    /// release (the button alone); START or the time's end gives it up.
    fn step_capture(&mut self, bindings: &mut Bindings, frame: &Frame) -> Event {
        let Some(mut capture) = self.capture else {
            return Event::None;
        };
        let start = frame.now.buttons & CTRL_START != 0 && frame.before.buttons & CTRL_START == 0;
        let chord = match capture.first {
            None => {
                capture.first = frame.now.newly_down(frame.before);
                None
            }
            Some(held) if !frame.now.is_down(held) => Some(Chord::plain(held)),
            Some(held) => frame
                .now
                .newly_down(frame.before)
                .filter(|&input| input != held)
                .map(|input| Chord::shifted(held, input)),
        };
        if start {
            self.capture = None;
            return Event::Cancelled(format!("{} unchanged", capture.target.log()));
        }
        if let Some(chord) = chord {
            self.capture = None;
            let (line, other) = assign(bindings, capture.target, chord);
            self.swap = other.map(|other| (capture.target, other));
            return Event::Changed(line);
        }
        if capture.first.is_none() {
            capture.left -= frame.dt;
            // A frame's worth of rounding left is the end.
            if capture.left <= 1e-3 {
                self.capture = None;
                return Event::Cancelled(format!("{} unchanged", capture.target.log()));
            }
        }
        self.capture = Some(capture);
        Event::None
    }
}

/// `target` onto `chord`, the function there taking `target`'s old chord,
/// or none where that was none or a touch panel (`Bindings::bind`): the
/// runlog's line, as the binding pages wrote it, and the function moved.
fn assign(bindings: &mut Bindings, target: Target, chord: Chord) -> (String, Option<Target>) {
    let other = match target {
        Target::Drive(action) => bindings
            .bind(Scheme::Driving, action, chord)
            .map(Target::Drive),
        Target::Drag(action) => bindings.bind(Scheme::Drag, action, chord).map(Target::Drag),
        Target::Menu(action) => bindings.bind_menu(action, chord).map(Target::Menu),
    };
    let displaced = other.map(|other| {
        format!(
            " ({} takes {})",
            other.log(),
            chord_of(bindings, other).map_or_else(|| "none".to_string(), Chord::log)
        )
    });
    (
        format!(
            "{} {}{}",
            target.log(),
            chord.log(),
            displaced.unwrap_or_default()
        ),
        other,
    )
}

/// A function's chord in its own scheme, none while unbound.
fn chord_of(bindings: &Bindings, target: Target) -> Option<Chord> {
    match target {
        Target::Drive(action) => bindings.chord(Scheme::Driving, action),
        Target::Drag(action) => bindings.chord(Scheme::Drag, action),
        Target::Menu(action) => Some(bindings.menu_chord(action)),
    }
}

fn is_default(bindings: &Bindings, target: Target) -> bool {
    match target {
        Target::Drive(action) => bindings.is_default(Scheme::Driving, action),
        Target::Drag(action) => bindings.is_default(Scheme::Drag, action),
        Target::Menu(action) => bindings.menu_is_default(action),
    }
}

/// Where a row goes: down from a top, or up to a last baseline.
#[derive(Clone, Copy)]
enum Flow {
    Down(f32),
    Up(f32),
}

/// A row's entries packed into lines no wider than [`ROW_WIDTH`], each
/// line centred under the figure, an entry wider than a line wrapped on
/// lines of its own. Flowing down, the next row's top; flowing up, the
/// lowest the ink of a row above may reach.
fn flow(out: &mut Vec<Shown>, entries: Vec<Entry>, at: Flow, width: &dyn Fn(&str) -> f32) -> f32 {
    if entries.is_empty() {
        return match at {
            Flow::Down(top) => top,
            Flow::Up(baseline) => baseline + DESCENT,
        };
    }
    let entries: Vec<(Item, Option<String>, bool, Vec<String>)> = entries
        .into_iter()
        .map(|entry| {
            let text = entry.text.map(|text| starred(text, entry.tuned));
            let lines = wrap(text.as_deref().unwrap_or("-"), ROW_WIDTH, width);
            (entry.item, text, entry.tuned, lines)
        })
        .collect();
    let widths: Vec<f32> = entries
        .iter()
        .map(|entry| entry.3.iter().map(|line| width(line)).fold(0.0, f32::max))
        .collect();
    // The lines: runs of entries side by side.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut run: Vec<usize> = Vec::new();
    let mut run_width = 0.0;
    for (k, entry) in entries.iter().enumerate() {
        let alone = entry.3.len() > 1;
        if !run.is_empty() && (alone || run_width + ENTRY_GAP + widths[k] > ROW_WIDTH) {
            groups.push(std::mem::take(&mut run));
            run_width = 0.0;
        }
        run_width += if run.is_empty() { 0.0 } else { ENTRY_GAP } + widths[k];
        run.push(k);
        if alone {
            groups.push(std::mem::take(&mut run));
            run_width = 0.0;
        }
    }
    if !run.is_empty() {
        groups.push(run);
    }
    let lines_in =
        |group: &Vec<usize>| group.iter().map(|&k| entries[k].3.len()).max().unwrap_or(1);
    let total: usize = groups.iter().map(lines_in).sum();
    let mut baseline = match at {
        Flow::Down(top) => top + ASCENT,
        Flow::Up(last) => last - (total - 1) as f32 * LINE,
    };
    let first = baseline;
    let mut bottom = baseline;
    for group in &groups {
        let span =
            group.iter().map(|&k| widths[k]).sum::<f32>() + ENTRY_GAP * (group.len() - 1) as f32;
        let mut x = figure::centre_x() - span / 2.0;
        for &k in group {
            let (item, text, tuned, lines) = &entries[k];
            let placed: Vec<([f32; 2], String)> = lines
                .iter()
                .enumerate()
                .map(|(j, line)| ([x, baseline + j as f32 * LINE], line.clone()))
                .collect();
            let last = baseline + (lines.len() - 1) as f32 * LINE;
            let rect = [
                x - 5.0,
                baseline - ASCENT - 3.0,
                widths[k] + 10.0,
                last - baseline + ASCENT + DESCENT + 6.0,
            ];
            out.push(Shown {
                item: *item,
                text: text.clone(),
                lines: placed,
                rect,
                leader: Vec::new(),
                point: [x + widths[k] / 2.0, (baseline + last) / 2.0 - ASCENT / 2.0],
                focused: false,
                active: false,
                selectable: !matches!(item, Item::Note | Item::Help(_) | Item::Answer(_)),
                tuned: *tuned,
            });
            x += widths[k] + ENTRY_GAP;
        }
        let rows = lines_in(group) as f32;
        bottom = baseline + (rows - 1.0) * LINE + DESCENT;
        baseline += rows * LINE;
    }
    match at {
        Flow::Down(_) => bottom + 8.0,
        Flow::Up(_) => first - ASCENT - 8.0,
    }
}

/// `text` in lines no wider than `max`: broken at its spaces and after its
/// slashes ("Lancer course/" "Entrer atelier"), a word wider than a line
/// where it must.
pub fn wrap(text: &str, max: f32, width: &dyn Fn(&str) -> f32) -> Vec<String> {
    // The words, each with whether a space stood before it.
    let mut words: Vec<(bool, String)> = Vec::new();
    for (k, piece) in text.split(' ').filter(|p| !p.is_empty()).enumerate() {
        let mut first = true;
        let mut rest = piece;
        while let Some(at) = rest.find('/') {
            let (head, tail) = rest.split_at(at + 1);
            words.push((first && k > 0, head.to_string()));
            first = false;
            rest = tail;
        }
        if !rest.is_empty() {
            words.push((first && k > 0, rest.to_string()));
        }
    }
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for (space, word) in words {
        let joined = if line.is_empty() {
            word.clone()
        } else if space {
            format!("{line} {word}")
        } else {
            format!("{line}{word}")
        };
        if line.is_empty() || width(&joined) <= max {
            line = joined;
        } else {
            lines.push(std::mem::replace(&mut line, word));
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    // A word wider than a line, broken where it must.
    let mut out = Vec::new();
    for line in lines {
        let mut piece = String::new();
        for c in line.chars() {
            piece.push(c);
            if width(&piece) > max && piece.chars().count() > 1 {
                piece.pop();
                out.push(std::mem::take(&mut piece).trim_end().to_string());
                piece.push(c);
            }
        }
        out.push(piece);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// Blocks `heights` tall, in order, `gap` apart, each as near as may be to
/// its `ideal` middle (least squares: the pool-adjacent-violators fit), kept
/// between `top` and `bottom` where they fit; their tops.
fn stack(ideal: &[f32], heights: &[f32], gap: f32, top: f32, bottom: f32) -> Vec<f32> {
    // A block's top less the stack above it in its column: the fit must
    // not fall from one block to the next.
    let mut offsets = Vec::with_capacity(heights.len());
    let mut sum = 0.0;
    for &h in heights {
        offsets.push(sum);
        sum += h + gap;
    }
    let wanted: Vec<f32> = ideal
        .iter()
        .zip(heights)
        .zip(&offsets)
        .map(|((&middle, &h), &offset)| middle - h / 2.0 - offset)
        .collect();
    let mut pools: Vec<(f32, usize)> = Vec::new();
    for &value in &wanted {
        pools.push((value, 1));
        while pools.len() > 1 {
            let (b, nb) = pools[pools.len() - 1];
            let (a, na) = pools[pools.len() - 2];
            if a <= b {
                break;
            }
            pools.pop();
            let n = na + nb;
            *pools.last_mut().unwrap() = ((a * na as f32 + b * nb as f32) / n as f32, n);
        }
    }
    let used = sum - gap;
    let lowest = (bottom - used).max(top);
    pools
        .iter()
        .flat_map(|&(value, n)| std::iter::repeat_n(value.clamp(top, lowest), n))
        .zip(&offsets)
        .map(|(z, offset)| z + offset)
        .collect()
}

/// The touchable thing under a tap.
fn hit(shown: &[Shown], tap: [f32; 2]) -> Option<Item> {
    shown
        .iter()
        .filter(|shown| shown.item != Item::Note)
        .find(|shown| {
            let [x, y, w, h] = shown.rect;
            tap[0] >= x - 4.0 && tap[0] <= x + w + 4.0 && tap[1] >= y - 4.0 && tap[1] <= y + h + 4.0
        })
        .map(|shown| shown.item)
}

/// The selectable thing nearest `from` in `dir`: within 45 degrees of the
/// way, or straight across it (a wide entry of the row below), where there
/// is one, the nearest along it with a step aside counted twice and a half.
fn neighbour(shown: &[Shown], from: Item, dir: Dir) -> Option<Item> {
    let origin = shown.iter().find(|shown| shown.item == from)?.point;
    let ways: Vec<(f32, f32, bool, Item)> = shown
        .iter()
        .filter(|shown| shown.selectable && shown.item != from)
        .filter_map(|shown| {
            let [x, y] = shown.point;
            let [left, top, w, h] = shown.rect;
            // Aside: from the way to the entry's own span.
            let off = |at: f32, from: f32, to: f32| (from - at).max(at - to).max(0.0);
            let (along, aside, centre) = match dir {
                Dir::Up => (origin[1] - y, off(origin[0], left, left + w), x - origin[0]),
                Dir::Down => (y - origin[1], off(origin[0], left, left + w), x - origin[0]),
                Dir::Left => (origin[0] - x, off(origin[1], top, top + h), y - origin[1]),
                Dir::Right => (x - origin[0], off(origin[1], top, top + h), y - origin[1]),
            };
            let inside = aside == 0.0 || centre.abs() <= along;
            (along > 1.0).then_some((along, aside, inside, shown.item))
        })
        .collect();
    let cone = ways.iter().any(|&(_, _, inside, _)| inside);
    ways.into_iter()
        .filter(|&(_, _, inside, _)| !cone || inside)
        .map(|(along, aside, _, item)| (along + 2.5 * aside, item))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, item)| item)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pad_bindings::Controller;

    fn measure(text: &str, scale: f32) -> f32 {
        text.chars().count() as f32 * 9.0 * scale
    }

    /// The keys' English as `English.bin` holds them
    /// (`the_names_are_the_original_s` checks).
    const ENGLISH: [(u32, &str); 17] = [
        (0x619B_23B0, "Accelerate"),
        (0x6AB8_0AFA, "Brake / Reverse"),
        (0xDC1C_D97D, "Shift Up"),
        (0x56AF_E190, "Shift Down"),
        (0xB70F_F4A4, "Handbrake"),
        (0x5E5C_5F2E, "Nitrous"),
        (0xD38D_F194, "Change Camera"),
        (0x1312_1940, "Look Back"),
        (0x4A13_41B3, "Enter Race / Shop"),
        (0x6026_C91F, "World Map"),
        (0x6EF0_9D0D, "Display SMS"),
        (0x70A3_0056, "Career Statistics"),
        (0x1CED_C132, "Reset Car"),
        (0xA081_F0CC, "Hydraulics Pressure"),
        (0x6473_0AAC, "Hydraulics Bounce"),
        (STEER, "Steer"),
        (PAUSE, "Pause"),
    ];

    struct Rig {
        screen: Screen,
        bindings: Bindings,
        strings: Strings,
        before: PadState,
    }

    impl Rig {
        fn new() -> Self {
            Self {
                screen: Screen::default(),
                bindings: Bindings::default(),
                strings: Strings::from_pairs(&ENGLISH),
                before: PadState::default(),
            }
        }

        fn shown(&self) -> Vec<Shown> {
            let words = Words {
                strings: &self.strings,
            };
            self.screen.shown(&self.bindings, &words, &measure)
        }

        fn text(&self, item: Item) -> Option<String> {
            self.shown()
                .into_iter()
                .find(|shown| shown.item == item)
                .and_then(|shown| shown.text)
        }

        fn spot(&self, spot: Spot) -> Option<String> {
            self.text(Item::Spot(spot))
        }

        /// A frame with `inputs` held, the menus' presses from the pad.
        fn frame(&mut self, inputs: &[Input], start: bool, dt: f32) -> Event {
            let mut now = PadState::default();
            for &input in inputs {
                match input {
                    Input::RearZone1 => now.rear[0] = true,
                    Input::RearZone2 => now.rear[1] = true,
                    Input::FrontTouch => now.front_touch = true,
                    other => now.buttons |= other.mask().unwrap(),
                }
            }
            if start {
                now.buttons |= CTRL_START;
            }
            let pressed = self
                .bindings
                .pressed_menu(&now, &self.before, &Default::default());
            self.step(now, pressed, None, dt)
        }

        fn step(&mut self, now: PadState, pressed: u32, tap: Option<[f32; 2]>, dt: f32) -> Event {
            let shown = self.shown();
            let before = self.before;
            let frame = Frame {
                pressed,
                now: &now,
                before: &before,
                stick: [0.0; 2],
                tap,
                touch: tap,
                rear: &[],
                dt,
            };
            let event = self.screen.update(&mut self.bindings, &frame, &shown);
            self.before = now;
            event
        }

        /// A frame of the front touch: `tap` its press, `touch` where it
        /// is held, `rear` the rear's fingers.
        fn touch(
            &mut self,
            tap: Option<[f32; 2]>,
            touch: Option<[f32; 2]>,
            rear: &[[f32; 2]],
        ) -> Event {
            let shown = self.shown();
            let now = PadState::default();
            let frame = Frame {
                pressed: 0,
                now: &now,
                before: &now,
                stick: [0.0; 2],
                tap,
                touch,
                rear,
                dt: 0.1,
            };
            let event = self.screen.update(&mut self.bindings, &frame, &shown);
            self.before = now;
            event
        }

        /// A press and its release.
        fn press(&mut self, input: Input) -> Event {
            let event = self.frame(&[input], false, 0.1);
            let release = self.frame(&[], false, 0.1);
            if release != Event::None {
                return release;
            }
            event
        }

        fn tap(&mut self, item: Item) -> Event {
            let shown = self.shown();
            let rect = shown.iter().find(|shown| shown.item == item).unwrap().rect;
            let at = [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0];
            let event = self.step(PadState::default(), 0, Some(at), 0.1);
            self.before = PadState::default();
            event
        }
    }

    /// The PS2 layout on the figure, each mode's callouts as the
    /// request names them.
    #[test]
    fn the_default_layout_per_mode() {
        let mut rig = Rig::new();
        for (spot, name) in [
            (Spot::Cross, "Accelerate"),
            (Spot::Square, "Brake / Reverse"),
            (Spot::Triangle, "Change Camera"),
            (Spot::Circle, "Look Back"),
            (Spot::R, "Handbrake"),
            (Spot::L, "Nitrous"),
            (Spot::Up, "Enter Race / Shop"),
            (Spot::Down, "Career Statistics"),
            (Spot::Right, "Display SMS"),
            (Spot::Left, "World Map"),
            (Spot::Select, "Reset Car"),
            (Spot::Start, "Pause"),
            (Spot::LeftStick, "Steer"),
            (Spot::RightStick, "Accelerate / Brake"),
        ] {
            assert_eq!(rig.spot(spot).as_deref(), Some(name), "{spot:?}");
        }
        // The front touch left a touch screen (2026-12-13), the rear's
        // zones unbound (2026-12-17).
        for spot in [Spot::FrontTouch, Spot::RearZone1, Spot::RearZone2] {
            assert_eq!(rig.spot(spot), None, "{spot:?}");
        }
        rig.tap(Item::Mode(Mode::Drag));
        assert_eq!(rig.screen.mode(), Mode::Drag);
        for (spot, name) in [
            (Spot::Cross, Some("Accelerate")),
            (Spot::Square, Some("Brake / Reverse")),
            (Spot::R, Some("Shift Up")),
            (Spot::L, Some("Shift Down")),
            (Spot::Circle, Some("Nitrous")),
            (Spot::RearZone1, None),
            (Spot::RearZone2, None),
            (Spot::FrontTouch, None),
            (Spot::LeftStick, Some("Steer")),
        ] {
            assert_eq!(rig.spot(spot).as_deref(), name, "{spot:?}");
        }
        let unassigned: Vec<String> = rig
            .shown()
            .into_iter()
            .filter(|shown| matches!(shown.item, Item::Unassigned(_)))
            .filter_map(|shown| shown.text)
            .collect();
        assert_eq!(
            unassigned,
            [
                "Handbrake",
                "Look Back",
                "Hydraulics Pressure",
                "Hydraulics Bounce",
                "Headlights"
            ]
        );
        rig.frame(&[Input::R], false, 0.1);
        rig.frame(&[], false, 0.1);
        assert_eq!(rig.screen.mode(), Mode::Menus);
        for (spot, name) in [
            (Spot::Cross, Some("Accept")),
            (Spot::Circle, Some("Back")),
            (Spot::Square, Some("Option")),
            (Spot::L, Some("Previous")),
            (Spot::R, Some("Next")),
            (Spot::Up, Some("Up")),
            (Spot::LeftStick, None),
            (Spot::Start, None),
        ] {
            assert_eq!(rig.spot(spot).as_deref(), name, "{spot:?}");
        }
        // No Unassigned row and no Clear in the menus.
        assert!(!rig
            .shown()
            .iter()
            .any(|shown| matches!(shown.item, Item::Unassigned(_) | Item::Help(HelpKey::Clear))));
    }

    /// The chords on their own row, their two buttons named.
    #[test]
    #[cfg(not(feature = "public"))] // the development build's pages or bindings
    fn the_chords_show_in_their_row() {
        let mut rig = Rig::new();
        let chords = |rig: &Rig| -> Vec<String> {
            rig.shown()
                .into_iter()
                .filter(|shown| matches!(shown.item, Item::Chord(_)))
                .filter_map(|shown| shown.text)
                .collect()
        };
        assert_eq!(
            chords(&rig),
            [
                "SELECT+SQUARE: Test mark",
                "SELECT+TRIANGLE: Overlay",
                "SELECT+CIRCLE: Developer view"
            ]
        );
        rig.bindings.bind(
            Scheme::Driving,
            Action::Headlights,
            Chord::shifted(Input::Select, Input::Up),
        );
        assert!(chords(&rig).contains(&"SELECT+UP: Headlights *".to_string()));
        // Selected, a chord is changed as a callout is.
        rig.tap(Item::Chord(Target::Drive(Action::Mark)));
        assert!(rig.screen.capturing());
        rig.frame(&[Input::Select], false, 0.1);
        let event = rig.frame(&[Input::Select, Input::Down], false, 0.1);
        assert_eq!(
            rig.bindings.chord(Scheme::Driving, Action::Mark),
            Some(Chord::shifted(Input::Select, Input::Down))
        );
        assert_eq!(event, Event::Changed("mark select+down".to_string()));
    }

    /// CROSS on a callout waits five seconds for a button: none, nothing
    /// changes; the time stops while a first button is held; START gives
    /// it up; a button pressed takes the function, the two swapped.
    #[test]
    fn a_change_waits_five_seconds_then_gives_up() {
        let mut rig = Rig::new();
        assert_eq!(rig.screen.focus(), Item::Spot(Spot::Cross));
        assert_eq!(rig.press(Input::Cross), Event::None);
        assert!(rig.screen.capturing());
        assert!(rig
            .shown()
            .iter()
            .any(|shown| shown.text.as_deref() == Some("Accelerate: press a button  5")));
        for _ in 0..48 {
            assert_eq!(rig.frame(&[], false, 0.1), Event::None);
        }
        assert!(rig.screen.capture_left().unwrap() < 0.05);
        assert_eq!(
            rig.frame(&[], false, 0.1),
            Event::Cancelled("throttle unchanged".to_string())
        );
        assert!(!rig.screen.capturing());
        assert!(rig.bindings.lines().is_empty());
        // START gives up at once.
        rig.press(Input::Cross);
        assert_eq!(
            rig.frame(&[], true, 0.1),
            Event::Cancelled("throttle unchanged".to_string())
        );
        rig.frame(&[], false, 0.1);
        // A first button held stops the time; its release is the button.
        rig.press(Input::Cross);
        rig.frame(&[Input::Square], false, 0.1);
        for _ in 0..80 {
            assert_eq!(rig.frame(&[Input::Square], false, 0.1), Event::None);
        }
        assert_eq!(
            rig.frame(&[], false, 0.1),
            Event::Changed("throttle square (brake takes cross)".to_string())
        );
        assert_eq!(rig.spot(Spot::Square).as_deref(), Some("Accelerate *"));
        assert_eq!(rig.spot(Spot::Cross).as_deref(), Some("Brake / Reverse *"));
        // The swap shown: both functions marked and named with their buttons.
        assert!(rig.shown().iter().any(|shown| shown.item == Item::Note
            && shown.text.as_deref() == Some("Accelerate: SQUARE   Brake / Reverse: CROSS")));
        let active: Vec<Item> = rig
            .shown()
            .into_iter()
            .filter(|shown| shown.active && matches!(shown.item, Item::Spot(_)))
            .map(|shown| shown.item)
            .collect();
        assert_eq!(active.len(), 2);
        assert!(active.contains(&Item::Spot(Spot::Cross)));
        assert!(active.contains(&Item::Spot(Spot::Square)));
    }

    /// Runs 0326 to 0333: a function displaced from a button its changed
    /// one held on a touch panel goes to the Unassigned row, named in the
    /// note, never onto the panel.
    #[test]
    fn a_swap_off_a_touch_panel_leaves_the_other_unassigned() {
        let mut rig = Rig::new();
        rig.bindings.bind(
            Scheme::Driving,
            Action::ShiftUp,
            Chord::plain(Input::RearZone2),
        );
        assert_eq!(rig.spot(Spot::RearZone2).as_deref(), Some("Shift Up *"));
        rig.tap(Item::Spot(Spot::RearZone2));
        assert!(rig.screen.capturing());
        rig.frame(&[Input::L], false, 0.1);
        assert_eq!(
            rig.frame(&[], false, 0.1),
            Event::Changed("shift_up l (nitrous takes none)".to_string())
        );
        assert_eq!(rig.spot(Spot::L).as_deref(), Some("Shift Up *"));
        assert_eq!(rig.spot(Spot::RearZone2), None);
        let item = Item::Unassigned(Target::Drive(Action::Nitrous));
        assert_eq!(rig.text(item).as_deref(), Some("Nitrous"));
        assert!(rig
            .shown()
            .iter()
            .any(|shown| shown.text.as_deref() == Some("Shift Up: L   Nitrous: Unassigned")));
        // The next change takes the note away.
        rig.tap(item);
        assert!(!rig.shown().iter().any(|shown| shown.item == Item::Note
            && shown.text.as_deref() == Some("Shift Up: L   Nitrous: Unassigned")));
    }

    /// SQUARE clears the selected function into the Unassigned row, which
    /// binds it again; the menus' are never cleared.
    #[test]
    fn clear_unbinds_and_the_row_binds_again() {
        let mut rig = Rig::new();
        rig.tap(Item::Spot(Spot::L));
        // The tap started a change; give it up, then clear.
        rig.frame(&[], true, 0.1);
        rig.frame(&[], false, 0.1);
        assert_eq!(rig.screen.focus(), Item::Spot(Spot::L));
        assert_eq!(
            rig.press(Input::Square),
            Event::Changed("nitrous none".to_string())
        );
        assert_eq!(rig.spot(Spot::L), None);
        let item = Item::Unassigned(Target::Drive(Action::Nitrous));
        assert_eq!(rig.text(item).as_deref(), Some("Nitrous"));
        rig.tap(item);
        assert!(rig.screen.capturing());
        rig.frame(&[Input::L], false, 0.1);
        assert_eq!(
            rig.frame(&[], false, 0.1),
            Event::Changed("nitrous l".to_string())
        );
        assert_eq!(rig.spot(Spot::L).as_deref(), Some("Nitrous"));
        assert!(rig.bindings.lines().is_empty());
        // The right stick: cleared to the look round.
        rig.tap(Item::Spot(Spot::RightStick));
        assert_eq!(rig.spot(Spot::RightStick).as_deref(), Some("Look Around *"));
        rig.tap(Item::Spot(Spot::RightStick));
        assert_eq!(
            rig.press(Input::Square),
            Event::Changed("driving right_stick look".to_string())
        );
        // The menus': refused.
        rig.tap(Item::Mode(Mode::Menus));
        rig.screen.focus = Item::Spot(Spot::Cross);
        assert_eq!(rig.press(Input::Square), Event::None);
        assert_eq!(rig.spot(Spot::Cross).as_deref(), Some("Accept"));
    }

    /// Reset to Default asks first and puts back the shown mode only.
    #[test]
    fn reset_asks_and_resets_one_mode() {
        let mut rig = Rig::new();
        rig.bindings.clear(Scheme::Driving, Action::Nitrous);
        rig.bindings.clear(Scheme::Drag, Action::Nitrous);
        rig.bindings
            .bind_menu(MenuAction::Next, Chord::plain(Input::Select));
        assert_eq!(rig.press(Input::Triangle), Event::None);
        assert!(rig
            .shown()
            .iter()
            .any(|shown| shown.text.as_deref() == Some("Driving: Reset to Default?")));
        // No, selected first.
        assert_eq!(rig.press(Input::Cross), Event::None);
        assert_eq!(rig.bindings.chord(Scheme::Driving, Action::Nitrous), None);
        // The bar's entry, then Yes.
        rig.tap(Item::Reset);
        rig.press(Input::Left);
        assert_eq!(
            rig.press(Input::Cross),
            Event::Changed("reset driving".to_string())
        );
        assert!(rig.bindings.is_default(Scheme::Driving, Action::Nitrous));
        assert_eq!(rig.bindings.chord(Scheme::Drag, Action::Nitrous), None);
        assert!(!rig.bindings.menu_is_default(MenuAction::Next));
        // The menus' on their own, the question answered by touch.
        rig.tap(Item::Mode(Mode::Menus));
        rig.tap(Item::Reset);
        assert_eq!(
            rig.tap(Item::Answer(true)),
            Event::Changed("reset menus".to_string())
        );
        assert!(rig.bindings.menu_is_default(MenuAction::Next));
        assert_eq!(rig.bindings.chord(Scheme::Drag, Action::Nitrous), None);
    }

    /// The D-pad moves by where things sit: up and down a column, across
    /// the figure, into the bar and the rows.
    #[test]
    #[cfg(not(feature = "public"))] // the development build's pages or bindings
    fn the_selection_moves_by_place() {
        let mut rig = Rig::new();
        rig.press(Input::Up);
        assert_eq!(rig.screen.focus(), Item::Spot(Spot::Circle));
        rig.press(Input::Down);
        rig.press(Input::Down);
        rig.press(Input::Down);
        assert_eq!(rig.screen.focus(), Item::Spot(Spot::RightStick));
        rig.screen.focus = Item::Spot(Spot::Cross);
        rig.press(Input::Left);
        assert_eq!(rig.screen.focus(), Item::Spot(Spot::FrontTouch));
        rig.press(Input::Left);
        assert!(
            figure::LEFT_COLUMN
                .iter()
                .any(|&spot| rig.screen.focus() == Item::Spot(spot)),
            "{:?}",
            rig.screen.focus()
        );
        rig.press(Input::Left);
        assert!(matches!(rig.screen.focus(), Item::Mode(_) | Item::Stick(_)));
        rig.screen.focus = Item::Spot(Spot::Select);
        rig.press(Input::Down);
        assert!(
            matches!(rig.screen.focus(), Item::Chord(_)),
            "{:?} {:?}",
            rig.screen.focus(),
            rig.shown()
                .iter()
                .map(|s| (s.item, s.point, s.rect))
                .collect::<Vec<_>>()
        );
        rig.press(Input::Down);
        assert!(matches!(rig.screen.focus(), Item::Unassigned(_)));
        // The left stick, with its repeat.
        rig.screen.focus = Item::Spot(Spot::Cross);
        let shown = rig.shown();
        let now = PadState::default();
        let mut frame = Frame {
            pressed: 0,
            now: &now,
            before: &now,
            stick: [0.0, -1.0],
            tap: None,
            touch: None,
            rear: &[],
            dt: 0.05,
        };
        rig.screen.update(&mut rig.bindings, &frame, &shown);
        assert_eq!(rig.screen.focus(), Item::Spot(Spot::Circle));
        let shown = rig.shown();
        rig.screen.update(&mut rig.bindings, &frame, &shown);
        assert_eq!(rig.screen.focus(), Item::Spot(Spot::Circle));
        frame.dt = 0.4;
        let shown = rig.shown();
        rig.screen.update(&mut rig.bindings, &frame, &shown);
        assert_eq!(rig.screen.focus(), Item::Spot(Spot::Triangle));
    }

    /// Every bar entry, callout and help button is touchable.
    #[test]
    fn everything_shown_is_touchable() {
        let mut rig = Rig::new();
        assert_eq!(
            rig.tap(Item::Stick(StickPage::Right)),
            Event::OpenStick(StickPage::Right)
        );
        assert_eq!(
            rig.tap(Item::Spot(Spot::LeftStick)),
            Event::OpenStick(StickPage::Left)
        );
        assert_eq!(rig.tap(Item::Help(HelpKey::Back)), Event::Back);
        rig.tap(Item::Spot(Spot::Triangle));
        assert!(rig.screen.capturing());
        rig.frame(&[], true, 0.1);
        rig.frame(&[], false, 0.1);
        rig.tap(Item::Help(HelpKey::Reset));
        assert!(rig
            .shown()
            .iter()
            .any(|shown| shown.item == Item::Answer(true)));
        let shown = rig.shown();
        for shown in shown.iter().filter(|shown| shown.selectable) {
            let [x, y, w, h] = shown.rect;
            assert!(
                x >= 0.0 && y >= 0.0 && x + w <= 960.0 && y + h <= 544.0,
                "{shown:?}"
            );
        }
    }

    /// An external controller's own buttons in their row: the touch
    /// panels' shifts on L2 and R2, L3 and R3 free.
    #[test]
    fn an_external_controllers_buttons_show_in_their_row() {
        let mut rig = Rig::new();
        assert!(!rig
            .shown()
            .iter()
            .any(|shown| matches!(shown.item, Item::Pad(_))));
        rig.bindings.set_controller(Some(Controller::Ds4));
        assert_eq!(
            rig.text(Item::Pad(Input::L2)).as_deref(),
            Some("L2: Shift Down")
        );
        assert_eq!(
            rig.text(Item::Pad(Input::R2)).as_deref(),
            Some("R2: Shift Up")
        );
        assert_eq!(rig.text(Item::Pad(Input::L3)).as_deref(), Some("L3: -"));
        assert_eq!(rig.spot(Spot::RearZone2), None);
        assert_eq!(rig.spot(Spot::R).as_deref(), Some("Handbrake"));
        rig.tap(Item::Pad(Input::R2));
        assert!(rig.screen.capturing());
        rig.frame(&[Input::R3], false, 0.1);
        assert_eq!(
            rig.frame(&[], false, 0.1),
            Event::Changed("shift_up r3".to_string())
        );
        assert_eq!(
            rig.text(Item::Pad(Input::R3)).as_deref(),
            Some("R3: Shift Up *")
        );
    }

    /// The device's font as the host measures it.
    fn model(text: &str, scale: f32) -> f32 {
        crate::text_wrap::model_width(text, scale)
    }

    fn ink(line: &([f32; 2], String)) -> [f32; 4] {
        let ([x, y], text) = line;
        [*x, y - ASCENT, x + model(text, SCALE), y + DESCENT]
    }

    fn overlap(a: [f32; 4], b: [f32; 4]) -> bool {
        a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
    }

    fn grown(b: [f32; 4], by: f32) -> [f32; 4] {
        [b[0] - by, b[1] - by, b[2] + by, b[3] + by]
    }

    /// Whether a segment meets a box.
    fn meets(s: [[f32; 2]; 2], b: [f32; 4]) -> bool {
        let inside = |p: [f32; 2]| p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3];
        if inside(s[0]) || inside(s[1]) {
            return true;
        }
        let corners = [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]];
        (0..4).any(|k| figure::segments_cross(s, [corners[k], corners[(k + 1) % 4]]))
    }

    /// Every way the screen is shown, in `strings`' words: each mode at
    /// rest, a change waiting (alone and with a first button held), the
    /// reset question, a swap's note, an external controller's row, half
    /// the functions cleared, and the longest names on the face buttons
    /// and the D-pad.
    fn pages(strings: &Strings) -> Vec<(String, Vec<Shown>)> {
        let words = Words { strings };
        let mut out = Vec::new();
        for mode in Mode::ALL {
            let scheme = mode.scheme().unwrap_or(Scheme::Driving);
            let mut states: Vec<(&str, Screen, Bindings)> = Vec::new();
            let screen = Screen {
                mode,
                ..Screen::default()
            };
            states.push(("rest", screen.clone(), Bindings::default()));
            for first in [None, Some(Input::Select)] {
                let mut waiting = screen.clone();
                waiting.capture = Some(Capture {
                    target: Target::Drive(Action::Engage),
                    first,
                    left: 4.0,
                });
                states.push(("change", waiting, Bindings::default()));
            }
            let mut asking = screen.clone();
            asking.question = Some(true);
            states.push(("question", asking, Bindings::default()));
            let mut swapped = screen.clone();
            swapped.swap = Some((
                Target::Drive(Action::CareerStats),
                Target::Drive(Action::BackReverse),
            ));
            states.push(("swap", swapped, Bindings::default()));
            let mut pad = Bindings::default();
            pad.set_controller(Some(crate::pad_bindings::Controller::Ds4));
            states.push(("controller", screen.clone(), pad));
            let mut cleared = Bindings::default();
            for action in Action::ALL.into_iter().step_by(2) {
                cleared.clear(scheme, action);
            }
            states.push(("cleared", screen.clone(), cleared));
            let mut long = Bindings::default();
            for (action, input) in [
                (Action::Engage, Input::Square),
                (Action::HydraulicPressure, Input::Triangle),
                (Action::HydraulicBounce, Input::Cross),
                (Action::CareerStats, Input::Circle),
                (Action::BackReverse, Input::R),
                (Action::ResetCar, Input::Up),
                (Action::Camera, Input::Right),
                (Action::WorldMap, Input::Left),
                (Action::ShiftUp, Input::Down),
                (Action::ShiftDown, Input::L),
            ] {
                long.bind(scheme, action, Chord::plain(input));
            }
            states.push(("long", screen.clone(), long));
            let mut moved = Bindings::default();
            moved.set_rear_zone(0, Zone::new(0, 0, 300, 500));
            moved.set_rear_zone(1, Zone::new(700, 500, 1000, 1000));
            states.push(("zones", screen.clone(), moved));
            let rear = Screen {
                rear: true,
                focus: Item::Zone(1),
                ..screen.clone()
            };
            states.push(("rear", rear.clone(), long.clone()));
            for size in [false, true] {
                let mut editing = rear.clone();
                editing.edit = Some(Edit {
                    zone: 1,
                    size,
                    before: rear_zones::DEFAULT[1],
                });
                states.push(("rear edit", editing, Bindings::default()));
            }
            let mut rear_question = rear.clone();
            rear_question.question = Some(false);
            states.push(("rear question", rear_question, Bindings::default()));
            for (name, screen, bindings) in states {
                out.push((
                    format!("{mode:?} {name}"),
                    screen.shown(&bindings, &words, &model),
                ));
            }
        }
        out
    }

    /// One page as drawn: every word on the screen and at the font's own
    /// size, no two words over each other, no leader crossing another or
    /// another callout's words or passing over a control but its own, and
    /// no words on the figure's lines.
    fn check(name: &str, shown: &[Shown]) {
        let screen = [0.0, 0.0, figure::SCREEN[0], figure::SCREEN[1]];
        let figure = figure::figure();
        let rear_page = shown.iter().any(|item| matches!(item.item, Item::Zone(_)));
        let boxes: Vec<(usize, [f32; 4], &str)> = shown
            .iter()
            .enumerate()
            .flat_map(|(k, item)| {
                item.lines
                    .iter()
                    .map(move |line| (k, ink(line), line.1.as_str()))
            })
            .collect();
        for &(_, b, text) in &boxes {
            assert!(
                b[0] >= 0.0 && b[1] >= 0.0 && b[2] <= screen[2] && b[3] <= screen[3],
                "{name}: {text:?} {b:?} off the screen"
            );
        }
        for (i, &(k, a, text)) in boxes.iter().enumerate() {
            for &(m, b, other) in &boxes[i + 1..] {
                if k != m {
                    assert!(!overlap(a, b), "{name}: {text:?} over {other:?}");
                }
            }
            // Clear of the figure's lines by half their width and a pixel;
            // on the Rear Touch page, which draws no figure, of its picture.
            let clear = figure::FRONT_LINE / 2.0 + 1.0;
            if rear_page {
                assert!(
                    !overlap(grown(a, clear), PICTURE),
                    "{name}: {text:?} on the picture"
                );
                continue;
            }
            for line in figure.front.iter().chain(&figure.rear) {
                for s in figure::segments(line) {
                    assert!(!meets(s, grown(a, clear)), "{name}: {text:?} on the figure");
                }
            }
        }
        let leaders: Vec<(usize, &Shown)> = shown
            .iter()
            .enumerate()
            .filter(|(_, item)| !item.leader.is_empty())
            .collect();
        for (i, &(k, item)) in leaders.iter().enumerate() {
            let Item::Spot(spot) = item.item else {
                panic!("{name}: a leader on {:?}", item.item);
            };
            for &(_, other) in &leaders[i + 1..] {
                for a in figure::segments(&item.leader) {
                    for b in figure::segments(&other.leader) {
                        assert!(
                            !figure::segments_cross(a, b),
                            "{name}: {:?}'s leader crosses {:?}'s",
                            item.item,
                            other.item
                        );
                    }
                }
            }
            for &(m, b, text) in &boxes {
                if m != k {
                    for s in figure::segments(&item.leader) {
                        assert!(!meets(s, b), "{name}: {spot:?}'s leader over {text:?}");
                    }
                }
            }
            for (owners, shape) in &figure.shapes {
                if owners.contains(&spot) {
                    continue;
                }
                for s in figure::segments(&item.leader) {
                    for b in figure::segments(shape) {
                        assert!(
                            figure::segment_distance(s, b) >= 3.0,
                            "{name}: {spot:?}'s leader over {owners:?}"
                        );
                    }
                }
            }
        }
    }

    /// The Author's mark after v87 (run 0362): every mode's page in every
    /// language the port offers, in every state, reads at the font's own
    /// size with no leader crossing another and no callouts over each
    /// other.
    #[test]
    fn every_page_reads_in_every_language() {
        use crate::language::{Strings, OFFERED};
        let mut read = 0;
        for language in OFFERED {
            let Ok(bytes) = std::fs::read(format!("../nfsu2/{}", language.file())) else {
                continue;
            };
            let strings = Strings::parse_wide(&bytes);
            for (name, shown) in pages(&strings) {
                check(&format!("{language:?} {name}"), &shown);
            }
            read += 1;
        }
        // The English names as the tests know them, whatever the install.
        let english = Strings::from_pairs(&ENGLISH);
        for (name, shown) in pages(&english) {
            check(&name, &shown);
        }
        assert!(SCALE >= 1.0);
        if std::path::Path::new("../nfsu2/LANGUAGES").is_dir() {
            assert_eq!(read, OFFERED.len());
        }
    }

    /// The pages as SVG for a look, into `$CONTROLS_SVG` (a folder):
    /// `cargo test --release --bin pcdrive -- --ignored controls_svg`.
    #[test]
    #[ignore]
    fn controls_svg() {
        use crate::language::{Strings, OFFERED};
        use std::fmt::Write;
        let Ok(folder) = std::env::var("CONTROLS_SVG") else {
            return;
        };
        let mut sets = vec![("Test".to_string(), Strings::from_pairs(&ENGLISH))];
        for language in OFFERED {
            if let Ok(bytes) = std::fs::read(format!("../nfsu2/{}", language.file())) {
                sets.push((format!("{language:?}"), Strings::parse_wide(&bytes)));
            }
        }
        let figure = figure::figure();
        for (language, strings) in &sets {
            for (name, shown) in pages(strings) {
                let mut svg = String::new();
                let _ = write!(
                    svg,
                    "<svg xmlns='http://www.w3.org/2000/svg' width='960' height='544'>                     <rect width='960' height='544' fill='#12161b'/>                     <rect width='176' height='544' fill='#1c2229'/>"
                );
                let poly = |svg: &mut String, points: &[[f32; 2]], colour: &str, w: f32| {
                    let text: Vec<String> = points
                        .iter()
                        .map(|p| format!("{},{}", p[0], p[1]))
                        .collect();
                    let _ = write!(
                        svg,
                        "<polyline points='{}' fill='none' stroke='{colour}' stroke-width='{w}'/>",
                        text.join(" ")
                    );
                };
                for line in &figure.rear {
                    poly(&mut svg, line, "#b4bbc4", figure::REAR_LINE);
                }
                for line in &figure.front {
                    poly(&mut svg, line, "#e2e6eb", figure::FRONT_LINE);
                }
                for item in &shown {
                    if !item.leader.is_empty() {
                        poly(&mut svg, &item.leader, "#96a0ac", figure::LEADER_LINE);
                    }
                    for line in &item.lines {
                        let b = ink(line);
                        let _ = write!(
                            svg,
                            "<rect x='{}' y='{}' width='{}' height='{}' fill='none' stroke='#553' stroke-width='1'/>                             <text x='{}' y='{}' font-family='Arial' font-size='21' fill='#e2e6eb'>{}</text>",
                            b[0],
                            b[1],
                            b[2] - b[0],
                            b[3] - b[1],
                            line.0[0],
                            line.0[1],
                            line.1.replace('&', "&amp;").replace('<', "&lt;")
                        );
                    }
                }
                svg.push_str("</svg>");
                let file = format!("{folder}/{language}-{}.svg", name.replace(' ', "-"));
                std::fs::write(file, svg).unwrap();
            }
        }
    }

    /// A label wraps at its spaces and after its slashes, a word wider than
    /// its line where it must; the columns stack in order between their
    /// bounds.
    #[test]
    fn labels_wrap_and_columns_stack() {
        let width = |text: &str| text.chars().count() as f32 * 10.0;
        assert_eq!(
            wrap("Lancer course/Entrer atelier", 150.0, &width),
            ["Lancer course/", "Entrer atelier"]
        );
        assert_eq!(
            wrap("Brake / Reverse", 100.0, &width),
            ["Brake /", "Reverse"]
        );
        assert_eq!(wrap("abcdefghij", 50.0, &width), ["abcde", "fghij"]);
        assert_eq!(wrap("Steer", 100.0, &width), ["Steer"]);
        let tops = stack(&[100.0, 101.0, 102.0], &[20.0, 20.0, 20.0], 5.0, 0.0, 500.0);
        assert_eq!(tops, [66.0, 91.0, 116.0]);
        let tops = stack(&[0.0, 300.0], &[20.0, 20.0], 5.0, 50.0, 200.0);
        assert_eq!(tops, [50.0, 180.0]);
    }

    /// The Rear Touch page (the Author's requests of 2026-12-13 and
    /// 2026-12-17): a drag moves a zone or an edge, the pad moves and sizes
    /// the one taken, CIRCLE puts it back, Reset puts the defaults back;
    /// the rear's fingers press a zone only inside it, the figure's
    /// callouts follow the zones' shapes, and the split takes four zones,
    /// each split keeping its own shapes; no zone is bound by default.
    #[test]
    fn the_rear_touch_page_shapes_the_zones() {
        let mut rig = Rig::new();
        rig.tap(Item::RearTouch);
        assert!(rig.screen.rear_page());
        assert_eq!(rig.screen.focus(), Item::Zone(0));
        assert_eq!(rig.text(Item::Zone(0)).as_deref(), Some("Rear zone 1: -"));
        assert_eq!(rig.text(Item::Zone(1)).as_deref(), Some("Rear zone 2: -"));
        assert_eq!(rig.text(Item::RearSplit).as_deref(), Some("Split: 2 zones"));
        assert_eq!(rig.text(Item::Zone(2)), None);
        assert!(!rig
            .shown()
            .iter()
            .any(|shown| matches!(shown.item, Item::Spot(_))));
        // The pad: CROSS takes zone 1, RIGHT moves it, SQUARE then UP
        // makes it shorter, CIRCLE puts it back.
        rig.press(Input::Cross);
        assert!(rig.screen.holding());
        rig.press(Input::Right);
        assert_eq!(rig.bindings.rear_zones()[0], Zone::new(175, 0, 525, 1000));
        rig.press(Input::Square);
        rig.press(Input::Up);
        assert_eq!(rig.bindings.rear_zones()[0], Zone::new(175, 0, 525, 975));
        assert_eq!(rig.press(Input::Circle), Event::None);
        assert_eq!(rig.bindings.rear_zones()[0], rear_zones::DEFAULT[0]);
        assert!(!rig.screen.holding() && rig.screen.rear_page());
        // CROSS keeps a change, and the file wants writing.
        rig.press(Input::Cross);
        rig.press(Input::Square);
        rig.press(Input::Left);
        assert_eq!(
            rig.press(Input::Cross),
            Event::Changed("rear_zone1=150,0,475,1000".to_string())
        );
        // A drag inside zone 2 moves it; the release writes it.
        let [x0, y0, x1, y1] = PICTURE;
        let at = |x: f32, y: f32| [x0 + x * (x1 - x0), y0 + y * (y1 - y0)];
        assert_eq!(
            rig.touch(Some(at(0.75, 0.5)), Some(at(0.75, 0.5)), &[]),
            Event::None
        );
        assert!(rig.screen.holding());
        assert_eq!(rig.screen.focus(), Item::Zone(1));
        rig.touch(None, Some(at(0.5, 0.5)), &[]);
        assert_eq!(rig.bindings.rear_zones()[1], Zone::new(250, 0, 575, 1000));
        assert_eq!(
            rig.touch(None, None, &[]),
            Event::Changed("rear_zone2=250,0,575,1000".to_string())
        );
        // An edge: zone 1's right one, dragged in.
        rig.touch(Some(at(0.474, 0.5)), Some(at(0.474, 0.5)), &[]);
        rig.touch(None, Some(at(0.3, 0.5)), &[]);
        rig.touch(None, None, &[]);
        assert_eq!(rig.bindings.rear_zones()[0], Zone::new(150, 0, 301, 1000));
        // The fingers: drawn where they are, pressing only inside a zone.
        rig.touch(None, None, &[[0.2, 0.5], [0.9, 0.5]]);
        let picture = rig.screen.picture(&rig.bindings);
        assert!(picture.page);
        assert_eq!(picture.pressed, [true, false, false, false]);
        assert_eq!(picture.fingers.len(), 2);
        let want = [at(0.25, 0.0)[0], y0, at(0.575, 0.0)[0], y1];
        assert!(picture.zones[1]
            .iter()
            .zip(want)
            .all(|(a, b)| (a - b).abs() < 1e-3));
        // Four ways: the quarters, each its own entry; back to two, the
        // shapes the two had.
        assert_eq!(
            rig.tap(Item::RearSplit),
            Event::Changed("rear_split=4".to_string())
        );
        assert_eq!(rig.bindings.rear_zones(), &rear_zones::DEFAULT_FOUR);
        assert_eq!(rig.text(Item::Zone(3)).as_deref(), Some("Rear zone 4: -"));
        rig.touch(Some(at(0.7, 0.8)), Some(at(0.7, 0.8)), &[]);
        assert_eq!(rig.screen.focus(), Item::Zone(3));
        rig.touch(None, None, &[]);
        rig.tap(Item::RearSplit);
        assert_eq!(rig.bindings.rear_zones()[1], Zone::new(250, 0, 575, 1000));
        // Reset to Default asks, then puts the halves back.
        rig.press(Input::Triangle);
        rig.press(Input::Left);
        assert_eq!(
            rig.press(Input::Cross),
            Event::Changed("reset rear_zones".to_string())
        );
        assert_eq!(rig.bindings.rear_zones(), &rear_zones::DEFAULT);
        // A mode leaves the page; the figure's zone callouts follow the
        // zones, each leader to its zone's outer edge.
        rig.tap(Item::Mode(Mode::Driving));
        assert!(!rig.screen.rear_page());
        rig.bindings.set_rear_zone(0, Zone::new(100, 200, 400, 600));
        let shown = rig.shown();
        let leader = &shown
            .iter()
            .find(|shown| shown.item == Item::Spot(Spot::RearZone1))
            .unwrap()
            .leader;
        let pad = figure::rear_pad();
        let end = leader.last().unwrap();
        assert!((end[0] - (pad[0] + 0.1 * (pad[2] - pad[0]))).abs() < 1e-3);
        assert!((end[1] - (pad[1] + 0.4 * (pad[3] - pad[1]))).abs() < 1e-3);
        assert!(!rig.screen.picture(&rig.bindings).page);
    }
}
