//! Cheat codes typed in free roam (ours: the Author asked for them on
//! 2026-12-09). The original takes its codes on the PC's keyboard at the
//! title's splash alone (`UG_LS_Splash.fng`, "press start"): the splash's
//! screen (`0x4C5500`, its factory in the table at `0x7F8B20`) turns the
//! controller `0x865930` on when it is made (`0x4A90F0` -> `0x579C90`) and
//! off when it goes (`0x4A92B0` -> `0x579CA0`), and the front end's typed
//! characters reach it only while it is on (`0x55DBD0` -> `0x57B8B0`,
//! [`cheat_flow`]). The Vita has no keyboard there, so the port opens a box
//! in free roam and types what the player enters into the same controller,
//! turned on for the box as the splash turns it on ([`Session::enter`]).
//!
//! - **Entry** (ours): L, R, SQUARE and CROSS held together, no other
//!   button with them, for [`CHORD_HOLD`] seconds, then let go
//!   ([`ChordHold`]): the Cheats page opens with no button down. Each is a held
//!   action by default (the PS2 layout's Nitrous, Handbrake, Brake /
//!   Reverse and Throttle, `pad_bindings`), so nothing fires on the way
//!   in, and a binding is at most two inputs, so no binding or chord of
//!   Options > Controls is it. It was L, R, DOWN and CROSS until the PS2
//!   layout (2026-12-11) put Career Statistics on DOWN, a press. Free roam only: the caller refuses it in a
//!   race, a shop, a menu or a scene.
//! - **The page** (ours, the Author's ask of 2026-12-15, [`page_rows`]):
//!   the pause menu's Cheats, a list of every cheat with On or Off beside
//!   it, Money an empty field that takes an amount on the system keyboard,
//!   then our four toggles and the original's twenty codes in its table's
//!   order. X turns a row on, a toggle off again; the line under the rows
//!   says what the focused one does, then for a while what X did
//!   ([`Entry::note`]). It replaced a box that took the codes typed
//!   (2026-12-09).
//! - **The original's codes**: the code fed to the controller as its keys,
//!   spaces left out ([`Session::enter`], [`Session::take`]); a code is a case-insensitive
//!   suffix of what was typed (`0x57B8B0`), and each stays on for the
//!   session, as the original's do. What each opens is read where the
//!   original reads it ([`original_effect`]):
//!   - `needperformance1`, `needperformance2` (type 2): the performance
//!     packages of that level (`0x579D90` in `0x529E30`, `0x52A110`);
//!   - `gimmevisual1` (type 1, argument 2): the level 2 visual parts
//!     (`0x579D80` in `0x529D60`, asked with the part's level). The
//!     compiled table gives `gimmevisual2` argument 2 as well
//!     (`0x7FBA20`), and the getter answers with the first row of a type
//!     and argument (`0x576000`), so `gimmevisual2` is taken (its byte set,
//!     the Select played) and opens nothing; no row has level 1 or 3
//!     ([`shadowed`]);
//!   - the eight `SPONSOR_<name>` codes (type 6): that sponsor's car, the
//!     profile's pool slot `0x5163C0` makes (category 8, the preset named
//!     `<name>`), in Quick Race's Sponsor Cars (`0x579D70` in `0x529F70`);
//!   - the five `AD_<brand>` codes (type 7): that vinyl of the Manufacturer
//!     group (price category `0x3D`, `0x579DA0`);
//!   - `regmybank`, `ordermebaby` (type 5, arguments 2 and 4): $200 and
//!     $1,000 into the bank a new career starts with (`0x5760A0`;
//!     `0x576090` read at the career's reset `0x532830`), and into the cash
//!     at once only while the career's opening has not played and the cash
//!     is 0 (`0x86347C`, `0x861E74`), a bare add (`0x500F80`) that shows
//!     nothing;
//!   - `regmebaby` (type 5, argument 3): the RX8 and the SKYLINE (models
//!     `0x15` and `0x1B`, `0x579D30` in `0x529F70`) in Quick Race, and the
//!     Contest vinyls (price category `0x44`, `0x579D60` in `0x515360`).
//!
//!   The original's own shops open everything in the Developer mode
//!   (`0x838464`), so the shop codes show on Career. A code taken for the
//!   first time plays the front end's Select sound ([`Entry::sounds`],
//!   `0x579CB0` -> `0x51DE60(_, 8)`), the original's only answer; the
//!   box's lines are ours.
//! - **Ours**: `money <amount>` adds to the bank, up to [`MONEY_CAP`], its
//!   amount on the pickups' "Bank Reward:" line (`cash_hud`); and
//!   four toggles, each entered again to turn it off ([`Toggle`]): `nos`
//!   (the bottle does not run down), `grip` (each wheel's grip times the
//!   original's highest wheel grip factor, nitrous stage 3's 1.7,
//!   `0x7A17A4`), `time` (the countdowns of the timed events stand: a
//!   magazine's or unique part's drive, `0x5016A0`, and a drift's Hurry,
//!   `0x607C80`) and `drift` (each drift that counts takes
//!   [`DRIFT_BONUS`] into its own score, banked or lost by the drift's own
//!   rules, [`DriftBonus`]).
//! - **The session**: nothing here is in the career's save. The original's
//!   table is a `.bss` global that lives as long as the game runs; the
//!   port's own restarts carry it ([`Session::words`],
//!   `boot_request::Carried::cheats`), and quitting the app clears it.

use crate::cheat_flow::{self, Activation, Controller, Row, Side};
use crate::pad_bindings::{Input, PadState};

/// The chord's inputs.
pub const CHORD: [Input; 4] = [Input::L, Input::R, Input::Square, Input::Cross];
/// How long the chord is held before the box opens, seconds (ours).
pub const CHORD_HOLD: f32 = 1.0;
/// The most `money` leaves in the bank: the original keeps its cash in an
/// `int` (`0x500F80` adds a signed word), so ours stops at its top.
pub const MONEY_CAP: u32 = i32::MAX as u32;
/// What `drift` adds to a drift (the Author's figure).
pub const DRIFT_BONUS: f32 = 1_000_000.0;
/// `grip`'s factor on each wheel's grip: the original's highest
/// (`0x7A17A4`, nitrous stage 3, `car_nitrous::GRIP_STAGES`).
pub const GRIP_FACTOR: f32 = crate::car_nitrous::GRIP_STAGES[2];
/// The most digits the Money field takes: [`MONEY_CAP`] has ten.
pub const MONEY_DIGITS: usize = 10;

