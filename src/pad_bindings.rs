//! Which Vita input raises which action: the original's own actions, by
//! their Controls screen's names (`UI_Options_PC_Controller.fng`,
//! `tools/research-run44/MENUS.md` section 3), and the runtime's few of its
//! own. The player sets them on Options > Controls; they are saved with the
//! settings (`settings_store`).
//!
//! The original's PC build carries keyboard defaults only; a pad's came from
//! DirectInput's mapper. The defaults here are the PS2 release's layout on
//! the Vita's buttons (the Author's request of 2026-12-11, from the PS2
//! game box as a player copied it, GameFAQs board 920467 thread 46790825):
//! [`Action::default_chord`], the drag's [`Action::drag_chord`]. A settings
//! file written before them holds its lines against the runtime's earlier
//! buttons ([`Action::legacy_chord`]) and keeps its bindings
//! ([`Bindings::legacy`]); a new file and Reset to Default take the PS2's.
//! START opens the pause menu and is never bound, so a binding cannot lock
//! the menu away.
//!
//! **The right stick** (ours, the PS2's alternate pedals): per scheme,
//! either the original's shared analog axis for the throttle and brake
//! (`JOY_EVENT_THROTTLE_ANALOG_ALTERNATE` and `_BRAKE_`, `0x93` and `0x96`,
//! `pad_analog::shared_axis`), up the throttle and down the brake, or the
//! runtime's look round the car ([`RightStick`]).
//!
//! Three schemes (item 95, ours): driving, [`Action`]; the drag's, the same
//! actions set apart for a drag test run (ours: a drag is driven
//! differently; how the original steers in one waits on the research race run,
//! R5); and the menus', the shops' and the World Map's, [`MenuAction`], each
//! set on a page of its own. A menu action is read as the button the menus
//! were written for ([`Bindings::pressed_menu`]), so every menu keeps reading
//! its buttons and takes whatever the player moves.
//!
//! **Chords** (ours, for more actions than the Vita has
//! buttons): an action can take an input held with another, SELECT+CROSS,
//! the first held shifting the second to another meaning ([`Chord`]). While
//! a shift is held, a plain binding of an input it shifts is not read, and
//! the shift's own plain binding goes on its release, only when nothing was
//! pressed with it ([`Taps`]); held, it reads as held while none of the
//! inputs it shifts are down.
//!
//! **An external controller** (ours, `pad_ports`): a PS TV's pad, or a
//! DualShock a plugin pairs with the handheld, has four buttons the Vita
//! lacks, L2, R2, L3 and R3 ([`Input::L2`] on). While one is connected its
//! kind ([`Controller`]) reads its own set of bindings, set on the same
//! Controls pages and kept per kind, so it comes back as the player left it
//! when that kind reconnects; while none is, the standard set (the
//! handheld's) is read. A kind never mapped reads the standard set, the
//! touch panels' actions moved onto L2 and R2 ([`Set::for_controller`]).
//!
//! **The rear touchpad** (ours, the Author's of 2026-12-13): two inputs,
//! its zones ([`Input::RearZone1`], `rear_zones`), whose shapes the
//! bindings keep beside the sets ([`Bindings::rear_zones`]).

use crate::rear_zones::{self, Zone};

/// SceCtrl's button bits, as `main.rs` reads them.
pub const CTRL_SELECT: u32 = 0x0000_0001;
/// START: never bound, so not an [`Input`]; the pause toggle and a movie's
/// skip read it on its raw edge.
pub const CTRL_START: u32 = 0x0000_0008;
pub const CTRL_UP: u32 = 0x0000_0010;
pub const CTRL_RIGHT: u32 = 0x0000_0020;
pub const CTRL_DOWN: u32 = 0x0000_0040;
pub const CTRL_LEFT: u32 = 0x0000_0080;
pub const CTRL_LTRIGGER: u32 = 0x0000_0100;
pub const CTRL_RTRIGGER: u32 = 0x0000_0200;
pub const CTRL_TRIANGLE: u32 = 0x0000_1000;
pub const CTRL_CIRCLE: u32 = 0x0000_2000;
pub const CTRL_CROSS: u32 = 0x0000_4000;
pub const CTRL_SQUARE: u32 = 0x0000_8000;
/// An external controller's own buttons, the port's bits for them (ours,
/// `pad_ports::from_paired`): above every bit SceCtrl gives an application,
/// so no handheld read ever raises one. Its L1 and R1 are [`CTRL_LTRIGGER`]
/// and [`CTRL_RTRIGGER`], where the handheld's L and R sit.
pub const CTRL_L2: u32 = 0x0100_0000;
pub const CTRL_R2: u32 = 0x0200_0000;
pub const CTRL_L3: u32 = 0x0400_0000;
pub const CTRL_R3: u32 = 0x0800_0000;

/// A Vita input an action can take; the last four an external
/// controller's only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Input {
    Cross,
    Circle,
    Square,
    Triangle,
    L,
    R,
    Up,
    Down,
    Left,
    Right,
    Select,
    /// The rear touchpad's zones (`rear_zones`), each pressed by a finger
    /// inside it; the rest of the pad presses nothing. 3 and 4 only when it
    /// is split four ways.
    RearZone1,
    RearZone2,
    RearZone3,
    RearZone4,
    FrontTouch,
    L2,
    R2,
    L3,
    R3,
}

pub const INPUT_COUNT: usize = 20;

impl Input {
    pub const ALL: [Input; INPUT_COUNT] = [
        Input::Cross,
        Input::Circle,
        Input::Square,
        Input::Triangle,
        Input::L,
        Input::R,
        Input::Up,
        Input::Down,
        Input::Left,
        Input::Right,
        Input::Select,
        Input::RearZone1,
        Input::RearZone2,
        Input::RearZone3,
        Input::RearZone4,
        Input::FrontTouch,
        Input::L2,
        Input::R2,
        Input::L3,
        Input::R3,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    /// As the menu shows it for an external controller's set, whose L and
    /// R are its L1 and R1.
    pub fn label_for(self, external: bool) -> &'static str {
        match self {
            Input::L if external => "L1",
            Input::R if external => "R1",
            other => other.label(),
        }
    }

    /// As the menu shows it.
    pub fn label(self) -> &'static str {
        match self {
            Input::Cross => "CROSS",
            Input::Circle => "CIRCLE",
            Input::Square => "SQUARE",
            Input::Triangle => "TRIANGLE",
            Input::L => "L",
            Input::R => "R",
            Input::Up => "UP",
            Input::Down => "DOWN",
            Input::Left => "LEFT",
            Input::Right => "RIGHT",
            Input::Select => "SELECT",
            Input::RearZone1 => "Rear zone 1",
            Input::RearZone2 => "Rear zone 2",
            Input::RearZone3 => "Rear zone 3",
            Input::RearZone4 => "Rear zone 4",
            Input::FrontTouch => "Touchscreen",
            Input::L2 => "L2",
            Input::R2 => "R2",
            Input::L3 => "L3",
            Input::R3 => "R3",
        }
    }

    /// As the settings file and the run log write it.
    pub fn log(self) -> &'static str {
        match self {
            Input::Cross => "cross",
            Input::Circle => "circle",
            Input::Square => "square",
            Input::Triangle => "triangle",
            Input::L => "l",
            Input::R => "r",
            Input::Up => "up",
            Input::Down => "down",
            Input::Left => "left",
            Input::Right => "right",
            Input::Select => "select",
            Input::RearZone1 => "rear_zone1",
            Input::RearZone2 => "rear_zone2",
            Input::RearZone3 => "rear_zone3",
            Input::RearZone4 => "rear_zone4",
            Input::FrontTouch => "front_touch",
            Input::L2 => "l2",
            Input::R2 => "r2",
            Input::L3 => "l3",
            Input::R3 => "r3",
        }
    }

    /// The other way; a file's `rear_touch`, the whole pad before its
    /// zones (2026-12-13), reads as zone 2, the right half it was split
    /// into.
    pub fn from_log(text: &str) -> Option<Input> {
        if text == "rear_touch" {
            return Some(Input::RearZone2);
        }
        Input::ALL.into_iter().find(|input| input.log() == text)
    }

    /// Its SceCtrl bit; the touch panels have none.
    pub fn mask(self) -> Option<u32> {
        Some(match self {
            Input::Cross => CTRL_CROSS,
            Input::Circle => CTRL_CIRCLE,
            Input::Square => CTRL_SQUARE,
            Input::Triangle => CTRL_TRIANGLE,
            Input::L => CTRL_LTRIGGER,
            Input::R => CTRL_RTRIGGER,
            Input::Up => CTRL_UP,
            Input::Down => CTRL_DOWN,
            Input::Left => CTRL_LEFT,
            Input::Right => CTRL_RIGHT,
            Input::Select => CTRL_SELECT,
            Input::L2 => CTRL_L2,
            Input::R2 => CTRL_R2,
            Input::L3 => CTRL_L3,
            Input::R3 => CTRL_R3,
            Input::RearZone1
            | Input::RearZone2
            | Input::RearZone3
            | Input::RearZone4
            | Input::FrontTouch => return None,
        })
    }

    /// The input an external controller's set takes for a touch panel's
    /// ([`Set::for_controller`]): the rear's zone 1 and the front touch L2,
    /// zone 2 R2, in reach on a pad, which a PS TV's has no panel for; zones
    /// 3 and 4, split four ways, the sticks' clicks L3 and R3.
    fn on_controller(self) -> Input {
        match self {
            Input::FrontTouch | Input::RearZone1 => Input::L2,
            Input::RearZone2 => Input::R2,
            Input::RearZone3 => Input::L3,
            Input::RearZone4 => Input::R3,
            other => other,
        }
    }

    /// The rear zone it is, 0 to 3.
    pub fn rear_zone(self) -> Option<usize> {
        match self {
            Input::RearZone1 => Some(0),
            Input::RearZone2 => Some(1),
            Input::RearZone3 => Some(2),
            Input::RearZone4 => Some(3),
            _ => None,
        }
    }

    /// Rear zone `index`, 0 to 3.
    pub fn of_rear_zone(index: usize) -> Option<Input> {
        [
            Input::RearZone1,
            Input::RearZone2,
            Input::RearZone3,
            Input::RearZone4,
        ]
        .get(index)
        .copied()
    }
}

/// An external controller's kind (ours): `sceCtrlGetControllerPortInfo`'s
/// type of the port it is on (`pad_ports`), each with a set of bindings of
/// its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Controller {
    Ds3,
    Ds4,
    /// Any other type a port reports.
    Other,
}

pub const CONTROLLER_COUNT: usize = 3;

impl Controller {
    pub const ALL: [Controller; CONTROLLER_COUNT] =
        [Controller::Ds3, Controller::Ds4, Controller::Other];

    pub fn index(self) -> usize {
        self as usize
    }

    /// As the Controls pages name it.
    pub fn label(self) -> &'static str {
        match self {
            Controller::Ds3 => "DUALSHOCK 3",
            Controller::Ds4 => "DUALSHOCK 4",
            Controller::Other => "External controller",
        }
    }

    /// As the settings file and the run log write it.
    pub fn log(self) -> &'static str {
        match self {
            Controller::Ds3 => "ds3",
            Controller::Ds4 => "ds4",
            Controller::Other => "pad",
        }
    }

    pub fn from_log(text: &str) -> Option<Controller> {
        Controller::ALL
            .into_iter()
            .find(|controller| controller.log() == text)
    }
}

/// An input, or an input with another held first that shifts it to another
/// meaning: SELECT+CROSS (ours).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    pub shift: Option<Input>,
    pub input: Input,
}

impl Chord {
    pub const fn plain(input: Input) -> Chord {
        Chord { shift: None, input }
    }

    pub const fn shifted(shift: Input, input: Input) -> Chord {
        Chord {
            shift: Some(shift),
            input,
        }
    }

    /// Whether either part is a touch panel, the front's or the rear's.
    pub fn touches(self) -> bool {
        [Some(self.input), self.shift]
            .into_iter()
            .flatten()
            .any(|input| input == Input::FrontTouch || input.rear_zone().is_some())
    }

    /// As the menu shows it: `SELECT+CROSS`.
    #[allow(dead_code)]
    pub fn label(self) -> String {
        self.label_for(false)
    }

    /// As the menu shows it in an external controller's set, its L and R
    /// named L1 and R1 ([`Input::label_for`]).
    pub fn label_for(self, external: bool) -> String {
        match self.shift {
            Some(shift) => format!(
                "{}+{}",
                shift.label_for(external),
                self.input.label_for(external)
            ),
            None => self.input.label_for(external).to_string(),
        }
    }

    /// The chord with each touch panel swapped for its pad button
    /// ([`Input::on_controller`]).
    fn on_controller(self) -> Chord {
        Chord {
            shift: self.shift.map(Input::on_controller),
            input: self.input.on_controller(),
        }
    }

    /// As the settings file and the run log write it: `select+cross`.
    pub fn log(self) -> String {
        match self.shift {
            Some(shift) => format!("{}+{}", shift.log(), self.input.log()),
            None => self.input.log().to_string(),
        }
    }

    /// The other way; an input shifting itself is refused.
    pub fn from_log(text: &str) -> Option<Chord> {
        match text.split_once('+') {
            Some((shift, input)) => {
                let (shift, input) = (Input::from_log(shift)?, Input::from_log(input)?);
                (shift != input).then_some(Chord::shifted(shift, input))
            }
            None => Input::from_log(text).map(Chord::plain),
        }
    }
}

/// Something the player can bind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Throttle,
    BackReverse,
    ShiftUp,
    ShiftDown,
    Handbrake,
    Nitrous,
    Camera,
    LookBack,
    Engage,
    WorldMap,
    ReadSms,
    CareerStats,
    ResetCar,
    /// The hydraulics' buttons (`JOY_EVENT_HYDRAULIC_PRESSURIZE`, `0xAA`,
    /// and `_BOUNCE`, `0xA5`; `car_hydraulics`), held with the left stick.
    HydraulicPressure,
    HydraulicBounce,
    Headlights,
    Mark,
    Overlay,
    /// The developer view's cycle (`main.rs`'s `DevView`, ours): SELECT
    /// with TRIANGLE before it was a binding, held in the code.
    DevView,
}

pub const ACTION_COUNT: usize = 19;

/// The actions a player is offered: every one, but in a public build not
/// the developer's three, which [`Action::ALL`] holds last so the rest keep
/// their indices.
pub const OFFERED: &[Action] = {
    let all: &[Action] = &Action::ALL;
    if cfg!(feature = "public") {
        all.split_at(ACTION_COUNT - 3).0
    } else {
        all
    }
};

impl Action {
    /// In the order the Controls page lists them: the original's first, in
    /// its own order (the PC's controller screen, `0x4DBA50`: Read SMS
    /// before Career Statistics, Hydraulics Pressure before Bounce), then
    /// the runtime's. The enum is in the same order: the bindings' arrays
    /// are indexed by it.
    pub const ALL: [Action; ACTION_COUNT] = [
        Action::Throttle,
        Action::BackReverse,
        Action::ShiftUp,
        Action::ShiftDown,
        Action::Handbrake,
        Action::Nitrous,
        Action::Camera,
        Action::LookBack,
        Action::Engage,
        Action::WorldMap,
        Action::ReadSms,
        Action::CareerStats,
        Action::ResetCar,
        Action::HydraulicPressure,
        Action::HydraulicBounce,
        Action::Headlights,
        Action::Mark,
        Action::Overlay,
        Action::DevView,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    /// The port's own action's name, which no original string says; the
    /// original's actions are named by their `PC_KEYS_*` labels
    /// (`options_canon::action_label`).
    pub fn own_name(self) -> Option<&'static str> {
        Some(match self {
            Action::Headlights => "Headlights",
            Action::Mark => "Test mark",
            Action::Overlay => "Overlay",
            Action::DevView => "Developer view",
            _ => return None,
        })
    }

    /// The developer's own: a test mark, the overlay's lines and the
    /// developer view, none of them in a public build.
    pub fn developer(self) -> bool {
        matches!(self, Action::Mark | Action::Overlay | Action::DevView)
    }

    /// Whether the original has the action; the rest are the runtime's.
    /// The original's headlamps are always lit (`0x5F6190`); it has no
    /// switch for them.
    pub fn canon(self) -> bool {
        !matches!(
            self,
            Action::Headlights | Action::Mark | Action::Overlay | Action::DevView
        )
    }

    pub fn log(self) -> &'static str {
        match self {
            Action::Throttle => "throttle",
            Action::BackReverse => "brake",
            Action::ShiftUp => "shift_up",
            Action::ShiftDown => "shift_down",
            Action::Handbrake => "handbrake",
            Action::Nitrous => "nitrous",
            Action::Camera => "camera",
            Action::LookBack => "look_back",
            Action::Engage => "engage",
            Action::WorldMap => "world_map",
            Action::CareerStats => "career_stats",
            Action::ReadSms => "read_sms",
            Action::ResetCar => "reset",
            Action::HydraulicBounce => "hydraulic_bounce",
            Action::HydraulicPressure => "hydraulic_pressure",
            Action::Headlights => "headlights",
            Action::Mark => "mark",
            Action::Overlay => "overlay",
            Action::DevView => "dev_view",
        }
    }

    pub fn from_log(text: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|action| action.log() == text)
    }

    /// The driving scheme's default: the PS2 release's layout on the
    /// Vita's buttons (the module's note). The left stick steers; X
    /// accelerates and SQUARE brakes and reverses (the right stick's up and
    /// down besides, [`RightStick::Pedals`]); TRIANGLE the camera, CIRCLE
    /// Look Back; R1 the handbrake and L1 the nitrous, the Vita's R and L;
    /// R2 Shift Up and L2 Shift Down, which the Vita lacks: unbound, the
    /// rear touchpad's zones (`rear_zones`) the player's to bind them to
    /// (the Author, 2026-12-17: the zones' shapes a default, "not the
    /// binding on them"; zone 2 and zone 1 were theirs from 2026-12-13),
    /// an external pad's R2 and L2 theirs ([`Set::for_controller`]), the
    /// touchscreen left a touch screen (the Author's ruling of 2026-12-13;
    /// it was Shift Down's before); the
    /// D-pad's up Enter Race / Shop, down Career Statistics, right Read SMS
    /// and left the World Map; SELECT Reset Car. The hydraulics have no
    /// button: the PS2 holds R1 and moves the left stick (community guides,
    /// not confirmed), which the port's hydraulics, two actions of their
    /// own held with the stick (`car_hydraulics`), do not read. The port's
    /// own: the headlamps unbound (the original has no switch), the test
    /// mark SELECT+SQUARE, the overlay SELECT+TRIANGLE and the developer
    /// view SELECT+CIRCLE, chords on SELECT, whose own Reset Car then goes
    /// on its release ([`Taps`]).
    pub fn default_chord(self) -> Option<Chord> {
        if cfg!(feature = "public") && self.developer() {
            return None;
        }
        let plain = |input| Some(Chord::plain(input));
        let select = |input| Some(Chord::shifted(Input::Select, input));
        match self {
            Action::Throttle => plain(Input::Cross),
            Action::BackReverse => plain(Input::Square),
            Action::Handbrake => plain(Input::R),
            Action::Nitrous => plain(Input::L),
            Action::Camera => plain(Input::Triangle),
            Action::LookBack => plain(Input::Circle),
            Action::Engage => plain(Input::Up),
            Action::WorldMap => plain(Input::Left),
            Action::ReadSms => plain(Input::Right),
            Action::CareerStats => plain(Input::Down),
            Action::ResetCar => plain(Input::Select),
            Action::ShiftUp
            | Action::ShiftDown
            | Action::HydraulicPressure
            | Action::HydraulicBounce
            | Action::Headlights => None,
            Action::Mark => select(Input::Square),
            Action::Overlay => select(Input::Triangle),
            Action::DevView => select(Input::Circle),
        }
    }

    /// The drag's scheme's default (ours, the Author's request of
    /// 2026-12-11): the PS2's buttons where a drag uses them, X the
    /// throttle and SQUARE the brake, but shifting is a drag's work and the
    /// Vita has no L2 or R2: Shift Up on R and Shift Down on L, the nitrous
    /// on CIRCLE; the lanes are the left stick's. The handbrake and Look
    /// Back lose their buttons to them; the rest as driving's.
    pub fn drag_chord(self) -> Option<Chord> {
        match self {
            Action::ShiftUp => Some(Chord::plain(Input::R)),
            Action::ShiftDown => Some(Chord::plain(Input::L)),
            Action::Nitrous => Some(Chord::plain(Input::Circle)),
            Action::Handbrake | Action::LookBack => None,
            other => other.default_chord(),
        }
    }

    /// The runtime's buttons before the PS2 layout (2026-12-11), both
    /// schemes': what a settings file without [`LAYOUT_MARK`] holds its
    /// lines against. Look Back took DOWN, which the chase views never
    /// used; Shift Up and Shift Down UP and the touchscreen; Read SMS
    /// (app action 17, `0x7FCAC0`; item 70, N55) LEFT+UP and Career
    /// Statistics (`JOY_EVENT_REQUEST_LEGEND`, `0xC1`; N67) LEFT+DOWN, no
    /// button being left; World Map and the hydraulics none (a ruling of
    /// 2026-09-27); the developer view SELECT+TRIANGLE, as the code held it.
    pub fn legacy_chord(self) -> Option<Chord> {
        let plain = |input| Some(Chord::plain(input));
        match self {
            Action::WorldMap | Action::HydraulicBounce | Action::HydraulicPressure => None,
            Action::ReadSms => Some(Chord::shifted(Input::Left, Input::Up)),
            Action::CareerStats => Some(Chord::shifted(Input::Left, Input::Down)),
            Action::DevView => Some(Chord::shifted(Input::Select, Input::Triangle)),
            Action::Throttle => plain(Input::R),
            Action::BackReverse => plain(Input::L),
            Action::ShiftUp => plain(Input::Up),
            Action::ShiftDown => plain(Input::FrontTouch),
            Action::Handbrake => plain(Input::Cross),
            // The whole rear pad then; its zone 2 now (`Input::from_log`).
            Action::Nitrous => plain(Input::RearZone2),
            Action::Camera => plain(Input::Triangle),
            Action::LookBack => plain(Input::Down),
            Action::Engage => plain(Input::Right),
            Action::ResetCar => plain(Input::Circle),
            Action::Headlights => plain(Input::Left),
            Action::Mark => plain(Input::Square),
            Action::Overlay => plain(Input::Select),
        }
    }
}

/// The settings file's mark of bindings written against the PS2 layout's
/// defaults (`bind.layout=ps2`): a file without it holds them against
/// [`Action::legacy_chord`] (`settings_store`).
pub const LAYOUT_MARK: (&str, &str) = ("layout", "ps2");

/// What a scheme's right stick does (ours): the PS2's alternate pedals,
/// up the throttle and down the brake through the original's shared
/// analog axis (`pad_analog::shared_axis`), or the runtime's look round
/// the chase views, which it did before (2026-12-11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RightStick {
    Look,
    Pedals,
}

impl RightStick {
    /// As the settings file writes it.
    pub fn log(self) -> &'static str {
        match self {
            RightStick::Look => "look",
            RightStick::Pedals => "pedals",
        }
    }

    pub fn from_log(text: &str) -> Option<RightStick> {
        [RightStick::Look, RightStick::Pedals]
            .into_iter()
            .find(|stick| stick.log() == text)
    }
}

/// The settings file's name of a scheme's right stick line.
const RIGHT_STICK: &str = "right_stick";

/// The menus', the shops' and the World Map's own actions (item 95, ours).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MenuAction {
    Up,
    Down,
    Left,
    Right,
    Accept,
    Back,
    BackToo,
    Option,
    Previous,
    Next,
}

pub const MENU_ACTION_COUNT: usize = 10;

impl MenuAction {
    pub const ALL: [MenuAction; MENU_ACTION_COUNT] = [
        MenuAction::Up,
        MenuAction::Down,
        MenuAction::Left,
        MenuAction::Right,
        MenuAction::Accept,
        MenuAction::Back,
        MenuAction::BackToo,
        MenuAction::Option,
        MenuAction::Previous,
        MenuAction::Next,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            MenuAction::Up => "Up",
            MenuAction::Down => "Down",
            MenuAction::Left => "Left",
            MenuAction::Right => "Right",
            MenuAction::Accept => "Accept",
            MenuAction::Back => "Back",
            MenuAction::BackToo => "Back, second",
            MenuAction::Option => "Option (a shop's other answer)",
            MenuAction::Previous => "Previous (paint type, layer)",
            MenuAction::Next => "Next (paint type, layer)",
        }
    }

    pub fn log(self) -> &'static str {
        match self {
            MenuAction::Up => "menu_up",
            MenuAction::Down => "menu_down",
            MenuAction::Left => "menu_left",
            MenuAction::Right => "menu_right",
            MenuAction::Accept => "menu_accept",
            MenuAction::Back => "menu_back",
            MenuAction::BackToo => "menu_back_too",
            MenuAction::Option => "menu_option",
            MenuAction::Previous => "menu_previous",
            MenuAction::Next => "menu_next",
        }
    }

    pub fn from_log(text: &str) -> Option<MenuAction> {
        MenuAction::ALL
            .into_iter()
            .find(|action| action.log() == text)
    }

    /// The button the menus test for it.
    pub fn button(self) -> u32 {
        match self {
            MenuAction::Up => CTRL_UP,
            MenuAction::Down => CTRL_DOWN,
            MenuAction::Left => CTRL_LEFT,
            MenuAction::Right => CTRL_RIGHT,
            MenuAction::Accept => CTRL_CROSS,
            MenuAction::Back => CTRL_CIRCLE,
            MenuAction::BackToo => CTRL_TRIANGLE,
            MenuAction::Option => CTRL_SQUARE,
            MenuAction::Previous => CTRL_LTRIGGER,
            MenuAction::Next => CTRL_RTRIGGER,
        }
    }

    /// The buttons the menus have always read.
    pub fn default_input(self) -> Input {
        match self {
            MenuAction::Up => Input::Up,
            MenuAction::Down => Input::Down,
            MenuAction::Left => Input::Left,
            MenuAction::Right => Input::Right,
            MenuAction::Accept => Input::Cross,
            MenuAction::Back => Input::Circle,
            MenuAction::BackToo => Input::Triangle,
            MenuAction::Option => Input::Square,
            MenuAction::Previous => Input::L,
            MenuAction::Next => Input::R,
        }
    }

    pub fn default_chord(self) -> Chord {
        Chord::plain(self.default_input())
    }
}