/// Our four toggles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggle {
    Nos,
    Grip,
    Time,
    Drift,
}

impl Toggle {
    pub const ALL: [Toggle; 4] = [Toggle::Nos, Toggle::Grip, Toggle::Time, Toggle::Drift];

    /// What is typed.
    pub fn code(self) -> &'static str {
        match self {
            Toggle::Nos => "nos",
            Toggle::Grip => "grip",
            Toggle::Time => "time",
            Toggle::Drift => "drift",
        }
    }

    /// As the HUD's line shows it.
    pub fn label(self) -> &'static str {
        match self {
            Toggle::Nos => "NOS",
            Toggle::Grip => "GRIP",
            Toggle::Time => "TIME",
            Toggle::Drift => "DRIFT",
        }
    }

    /// Its row on the Cheats page.
    pub fn name(self) -> &'static str {
        match self {
            Toggle::Nos => "Endless nitrous",
            Toggle::Grip => "Most grip",
            Toggle::Time => "Timers stand still",
            Toggle::Drift => "Million-point drifts",
        }
    }

    /// What it does while on.
    pub fn effect(self) -> &'static str {
        match self {
            Toggle::Nos => "Nitrous does not run down.",
            Toggle::Grip => "The tyres grip at the most the game gives them.",
            Toggle::Time => "The clock stands in timed events.",
            Toggle::Drift => "Each drift that counts takes 1,000,000 points.",
        }
    }

    fn bit(self) -> u32 {
        1 << (self as u32)
    }

    fn from_code(text: &str) -> Option<Toggle> {
        Toggle::ALL
            .into_iter()
            .find(|toggle| toggle.code().eq_ignore_ascii_case(text))
    }
}

/// The career's cash as the original's type 5 codes read it: the opening
/// played (`0x86347C`) and the cash (`0x861E74`, `0x500F90`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cash {
    pub opening_played: bool,
    pub cash: u32,
}

/// One of the original's codes taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Taken {
    pub index: usize,
    /// Already on before (its completion byte was set): no notice
    /// (`0x579CB0`'s event 8 is a first completion's).
    pub again: bool,
    /// The cash granted at once (`0x500F80`).
    pub grant: Option<u32>,
}

/// What an entry did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    /// Nothing typed.
    Empty,
    /// `money` and an amount: the caller adds it with [`add_money`].
    Money { amount: u32 },
    /// `money` with no amount it can read.
    BadMoney,
    /// One of ours turned on or off.
    Toggled { toggle: Toggle, on: bool },
    /// The original's codes the text ended with.
    Original { taken: Vec<Taken>, bank: u32 },
    /// Not a code.
    Unknown,
}

impl Entry {
    /// The front end's sounds an entry plays (`fe_sounds` ids): one Select
    /// (`fe_sounds::Action::Select` on `Generic`, id 4 of
    /// `FE_COMMON_MB.abk`) for each of the original's codes taken for the
    /// first time, `0x579CB0` calling `0x51DE60(_, 8)` on a row whose
    /// completion byte was clear, the original's only answer to a code.
    /// Ours and a code taken again play none.
    pub fn sounds(&self) -> Vec<i32> {
        let Entry::Original { taken, .. } = self else {
            return Vec::new();
        };
        let select = crate::fe_sounds::table()[crate::fe_sounds::Action::Select as usize]
            [crate::fe_sounds::Control::Generic as usize];
        taken
            .iter()
            .filter(|t| !t.again)
            .map(|_| i32::from(select))
            .collect()
    }

    /// Whether the code was taken.
    pub fn taken(&self) -> bool {
        matches!(
            self,
            Entry::Money { .. } | Entry::Toggled { .. } | Entry::Original { .. }
        )
    }

    /// The box's lines: whether it was taken, then what it did.
    pub fn lines(&self) -> Vec<String> {
        match self {
            Entry::Empty => vec!["No code entered.".to_string()],
            Entry::Money { amount } => vec![
                "Cheat taken: money.".to_string(),
                format!("${} added to the bank.", thousands(*amount)),
            ],
            Entry::BadMoney => vec![
                "Not taken: money needs an amount,".to_string(),
                "as money 5000.".to_string(),
            ],
            Entry::Toggled { toggle, on } => {
                let mut lines = vec![format!(
                    "Cheat taken: {} {}.",
                    toggle.code(),
                    if *on { "On" } else { "Off" }
                )];
                if *on {
                    lines.push(toggle.effect().to_string());
                }
                lines
            }
            Entry::Original { taken, bank } => {
                let mut lines = Vec::new();
                for t in taken {
                    let code = cheat_flow::ORIGINAL[t.index].0;
                    lines.push(if t.again {
                        format!("Cheat taken: {code}, already on.")
                    } else {
                        format!("Cheat taken: {code}.")
                    });
                    lines.push(original_effect(t.index));
                    if let Some(amount) = t.grant {
                        lines.push(format!("${} added to the bank now.", thousands(amount)));
                    }
                }
                if *bank > 0
                    && taken.iter().any(|t| {
                        let (_, kind, argument) = cheat_flow::ORIGINAL[t.index];
                        kind == 5 && matches!(argument, 2 | 4)
                    })
                {
                    lines.push(format!("A new career starts with ${}.", thousands(*bank)));
                }
                lines
            }
            Entry::Unknown => vec!["Not a cheat code.".to_string()],
        }
    }

    /// The Cheats page's line for what X did.
    pub fn note(&self) -> String {
        match self {
            Entry::Empty => "Nothing entered: the bank is as it was.".to_string(),
            Entry::Money { amount } => format!("${} added to the bank.", thousands(*amount)),
            Entry::BadMoney => "Not an amount: type digits only, as 5000.".to_string(),
            Entry::Toggled { toggle, on } => {
                format!("{} {}.", toggle.name(), if *on { "on" } else { "off" })
            }
            Entry::Original { taken, .. } => {
                let mut parts = Vec::new();
                for t in taken {
                    let code = cheat_flow::ORIGINAL[t.index].0;
                    if t.again {
                        parts.push(format!("{code} is already on."));
                        continue;
                    }
                    parts.push(format!("{code} on."));
                    if let Some(amount) = t.grant {
                        parts.push(format!("${} added to the bank now.", thousands(amount)));
                    }
                }
                parts.join(" ")
            }
            Entry::Unknown => "Not a cheat code.".to_string(),
        }
    }
}

/// What the Money field's text does: digits, with commas and a leading `$`
/// allowed, added to the bank; nothing typed leaves it.
pub fn money(text: &str) -> Entry {
    if text.trim().is_empty() {
        return Entry::Empty;
    }
    match money_amount(text) {
        Some(amount) => Entry::Money { amount },
        None => Entry::BadMoney,
    }
}

/// A row of the Cheats page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageRow {
    /// The empty field that takes an amount.
    Money,
    Toggle(Toggle),
    /// The original's code, by its row in [`cheat_flow::ORIGINAL`].
    Original(usize),
}

/// The Cheats page: Money, our toggles, then the original's codes in its
/// table's order.
pub fn page_rows() -> Vec<PageRow> {
    let mut rows = vec![PageRow::Money];
    rows.extend(Toggle::ALL.into_iter().map(PageRow::Toggle));
    rows.extend((0..cheat_flow::ORIGINAL.len()).map(PageRow::Original));
    rows
}

impl PageRow {
    /// Its name: ours in words, the original's as its code is typed.
    pub fn name(self) -> &'static str {
        match self {
            PageRow::Money => "Money",
            PageRow::Toggle(toggle) => toggle.name(),
            PageRow::Original(index) => cheat_flow::ORIGINAL[index].0,
        }
    }

    /// Its value: Money's field empty, the rest On or Off.
    pub fn value(self, session: &Session) -> &'static str {
        let on = match self {
            PageRow::Money => return "",
            PageRow::Toggle(toggle) => session.on(toggle),
            PageRow::Original(index) => session.original_on(index),
        };
        if on {
            "On"
        } else {
            "Off"
        }
    }

    /// The line under the rows while it is focused.
    pub fn detail(self) -> String {
        match self {
            PageRow::Money => format!(
                "X types an amount, added to your bank (up to ${}).",
                thousands(MONEY_CAP)
            ),
            PageRow::Toggle(toggle) => format!("{} X turns it on or off.", toggle.effect()),
            PageRow::Original(index) => format!(
                "The original game's code. {} Once on, it stays on until the game is quit, as in the original.",
                original_effect(index)
            ),
        }
    }
}

/// Whether an earlier row has the same type and argument: `0x576000`
/// answers every getter with the first such row's byte, so this row's is
/// never read. Only `gimmevisual2` (row 3, behind `gimmevisual1`).
pub fn shadowed(index: usize) -> bool {
    let Some(&(_, kind, argument)) = cheat_flow::ORIGINAL.get(index) else {
        return false;
    };
    cheat_flow::ORIGINAL[..index]
        .iter()
        .any(|&(_, k, a)| k == kind && a == argument)
}

/// What one of the original's codes opens, by its row.
pub fn original_effect(index: usize) -> String {
    let Some(&(_, kind, argument)) = cheat_flow::ORIGINAL.get(index) else {
        return String::new();
    };
    if shadowed(index) {
        let first = cheat_flow::ORIGINAL
            .iter()
            .find(|&&(_, k, a)| k == kind && a == argument)
            .map_or("?", |row| row.0);
        return format!("Nothing opens: the game reads {first} for these parts.");
    }
    match (kind, argument) {
        (2, level) => format!("Level {level} performance packages open in the shops."),
        (1, level) => format!("Level {level} visual parts open in the shops."),
        (6, _) => format!(
            "The sponsor car {} in Quick Race's Sponsor Cars.",
            SPONSORS.get(index - FIRST_SPONSOR).copied().unwrap_or("?")
        ),
        (7, _) => format!(
            "The vinyl {} opens in the shops.",
            BRANDS.get(index - FIRST_BRAND).copied().unwrap_or("?")
        ),
        (5, 2) => "$200 more for a new career.".to_string(),
        (5, 4) => "$1,000 more for a new career.".to_string(),
        (5, 3) => "The RX8 and SKYLINE in Quick Race; the Contest vinyls open.".to_string(),
        _ => String::new(),
    }
}

/// The type 6 rows' names, in order (`0x7F7C6C`, `career_reset::SPECIAL_NAMES`):
/// each row's argument is `bStringHash("SPONSOR_<name>")` and the pool's
/// car is the preset `<name>` (`0x5163C0`).
pub const SPONSORS: [&str; 8] = crate::career_reset::SPECIAL_NAMES;
const FIRST_SPONSOR: usize = 4;
/// The type 7 rows' vinyls, in order: each argument is the part's
/// `bStringHash`.
pub const BRANDS: [&str; 5] = [
    "AD_BESTBUY",
    "AD_OLDSPICE",
    "AD_EDGE",
    "AD_BURGERKING",
    "AD_CINGULAR",
];
const FIRST_BRAND: usize = 12;

/// `0x579D30`'s two models, the RX8 and the SKYLINE.
pub const MODELS: [u32; 2] = [0x15, 0x1B];

/// `1234567` as `1,234,567`.
pub fn thousands(value: u32) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (at, c) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The bank after `money`: never past [`MONEY_CAP`].
pub fn add_money(bank: u32, amount: u32) -> u32 {
    bank.min(MONEY_CAP).saturating_add(amount).min(MONEY_CAP)
}