/// Which scheme reads the driving actions: the drag's on a drag test run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Driving,
    Drag,
}

/// The prefix of the drag's actions in the settings file and the run log.
const DRAG_PREFIX: &str = "drag_";

/// What Options > Controls waits to bind: a driving action, the drag's or a
/// menu's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Drive(Action),
    Drag(Action),
    Menu(MenuAction),
}

impl Target {
    pub fn log(self) -> String {
        match self {
            Target::Drive(action) => action.log().to_string(),
            Target::Drag(action) => format!("{DRAG_PREFIX}{}", action.log()),
            Target::Menu(action) => action.log().to_string(),
        }
    }
}

/// One frame of the pad as the bindings read it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PadState {
    pub buttons: u32,
    /// The rear touchpad's zones, each with a finger in it
    /// (`rear_zones::pressed`); 3 and 4 only split four ways.
    pub rear: [bool; rear_zones::ZONES],
    pub front_touch: bool,
    /// The menus' presses a front touch made this frame (`fe_touch`, the
    /// PC's mouse): [`MenuAction::button`]'s bits, whatever the bindings,
    /// which [`Bindings::pressed_menu`] adds to the pad's own.
    pub clicked: u32,
}

impl PadState {
    pub fn is_down(&self, input: Input) -> bool {
        if let Some(zone) = input.rear_zone() {
            return self.rear[zone];
        }
        match input {
            Input::FrontTouch => self.front_touch,
            other => other.mask().is_some_and(|mask| self.buttons & mask != 0),
        }
    }

    /// The first input down now that was not down in `before`.
    pub fn newly_down(&self, before: &PadState) -> Option<Input> {
        Input::ALL
            .into_iter()
            .find(|&input| self.is_down(input) && !before.is_down(input))
    }

    /// Whether `input` went down this frame.
    pub fn went_down(&self, input: Input, before: &PadState) -> bool {
        self.is_down(input) && !before.is_down(input)
    }
}

/// Which inputs nothing has been pressed with since they went down: a
/// shift's own plain binding goes on its release, a tap, only so. Kept a
/// frame at a time, before the bindings are read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Taps {
    alone: [bool; INPUT_COUNT],
}

impl Taps {
    /// One frame of the pad, `bound` every chord in use. A shift pressed
    /// after the input it shifts makes the chord as surely as one pressed
    /// before it, so it is no tap either: run 0103's Shift Up and Down on
    /// LEFT+R and LEFT+L toggled the headlights, LEFT's own action, whenever
    /// the trigger went down first.
    pub fn update(&mut self, pad: &PadState, before: &PadState, bound: &[Chord]) {
        let fresh = Input::ALL.map(|input| pad.went_down(input, before));
        for input in Input::ALL {
            if fresh[input.index()] {
                self.alone[input.index()] = true;
            }
        }
        for input in Input::ALL.into_iter().filter(|input| fresh[input.index()]) {
            for other in Input::ALL {
                if other != input && pad.is_down(other) {
                    self.alone[other.index()] = false;
                    if bound
                        .iter()
                        .any(|chord| chord.shift == Some(input) && chord.input == other)
                    {
                        self.alone[input.index()] = false;
                    }
                }
            }
        }
    }

    /// `input` let go this frame with nothing pressed while it was held.
    pub fn tapped(&self, input: Input, pad: &PadState, before: &PadState) -> bool {
        before.is_down(input) && !pad.is_down(input) && self.alone[input.index()]
    }
}

/// Whether `input` shifts another among `bound`, a scheme's chords.
fn shifts(input: Input, bound: &[Chord]) -> bool {
    bound.iter().any(|chord| chord.shift == Some(input))
}

/// Whether `chord` is down on `pad` among `bound`: a shifted one with its
/// shift and its input down; a plain one with its input down, no shift down
/// that shifts its input among `bound`, and, when its input itself shifts
/// others, none of those down with it.
fn chord_down(chord: Chord, bound: &[Chord], pad: &PadState) -> bool {
    match chord.shift {
        Some(shift) => pad.is_down(shift) && pad.is_down(chord.input),
        None => {
            pad.is_down(chord.input)
                && !bound.iter().any(|other| {
                    other.input == chord.input && other.shift.is_some_and(|s| pad.is_down(s))
                })
                && !bound
                    .iter()
                    .any(|other| other.shift == Some(chord.input) && pad.is_down(other.input))
        }
    }
}

/// Whether `chord` went down this frame among `bound`: a shifted one as it
/// comes together; a plain one with its input's press, unless shifted then;
/// a plain one whose input shifts others, on its tap.
fn chord_pressed(
    chord: Chord,
    bound: &[Chord],
    pad: &PadState,
    before: &PadState,
    taps: &Taps,
) -> bool {
    match chord.shift {
        Some(_) => chord_down(chord, bound, pad) && !chord_down(chord, bound, before),
        None if shifts(chord.input, bound) => taps.tapped(chord.input, pad, before),
        None => pad.went_down(chord.input, before) && chord_down(chord, bound, pad),
    }
}

/// Each action's chord in one set: driving's, the drag's and the menus',
/// and each scheme's right stick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Set {
    drive: [Option<Chord>; ACTION_COUNT],
    drag: [Option<Chord>; ACTION_COUNT],
    menu: [Chord; MENU_ACTION_COUNT],
    /// Driving's and the drag's ([`Scheme::index`]).
    stick: [RightStick; 2],
}

impl Default for Set {
    /// The PS2 layout's ([`Action::default_chord`]).
    fn default() -> Self {
        Self {
            drive: Action::ALL.map(Action::default_chord),
            drag: Action::ALL.map(Action::drag_chord),
            menu: MenuAction::ALL.map(MenuAction::default_chord),
            stick: [RightStick::Pedals; 2],
        }
    }
}

impl Scheme {
    fn index(self) -> usize {
        match self {
            Scheme::Driving => 0,
            Scheme::Drag => 1,
        }
    }
}

impl Set {
    /// The runtime's buttons before the PS2 layout
    /// ([`Action::legacy_chord`]), the right stick the look round.
    pub fn legacy() -> Set {
        Set {
            drive: Action::ALL.map(Action::legacy_chord),
            drag: Action::ALL.map(Action::legacy_chord),
            menu: MenuAction::ALL.map(MenuAction::default_chord),
            stick: [RightStick::Look; 2],
        }
    }

    fn scheme(&self, scheme: Scheme) -> &[Option<Chord>; ACTION_COUNT] {
        match scheme {
            Scheme::Driving => &self.drive,
            Scheme::Drag => &self.drag,
        }
    }

    fn scheme_mut(&mut self, scheme: Scheme) -> &mut [Option<Chord>; ACTION_COUNT] {
        match scheme {
            Scheme::Driving => &mut self.drive,
            Scheme::Drag => &mut self.drag,
        }
    }

    fn bound(&self, scheme: Scheme) -> Vec<Chord> {
        self.scheme(scheme).iter().flatten().copied().collect()
    }

    /// An external controller's set made from this one (ours): every chord
    /// on a touch panel moved onto the pad's own buttons
    /// ([`Input::on_controller`]), unless its scheme already has the chord
    /// that makes, so a PS TV's pad, which has no panels, reaches every
    /// action this set reaches; then driving's shifts, unbound, on the
    /// PS2's R2 and L2 when nothing has them.
    pub fn for_controller(&self) -> Set {
        let mut set = *self;
        for scheme in [Scheme::Driving, Scheme::Drag] {
            let chords = set.scheme_mut(scheme);
            for index in 0..ACTION_COUNT {
                let Some(chord) = chords[index] else {
                    continue;
                };
                let moved = chord.on_controller();
                if moved != chord && !chords.contains(&Some(moved)) {
                    chords[index] = Some(moved);
                }
            }
        }
        let chords = set.scheme_mut(Scheme::Driving);
        for (action, input) in [(Action::ShiftUp, Input::R2), (Action::ShiftDown, Input::L2)] {
            let chord = Some(Chord::plain(input));
            let index = action.index();
            if chords[index].is_none() && !chords.contains(&chord) {
                chords[index] = chord;
            }
        }
        for index in 0..MENU_ACTION_COUNT {
            let moved = set.menu[index].on_controller();
            if moved != set.menu[index] && !set.menu.contains(&moved) {
                set.menu[index] = moved;
            }
        }
        set
    }

    fn all_chords(&self) -> Vec<Chord> {
        let mut chords = self.bound(Scheme::Driving);
        chords.extend(self.bound(Scheme::Drag));
        chords.extend(self.menu);
        chords
    }

    fn chord(&self, scheme: Scheme, action: Action) -> Option<Chord> {
        self.scheme(scheme)[action.index()]
    }

    fn bind(&mut self, scheme: Scheme, action: Action, chord: Chord) -> Option<Action> {
        let chords = self.scheme_mut(scheme);
        let old = chords[action.index()];
        let displaced = Action::ALL
            .into_iter()
            .find(|&other| other != action && chords[other.index()] == Some(chord));
        if let Some(other) = displaced {
            // Never onto a touch panel the player did not pick: a finger
            // resting on the rear one held a handbrake parked there by a
            // swap through two drags that never launched (runs 0326 to
            // 0333). The displaced action is left unbound instead.
            chords[other.index()] = old.filter(|old| !old.touches());
        }
        chords[action.index()] = Some(chord);
        displaced
    }

    fn bind_menu(&mut self, action: MenuAction, chord: Chord) -> Option<MenuAction> {
        let old = self.menu[action.index()];
        let displaced = MenuAction::ALL
            .into_iter()
            .find(|&other| other != action && self.menu[other.index()] == chord);
        if let Some(other) = displaced {
            self.menu[other.index()] = old;
        }
        self.menu[action.index()] = chord;
        displaced
    }

    /// `action=chord` for every action of `scheme` off `base`'s.
    fn changed(&self, base: &Set, scheme: Scheme) -> Vec<(Action, Option<Chord>)> {
        Action::ALL
            .into_iter()
            .filter(|&action| self.chord(scheme, action) != base.chord(scheme, action))
            .map(|action| (action, self.chord(scheme, action)))
            .collect()
    }

    fn menu_changed(&self, base: &Set) -> Vec<(MenuAction, Chord)> {
        MenuAction::ALL
            .into_iter()
            .filter(|&action| self.menu[action.index()] != base.menu[action.index()])
            .map(|action| (action, self.menu[action.index()]))
            .collect()
    }

    /// `scheme`'s actions, chords and right stick back at `base`'s.
    fn reset(&mut self, scheme: Scheme, base: &Set) {
        *self.scheme_mut(scheme) = *base.scheme(scheme);
        self.stick[scheme.index()] = base.stick[scheme.index()];
    }

    fn apply_line(&mut self, action: &str, value: &str) -> bool {
        let (stick_scheme, stick_name) = match action.strip_prefix(DRAG_PREFIX) {
            Some(name) => (Scheme::Drag, name),
            None => (Scheme::Driving, action),
        };
        if stick_name == RIGHT_STICK {
            return match RightStick::from_log(value) {
                Some(stick) => {
                    self.stick[stick_scheme.index()] = stick;
                    true
                }
                None => false,
            };
        }
        if let Some(action) = MenuAction::from_log(action) {
            return match Chord::from_log(value) {
                Some(chord) => {
                    self.bind_menu(action, chord);
                    true
                }
                None => false,
            };
        }
        let (scheme, name) = match action.strip_prefix(DRAG_PREFIX) {
            Some(name) => (Scheme::Drag, name),
            None => (Scheme::Driving, action),
        };
        let Some(action) = Action::from_log(name) else {
            return false;
        };
        if value == "none" {
            self.scheme_mut(scheme)[action.index()] = None;
            return true;
        }
        match Chord::from_log(value) {
            Some(chord) => {
                self.bind(scheme, action, chord);
                true
            }
            None => false,
        }
    }

    /// The settings file's lines for every binding off `base`'s.
    fn lines(&self, base: &Set) -> Vec<String> {
        let none = |chord: Option<Chord>| chord.map_or("none".to_string(), Chord::log);
        self.changed(base, Scheme::Driving)
            .into_iter()
            .map(|(action, chord)| format!("{}={}", action.log(), none(chord)))
            .chain(
                self.changed(base, Scheme::Drag)
                    .into_iter()
                    .map(|(action, chord)| {
                        format!("{DRAG_PREFIX}{}={}", action.log(), none(chord))
                    }),
            )
            .chain(
                self.menu_changed(base)
                    .into_iter()
                    .map(|(action, chord)| format!("{}={}", action.log(), chord.log())),
            )
            .chain(
                [Scheme::Driving, Scheme::Drag]
                    .into_iter()
                    .filter_map(|scheme| {
                        let stick = self.stick[scheme.index()];
                        (stick != base.stick[scheme.index()]).then(|| {
                            let prefix = if scheme == Scheme::Drag {
                                DRAG_PREFIX
                            } else {
                                ""
                            };
                            format!("{prefix}{RIGHT_STICK}={}", stick.log())
                        })
                    }),
            )
            .collect()
    }
}

/// The prefix of an external controller's set's lines in the settings
/// file: `pad_ds4=own`, then `pad_ds4.nitrous=r2` for each binding off that
/// kind's default ([`Set::for_controller`] of the defaults).
const PAD_PREFIX: &str = "pad_";

/// The bindings: the standard set, each external controller kind's own,
/// and which of them the pad reads now ([`Bindings::set_controller`]).
/// Every read and change below is the set in use's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bindings {
    standard: Set,
    /// A kind's own set, once it differs from the standard's
    /// [`Set::for_controller`]; `None` reads that.
    own: [Option<Set>; CONTROLLER_COUNT],
    connected: Option<Controller>,
    /// The set in use, written back by every change ([`Self::store`]).
    active: Set,
    /// The defaults a settings file's lines are read against
    /// ([`Self::apply_line`]): the PS2 layout's, or [`Set::legacy`] for a
    /// file written before it. Every write is against the PS2's.
    file_base: Set,
    /// The rear touchpad's zones (`rear_zones`), whatever the set: a
    /// controller's has the touch panels on its own buttons. Split two ways
    /// or four, each split's shapes kept apart.
    rear_split: rear_zones::Split,
    rear_two: [Zone; 2],
    rear_four: [Zone; 4],
}

/// The settings file's names of the rear zones' lines: split two ways, as
/// they were first written, and four ways.
const REAR_ZONE_LINES: [&str; 2] = ["rear_zone1", "rear_zone2"];
const REAR_FOUR_LINES: [&str; 4] = ["rear4_zone1", "rear4_zone2", "rear4_zone3", "rear4_zone4"];
/// The settings file's line of the split, written only for four.
const REAR_SPLIT_LINE: &str = "rear_split";

impl Default for Bindings {
    /// The PS2 layout's, a new settings file's.
    fn default() -> Self {
        Self {
            standard: Set::default(),
            own: [None; CONTROLLER_COUNT],
            connected: None,
            active: Set::default(),
            file_base: Set::default(),
            rear_split: rear_zones::Split::Two,
            rear_two: rear_zones::DEFAULT,
            rear_four: rear_zones::DEFAULT_FOUR,
        }
    }
}

impl Bindings {
    /// A settings file's from before the PS2 layout (no [`LAYOUT_MARK`]):
    /// the runtime's earlier buttons, which its lines are read against, so
    /// a player's file keeps the bindings it had. Reset to Default takes
    /// the PS2's.
    pub fn legacy() -> Self {
        Self {
            standard: Set::legacy(),
            active: Set::legacy(),
            file_base: Set::legacy(),
            ..Self::default()
        }
    }

    /// The set `controller` reads: the standard one with none connected.
    fn set_for(&self, controller: Option<Controller>) -> Set {
        match controller {
            None => self.standard,
            Some(kind) => self.own[kind.index()].unwrap_or_else(|| self.standard.for_controller()),
        }
    }

    /// The set in use's defaults: an external kind's, the defaults on its
    /// buttons.
    fn base(&self) -> Set {
        match self.connected {
            None => Set::default(),
            Some(_) => Set::default().for_controller(),
        }
    }

    /// The set in use written back where it came from; a kind's own set
    /// back to following the standard one when it is that again.
    fn store(&mut self) {
        match self.connected {
            None => self.standard = self.active,
            Some(kind) => {
                let follows = self.active == self.standard.for_controller();
                self.own[kind.index()] = (!follows).then_some(self.active);
            }
        }
    }

    /// The rear touchpad's zones in use: two or four.
    pub fn rear_zones(&self) -> &[Zone] {
        match self.rear_split {
            rear_zones::Split::Two => &self.rear_two,
            rear_zones::Split::Four => &self.rear_four,
        }
    }

    /// How many ways the rear touchpad is split.
    pub fn rear_split(&self) -> rear_zones::Split {
        self.rear_split
    }

    /// Split two ways or four, each with the shapes it last had.
    pub fn set_rear_split(&mut self, split: rear_zones::Split) {
        self.rear_split = split;
    }

    /// One zone in use given a new shape; one the pad cannot hold, or past
    /// the split's zones, is refused.
    pub fn set_rear_zone(&mut self, index: usize, zone: Zone) -> bool {
        let zones: &mut [Zone] = match self.rear_split {
            rear_zones::Split::Two => &mut self.rear_two,
            rear_zones::Split::Four => &mut self.rear_four,
        };
        let taken = index < zones.len() && zone.valid();
        if taken {
            zones[index] = zone;
        }
        taken
    }

    /// Split two ways, every zone of both splits at its default.
    pub fn reset_rear_zones(&mut self) {
        self.rear_split = rear_zones::Split::Two;
        self.rear_two = rear_zones::DEFAULT;
        self.rear_four = rear_zones::DEFAULT_FOUR;
    }

    /// Which zones the rear's fingers press, fractions of the pad.
    pub fn rear_pressed(&self, fingers: &[[f32; 2]]) -> [bool; rear_zones::ZONES] {
        rear_zones::pressed(self.rear_zones(), fingers)
    }

    /// A zone in use's run log and settings line: `rear_zone1=0,0,500,1000`
    /// split two ways, `rear4_zone3=...` four.
    pub fn rear_zone_line(&self, index: usize) -> String {
        let zones = self.rear_zones();
        let index = index.min(zones.len() - 1);
        let names: &[&str] = match self.rear_split {
            rear_zones::Split::Two => &REAR_ZONE_LINES,
            rear_zones::Split::Four => &REAR_FOUR_LINES,
        };
        format!("{}={}", names[index], zones[index].log())
    }

    /// The split's run log and settings line: `rear_split=4`.
    pub fn rear_split_line(&self) -> String {
        format!("{REAR_SPLIT_LINE}={}", self.rear_split.log())
    }

    /// The external controller connected, if any.
    pub fn controller(&self) -> Option<Controller> {
        self.connected
    }

    /// Reads `controller`'s set from now on (`pad_ports`), the standard
    /// one with `None`; whether the controller changed.
    pub fn set_controller(&mut self, controller: Option<Controller>) -> bool {
        if controller == self.connected {
            return false;
        }
        self.connected = controller;
        self.active = self.set_for(controller);
        true
    }

    /// Whether `controller` has a set of its own, not the standard one's.
    #[allow(dead_code)]
    pub fn has_own(&self, controller: Controller) -> bool {
        self.own[controller.index()].is_some()
    }

    /// A chord as the Controls pages name it for the set in use.
    pub fn label(&self, chord: Chord) -> String {
        chord.label_for(self.connected.is_some())
    }