/// `money`'s amount: digits, with commas and a leading `$` allowed;
/// nothing else, and not 0.
fn money_amount(text: &str) -> Option<u32> {
    let text = text.trim();
    let text = text.strip_prefix('$').unwrap_or(text);
    if text.is_empty() || !text.chars().all(|c| c.is_ascii_digit() || c == ',') {
        return None;
    }
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    let amount = digits
        .parse::<u64>()
        .ok()
        .map_or(MONEY_CAP, |v| v.min(u64::from(MONEY_CAP)) as u32);
    (amount > 0).then_some(amount)
}

/// The session's cheats: the original's controller and rows, the words its
/// cash codes set, and our toggles.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub rows: Vec<Row>,
    pub controller: Controller,
    pub side: Side,
    toggles: u32,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    /// The game's start: the constructor's rows (`0x575770`, `0x864F24`
    /// clear, as the port has always built them), nothing on.
    pub fn new() -> Self {
        Session {
            rows: cheat_flow::rows(false),
            controller: Controller::default(),
            side: Side::default(),
            toggles: 0,
        }
    }

    /// Out of what a restart carried ([`Self::words`]).
    pub fn from_words(words: [u32; 4]) -> Self {
        let mut session = Session::new();
        for row in &mut session.rows {
            row.complete = u8::from(words[0] & (1 << row.index) != 0);
        }
        session.toggles = words[1] & Toggle::ALL.iter().fold(0, |all, t| all | t.bit());
        session.side.g86512c = words[2];
        session.side.g865130 = words[3];
        session
    }

    /// What a restart carries: the rows' completion bits, our toggles and
    /// the two bank words (`0x86512C`, `0x865130`). All 0 for none.
    pub fn words(&self) -> [u32; 4] {
        let complete = self
            .rows
            .iter()
            .filter(|row| row.complete != 0 && row.index < 32)
            .fold(0, |bits, row| bits | (1 << row.index));
        [complete, self.toggles, self.side.g86512c, self.side.g865130]
    }

    pub fn on(&self, toggle: Toggle) -> bool {
        self.toggles & toggle.bit() != 0
    }

    /// One of the original's codes on (its completion byte set).
    pub fn original_on(&self, index: usize) -> bool {
        self.rows.get(index).is_some_and(|row| row.complete != 0)
    }

    /// The page's X on one of ours: on, or off again.
    pub fn flip(&mut self, toggle: Toggle) -> Entry {
        self.toggles ^= toggle.bit();
        Entry::Toggled {
            toggle,
            on: self.on(toggle),
        }
    }

    /// The page's X on one of the original's codes: its text fed to the
    /// controller as the splash takes it ([`Self::enter`]).
    pub fn take(&mut self, index: usize, cash: Cash) -> Entry {
        match cheat_flow::ORIGINAL.get(index) {
            Some(&(code, _, _)) => self.enter(code, cash),
            None => Entry::Unknown,
        }
    }

    pub fn active(&self) -> Vec<Toggle> {
        Toggle::ALL.into_iter().filter(|&t| self.on(t)).collect()
    }

    /// The HUD's small line while any toggle is on.
    pub fn hud_line(&self) -> Option<String> {
        let active = self.active();
        (!active.is_empty()).then(|| {
            let labels: Vec<&str> = active.iter().map(|t| t.label()).collect();
            format!("CHEATS {}", labels.join(" "))
        })
    }

    /// The run log's view: the toggles on, the original's codes on and the
    /// bank they set.
    pub fn log_line(&self) -> String {
        let toggles: Vec<&str> = self.active().iter().map(|t| t.code()).collect();
        let codes: Vec<&str> = self
            .rows
            .iter()
            .filter(|row| row.complete != 0)
            .map(|row| row.code.as_str())
            .collect();
        format!(
            "on [{}] codes [{}] bank {}",
            toggles.join(" "),
            codes.join(" "),
            self.bank()
        )
    }

    /// `0x576090`: what a new career's cash starts at, wrapping as the
    /// original's sum does.
    pub fn bank(&self) -> u32 {
        cheat_flow::reset_bank(&self.side)
    }

    /// `0x579D30`: a stock model the type 5 code of argument 3 opens.
    pub fn model_unlocked(&self, model: u32) -> bool {
        cheat_flow::getter(&self.rows, 5, 3) != 0 && MODELS.contains(&model)
    }

    /// `0x579D70`: a sponsor slot's car by its handle
    /// (`bStringHash("SPONSOR_<name>")`), the byte as the original returns
    /// it.
    pub fn sponsor_car(&self, handle: u32) -> bool {
        cheat_flow::getter(&self.rows, 6, handle) != 0
    }

    /// The text the box took. Ours first (`money`, the toggles), then the
    /// original's controller fed the text as keys, spaces left out, from an
    /// empty history: the box stands in for the splash, whose making turns
    /// the controller on with its latch, time and count cleared
    /// (`0x579C90`, [`Controller::default`]), and one entry is one box.
    pub fn enter(&mut self, text: &str, cash: Cash) -> Entry {
        let text = text.trim();
        if text.is_empty() {
            return Entry::Empty;
        }
        let mut words = text.split_whitespace();
        let first = words.next().unwrap_or_default();
        if first.eq_ignore_ascii_case("money") {
            let rest: Vec<&str> = words.collect();
            return match money_amount(&rest.concat()) {
                Some(amount) => Entry::Money { amount },
                None => Entry::BadMoney,
            };
        }
        if words.next().is_none() {
            if let Some(toggle) = Toggle::from_code(first) {
                self.toggles ^= toggle.bit();
                return Entry::Toggled {
                    toggle,
                    on: self.on(toggle),
                };
            }
        }
        self.side.g86347c = u32::from(cash.opening_played);
        self.side.g500f90 = cash.cash;
        let was: Vec<u8> = self.rows.iter().map(|row| row.complete).collect();
        let mut taken = Vec::new();
        for ch in text.bytes().filter(|b| !b.is_ascii_whitespace()) {
            for (index, activation) in
                cheat_flow::feed(&mut self.rows, &mut self.controller, &mut self.side, ch)
            {
                if let Activation {
                    accepted: true,
                    grant,
                    ..
                } = activation
                {
                    taken.push(Taken {
                        index,
                        again: was[index] != 0,
                        grant,
                    });
                }
            }
        }
        // The cash and the opening are the caller's, the bank words the
        // session's; the controller starts each box empty.
        self.side.g86347c = 0;
        self.side.g500f90 = 0;
        self.controller = Controller::default();
        if taken.is_empty() {
            Entry::Unknown
        } else {
            Entry::Original {
                taken,
                bank: self.bank(),
            }
        }
    }
}

/// The chord's hold (ours): the four held with no other button for
/// [`CHORD_HOLD`] seconds, then every button let go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChordHold {
    held: f32,
    armed: bool,
}

/// The pad's buttons that are down, the touch panels apart (gripped by a
/// hand, they are not counted).
fn buttons_down(pad: &PadState) -> impl Iterator<Item = Input> + '_ {
    Input::ALL
        .into_iter()
        .filter(|input| input.mask().is_some())
        .filter(|&input| pad.is_down(input))
}

/// Whether the chord is down on `pad`: its four buttons, and none of the
/// others (the touch panels, gripped by a hand, are not counted).
pub fn chord_down(pad: &PadState) -> bool {
    CHORD.iter().all(|&input| pad.is_down(input))
        && Input::ALL
            .into_iter()
            .filter(|input| !CHORD.contains(input))
            .filter(|input| input.mask().is_some())
            .all(|input| !pad.is_down(input))
}

impl ChordHold {
    /// One frame of `dt` seconds; true on the frame the box should open:
    /// the first with no button down after the chord's hold. While not
    /// `allowed`, or with any other button down, it starts again.
    pub fn update(&mut self, pad: &PadState, dt: f32, allowed: bool) -> bool {
        if !allowed || buttons_down(pad).any(|input| !CHORD.contains(&input)) {
            *self = ChordHold::default();
            return false;
        }
        if self.armed {
            if buttons_down(pad).next().is_some() {
                return false;
            }
            *self = ChordHold::default();
            return true;
        }
        if chord_down(pad) {
            self.held += dt.max(0.0);
            self.armed = self.held >= CHORD_HOLD;
        } else {
            self.held = 0.0;
        }
        false
    }
}

/// `drift`'s bonus (ours): a drift that counts (the node gone active,
/// `0x56E920` past its 0.1 s and 50 points) takes [`DRIFT_BONUS`] into its
/// moment's score once. The node's own rules then bank it (`0x56D620`,
/// carried whole by `0x79DA44`'s 1 and no cap on node 0) or lose it to a hit
/// (`0x56D5C0`). A moment's score past the next multiplier's need climbs
/// the multiplier one a frame (`0x56CB50`), as any drift that big would.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DriftBonus {
    given: bool,
}

impl DriftBonus {
    /// After the drift's frame; true when the bonus went in.
    pub fn frame(&mut self, on: bool, node: &mut crate::drift_score::Node) -> bool {
        let active = node.state == crate::drift_score::State::Active;
        if !active {
            self.given = false;
            return false;
        }
        if on && !self.given {
            node.current += DRIFT_BONUS;
            self.given = true;
            return true;
        }
        false
    }
}