    /// An input as the Controls pages name it for the set in use.
    pub fn input_label(&self, input: Input) -> &'static str {
        input.label_for(self.connected.is_some())
    }

    /// Every chord in use, driving's, the drag's and the menus', for
    /// `Taps::update`.
    pub fn all_chords(&self) -> Vec<Chord> {
        self.active.all_chords()
    }

    pub fn chord(&self, scheme: Scheme, action: Action) -> Option<Chord> {
        self.active.chord(scheme, action)
    }

    /// Whether `action`'s chord is down this frame.
    pub fn held(&self, scheme: Scheme, action: Action, pad: &PadState) -> bool {
        self.chord(scheme, action)
            .is_some_and(|chord| chord_down(chord, &self.active.bound(scheme), pad))
    }

    /// Whether `action`'s chord went down this frame (a shift's own, on its
    /// tap).
    pub fn pressed(
        &self,
        scheme: Scheme,
        action: Action,
        pad: &PadState,
        before: &PadState,
        taps: &Taps,
    ) -> bool {
        self.chord(scheme, action).is_some_and(|chord| {
            chord_pressed(chord, &self.active.bound(scheme), pad, before, taps)
        })
    }

    /// Gives `action` the `chord` in `scheme`. An action that had it takes
    /// `action`'s old chord, so no chord ever raises two actions; it is left
    /// unbound when `action` had none or had a touch panel's (never parked
    /// on a panel the player did not pick, runs 0326 to 0333). That action
    /// is returned.
    pub fn bind(&mut self, scheme: Scheme, action: Action, chord: Chord) -> Option<Action> {
        let displaced = self.active.bind(scheme, action, chord);
        self.store();
        displaced
    }

    /// Leaves `action` with no chord in `scheme` (item 131, ours: the
    /// buttons pages' Clear). A driving or drag action may have none, as the
    /// settings file's `none` gives; a menu action never does.
    pub fn clear(&mut self, scheme: Scheme, action: Action) {
        self.active.scheme_mut(scheme)[action.index()] = None;
        self.store();
    }

    pub fn is_default(&self, scheme: Scheme, action: Action) -> bool {
        self.chord(scheme, action) == self.base().chord(scheme, action)
    }

    /// `action=chord` for every action of `scheme` off its default, for the
    /// settings file and the run log.
    #[allow(dead_code)]
    pub fn changed(&self, scheme: Scheme) -> Vec<(Action, Option<Chord>)> {
        self.active.changed(&self.base(), scheme)
    }

    /// `scheme`'s actions and right stick back at the defaults of the set in
    /// use (the PS2 layout's, an external kind's on its buttons), the other
    /// scheme and the menus' untouched: Options > Controls' Reset to
    /// Default (ours).
    pub fn reset(&mut self, scheme: Scheme) {
        let base = self.base();
        self.active.reset(scheme, &base);
        self.store();
    }

    /// The menus' actions back at their defaults, the schemes untouched.
    pub fn reset_menus(&mut self) {
        self.active.menu = self.base().menu;
        self.store();
    }

    /// What `scheme`'s right stick does.
    pub fn right_stick(&self, scheme: Scheme) -> RightStick {
        self.active.stick[scheme.index()]
    }

    pub fn set_right_stick(&mut self, scheme: Scheme, stick: RightStick) {
        self.active.stick[scheme.index()] = stick;
        self.store();
    }

    /// The scheme's actions bound to nothing, in [`Action::ALL`]'s order.
    pub fn unbound(&self, scheme: Scheme) -> Vec<Action> {
        OFFERED
            .iter()
            .copied()
            .filter(|&action| self.chord(scheme, action).is_none())
            .collect()
    }

    /// The developer's actions unbound in every scheme (a public build's
    /// settings, [`Action::developer`]).
    pub fn clear_developer(&mut self) {
        for action in Action::ALL.into_iter().filter(|action| action.developer()) {
            for scheme in [Scheme::Driving, Scheme::Drag] {
                self.clear(scheme, action);
            }
        }
    }

    /// The default chord of `action` in `scheme` for the set in use.
    pub fn default_chord(&self, scheme: Scheme, action: Action) -> Option<Chord> {
        self.base().chord(scheme, action)
    }

    /// A menu action's chord.
    pub fn menu_chord(&self, action: MenuAction) -> Chord {
        self.active.menu[action.index()]
    }

    /// Gives a menu action the `chord`, swapping with the menu action that
    /// had it, which is returned; a menu action is never left without one.
    pub fn bind_menu(&mut self, action: MenuAction, chord: Chord) -> Option<MenuAction> {
        let displaced = self.active.bind_menu(action, chord);
        self.store();
        displaced
    }

    pub fn menu_is_default(&self, action: MenuAction) -> bool {
        self.menu_chord(action) == self.base().menu[action.index()]
    }

    /// The menu actions off their defaults.
    pub fn menu_changed(&self) -> Vec<(MenuAction, Chord)> {
        self.active.menu_changed(&self.base())
    }

    /// A chord as the port's key lines write it: the Controls pages' label,
    /// CROSS written X ("X choose", "SELECT+X").
    pub fn key_word(&self, chord: Chord) -> String {
        let word = |input: Input| match input {
            Input::Cross => "X",
            other => self.input_label(other),
        };
        match chord.shift {
            Some(shift) => format!("{}+{}", word(shift), word(chord.input)),
            None => word(chord.input).to_string(),
        }
    }

    /// A key line the port writes with the menus' own buttons ("UP/DOWN
    /// select   X choose   CIRCLE back", the World Map's "SQUARE
    /// Deactivate GPS"), each button word on the chord its menu action is
    /// bound to now (run 0336: the lines kept the defaults after a
    /// change). A word stays as written while its action keeps its button,
    /// so the defaults give the line back unchanged; START is no menu
    /// action and stays.
    pub fn menu_line(&self, line: &str) -> String {
        let mut out = String::with_capacity(line.len());
        let mut word = String::new();
        let mut flush = |word: &mut String, out: &mut String| {
            let action = match word.as_str() {
                "UP" => Some(MenuAction::Up),
                "DOWN" => Some(MenuAction::Down),
                "LEFT" => Some(MenuAction::Left),
                "RIGHT" => Some(MenuAction::Right),
                "X" => Some(MenuAction::Accept),
                "CIRCLE" | "O" => Some(MenuAction::Back),
                "TRIANGLE" => Some(MenuAction::BackToo),
                "SQUARE" => Some(MenuAction::Option),
                "L" => Some(MenuAction::Previous),
                "R" => Some(MenuAction::Next),
                _ => None,
            };
            match action {
                Some(action) if self.menu_chord(action) != action.default_chord() => {
                    out.push_str(&self.key_word(self.menu_chord(action)));
                }
                _ => out.push_str(word),
            }
            word.clear();
        };
        for c in line.chars() {
            if c.is_ascii_alphanumeric() {
                word.push(c);
            } else {
                flush(&mut word, &mut out);
                out.push(c);
            }
        }
        flush(&mut word, &mut out);
        out
    }

    /// The button word of `action`'s chord in `scheme` ([`Self::key_word`]),
    /// none while it is unbound: what a prompt names for it (run 0336).
    pub fn action_word(&self, scheme: Scheme, action: Action) -> Option<String> {
        self.chord(scheme, action).map(|chord| self.key_word(chord))
    }

    /// Whether CROSS also engages while a race's, a shoot's or a door's
    /// notice is up and the car all but stands (run 0195's ask, beside the
    /// Interact binding): only while plain CROSS drives nothing that acts at
    /// a stand in `scheme`, unbound or the older layout's handbrake. On the
    /// PS2 layout's CROSS, Accelerate, it does not: pulling away from a
    /// door opened the door (run 0328).
    pub fn cross_engages(&self, scheme: Scheme) -> bool {
        let cross = Chord::plain(Input::Cross);
        Action::ALL
            .into_iter()
            .filter(|&action| self.chord(scheme, action) == Some(cross))
            .all(|action| matches!(action, Action::Handbrake | Action::Engage))
    }

    /// Whether a menu action's chord is down this frame: the button a shop
    /// reads both edges of (`shop_purge`).
    pub fn held_menu(&self, action: MenuAction, pad: &PadState) -> bool {
        chord_down(self.menu_chord(action), &self.active.menu, pad)
    }

    /// The buttons the menus test, set for each menu action whose chord went
    /// down this frame. With the defaults it is the buttons pressed.
    pub fn pressed_menu(&self, pad: &PadState, before: &PadState, taps: &Taps) -> u32 {
        let bound = self.active.menu.to_vec();
        MenuAction::ALL
            .into_iter()
            .filter(|&action| chord_pressed(self.menu_chord(action), &bound, pad, before, taps))
            .fold(pad.clicked, |mask, action| mask | action.button())
    }

    /// Sets one binding from its settings file line,
    /// `bind.<action>=<chord>`, the drag's as `bind.drag_<action>`, or
    /// `none` (a driving action's only); an external controller kind's as
    /// `bind.pad_<kind>.<action>=<chord>`, with `bind.pad_<kind>=own` its
    /// set's own mark; anything else is refused whole.
    pub fn apply_line(&mut self, action: &str, value: &str) -> bool {
        if let Some(index) = REAR_ZONE_LINES.iter().position(|&name| name == action) {
            return Zone::from_log(value)
                .filter(|zone| zone.valid())
                .map(|zone| self.rear_two[index] = zone)
                .is_some();
        }
        if let Some(index) = REAR_FOUR_LINES.iter().position(|&name| name == action) {
            return Zone::from_log(value)
                .filter(|zone| zone.valid())
                .map(|zone| self.rear_four[index] = zone)
                .is_some();
        }
        if action == REAR_SPLIT_LINE {
            return rear_zones::Split::from_log(value)
                .map(|split| self.rear_split = split)
                .is_some();
        }
        let taken = match action.strip_prefix(PAD_PREFIX) {
            Some(rest) => {
                let (kind, line) = match rest.split_once('.') {
                    Some((kind, line)) => (kind, Some(line)),
                    None => (rest, None),
                };
                let Some(kind) = Controller::from_log(kind) else {
                    return false;
                };
                // Against the defaults the file was written with.
                let base = self.file_base.for_controller();
                match line {
                    None if value != "own" => return false,
                    None => {
                        self.own[kind.index()].get_or_insert(base);
                        true
                    }
                    Some(line) => {
                        let mut set = self.own[kind.index()].unwrap_or(base);
                        let taken = set.apply_line(line, value);
                        if taken {
                            self.own[kind.index()] = Some(set);
                        }
                        taken
                    }
                }
            }
            None => self.standard.apply_line(action, value),
        };
        self.active = self.set_for(self.connected);
        taken
    }

    /// The settings file's lines for every binding off its default: the
    /// standard set's, then each kind's own set's.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = self.standard.lines(&Set::default());
        for (index, zone) in self.rear_two.iter().enumerate() {
            if *zone != rear_zones::DEFAULT[index] {
                lines.push(format!("{}={}", REAR_ZONE_LINES[index], zone.log()));
            }
        }
        for (index, zone) in self.rear_four.iter().enumerate() {
            if *zone != rear_zones::DEFAULT_FOUR[index] {
                lines.push(format!("{}={}", REAR_FOUR_LINES[index], zone.log()));
            }
        }
        if self.rear_split != rear_zones::Split::Two {
            lines.push(self.rear_split_line());
        }
        let base = Set::default().for_controller();
        for kind in Controller::ALL {
            if let Some(set) = self.own[kind.index()] {
                let name = format!("{PAD_PREFIX}{}", kind.log());
                lines.push(format!("{name}=own"));
                lines.extend(
                    set.lines(&base)
                        .into_iter()
                        .map(|line| format!("{name}.{line}")),
                );
            }
        }
        lines
    }

    /// Every binding of the set in use as `action=chord`, for the run log.
    pub fn summary(&self) -> String {
        let none = |chord: Option<Chord>| chord.map_or("none".to_string(), Chord::log);
        self.connected
            .map(|kind| format!("{PAD_PREFIX}{}", kind.log()))
            .into_iter()
            .chain(Action::ALL.into_iter().map(|action| {
                format!(
                    "{}={}",
                    action.log(),
                    none(self.chord(Scheme::Driving, action))
                )
            }))
            .chain(Action::ALL.into_iter().map(|action| {
                format!(
                    "{DRAG_PREFIX}{}={}",
                    action.log(),
                    none(self.chord(Scheme::Drag, action))
                )
            }))
            .chain(
                MenuAction::ALL
                    .into_iter()
                    .map(|action| format!("{}={}", action.log(), self.menu_chord(action).log())),
            )
            .chain([Scheme::Driving, Scheme::Drag].map(|scheme| {
                let prefix = if scheme == Scheme::Drag {
                    DRAG_PREFIX
                } else {
                    ""
                };
                format!("{prefix}{RIGHT_STICK}={}", self.right_stick(scheme).log())
            }))
            .chain([self.rear_split_line()])
            .chain((0..self.rear_zones().len()).map(|index| self.rear_zone_line(index)))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRIVING: Scheme = Scheme::Driving;

    fn pad(inputs: &[Input]) -> PadState {
        let mut state = PadState::default();
        for &input in inputs {
            match input {
                Input::FrontTouch => state.front_touch = true,
                other => match other.rear_zone() {
                    Some(zone) => state.rear[zone] = true,
                    None => state.buttons |= other.mask().unwrap(),
                },
            }
        }
        state
    }

    fn plain(input: Input) -> Option<Chord> {
        Some(Chord::plain(input))
    }

    /// The Controls page's order: the PC's controller screen's (`0x4DBA50`)
    /// for the original's actions, the runtime's after; each action at its
    /// own index, which the bindings' arrays are kept by.
    #[test]
    fn the_actions_are_in_the_originals_order() {
        assert_eq!(
            Action::ALL[..15],
            [
                Action::Throttle,
                Action::BackReverse,
                Action::ShiftUp,
                Action::ShiftDown,
                Action::Handbrake,
                Action::Nitrous,
                Action::Camera,
                Action::LookBack,
                Action::Engage,
                Action::WorldMap,
                Action::ReadSms,
                Action::CareerStats,
                Action::ResetCar,
                Action::HydraulicPressure,
                Action::HydraulicBounce,
            ]
        );
        for action in &Action::ALL[..15] {
            assert!(crate::options_canon::ACTION_LABELS
                .iter()
                .any(|(a, _)| a == action));
        }
        let own: Vec<&str> = Action::ALL.iter().filter_map(|a| a.own_name()).collect();
        assert_eq!(
            own,
            ["Headlights", "Test mark", "Overlay", "Developer view"]
        );
        for (at, action) in Action::ALL.into_iter().enumerate() {
            assert_eq!(action.index(), at);
            assert_eq!(Action::from_log(action.log()), Some(action));
        }
        let canon = Action::ALL.iter().position(|a| !a.canon()).unwrap();
        assert!(Action::ALL[canon..].iter().all(|a| !a.canon()));
    }

    /// The PS2 release's layout on the Vita's buttons (the Author's request
    /// of 2026-12-11): every action where the module's note puts it.
    #[test]
    #[cfg(not(feature = "public"))] // the development build's pages or bindings
    fn the_defaults_are_the_ps2_layout() {
        let bindings = Bindings::default();
        let select = |input| Some(Chord::shifted(Input::Select, input));
        for (action, chord) in [
            (Action::Throttle, plain(Input::Cross)),
            (Action::BackReverse, plain(Input::Square)),
            (Action::Camera, plain(Input::Triangle)),
            (Action::LookBack, plain(Input::Circle)),
            (Action::Handbrake, plain(Input::R)),
            (Action::Nitrous, plain(Input::L)),
            (Action::ShiftUp, None),
            (Action::ShiftDown, None),
            (Action::Engage, plain(Input::Up)),
            (Action::CareerStats, plain(Input::Down)),
            (Action::ReadSms, plain(Input::Right)),
            (Action::WorldMap, plain(Input::Left)),
            (Action::ResetCar, plain(Input::Select)),
            (Action::HydraulicPressure, None),
            (Action::HydraulicBounce, None),
            (Action::Headlights, None),
            (Action::Mark, select(Input::Square)),
            (Action::Overlay, select(Input::Triangle)),
            (Action::DevView, select(Input::Circle)),
        ] {
            assert_eq!(bindings.chord(DRIVING, action), chord, "{action:?}");
        }
        // The drag's: shifting on the shoulders, the nitrous on CIRCLE.
        for (action, chord) in [
            (Action::Throttle, plain(Input::Cross)),
            (Action::BackReverse, plain(Input::Square)),
            (Action::ShiftUp, plain(Input::R)),
            (Action::ShiftDown, plain(Input::L)),
            (Action::Nitrous, plain(Input::Circle)),
            (Action::Handbrake, None),
            (Action::LookBack, None),
            (Action::Camera, plain(Input::Triangle)),
        ] {
            assert_eq!(bindings.chord(Scheme::Drag, action), chord, "{action:?}");
        }
        // Every chord one action's in each scheme, and all at their default.
        for scheme in [DRIVING, Scheme::Drag] {
            let mut seen = std::collections::HashSet::new();
            for action in Action::ALL {
                if let Some(chord) = bindings.chord(scheme, action) {
                    assert!(seen.insert(chord), "{scheme:?} {action:?} shares an input");
                }
                assert!(bindings.is_default(scheme, action));
            }
            assert_eq!(bindings.right_stick(scheme), RightStick::Pedals);
        }
        assert_eq!(
            bindings.unbound(DRIVING),
            vec![
                Action::ShiftUp,
                Action::ShiftDown,
                Action::HydraulicPressure,
                Action::HydraulicBounce,
                Action::Headlights
            ]
        );
        assert!(bindings.lines().is_empty());
        // The menus' as they were.
        assert!(MenuAction::ALL
            .iter()
            .all(|&action| bindings.menu_chord(action) == action.default_chord()));
    }

    /// The runtime's buttons before the PS2 layout, which a settings file
    /// without the layout's mark is read against: all different, the
    /// drag's as driving's, the right stick the look round.
    #[test]
    fn the_legacy_defaults_are_the_runtimes_earlier_buttons() {
        let bindings = Bindings::legacy();
        assert_eq!(bindings.chord(DRIVING, Action::Throttle), plain(Input::R));
        assert_eq!(
            bindings.chord(DRIVING, Action::Nitrous),
            plain(Input::RearZone2)
        );
        assert_eq!(bindings.chord(DRIVING, Action::Mark), plain(Input::Square));
        assert_eq!(
            bindings.chord(DRIVING, Action::DevView),
            Some(Chord::shifted(Input::Select, Input::Triangle))
        );
        let mut seen = std::collections::HashSet::new();
        for action in Action::ALL {
            if let Some(chord) = bindings.chord(DRIVING, action) {
                assert!(seen.insert(chord), "{action:?} shares an input");
            }
            assert_eq!(
                bindings.chord(Scheme::Drag, action),
                bindings.chord(DRIVING, action)
            );
        }
        assert_eq!(bindings.right_stick(DRIVING), RightStick::Look);
        assert!(!bindings.is_default(DRIVING, Action::Throttle));
    }

    #[test]
    fn binding_a_taken_input_swaps_the_two() {
        let mut bindings = Bindings::default();
        // Nitrous onto SQUARE, which the brake had: the brake takes L.
        let displaced = bindings.bind(DRIVING, Action::Nitrous, Chord::plain(Input::Square));
        assert_eq!(displaced, Some(Action::BackReverse));
        assert_eq!(
            bindings.chord(DRIVING, Action::Nitrous),
            plain(Input::Square)
        );
        assert_eq!(
            bindings.chord(DRIVING, Action::BackReverse),
            plain(Input::L)
        );
        assert_eq!(
            bindings.changed(DRIVING),
            vec![
                (Action::BackReverse, plain(Input::L)),
                (Action::Nitrous, plain(Input::Square)),
            ]
        );
        // Onto a free chord, nothing else moves.
        let free = Chord::shifted(Input::Select, Input::Up);
        assert_eq!(bindings.bind(DRIVING, Action::LookBack, free), None);
        assert_eq!(bindings.chord(DRIVING, Action::LookBack), Some(free));
        // An unbound action taking a bound chord leaves the other unbound.
        assert_eq!(
            bindings.bind(DRIVING, Action::Headlights, Chord::plain(Input::Down)),
            Some(Action::CareerStats)
        );
        assert_eq!(bindings.chord(DRIVING, Action::CareerStats), None);
    }

    /// Clear (item 131): the action keeps no chord in its scheme only, the
    /// settings file says `none` for it, and binding it again works.
    #[test]
    fn clearing_an_action_leaves_it_unbound() {
        let mut bindings = Bindings::default();
        bindings.clear(Scheme::Drag, Action::Nitrous);
        assert_eq!(bindings.chord(Scheme::Drag, Action::Nitrous), None);
        assert_eq!(bindings.chord(DRIVING, Action::Nitrous), plain(Input::L));
        assert_eq!(
            bindings.changed(Scheme::Drag),
            vec![(Action::Nitrous, None)]
        );
        assert_eq!(bindings.lines(), vec!["drag_nitrous=none"]);
        assert!(bindings.unbound(Scheme::Drag).contains(&Action::Nitrous));
        let pad = pad(&[Input::Circle]);
        assert!(!bindings.held(Scheme::Drag, Action::Nitrous, &pad));
        assert_eq!(
            bindings.bind(Scheme::Drag, Action::Nitrous, Chord::plain(Input::Circle)),
            None
        );
        assert!(bindings.is_default(Scheme::Drag, Action::Nitrous));
    }

    /// Reset to Default (ours): one scheme back at the PS2 layout's, the
    /// other and the menus' as they were; the menus' on their own.
    #[test]
    fn reset_takes_one_scheme_back() {
        let mut bindings = Bindings::default();
        bindings.bind(DRIVING, Action::Nitrous, Chord::plain(Input::Square));
        bindings.set_right_stick(DRIVING, RightStick::Look);
        bindings.clear(Scheme::Drag, Action::ShiftUp);
        bindings.bind_menu(MenuAction::Accept, Chord::plain(Input::Circle));
        bindings.reset(DRIVING);
        assert!(Action::ALL
            .iter()
            .all(|&action| bindings.is_default(DRIVING, action)));
        assert_eq!(bindings.right_stick(DRIVING), RightStick::Pedals);
        assert_eq!(bindings.chord(Scheme::Drag, Action::ShiftUp), None);
        assert!(!bindings.menu_is_default(MenuAction::Accept));
        bindings.reset_menus();
        assert!(bindings.menu_is_default(MenuAction::Accept));
        assert_eq!(bindings.chord(Scheme::Drag, Action::ShiftUp), None);
        bindings.reset(Scheme::Drag);
        assert!(bindings.lines().is_empty());
        // A file's earlier buttons, reset: the PS2's.
        let mut legacy = Bindings::legacy();
        legacy.reset(DRIVING);
        assert_eq!(legacy.chord(DRIVING, Action::Throttle), plain(Input::Cross));
        assert_eq!(
            legacy.chord(Scheme::Drag, Action::Throttle),
            plain(Input::R)
        );
    }

    #[test]
    fn a_pad_reads_through_the_bindings() {
        let bindings = Bindings::default();
        let taps = Taps::default();
        let before = PadState::default();
        let now = pad(&[Input::Cross, Input::Triangle, Input::L]);
        assert!(bindings.held(DRIVING, Action::Throttle, &now));
        assert!(bindings.held(DRIVING, Action::Nitrous, &now));
        assert!(!bindings.held(DRIVING, Action::BackReverse, &now));
        assert!(bindings.pressed(DRIVING, Action::Camera, &now, &before, &taps));
        assert!(!bindings.pressed(DRIVING, Action::Camera, &now, &now, &taps));
        assert_eq!(now.newly_down(&before), Some(Input::Cross));
    }

    /// The PS2 layout's SELECT: Reset Car on its release when nothing was
    /// pressed with it; with SQUARE the test mark, with TRIANGLE the
    /// overlay, and then no reset, no brake and no camera.
    #[test]
    #[cfg(not(feature = "public"))] // the development build's pages or bindings
    fn select_resets_on_its_release_and_shifts_the_marks() {
        let bindings = Bindings::default();
        let mut taps = Taps::default();
        let mut before = PadState::default();
        let mut step = |now: PadState| {
            taps.update(&now, &before, &bindings.all_chords());
            let read = [
                bindings.pressed(DRIVING, Action::ResetCar, &now, &before, &taps),
                bindings.pressed(DRIVING, Action::Mark, &now, &before, &taps),
                bindings.pressed(DRIVING, Action::Overlay, &now, &before, &taps),
                bindings.held(DRIVING, Action::BackReverse, &now),
                bindings.pressed(DRIVING, Action::Camera, &now, &before, &taps),
            ];
            before = now;
            read
        };
        let none = [false; 5];
        // SELECT tapped: the reset on the release.
        assert_eq!(step(pad(&[Input::Select])), none);
        assert_eq!(step(pad(&[])), [true, false, false, false, false]);
        // SELECT and SQUARE: the mark, no brake, no reset.
        assert_eq!(step(pad(&[Input::Select])), none);
        assert_eq!(
            step(pad(&[Input::Select, Input::Square])),
            [false, true, false, false, false]
        );
        assert_eq!(step(pad(&[Input::Select])), none);
        assert_eq!(step(pad(&[])), none);
        // SELECT and TRIANGLE: the overlay, not the camera.
        assert_eq!(step(pad(&[Input::Select])), none);
        assert_eq!(
            step(pad(&[Input::Select, Input::Triangle])),
            [false, false, true, false, false]
        );
        assert_eq!(step(pad(&[])), none);
        // SQUARE alone brakes; TRIANGLE alone is the camera.
        assert_eq!(
            step(pad(&[Input::Square])),
            [false, false, false, true, false]
        );
        assert_eq!(
            step(pad(&[Input::Triangle])),
            [false, false, false, false, true]
        );
    }

    /// SELECT held shifts CROSS to Nitrous, and UP to Headlights; CROSS
    /// alone stays the handbrake, and SELECT alone, the overlay, goes on its
    /// tap only (ours: more actions than buttons). The earlier buttons'.
    #[test]
    fn a_shift_gives_an_input_a_second_meaning() {
        let mut bindings = Bindings::legacy();
        bindings.bind(
            DRIVING,
            Action::Nitrous,
            Chord::shifted(Input::Select, Input::Cross),
        );
        bindings.bind(
            DRIVING,
            Action::Headlights,
            Chord::shifted(Input::Select, Input::Up),
        );
        let mut taps = Taps::default();
        let mut before = PadState::default();
        let step = |now: PadState, taps: &mut Taps, before: &mut PadState| {
            taps.update(&now, before, &bindings.all_chords());
            let read = (
                bindings.held(DRIVING, Action::Handbrake, &now),
                bindings.held(DRIVING, Action::Nitrous, &now),
                bindings.pressed(DRIVING, Action::Headlights, &now, before, taps),
                bindings.pressed(DRIVING, Action::Overlay, &now, before, taps),
                bindings.pressed(DRIVING, Action::ShiftUp, &now, before, taps),
            );
            *before = now;
            read
        };
        // CROSS alone: the handbrake.
        assert_eq!(
            step(pad(&[Input::Cross]), &mut taps, &mut before),
            (true, false, false, false, false)
        );
        step(pad(&[]), &mut taps, &mut before);
        // SELECT then CROSS: nitrous, not the handbrake; no overlay on the
        // release.
        assert_eq!(
            step(pad(&[Input::Select]), &mut taps, &mut before),
            (false, false, false, false, false)
        );
        assert_eq!(
            step(pad(&[Input::Select, Input::Cross]), &mut taps, &mut before),
            (false, true, false, false, false)
        );
        step(pad(&[Input::Select]), &mut taps, &mut before);
        assert_eq!(
            step(pad(&[]), &mut taps, &mut before),
            (false, false, false, false, false)
        );
        // SELECT then UP: the headlights once, not Shift Up.
        step(pad(&[Input::Select]), &mut taps, &mut before);
        assert_eq!(
            step(pad(&[Input::Select, Input::Up]), &mut taps, &mut before),
            (false, false, true, false, false)
        );
        assert_eq!(
            step(pad(&[Input::Select, Input::Up]), &mut taps, &mut before),
            (false, false, false, false, false)
        );
        step(pad(&[]), &mut taps, &mut before);
        // UP alone: Shift Up.
        assert_eq!(
            step(pad(&[Input::Up]), &mut taps, &mut before),
            (false, false, false, false, true)
        );
        step(pad(&[]), &mut taps, &mut before);
        // SELECT tapped alone: the overlay, on the release.
        assert_eq!(
            step(pad(&[Input::Select]), &mut taps, &mut before),
            (false, false, false, false, false)
        );
        assert_eq!(
            step(pad(&[]), &mut taps, &mut before),
            (false, false, false, true, false)
        );
    }

    /// The drag's scheme moves on its own, and its lines carry their prefix.
    #[test]
    fn the_drags_scheme_is_its_own() {
        let mut bindings = Bindings::default();
        assert!(bindings.apply_line("drag_shift_up", "cross"));
        assert_eq!(
            bindings.chord(Scheme::Drag, Action::ShiftUp),
            plain(Input::Cross)
        );
        // The throttle had CROSS in the drag's scheme and takes R there.
        assert_eq!(
            bindings.chord(Scheme::Drag, Action::Throttle),
            plain(Input::R)
        );
        assert!(Action::ALL
            .iter()
            .all(|&action| bindings.is_default(DRIVING, action)));
        assert_eq!(
            bindings.lines(),
            vec!["drag_throttle=r", "drag_shift_up=cross"]
        );
        assert_eq!(
            Target::Drag(Action::Nitrous).log(),
            "drag_nitrous".to_string()
        );
    }

    /// The right stick per scheme: its lines off the default, read back,
    /// anything else refused.
    #[test]
    fn the_right_stick_round_trips() {
        let mut bindings = Bindings::default();
        bindings.set_right_stick(Scheme::Drag, RightStick::Look);
        assert_eq!(bindings.lines(), vec!["drag_right_stick=look"]);
        let mut read = Bindings::default();
        assert!(read.apply_line("drag_right_stick", "look"));
        assert_eq!(read, bindings);
        assert!(!read.apply_line("right_stick", "pedal"));
        assert_eq!(read.right_stick(DRIVING), RightStick::Pedals);
        assert!(read.summary().contains("drag_right_stick=look"));
    }

    /// Run 0103's bindings, Shift Up on LEFT+R and Shift Down on LEFT+L
    /// with the headlights on LEFT: the trigger first and LEFT after it is
    /// the chord, once, and LEFT's release toggles nothing; LEFT tapped
    /// alone, or with the throttle held, toggles the headlights.
    #[test]
    fn a_shift_pressed_after_its_input_is_no_tap() {
        let mut bindings = Bindings::legacy();
        bindings.bind(
            DRIVING,
            Action::ShiftUp,
            Chord::shifted(Input::Left, Input::R),
        );
        bindings.bind(
            DRIVING,
            Action::ShiftDown,
            Chord::shifted(Input::Left, Input::L),
        );
        let chords = bindings.all_chords();
        let mut taps = Taps::default();
        let mut before = PadState::default();
        let mut step = |now: PadState| {
            taps.update(&now, &before, &chords);
            let read = (
                bindings.pressed(DRIVING, Action::ShiftUp, &now, &before, &taps),
                bindings.pressed(DRIVING, Action::Headlights, &now, &before, &taps),
            );
            before = now;
            read
        };
        assert_eq!(step(pad(&[Input::R])), (false, false));
        assert_eq!(step(pad(&[Input::R, Input::Left])), (true, false));
        assert_eq!(step(pad(&[Input::R])), (false, false));
        assert_eq!(step(pad(&[])), (false, false));
        // LEFT first, then R: the chord, and no headlights.
        assert_eq!(step(pad(&[Input::Left])), (false, false));
        assert_eq!(step(pad(&[Input::Left, Input::R])), (true, false));
        assert_eq!(step(pad(&[Input::Left])), (false, false));
        assert_eq!(step(pad(&[])), (false, false));
        // LEFT tapped alone, then with the throttle held.
        assert_eq!(step(pad(&[Input::Left])), (false, false));
        assert_eq!(step(pad(&[])), (false, true));
        assert_eq!(step(pad(&[Input::Cross])), (false, false));
        assert_eq!(step(pad(&[Input::Cross, Input::Left])), (false, false));
        assert_eq!(step(pad(&[Input::Cross])), (false, true));
    }

    /// The menus' scheme reads as the buttons they test; moved, the moved
    /// input raises the menu's button and the swapped action keeps one.
    #[test]
    fn the_menus_read_their_buttons_through_their_own_scheme() {
        let mut bindings = Bindings::default();
        let taps = Taps::default();
        let before = PadState::default();
        let cross = pad(&[Input::Cross]);
        assert_eq!(bindings.pressed_menu(&cross, &before, &taps), CTRL_CROSS);
        assert_eq!(bindings.pressed_menu(&cross, &cross, &taps), 0);
        // Accept onto CIRCLE: Back takes CROSS.
        assert_eq!(
            bindings.bind_menu(MenuAction::Accept, Chord::plain(Input::Circle)),
            Some(MenuAction::Back)
        );
        assert_eq!(
            bindings.menu_chord(MenuAction::Back),
            Chord::plain(Input::Cross)
        );
        let circle = pad(&[Input::Circle]);
        assert_eq!(bindings.pressed_menu(&circle, &before, &taps), CTRL_CROSS);
        assert_eq!(bindings.pressed_menu(&cross, &before, &taps), CTRL_CIRCLE);
        // The driving scheme does not move with it.
        assert!(Action::ALL
            .iter()
            .all(|&action| bindings.is_default(DRIVING, action)));
        // The touch panels can take a menu action.
        bindings.bind_menu(MenuAction::Option, Chord::plain(Input::RearZone2));
        let touch = pad(&[Input::RearZone2]);
        assert_eq!(bindings.pressed_menu(&touch, &before, &taps), CTRL_SQUARE);
        assert!(bindings.apply_line("menu_next", "select"));
        assert_eq!(
            bindings.menu_chord(MenuAction::Next),
            Chord::plain(Input::Select)
        );
        assert!(!bindings.apply_line("menu_next", "none"));
        // A chord in the menus' scheme.
        assert!(bindings.apply_line("menu_previous", "select+l"));
        let shifted = pad(&[Input::Select, Input::L]);
        let select = pad(&[Input::Select]);
        assert_eq!(
            bindings.pressed_menu(&shifted, &select, &taps),
            CTRL_LTRIGGER
        );
    }

    #[test]
    fn a_saved_line_sets_or_is_refused() {
        let mut bindings = Bindings::legacy();
        assert!(bindings.apply_line("nitrous", "circle"));
        assert_eq!(
            bindings.chord(DRIVING, Action::Nitrous),
            plain(Input::Circle)
        );
        // Circle's function left unbound, not parked on the rear touchpad
        // nitrous had (runs 0326 to 0333); a file's own line binds it.
        assert_eq!(bindings.chord(DRIVING, Action::ResetCar), None);
        assert!(bindings.apply_line("reset", "rear_touch"));
        assert_eq!(
            bindings.chord(DRIVING, Action::ResetCar),
            plain(Input::RearZone2)
        );
        assert!(!bindings.apply_line("warp", "circle"));
        assert!(!bindings.apply_line("nitrous", "start"));
        assert!(!bindings.apply_line("nitrous", "select+select"));
        assert!(bindings.apply_line("look_back", "none"));
        assert_eq!(bindings.chord(DRIVING, Action::LookBack), None);
        assert!(bindings.apply_line("headlights", "select+up"));
        assert_eq!(
            bindings.chord(DRIVING, Action::Headlights),
            Some(Chord::shifted(Input::Select, Input::Up))
        );
        assert_eq!(
            Chord::from_log(&Chord::shifted(Input::L, Input::Square).log()),
            Some(Chord::shifted(Input::L, Input::Square))
        );
    }

    /// A front touch's press (`fe_touch`) is the menus' whatever the
    /// bindings: Accept on X stays Accept with Accept moved to SQUARE.
    #[test]
    fn a_touch_press_is_the_menus() {
        let mut bindings = Bindings::default();
        bindings.bind_menu(MenuAction::Accept, Chord::plain(Input::Square));
        let taps = Taps::default();
        let clicked = PadState {
            clicked: MenuAction::Accept.button(),
            ..PadState::default()
        };
        let pressed = bindings.pressed_menu(&clicked, &PadState::default(), &taps);
        assert_eq!(pressed, CTRL_CROSS);
        assert_eq!(
            bindings.pressed_menu(&PadState::default(), &PadState::default(), &taps),
            0
        );
    }

    /// An external controller's four own buttons: their bits, their
    /// names, and L and R named L1 and R1 in its set.
    #[test]
    fn a_controllers_own_buttons_read_and_name() {
        let now = pad(&[Input::L2, Input::R3]);
        assert_eq!(now.buttons, CTRL_L2 | CTRL_R3);
        assert!(now.is_down(Input::L2) && !now.is_down(Input::L));
        assert_eq!(now.newly_down(&PadState::default()), Some(Input::L2));
        for input in Input::ALL {
            assert_eq!(Input::from_log(input.log()), Some(input));
        }
        assert_eq!(
            Chord::from_log("l2+r3"),
            Some(Chord::shifted(Input::L2, Input::R3))
        );
        let chord = Chord::shifted(Input::L, Input::R2);
        assert_eq!(chord.label(), "L+R2");
        assert_eq!(chord.label_for(true), "L1+R2");
        // No handheld bit is one of the four.
        let handheld = Input::ALL[..13]
            .iter()
            .filter_map(|input| input.mask())
            .fold(0, |mask, bit| mask | bit);
        assert_eq!(handheld & (CTRL_L2 | CTRL_R2 | CTRL_L3 | CTRL_R3), 0);
        assert_eq!(handheld & CTRL_START, 0);
    }

    /// A kind never mapped reads the standard set with the touch panels'
    /// actions on L2 and R2: the PS2's own Shift Down and Shift Up.
    #[test]
    fn a_controller_starts_from_the_standard_set_on_its_buttons() {
        let mut bindings = Bindings::default();
        assert!(bindings.set_controller(Some(Controller::Ds4)));
        assert_eq!(bindings.controller(), Some(Controller::Ds4));
        assert_eq!(bindings.chord(DRIVING, Action::ShiftUp), plain(Input::R2));
        assert_eq!(bindings.chord(DRIVING, Action::ShiftDown), plain(Input::L2));
        assert_eq!(
            bindings.chord(DRIVING, Action::Throttle),
            plain(Input::Cross)
        );
        assert!(Action::ALL
            .iter()
            .all(|&action| bindings.is_default(DRIVING, action)));
        assert!(!bindings.has_own(Controller::Ds4));
        assert_eq!(bindings.label(Chord::plain(Input::R)), "R1");
        let held = pad(&[Input::R2]);
        assert!(bindings.held(DRIVING, Action::ShiftUp, &held));
        // A touch chord whose pad chord is taken stays on the panel.
        let mut taken = Bindings::default();
        taken.bind(DRIVING, Action::ShiftUp, Chord::plain(Input::RearZone2));
        taken.bind(DRIVING, Action::Camera, Chord::plain(Input::R2));
        taken.set_controller(Some(Controller::Ds3));
        assert_eq!(
            taken.chord(DRIVING, Action::ShiftUp),
            plain(Input::RearZone2)
        );
        assert_eq!(taken.chord(DRIVING, Action::Camera), plain(Input::R2));
        // Reset on a kind: its defaults on its buttons.
        taken.reset(DRIVING);
        assert_eq!(taken.chord(DRIVING, Action::ShiftUp), plain(Input::R2));
        assert_eq!(taken.chord(DRIVING, Action::Camera), plain(Input::Triangle));
    }

    /// The Author's design: a controller's mapping is its own, kept per
    /// kind; while none is connected the standard one is read, untouched
    /// by the controller's changes, and the controller's comes back as it
    /// was left when that kind reconnects.
    #[test]
    fn each_kind_keeps_its_own_set_across_connections() {
        let mut bindings = Bindings::default();
        bindings.set_controller(Some(Controller::Ds4));
        bindings.bind(DRIVING, Action::Throttle, Chord::plain(Input::R2));
        assert!(bindings.has_own(Controller::Ds4));
        // Shift Up had R2 and takes the throttle's CROSS.
        assert_eq!(
            bindings.chord(DRIVING, Action::ShiftUp),
            plain(Input::Cross)
        );
        assert!(!bindings.is_default(DRIVING, Action::Throttle));
        // Bound back, the set is the standard one's again and follows it.
        bindings.bind(DRIVING, Action::Throttle, Chord::plain(Input::Cross));
        assert!(!bindings.has_own(Controller::Ds4));
        bindings.bind(DRIVING, Action::Throttle, Chord::plain(Input::R2));
        // Disconnected: the standard set, as it was.
        assert!(bindings.set_controller(None));
        assert_eq!(
            bindings.chord(DRIVING, Action::Throttle),
            plain(Input::Cross)
        );
        assert_eq!(bindings.chord(DRIVING, Action::ShiftUp), None);
        // A change to the standard set reaches a kind never mapped, not one
        // with its own.
        bindings.bind(DRIVING, Action::Camera, Chord::plain(Input::Select));
        bindings.set_controller(Some(Controller::Ds3));
        assert_eq!(
            bindings.chord(DRIVING, Action::Camera),
            plain(Input::Select)
        );
        bindings.set_controller(Some(Controller::Ds4));
        assert_eq!(bindings.chord(DRIVING, Action::Throttle), plain(Input::R2));
        assert_eq!(
            bindings.chord(DRIVING, Action::Camera),
            plain(Input::Triangle)
        );
        // The same kind again changes nothing.
        assert!(!bindings.set_controller(Some(Controller::Ds4)));
    }

    /// A kind's set in the settings file: its mark, then its lines off its
    /// own defaults; read back into the same sets, the standard one in use.
    #[test]
    fn a_kinds_set_round_trips_through_its_lines() {
        let mut bindings = Bindings::default();
        bindings.bind(DRIVING, Action::Camera, Chord::plain(Input::Select));
        bindings.set_controller(Some(Controller::Ds4));
        bindings.bind(DRIVING, Action::Throttle, Chord::plain(Input::R2));
        bindings.bind_menu(MenuAction::Accept, Chord::plain(Input::L3));
        bindings.set_controller(Some(Controller::Ds3));
        // Its set is the defaults on its buttons while the standard one is
        // not: its own, with no line but its mark.
        bindings.bind(DRIVING, Action::Camera, Chord::plain(Input::Triangle));
        assert_eq!(
            bindings.chord(DRIVING, Action::ResetCar),
            plain(Input::Select)
        );
        bindings.set_controller(None);
        let lines = bindings.lines();
        assert_eq!(
            lines,
            vec![
                "camera=select",
                "reset=triangle",
                "pad_ds3=own",
                "pad_ds4=own",
                "pad_ds4.throttle=r2",
                "pad_ds4.shift_up=cross",
                "pad_ds4.camera=select",
                "pad_ds4.reset=triangle",
                "pad_ds4.menu_accept=l3",
            ]
        );
        let mut read = Bindings::default();
        for line in &lines {
            let (key, value) = line.split_once('=').unwrap();
            assert!(read.apply_line(key, value), "{line}");
        }
        assert_eq!(read, bindings);
        read.set_controller(Some(Controller::Ds3));
        assert_eq!(read.chord(DRIVING, Action::Camera), plain(Input::Triangle));
        read.set_controller(Some(Controller::Ds4));
        assert_eq!(read.menu_chord(MenuAction::Accept), Chord::plain(Input::L3));
        assert!(!read.apply_line("pad_ps5.throttle", "r2"));
        assert!(!read.apply_line("pad_ds4", "yes"));
        assert!(!read.apply_line("pad_ds4.warp", "r2"));
    }

    /// A file of the earlier buttons read against them keeps its bindings,
    /// a kind's set included; written against the PS2's and read again,
    /// the same.
    #[test]
    fn a_legacy_files_lines_keep_their_bindings() {
        let mut legacy = Bindings::legacy();
        for (key, value) in [
            ("nitrous", "square"),
            // What the earlier swap moved there, as its file carries it.
            ("mark", "rear_touch"),
            ("drag_shift_up", "cross"),
            ("pad_ds4", "own"),
            ("pad_ds4.throttle", "r2"),
        ] {
            assert!(legacy.apply_line(key, value), "{key}");
        }
        assert_eq!(legacy.chord(DRIVING, Action::Nitrous), plain(Input::Square));
        assert_eq!(legacy.chord(DRIVING, Action::Mark), plain(Input::RearZone2));
        assert_eq!(legacy.chord(DRIVING, Action::Throttle), plain(Input::R));
        let lines = legacy.lines();
        let mut read = Bindings::default();
        for line in &lines {
            let (key, value) = line.split_once('=').unwrap();
            assert!(read.apply_line(key, value), "{line}");
        }
        for scheme in [DRIVING, Scheme::Drag] {
            for action in Action::ALL {
                assert_eq!(
                    read.chord(scheme, action),
                    legacy.chord(scheme, action),
                    "{scheme:?} {action:?}"
                );
            }
            assert_eq!(read.right_stick(scheme), RightStick::Look);
        }
        read.set_controller(Some(Controller::Ds4));
        legacy.set_controller(Some(Controller::Ds4));
        for action in Action::ALL {
            assert_eq!(read.chord(DRIVING, action), legacy.chord(DRIVING, action));
        }
    }

    /// Run 0328: with Accelerate on CROSS, the PS2 layout's, CROSS pulling
    /// away from a door must not open it; the Interact binding (UP) does.
    /// The older layout's CROSS, the handbrake, still engages at a stand
    /// (run 0195), and so does a CROSS bound to nothing.
    #[test]
    fn cross_engages_only_where_it_drives_nothing_at_a_stand() {
        let mut bindings = Bindings::default();
        assert_eq!(
            bindings.chord(DRIVING, Action::Throttle),
            plain(Input::Cross)
        );
        assert_eq!(bindings.chord(DRIVING, Action::Engage), plain(Input::Up));
        assert!(!bindings.cross_engages(DRIVING));
        assert!(Bindings::legacy().cross_engages(DRIVING));
        bindings.clear(DRIVING, Action::Throttle);
        assert!(bindings.cross_engages(DRIVING));
        bindings.bind(DRIVING, Action::Nitrous, Chord::plain(Input::Cross));
        assert!(!bindings.cross_engages(DRIVING));
        bindings.bind(DRIVING, Action::Engage, Chord::plain(Input::Cross));
        assert!(bindings.cross_engages(DRIVING));
    }

    /// Run 0336: the key lines name the buttons the menu actions are bound
    /// to now; on the defaults a line comes back as written.
    #[test]
    fn a_key_line_follows_the_menu_bindings() {
        let lines = [
            "UP/DOWN select   X choose   CIRCLE back   START resume",
            "L/R colour slot   D-pad colour   X choose   CIRCLE back",
            "[X]   O",
            "SQUARE Deactivate GPS",
            "X or START skips after half a second",
        ];
        let mut bindings = Bindings::default();
        for line in lines {
            assert_eq!(bindings.menu_line(line), line);
        }
        // Accept onto TRIANGLE swaps BackToo onto CROSS; Previous onto
        // SELECT+L.
        bindings.bind_menu(MenuAction::Accept, Chord::plain(Input::Triangle));
        bindings.bind_menu(
            MenuAction::Previous,
            Chord::shifted(Input::Select, Input::L),
        );
        assert_eq!(
            bindings.menu_line(lines[0]),
            "UP/DOWN select   TRIANGLE choose   CIRCLE back   START resume"
        );
        assert_eq!(
            bindings.menu_line(lines[1]),
            "SELECT+L/R colour slot   D-pad colour   TRIANGLE choose   CIRCLE back"
        );
        assert_eq!(bindings.menu_line(lines[2]), "[TRIANGLE]   O");
        bindings.bind_menu(MenuAction::Back, Chord::plain(Input::Cross));
        assert_eq!(bindings.menu_line(lines[2]), "[TRIANGLE]   X");
        assert_eq!(
            bindings.key_word(Chord::shifted(Input::Select, Input::Cross)),
            "SELECT+X"
        );
    }

    /// Runs 0326 to 0333: rebinding the drag's nitrous, handbrake and camera
    /// in turn parked the handbrake on the rear touchpad, and a resting
    /// finger held its clutch through two drags. A swap now leaves the
    /// displaced action unbound rather than move it onto a touch panel;
    /// one onto a button still swaps.
    #[test]
    fn a_swap_never_parks_an_action_on_a_touch_panel() {
        let drag = Scheme::Drag;
        let mut bindings = Bindings::legacy();
        assert_eq!(
            bindings.chord(drag, Action::Nitrous),
            plain(Input::RearZone2)
        );
        bindings.bind(drag, Action::Handbrake, Chord::plain(Input::Circle));
        // drag_nitrous circle: the handbrake had it and nitrous the rear pad.
        assert_eq!(
            bindings.bind(drag, Action::Nitrous, Chord::plain(Input::Circle)),
            Some(Action::Handbrake)
        );
        assert_eq!(bindings.chord(drag, Action::Handbrake), None);
        bindings.bind(drag, Action::Handbrake, Chord::plain(Input::Triangle));
        bindings.bind(drag, Action::Camera, Chord::plain(Input::Triangle));
        for action in Action::ALL {
            assert_ne!(
                bindings.chord(drag, action),
                plain(Input::RearZone2),
                "{action:?}"
            );
        }
        assert_eq!(bindings.chord(drag, Action::Nitrous), plain(Input::Circle));
        assert_eq!(bindings.chord(drag, Action::Camera), plain(Input::Triangle));
        assert_eq!(bindings.chord(drag, Action::Handbrake), None);
        assert!(bindings.unbound(drag).contains(&Action::Handbrake));
        // From a button the displaced action still takes the old button; a
        // touch panel the player picks is kept.
        let mut bindings = Bindings::default();
        assert_eq!(
            bindings.bind(DRIVING, Action::Nitrous, Chord::plain(Input::Triangle)),
            Some(Action::Camera)
        );
        assert_eq!(bindings.chord(DRIVING, Action::Camera), plain(Input::L));
        bindings.bind(DRIVING, Action::ShiftUp, Chord::plain(Input::RearZone2));
        bindings.bind(DRIVING, Action::Nitrous, Chord::plain(Input::RearZone2));
        assert_eq!(
            bindings.chord(DRIVING, Action::Nitrous),
            plain(Input::RearZone2)
        );
        assert_eq!(
            bindings.chord(DRIVING, Action::ShiftUp),
            plain(Input::Triangle)
        );
        assert!(Chord::shifted(Input::FrontTouch, Input::Cross).touches());
        assert!(!Chord::plain(Input::Cross).touches());
    }

    /// Run 0336: the notices' Interact prompt names the button bound now,
    /// none while Interact is unbound.
    #[test]
    fn the_interact_prompt_names_its_bound_button() {
        let mut bindings = Bindings::default();
        assert_eq!(
            bindings.action_word(DRIVING, Action::Engage).as_deref(),
            Some("UP")
        );
        assert_eq!(
            Bindings::legacy()
                .action_word(DRIVING, Action::Engage)
                .as_deref(),
            Some("RIGHT")
        );
        bindings.bind(DRIVING, Action::Engage, Chord::plain(Input::Triangle));
        assert_eq!(
            bindings.action_word(DRIVING, Action::Engage).as_deref(),
            Some("TRIANGLE")
        );
        bindings.bind(
            DRIVING,
            Action::Engage,
            Chord::shifted(Input::Select, Input::Cross),
        );
        assert_eq!(
            bindings.action_word(DRIVING, Action::Engage).as_deref(),
            Some("SELECT+X")
        );
        bindings.clear(DRIVING, Action::Engage);
        assert_eq!(bindings.action_word(DRIVING, Action::Engage), None);
    }

    #[test]
    fn the_rear_zones_shift_and_round_trip() {
        let mut bindings = Bindings::default();
        assert_eq!(bindings.rear_zones(), &rear_zones::DEFAULT);
        // No zone and no touch drives anything by default (2026-12-13,
        // 2026-12-17); an external pad's R2 and L2 shift.
        assert!(Action::ALL.iter().all(|&action| bindings
            .chord(DRIVING, action)
            .is_none_or(|chord| !chord.touches())));
        let pad_set = Set::default().for_controller();
        assert_eq!(pad_set.chord(DRIVING, Action::ShiftUp), plain(Input::R2));
        assert_eq!(pad_set.chord(DRIVING, Action::ShiftDown), plain(Input::L2));
        // Bound, a finger on the right zone shifts up, on the left down.
        bindings.bind(DRIVING, Action::ShiftUp, Chord::plain(Input::RearZone2));
        bindings.bind(DRIVING, Action::ShiftDown, Chord::plain(Input::RearZone1));
        let at = |bindings: &Bindings, finger: [f32; 2]| PadState {
            rear: bindings.rear_pressed(&[finger]),
            ..PadState::default()
        };
        let right = at(&bindings, [0.8, 0.5]);
        assert!(bindings.held(DRIVING, Action::ShiftUp, &right));
        assert!(!bindings.held(DRIVING, Action::ShiftDown, &right));
        let left = at(&bindings, [0.2, 0.5]);
        assert!(bindings.held(DRIVING, Action::ShiftDown, &left));
        assert!(Action::ALL
            .iter()
            .all(|&action| bindings.chord(DRIVING, action) != plain(Input::FrontTouch)));
        // A zone off its default is written and read back; one the pad
        // cannot hold is refused.
        let zone = Zone::new(600, 0, 1000, 500);
        assert!(bindings.set_rear_zone(1, zone));
        assert!(!bindings.set_rear_zone(0, Zone::new(0, 0, 50, 1000)));
        let lines = bindings.lines();
        assert!(lines.contains(&"rear_zone2=600,0,1000,500".to_string()));
        assert!(!lines.iter().any(|line| line.starts_with("rear_zone1")));
        let mut read = Bindings::default();
        for line in &lines {
            let (key, value) = line.split_once('=').unwrap();
            assert!(read.apply_line(key, value), "{line}");
        }
        assert_eq!(read.rear_zones(), bindings.rear_zones());
        assert!(!read.apply_line("rear_zone1", "0,0,50,1000"));
        // Outside every zone the rear presses nothing.
        assert_eq!(bindings.rear_pressed(&[[0.8, 0.9]]), [false; 4]);
        assert!(!bindings.held(DRIVING, Action::ShiftUp, &at(&bindings, [0.8, 0.9])));
        // An earlier file's whole pad reads as zone 2.
        assert_eq!(
            Chord::from_log("rear_touch"),
            Some(Chord::plain(Input::RearZone2))
        );
        // Four ways: written with its split, each split's shapes its own.
        bindings.set_rear_split(rear_zones::Split::Four);
        assert_eq!(bindings.rear_zones(), &rear_zones::DEFAULT_FOUR);
        assert!(bindings.set_rear_zone(3, Zone::new(600, 600, 900, 900)));
        let finger = at(&bindings, [0.7, 0.7]);
        assert!(finger.is_down(Input::RearZone4));
        let lines = bindings.lines();
        assert!(lines.contains(&"rear_split=4".to_string()));
        assert!(lines.contains(&"rear4_zone4=600,600,900,900".to_string()));
        assert!(lines.contains(&"rear_zone2=600,0,1000,500".to_string()));
        let mut read = Bindings::default();
        for line in &lines {
            let (key, value) = line.split_once('=').unwrap();
            assert!(read.apply_line(key, value), "{line}");
        }
        assert_eq!(read.rear_split(), rear_zones::Split::Four);
        assert_eq!(read.rear_zones(), bindings.rear_zones());
        read.set_rear_split(rear_zones::Split::Two);
        assert_eq!(read.rear_zones()[1], zone);
        bindings.reset_rear_zones();
        assert_eq!(bindings.rear_split(), rear_zones::Split::Two);
        assert!(bindings
            .lines()
            .iter()
            .all(|line| !line.starts_with("rear")));
    }
}