/// `time`'s hold on a drift's Hurry (ours): the start moved on by the
/// frame's race ticks, so the countdown stands where it was. A clock that
/// went back moves nothing, and the start never lands on 0 or `0x7FFFFFFF`,
/// the two the Hurry reads as unset (`0x606FA4`).
pub fn hold_start(start: u32, before: u32, now: u32) -> u32 {
    let ticks = now.wrapping_sub(before);
    if ticks as i32 <= 0 {
        return start;
    }
    match start.wrapping_add(ticks) {
        0 | 0x7FFF_FFFF => start.wrapping_add(ticks).wrapping_add(1),
        moved => moved,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::bstring_hash;
    use crate::drift_score::{Node, State, Style};

    fn cash() -> Cash {
        Cash {
            opening_played: true,
            cash: 5000,
        }
    }

    #[test]
    fn the_type_6_and_7_arguments_are_the_names_hashes() {
        for (k, name) in SPONSORS.iter().enumerate() {
            assert_eq!(
                cheat_flow::ORIGINAL[FIRST_SPONSOR + k].2,
                bstring_hash(&format!("SPONSOR_{name}")),
                "{name}"
            );
            assert_eq!(cheat_flow::ORIGINAL[FIRST_SPONSOR + k].1, 6);
        }
        for (k, name) in BRANDS.iter().enumerate() {
            assert_eq!(cheat_flow::ORIGINAL[FIRST_BRAND + k].2, bstring_hash(name));
            assert_eq!(cheat_flow::ORIGINAL[FIRST_BRAND + k].1, 7);
        }
    }

    /// Only `gimmevisual2` stands behind an earlier row: taken, it sets its
    /// byte and plays the Select, and the level 2 parts stay shut.
    #[test]
    fn gimmevisual2_opens_nothing() {
        let shadowed: Vec<usize> = (0..cheat_flow::ORIGINAL.len())
            .filter(|&i| shadowed(i))
            .collect();
        assert_eq!(shadowed, vec![3]);
        let mut s = Session::new();
        let entry = s.enter("gimmevisual2", cash());
        assert_eq!(entry.sounds(), vec![4]);
        assert_eq!(
            entry.lines(),
            vec![
                "Cheat taken: gimmevisual2.".to_string(),
                "Nothing opens: the game reads gimmevisual1 for these parts.".to_string(),
            ]
        );
        assert_eq!(s.rows[3].complete, 1);
        assert_eq!(cheat_flow::getter(&s.rows, 1, 2), 0);
        s.enter("gimmevisual1", cash());
        assert_eq!(cheat_flow::getter(&s.rows, 1, 2), 1);
        assert_eq!(
            original_effect(2),
            "Level 2 visual parts open in the shops."
        );
    }

    /// `0x579D30`'s two models are the RX8 and the SKYLINE of the car
    /// table.
    #[test]
    fn the_two_models_are_the_rx8_and_the_skyline() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        assert_eq!(
            crate::car_suspension::car_index(&globalb, "RX8"),
            Some(MODELS[0])
        );
        assert_eq!(
            crate::car_suspension::car_index(&globalb, "SKYLINE"),
            Some(MODELS[1])
        );
    }

    /// The five brand codes' vinyls are the Manufacturer group's (category
    /// 22, the price category `0x3D` the hash cheat answers), and the
    /// Contest group (27) is `0x44`, `regmebaby`'s.
    #[test]
    fn the_brand_vinyls_are_the_manufacturer_groups() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let db = crate::car_parts_db::PartsDatabase::parse(&globalb).expect("parts");
        let catalogue = crate::car_vinyls::Catalogue::parse(&db);
        for name in BRANDS {
            let vinyl = catalogue
                .find(bstring_hash(name))
                .unwrap_or_else(|| panic!("{name}"));
            assert_eq!(vinyl.category, 22, "{name}");
        }
        assert_eq!(
            crate::car_vinyls::shop_item(22),
            Some(crate::shop_access::HASH_CHEAT_CATEGORY as u32)
        );
        assert_eq!(
            crate::car_vinyls::shop_item(27),
            Some(crate::shop_access::CHEAT_PRICE_CATEGORY as u32)
        );
    }

    #[test]
    fn our_toggles_turn_on_and_off() {
        let mut s = Session::new();
        assert_eq!(s.hud_line(), None);
        assert_eq!(
            s.enter(" NOS ", cash()),
            Entry::Toggled {
                toggle: Toggle::Nos,
                on: true
            }
        );
        assert!(s.on(Toggle::Nos));
        s.enter("drift", cash());
        assert_eq!(s.hud_line().as_deref(), Some("CHEATS NOS DRIFT"));
        assert_eq!(
            s.enter("nos", cash()),
            Entry::Toggled {
                toggle: Toggle::Nos,
                on: false
            }
        );
        assert_eq!(s.active(), vec![Toggle::Drift]);
        let lines = s.enter("grip", cash()).lines();
        assert_eq!(lines[0], "Cheat taken: grip On.");
        let lines = s.enter("grip", cash()).lines();
        assert_eq!(lines, vec!["Cheat taken: grip Off.".to_string()]);
        // A toggle's word with more after it is not the toggle.
        assert_eq!(s.enter("time please", cash()), Entry::Unknown);
    }

    #[test]
    fn money_takes_an_amount() {
        let mut s = Session::new();
        assert_eq!(s.enter("money 5000", cash()), Entry::Money { amount: 5000 });
        assert_eq!(
            s.enter("MONEY $1,500", cash()),
            Entry::Money { amount: 1500 }
        );
        assert_eq!(
            s.enter("money 1 000", cash()),
            Entry::Money { amount: 1000 }
        );
        assert_eq!(s.enter("money", cash()), Entry::BadMoney);
        assert_eq!(s.enter("money 0", cash()), Entry::BadMoney);
        assert_eq!(s.enter("money lots", cash()), Entry::BadMoney);
        assert_eq!(s.enter("money -5", cash()), Entry::BadMoney);
        assert_eq!(
            s.enter("money 99999999999", cash()),
            Entry::Money { amount: MONEY_CAP }
        );
        // Not a toggle, so nothing stays on.
        assert_eq!(s.hud_line(), None);
        assert_eq!(add_money(100, 50), 150);
        assert_eq!(add_money(MONEY_CAP - 1, 50), MONEY_CAP);
        assert_eq!(add_money(u32::MAX, 1), MONEY_CAP);
        let lines = Entry::Money { amount: 1_234_567 }.lines();
        assert_eq!(lines[1], "$1,234,567 added to the bank.");
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
    }

    #[test]
    fn the_originals_codes_go_through_the_controller() {
        let mut s = Session::new();
        let entry = s.enter("NeedPerformance1", cash());
        let Entry::Original { taken, .. } = &entry else {
            panic!("{entry:?}");
        };
        assert_eq!(taken.len(), 1);
        assert_eq!(taken[0].index, 0);
        assert!(!taken[0].again);
        assert_eq!(cheat_flow::performance_level(&s.rows, 1), 1);
        assert_eq!(cheat_flow::performance_level(&s.rows, 2), 0);
        // Spaces are left out, and the code is a suffix of what was typed.
        let entry = s.enter("xx need performance 2", cash());
        assert!(entry.taken(), "{entry:?}");
        assert_eq!(cheat_flow::performance_level(&s.rows, 2), 1);
        // Again: taken, already on, still on.
        let Entry::Original { taken, .. } = s.enter("needperformance1", cash()) else {
            panic!();
        };
        assert!(taken[0].again);
        assert_eq!(s.enter("needperformance", cash()), Entry::Unknown);
        // Only a first take plays the front end's Select (`0x579CB0`'s
        // `0x51DE60(_, 8)`): id 4, the common bank's.
        assert_eq!(
            Session::new().enter("needperformance1", cash()).sounds(),
            vec![4]
        );
        assert_eq!(
            s.enter("needperformance1", cash()).sounds(),
            Vec::<i32>::new()
        );
        assert_eq!(s.enter("nos", cash()).sounds(), Vec::<i32>::new());
        assert_eq!(
            crate::fe_sounds::id(4),
            Some((
                crate::fe_sounds::COMMON_SLOT,
                crate::fe_sounds::COMMON_EVENT,
                4
            ))
        );
        // The compiled visual codes both open level 2.
        s.enter("gimmevisual1", cash());
        assert_eq!(cheat_flow::getter(&s.rows, 1, 2), 1);
        assert_eq!(cheat_flow::getter(&s.rows, 1, 1), 0);
    }

    #[test]
    fn the_sponsor_vinyl_and_model_codes_answer_their_getters() {
        let mut s = Session::new();
        let chingy = bstring_hash("SPONSOR_CHINGY");
        assert!(!s.sponsor_car(chingy));
        s.enter("gimmechingy", cash());
        assert!(s.sponsor_car(chingy));
        assert!(!s.sponsor_car(bstring_hash("SPONSOR_CAPONE")));
        s.enter("gottahavebk", cash());
        assert_eq!(
            cheat_flow::getter(&s.rows, 7, bstring_hash("AD_BURGERKING")),
            1
        );
        assert!(!s.model_unlocked(0x1B));
        let entry = s.enter("regmebaby", cash());
        assert_eq!(
            entry.lines()[1],
            "The RX8 and SKYLINE in Quick Race; the Contest vinyls open."
        );
        assert!(s.model_unlocked(0x15));
        assert!(s.model_unlocked(0x1B));
        assert!(!s.model_unlocked(0x16));
    }

    #[test]
    fn the_cash_codes_set_the_bank_and_grant_only_before_the_opening() {
        let mut s = Session::new();
        let entry = s.enter("regmybank", cash());
        let Entry::Original { taken, bank } = &entry else {
            panic!();
        };
        assert_eq!(taken[0].grant, None);
        assert_eq!(*bank, 200);
        assert_eq!(
            entry.lines(),
            vec![
                "Cheat taken: regmybank.".to_string(),
                "$200 more for a new career.".to_string(),
                "A new career starts with $200.".to_string(),
            ]
        );
        // The opening not played and no cash: the cash too (`0x5760A0`).
        let fresh = Cash {
            opening_played: false,
            cash: 0,
        };
        let Entry::Original { taken, bank } = s.enter("ordermebaby", fresh) else {
            panic!();
        };
        assert_eq!(taken[0].grant, Some(1000));
        assert_eq!(bank, 1200);
        assert_eq!(s.bank(), 1200);
        // Cash already there: none.
        let mut t = Session::new();
        let Entry::Original { taken, .. } = t.enter(
            "ordermebaby",
            Cash {
                opening_played: false,
                cash: 1,
            },
        ) else {
            panic!();
        };
        assert_eq!(taken[0].grant, None);
        assert_eq!(t.side.g500f90, 0);
    }

    #[test]
    fn a_restart_carries_the_session() {
        let mut s = Session::new();
        for code in [
            "nos",
            "time",
            "gimmechingy",
            "regmybank",
            "needperformance2",
        ] {
            assert!(s.enter(code, cash()).taken(), "{code}");
        }
        let words = s.words();
        assert_eq!(words[2], 200);
        let back = Session::from_words(words);
        assert_eq!(back.words(), words);
        assert!(back.on(Toggle::Nos) && back.on(Toggle::Time) && !back.on(Toggle::Grip));
        assert!(back.sponsor_car(bstring_hash("SPONSOR_CHINGY")));
        assert_eq!(cheat_flow::performance_level(&back.rows, 2), 1);
        assert_eq!(back.bank(), 200);
        assert_eq!(Session::from_words([0; 4]), Session::new());
        assert_eq!(Session::new().words(), [0; 4]);
        assert_eq!(
            back.log_line(),
            "on [nos time] codes [needperformance2 gimmechingy regmybank] bank 200"
        );
    }

    #[test]
    fn unknown_and_empty_text() {
        let mut s = Session::new();
        assert_eq!(s.enter("   ", cash()), Entry::Empty);
        assert_eq!(s.enter("hello", cash()), Entry::Unknown);
        assert!(!Entry::Unknown.taken());
        assert_eq!(s, Session::new());
    }

    fn pad(inputs: &[Input]) -> PadState {
        let mut pad = PadState::default();
        for input in inputs {
            match input.mask() {
                Some(mask) => pad.buttons |= mask,
                None => match input.rear_zone() {
                    Some(zone) => pad.rear[zone] = true,
                    None => pad.front_touch = true,
                },
            }
        }
        pad
    }

    #[test]
    fn the_chord_opens_once_held_and_let_go() {
        let all = pad(&CHORD);
        let none = pad(&[]);
        let mut hold = ChordHold::default();
        assert!(!hold.update(&all, 0.5, true));
        assert!(!hold.update(&all, 0.4, true));
        // Let go short of the hold: nothing.
        assert!(!hold.update(&none, 0.1, true));
        assert!(!hold.update(&all, 0.6, true));
        assert!(!hold.update(&all, 0.6, true));
        // Held past it, it waits for every button to be let go.
        assert!(!hold.update(&all, 5.0, true));
        assert!(!hold.update(&pad(&[Input::L, Input::Cross]), 0.1, true));
        assert!(hold.update(&none, 0.1, true));
        // Once: the next needs its own hold.
        assert!(!hold.update(&none, 0.1, true));
        assert!(!hold.update(&all, 0.5, true));
        assert!(!hold.update(&none, 0.1, true));
        // Not allowed: the hold starts again, and an armed one is dropped.
        let mut hold = ChordHold::default();
        assert!(!hold.update(&all, 0.9, true));
        assert!(!hold.update(&all, 0.9, false));
        assert!(!hold.update(&all, 0.9, true));
        assert!(!hold.update(&all, 0.2, true));
        assert!(!hold.update(&none, 0.1, false));
        assert!(!hold.update(&none, 0.1, true));
        // Another button with it, before or after the hold, or one short:
        // never.
        let mut hold = ChordHold::default();
        let mut more = CHORD.to_vec();
        more.push(Input::Circle);
        assert!(!hold.update(&pad(&more), 2.0, true));
        assert!(!hold.update(&none, 0.1, true));
        assert!(!hold.update(&pad(&CHORD[..3]), 2.0, true));
        assert!(!hold.update(&none, 0.1, true));
        assert!(!hold.update(&all, 2.0, true));
        assert!(!hold.update(&pad(&[Input::Down]), 0.1, true));
        assert!(!hold.update(&none, 0.1, true));
        // A hand on a touch panel is no other button.
        let mut touched = CHORD.to_vec();
        touched.push(Input::RearZone2);
        assert!(!hold.update(&pad(&touched), 2.0, true));
        assert!(hold.update(&pad(&[Input::RearZone2]), 0.1, true));
    }

    /// No default binding is a press on the chord's buttons (each is held),
    /// and none of the default chords is made of them alone.
    #[test]
    fn the_chord_fires_no_default_action() {
        use crate::pad_bindings::Action;
        for action in Action::ALL {
            let Some(chord) = action.default_chord() else {
                continue;
            };
            if chord.shift.is_none() && CHORD.contains(&chord.input) {
                assert!(
                    matches!(
                        action,
                        Action::Throttle
                            | Action::BackReverse
                            | Action::Nitrous
                            | Action::Handbrake
                    ),
                    "{action:?}"
                );
            }
            if let Some(shift) = chord.shift {
                assert!(
                    !(CHORD.contains(&shift) && CHORD.contains(&chord.input)),
                    "{action:?}"
                );
            }
        }
    }

    fn drift_node() -> Node {
        Node::new(Style {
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
        })
    }

    /// A drift that counts takes the bonus once and banks it; one lost to a
    /// hit loses it; with the toggle off, nothing.
    #[test]
    fn the_drift_bonus_rides_the_drifts_own_bank() {
        let run = |on: bool, lose: bool| {
            let mut node = drift_node();
            let mut bonus = DriftBonus::default();
            let mut given = 0;
            let dt = 1.0 / 60.0;
            let mut now = 0.0;
            for _ in 0..60 {
                node.update(now, dt);
                node.feed(4.0, now);
                given += i32::from(bonus.frame(on, &mut node));
                now += dt;
            }
            assert_eq!(node.state, State::Active);
            if lose {
                node.abort(true);
            }
            for _ in 0..60 {
                node.update(now, dt);
                given += i32::from(bonus.frame(on, &mut node));
                now += dt;
            }
            (node.bank, given)
        };
        let (plain, none) = run(false, false);
        assert_eq!(none, 0);
        assert!(plain > 0.0 && plain < 1000.0, "{plain}");
        let (cheated, once) = run(true, false);
        assert_eq!(once, 1);
        // `f32` at a million holds a sixteenth: the frames' sums round.
        assert!(
            (cheated - plain - DRIFT_BONUS).abs() <= 8.0,
            "{cheated} {plain}"
        );
        let (lost, _) = run(true, true);
        assert_eq!(lost, 0.0);
    }

    #[test]
    fn the_hurry_stands_while_held() {
        assert_eq!(hold_start(1000, 5000, 5040), 1040);
        assert_eq!(hold_start(u32::MAX, 10, 11), 1);
        assert_eq!(hold_start(0x7FFF_FFFE, 10, 11), 0x8000_0000);
        assert_eq!(hold_start(1000, 5040, 5000), 1000);
        let mut hurry = crate::race_hurry::Hurry {
            start: 4000,
            limit: 10.0,
        };
        let before = hurry.remaining(8000);
        hurry.start = hold_start(hurry.start, 8000, 12000);
        assert_eq!(hurry.remaining(12000), before);
        assert!(hurry.running());
    }

    #[test]
    fn the_page_lists_money_ours_then_the_originals() {
        let rows = page_rows();
        assert_eq!(
            rows.len(),
            1 + Toggle::ALL.len() + cheat_flow::ORIGINAL.len()
        );
        assert_eq!(rows[0], PageRow::Money);
        assert_eq!(rows[1..5], Toggle::ALL.map(PageRow::Toggle));
        let s = Session::new();
        assert_eq!(PageRow::Money.value(&s), "");
        for (at, row) in rows.iter().enumerate() {
            assert!(!row.name().is_empty() && row.name().len() <= 24, "{row:?}");
            assert!(row.detail().len() > 20, "{row:?}");
            if at > 0 {
                assert_eq!(row.value(&s), "Off", "{row:?}");
            }
        }
        for index in 0..cheat_flow::ORIGINAL.len() {
            assert_eq!(rows[5 + index], PageRow::Original(index));
            assert_eq!(rows[5 + index].name(), cheat_flow::ORIGINAL[index].0);
        }
    }

    #[test]
    fn the_pages_x_turns_each_row_on() {
        let mut s = Session::new();
        let fresh = cash();
        for toggle in Toggle::ALL {
            let row = PageRow::Toggle(toggle);
            assert_eq!(s.flip(toggle), Entry::Toggled { toggle, on: true });
            assert_eq!(row.value(&s), "On");
            assert_eq!(s.flip(toggle).note(), format!("{} off.", toggle.name()));
            assert_eq!(row.value(&s), "Off");
        }
        // Each of the original's rows takes itself and nothing else, once.
        for index in 0..cheat_flow::ORIGINAL.len() {
            let entry = s.take(index, fresh);
            let Entry::Original { taken, .. } = &entry else {
                panic!("{index}: {entry:?}");
            };
            assert_eq!(taken.len(), 1, "{index}");
            assert_eq!(taken[0].index, index);
            assert!(!taken[0].again, "{index}");
            assert_eq!(PageRow::Original(index).value(&s), "On");
            assert!(entry.note().starts_with(cheat_flow::ORIGINAL[index].0));
            let again = s.take(index, fresh);
            assert!(again.note().ends_with("is already on."), "{}", again.note());
            assert!(again.sounds().is_empty());
        }
        assert_eq!(s.take(99, fresh), Entry::Unknown);
    }

    #[test]
    fn the_money_field_takes_an_amount() {
        assert_eq!(money("5000"), Entry::Money { amount: 5000 });
        assert_eq!(money(" $5,000 "), Entry::Money { amount: 5000 });
        assert_eq!(money("99999999999"), Entry::Money { amount: MONEY_CAP });
        assert_eq!(money(""), Entry::Empty);
        assert_eq!(money("   "), Entry::Empty);
        assert_eq!(money("0"), Entry::BadMoney);
        assert_eq!(money("five"), Entry::BadMoney);
        assert_eq!(money("50 00"), Entry::BadMoney);
        assert_eq!(money("5000").note(), "$5,000 added to the bank.");
        assert_eq!(MONEY_CAP.to_string().len(), MONEY_DIGITS);
        for index in 0..cheat_flow::ORIGINAL.len() {
            assert!(!original_effect(index).is_empty(), "{index}");
        }
    }
}
