//! The SMS screens and the HUD's envelope (item 70, research note N55,
//! `tools/research-next/NEXT.md` "N55", `n55_flow_spec.json`,
//! `n55_screen_flags_spec.json`, `n55_objects_spec.json`; the N14 layout
//! packet `n14_layout_spec.json`): what `sms_mailbox` and `sms_display`
//! decide, put on the original's packages and driven by the menus' buttons.
//!
//! - **The packages** are `GLOBAL/InGameCommon.bun`'s (not `FrontB.lzc`, as
//!   the task first said): `UI_SMS_Mailbox.fng`, ten rows of
//!   `MESSAGE_TEXT_n`, `HIGH_LIGHT_n` and `ENGAGE_PHONE_ICON_n` under the
//!   folder's title (`0x980822B3`), and `UI_EngageMessageDialog.fng`, the
//!   subject (`0x2C167533`), the sender (`0xFECED617`) and ten rows of
//!   `Body_Text_n` (`0x497850`).
//! - **Opening** is flow action `0x0D` (`0x4976B0`, `sms_mailbox::open`), on
//!   the Read SMS shortcut (Tab and F3 on the PC, `0x7FCAC0`), a message
//!   that pops up by itself (`sms_dispatch::popup`) or the first night's
//!   flow (`career_tutorial::FLOW`); only with the game flow at 4 or more
//!   (`0x606730`), free roam here.
//! - **The dialog** (`0x497B00`): Accept leaves to the world (`0x4977C0`);
//!   Back files the read messages when the dialog was opened directly (mode
//!   1), remembers the message's folder (`0x7F4434`) and opens the mailbox
//!   there. Its construction marks the message read (`0x514DC0`), the
//!   moment the first night's read flag is set (N55c).
//! - **The mailbox** (`0x4CCC10`, `sms_mailbox::Mailbox`): Accept opens the
//!   selected message (`0x497810`, the folder and the entry remembered for
//!   the way back), Back leaves, the delete prompt (`0x558790`: "Are you
//!   sure you want to delete this message?", Yes, No; the cancel the
//!   default) deletes it.
//! - **Leaving** (`0x4977C0`): every read message filed (`0x514D80`); the
//!   flow's leave (`0x6069B4` -> `0x497730`) sets the first night's mailbox
//!   flag, whichever screen was last (N55c).
//! - **The envelope** (`HUD_SingleRace.fng`'s group `0x3345911D`,
//!   `ENGAGE_SMS_MAIL` and the count `0x668C9CD6`): the notification of type
//!   `0x13` requested while the pending count rises and removed at zero
//!   (`0x4DB8C0`), its state 2 to 3 after a second (but on the first night)
//!   and 3 to 4 after four (`0x4C8AC0`), drawn by `0x4ABAF0`. The count's
//!   format (`0x783FE5`) is an empty string: the original draws no number.
//!
//! - **The opening tick**: the mailbox's constructor (`0x4E1BF0`) stamps
//!   the clock (`+0x4C`), and its handler ignores Back, Accept, the folders
//!   and Delete while the clock still reads it, so a press on the frame
//!   the mailbox opens does nothing there. The dialog has no such test.
//! - **Accept on an empty folder** goes through the handler as any Accept:
//!   state 2, and at the tick state 4 and `0x497810`, which with nothing
//!   selected opens nothing; the mailbox stays as it was, Back still
//!   leaving it. No script runs: the package answers `PAD_ACCEPT` with
//!   none, and the handler plays no sound for it.
//! - **The sounds** (handed to the caller by [`Screen::take_sounds`]): the
//!   mailbox's Back plays the front end's Back on its Generic control
//!   (`0x4CCCE9`, `0x50D150(F+4, 10, F+0x30)`, `+0x30` 0); the dialog's
//!   Back (`0x497B00`) plays none, its Accept (the raw `0x406415E3`) the
//!   Back's sample as it closes (`0x497B41`, `0x51DE60(F+4, 10)`). Each page, the mailbox and the dialog,
//!   plays the bare id 0xF (`0x50D180`) at its input-ready (`0x35F8620B`,
//!   `0x4CCC83` and `0x497B4F`), which its package's `CALL` sends 180 ms
//!   after it is built ([`Screen::update`]).
//!
//! Ours: the tick's work comes with the press, not a frame later; the
//! mailbox list's window keeps the selection in view a row at a time; the
//! delete prompt is `GenericDialog_SMALL.fng` (the call names the default
//! dialog, an empty name).

use crate::feng::{feng_hash, Change, Changes, Package};
use crate::language::Strings;
use crate::sms_data::MessageData;
use crate::sms_display;
use crate::sms_mailbox::{self, event, Action, Finish, Mailbox, Open};
use crate::sms_manager::Manager;

pub const BUNDLE: &str = "GLOBAL/InGameCommon.bun";
pub const MAILBOX_PACKAGE: &str = "UI_SMS_Mailbox.fng";
pub const DIALOG_PACKAGE: &str = "UI_EngageMessageDialog.fng";

/// The scripts by id.
pub mod script {
    pub const INIT: u32 = 0x0017_44B3;
    pub const HIDE: u32 = 0x0016_A259;
    pub const SHOW: u32 = 0x001C_A7C0;
    pub const ANIMATION: u32 = 0x375D_11BF;
    pub const PULSE: u32 = 0x0382_6A28;
    pub const STATIC: u32 = 0x7AB7_0D67;
    pub const HIGHLIGHT: u32 = 0x249D_B7B7;
    pub const UNHIGHLIGHT: u32 = 0x7AB5_521A;
    /// `ANIMATION`'s and `PULSE`'s length in the HUD's package, one loop.
    pub const LOOP_MS: f32 = 800.0;
}

/// The HUD's envelope (`0x4F83D0`'s bindings, the object's fields `+20` to
/// `+3C`).
pub mod hud {
    /// The group the original's notification draws in (`0x000DCC4B`).
    pub const GROUP: u32 = 0x3345_911D;
    /// `+20`: the button.
    pub const BUTTON: u32 = 0x5091_0822;
    /// `+28`: its board.
    pub const BOARD: u32 = 0xA206_A0B4;
    /// `+34`: hidden while it animates.
    pub const BACKING: u32 = 0x3B1B_624A;
    /// `+38`: `ENGAGE_SMS_MAIL`, the sender's icon.
    pub const ENVELOPE: u32 = 0x4B9B_8F5A;
    /// `+3C`: the count.
    pub const COUNT: u32 = 0x668C_9CD6;
    /// The button's textures: while new, and static.
    pub const BUTTON_NEW: u32 = 0x6FFF_0767;
    pub const BUTTON_STATIC: u32 = 0xEA57_0722;
    /// What the HUD's draw keeps of the package.
    pub const OBJECTS: [u32; 3] = [GROUP, ENVELOPE, COUNT];
}

/// The mailbox's own objects.
pub mod mailbox {
    pub const FOLDER_TITLE: u32 = 0x9808_22B3;
    /// The Delete Message and Read Message buttons, shown with a message.
    pub const DELETE_GROUP: u32 = 0x31CF_7EC2;
    pub const READ_GROUP: u32 = 0x7D8C_9EE7;
    /// The folders' language keys (`0x7F4438`'s 1 to 5): Inbox, Game Tips,
    /// Special Events, Rachel, Unlocks.
    pub const FOLDER_KEYS: [u32; 5] = [
        0xC06E_138A,
        0xF8CB_19A3,
        0x06F8_E5BF,
        0xE244_2059,
        0xEA33_E5B6,
    ];
    /// The delete prompt (`0x4CCE82`): the question, Yes, No.
    pub const DELETE_QUESTION: u32 = 0xF0A6_E6B5;
    pub const DELETE_YES: u32 = 0x0000_F770;
    pub const DELETE_NO: u32 = 0x0000_061C;
}

/// The textures the screens and the envelope draw that no package names: the
/// read and unread mail, every sender's icon and the button's two.
pub fn textures() -> Vec<u32> {
    let mut all = vec![
        sms_display::TEXTURE_UNREAD,
        sms_display::TEXTURE_READ,
        hud::BUTTON_NEW,
        hud::BUTTON_STATIC,
    ];
    for class in 1..=7 {
        all.push(sms_display::sender_icon(class).0);
    }
    all
}

fn set(changes: &mut Changes, hash: u32) -> &mut Change {
    changes.by_hash.entry(hash).or_default()
}

fn looped(ms: f32) -> f32 {
    ms.rem_euclid(script::LOOP_MS)
}

// ---------------------------------------------------------------------------
// The envelope.

/// What `0x4DB8C0` asks of the notification manager.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notify {
    /// `0x4C9170(0x13, count)`.
    Request(u32),
    /// The type `0x13` removed.
    Remove,
}

/// `0x4DB8C0`, with the HUD manager's mask (`manager`): no pending message
/// removes the notification and forgets the count; a count above the one
/// remembered requests it; a fall above zero keeps the old count.
pub fn notify(pending: u32, remembered: u32, manager: bool) -> (u32, Option<Notify>) {
    if !manager {
        return (remembered, None);
    }
    if pending == 0 {
        return (0, Some(Notify::Remove));
    }
    if (remembered as i32) < (pending as i32) {
        return (pending, Some(Notify::Request(pending)));
    }
    (remembered, None)
}

/// The tick factor and the two waits (`0x784268`, `0x78E07C`, `0x78E080`):
/// the game's 4000 ticks a second, one second and four.
pub const TICK_SECONDS: f32 = 0.000_25;
pub const ANIMATE_SECONDS: f32 = 1.0;
pub const STATIC_SECONDS: f32 = 4.0;

/// `0x4C8AC0`: state 2 to 3 once more than a second has passed since the
/// stamp, unless the first night's tutorial runs (`tutorial` neither 0 nor
/// 9); 3 to 4 past four seconds. The product is the x87's, wider than an
/// f32: 4000 ticks are already past the second, the factor being a hair
/// over a quarter of a thousandth.
pub fn timer(state: u8, elapsed_ticks: u32, tutorial: u32) -> u8 {
    let seconds = f64::from(elapsed_ticks as i32) * f64::from(TICK_SECONDS);
    match state {
        2 if (tutorial == 0 || tutorial == 9) && seconds > f64::from(ANIMATE_SECONDS) => 3,
        3 if seconds > f64::from(STATIC_SECONDS) => 4,
        other => other,
    }
}

/// The notification's life on the HUD.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Envelope {
    /// `0x4DB8C0`'s remembered count.
    pub remembered: u32,
    /// 0 none; 2 and 3 animating; 4 static.
    pub state: u8,
    /// The request's tick, and the count it carried.
    pub stamp: u32,
    pub count: u32,
}

impl Envelope {
    /// One frame: the pending count, whether the free-roam HUD takes
    /// notifications, the game's tick and the tutorial's state. A request
    /// starts the animation over (ours: a new message arriving); a removal
    /// hides it.
    pub fn update(&mut self, pending: u32, manager: bool, now: u32, tutorial: u32) {
        let (remembered, action) = notify(pending, self.remembered, manager);
        self.remembered = remembered;
        match action {
            Some(Notify::Request(count)) => {
                self.state = 2;
                self.stamp = now;
                self.count = count;
            }
            Some(Notify::Remove) => self.state = 0,
            None => {}
        }
        if self.state != 0 {
            self.state = timer(self.state, now.wrapping_sub(self.stamp), tutorial);
        }
    }
}

/// `0x4ABAF0`'s sender: the newest entry neither read nor deleted, slot 0
/// never (the loop's strict `> 0`); 8, the default icon, when none.
pub fn envelope_sender(entries: &[(u8, u8, i8)]) -> i8 {
    entries
        .iter()
        .skip(1)
        .rev()
        .find(|&&(read, deleted, _)| read != 1 && deleted != 1)
        .map_or(8, |&(_, _, class)| class)
}

/// The envelope's objects in `state`, `ms` into it (`0x4ABAF0`); `None` for
/// a state that draws nothing.
pub fn envelope_changes(state: u8, sender: i8, ms: f32) -> Option<Changes> {
    let mut changes = Changes {
        only: Some(hud::OBJECTS.into_iter().collect()),
        ..Changes::default()
    };
    set(&mut changes, hud::GROUP).hidden = Some(false);
    match state {
        2 | 3 => {
            let button = set(&mut changes, hud::BUTTON);
            button.texture = Some(hud::BUTTON_NEW);
            button.script = Some((script::PULSE, looped(ms)));
            let envelope = set(&mut changes, hud::ENVELOPE);
            envelope.texture = Some(sms_display::sender_icon(sender).0);
            envelope.hidden = Some(false);
            envelope.script = Some((script::ANIMATION, looped(ms)));
            let count = set(&mut changes, hud::COUNT);
            count.hidden = Some(true);
            count.script = Some((script::HIDE, 0.0));
            set(&mut changes, hud::BACKING).hidden = Some(true);
            let board = set(&mut changes, hud::BOARD);
            board.hidden = Some(false);
            board.script = Some((script::PULSE, looped(ms)));
        }
        4 => {
            let envelope = set(&mut changes, hud::ENVELOPE);
            envelope.texture = Some(hud::ENVELOPE);
            envelope.hidden = Some(false);
            envelope.script = Some((script::STATIC, 0.0));
            let button = set(&mut changes, hud::BUTTON);
            button.texture = Some(hud::BUTTON_STATIC);
            button.script = Some((script::INIT, 0.0));
            let count = set(&mut changes, hud::COUNT);
            count.hidden = Some(false);
            count.script = Some((script::STATIC, 0.0));
            // `0x537BE0` with the format `0x783FE5`, empty.
            count.text = Some(String::new());
            let board = set(&mut changes, hud::BOARD);
            board.hidden = Some(false);
            board.script = Some((script::STATIC, 0.0));
        }
        _ => return None,
    }
    Some(changes)
}

/// [`envelope_changes`] on the HUD's package: in states 2 and 3 the
/// envelope's colour, [`envelope_colour`]'s.
pub fn envelope_changes_on(package: &Package, state: u8, sender: i8, ms: f32) -> Option<Changes> {
    let mut changes = envelope_changes(state, sender, ms)?;
    if matches!(state, 2 | 3) {
        if let Some(rgba) = envelope_colour(package, sender, ms) {
            set(&mut changes, hud::ENVELOPE).colour = Some(rgba);
        }
    }
    Some(changes)
}

/// The envelope's colour as `animation` plays, `ms` into it: `0x4ABAF0`
/// moves the script's colour track by the sender's colour less the track's
/// value at its start (`0x535570` at time 0, the base key shifted), so the
/// authored blink plays in the sender's colour ([`sms_display::sender_icon`]).
/// RGBA; `None` without the object or its script.
pub fn envelope_colour(package: &Package, sender: i8, ms: f32) -> Option<[u8; 4]> {
    let object = package
        .objects
        .iter()
        .find(|object| object.hash == hud::ENVELOPE)?;
    let animation = object.script(script::ANIMATION)?;
    let now = object.scripted_at(animation, looped(ms));
    let start = object.scripted_at(animation, 0.0);
    let class = sms_display::sender_icon(sender).1;
    let mut words = [0u8; 4];
    for (k, word) in words.iter_mut().enumerate() {
        let value = *now.get(k)? as i32 + i32::from(class[k]) - *start.get(k)? as i32;
        *word = value.clamp(0, 255) as u8;
    }
    let [b, g, r, a] = words;
    Some([r, g, b, a])
}

/// The envelope's sender from the manager.
pub fn manager_sender(manager: &Manager, data: &MessageData) -> i8 {
    let entries: Vec<(u8, u8, i8)> = manager
        .entries
        .iter()
        .map(|e| {
            let class = data
                .messages
                .get(e.definition)
                .map_or(0, |d| d.sender_class);
            (e.flags.read, e.flags.deleted, class)
        })
        .collect();
    envelope_sender(&entries)
}

// ---------------------------------------------------------------------------
// The screens.

/// The menus' buttons as the screens read them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Up,
    Down,
    Left,
    Right,
    Accept,
    Back,
    Delete,
}

/// What a step did that the caller acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    None,
    /// A dialog was built on `entry` and the message read (`0x514DC0`):
    /// `was_unread` is the first night's read flag's condition.
    Read {
        entry: usize,
        was_unread: bool,
    },
    /// The screens closed (`0x4977C0`), the flow's leave (`0x497730`).
    Closed,
}

/// One of the two packages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    /// `UI_EngageMessageDialog.fng` on an entry: its handler's state
    /// (`+0x100`), the body's first row shown and its row count.
    Dialog {
        entry: usize,
        state: u8,
        start: usize,
        rows: usize,
    },
    /// `UI_SMS_Mailbox.fng`: the list's first row shown, and the delete
    /// prompt when it is up, Yes selected or not.
    Mailbox {
        mailbox: Mailbox,
        first: usize,
        question: Option<bool>,
    },
}

/// The SMS screens while they are up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    /// `0x83632C`: 1 the dialog opened directly, 2 the mailbox.
    pub mode: u32,
    /// The clock when the mailbox was last built (`+0x4C`, `0x4E1BF0`).
    pub opened: u32,
    /// `0x7F4434`: the folder the mailbox opens on.
    pub folder: i32,
    /// `0x836334`: the message the mailbox selects.
    pub entry: Option<usize>,
    pub page: Page,
    /// The clock when the page showing was built: its package's `CALL`
    /// runs from there.
    pub built: u32,
    /// Whether that page's input-ready (`0x35F8620B`) has come.
    pub ready: bool,
    /// The front end's sounds asked for since the caller last took them
    /// ([`Screen::take_sounds`]).
    pub sounds: Vec<Sound>,
}

/// A front end sound the screens ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// A menu action on a control (`0x50D150`, `fe_sounds::sample`).
    Menu(crate::fe_sounds::Action, crate::fe_sounds::Control),
    /// A bare id (`0x50D180`, `fe_sounds::id`).
    Id(i32),
}

/// The bare id both screens play at their input-ready (`0x4CCC83`,
/// `0x497B4F`: `0x50D180(0xF)`), the common bank's.
pub const READY_SOUND: i32 = 0xF;

/// When the input-ready comes: both packages' Event Handler's `CALL` sends
/// `0x35F8620B` to the screen's code at 180 ms, in the clock's ticks
/// (4000 a second).
pub const READY_TICKS: u32 = 180 * 4;

impl Screen {
    /// Flow action `0x0D`'s entry (`0x4976B0`) at the clock `now`
    /// (`0x8651AC`).
    pub fn open(manager: &mut Manager, data: &MessageData, now: u32) -> (Self, Outcome) {
        let open = sms_mailbox::open(manager);
        let mut screen = Self {
            mode: open.mode(),
            opened: now,
            folder: 1,
            entry: None,
            page: Page::Dialog {
                entry: 0,
                state: 0,
                start: 0,
                rows: 0,
            },
            built: now,
            ready: false,
            sounds: Vec::new(),
        };
        let outcome = match open {
            Open::Dialog { entry } => screen.dialog(entry, manager),
            Open::Mailbox { folder } => {
                screen.folder = folder;
                screen.mailbox(manager, data, now);
                Outcome::None
            }
        };
        (screen, outcome)
    }

    /// `0x497850`: the dialog on `entry`, the message read first.
    fn dialog(&mut self, entry: usize, manager: &mut Manager) -> Outcome {
        let was_unread = manager
            .entries
            .get(entry)
            .is_some_and(|e| e.flags.read != 1);
        manager.read(entry, 0);
        self.entry = Some(entry);
        self.page = Page::Dialog {
            entry,
            state: 0,
            start: 0,
            rows: 0,
        };
        Outcome::Read { entry, was_unread }
    }

    /// `0x4E1BF0`: the mailbox on the remembered folder, the remembered
    /// message selected when it is listed (`0x4CC900`), stamped `now`.
    fn mailbox(&mut self, manager: &Manager, data: &MessageData, now: u32) {
        self.opened = now;
        let mut mailbox = Mailbox::new(manager, data, self.folder);
        mailbox.remembered = self.entry;
        if let Some(at) = self
            .entry
            .and_then(|entry| mailbox.list.iter().position(|&i| i == entry))
        {
            mailbox.selection = at;
        }
        let first = mailbox
            .selection
            .saturating_sub(sms_mailbox::VISIBLE_ROWS - 1);
        self.page = Page::Mailbox {
            mailbox,
            first,
            question: None,
        };
    }

    /// The dialog's body rows, once its text is cut (the caller's font).
    pub fn set_body_rows(&mut self, count: usize) {
        if let Page::Dialog { rows, start, .. } = &mut self.page {
            *rows = count;
            *start = (*start).min(count.saturating_sub(sms_display::VISIBLE_ROWS));
        }
    }

    /// The sounds asked for since the last take, menu actions into
    /// `menu` and bare ids into `ids`.
    pub fn take_sounds(
        &mut self,
        menu: &mut Vec<(crate::fe_sounds::Action, crate::fe_sounds::Control)>,
        ids: &mut Vec<i32>,
    ) {
        for sound in self.sounds.drain(..) {
            match sound {
                Sound::Menu(action, control) => menu.push((action, control)),
                Sound::Id(id) => ids.push(id),
            }
        }
    }

    /// The clock moved to `now`: the page's input-ready once its `CALL`
    /// reaches 180 ms, and with it the screens' bare sound 0xF (the
    /// mailbox's `0x4CCC83`, which also redraws its rows and arrows, and
    /// the dialog's `0x497B4F`).
    pub fn update(&mut self, now: u32) {
        if !self.ready && now.wrapping_sub(self.built) >= READY_TICKS {
            self.ready = true;
            self.sounds.push(Sound::Id(READY_SOUND));
        }
    }

    /// A page built at `now`: its input-ready to come.
    fn page_built(&mut self, now: u32) {
        self.built = now;
        self.ready = false;
    }

    /// One button at the clock `now` (`0x8651AC`).
    pub fn input(
        &mut self,
        input: Input,
        manager: &mut Manager,
        data: &MessageData,
        now: u32,
    ) -> Outcome {
        // `0x4CCC10`: the tick the mailbox opened.
        let suppressed = self.opened == now;
        match &mut self.page {
            Page::Dialog {
                entry,
                state,
                start,
                rows,
            } => {
                let entry = *entry;
                match input {
                    Input::Up => {
                        *start = start.saturating_sub(1);
                        Outcome::None
                    }
                    Input::Down => {
                        let last = rows.saturating_sub(sms_display::VISIBLE_ROWS);
                        *start = (*start + 1).min(last);
                        Outcome::None
                    }
                    // `0x497B00`: Back, then the finished event.
                    Input::Back => {
                        if self.mode == 1 {
                            manager.file_read();
                            if let Some(folder) = manager
                                .entries
                                .get(entry)
                                .and_then(|e| data.messages.get(e.definition))
                            {
                                self.folder = i32::from(folder.folder);
                            }
                        }
                        *state = 3;
                        self.mailbox(manager, data, now);
                        self.page_built(now);
                        Outcome::None
                    }
                    // `0x497B31`: the raw accept closes it with BACK's
                    // sample (`0x51DE60(pkg, 10)`).
                    Input::Accept => {
                        *state = 3;
                        close(manager);
                        self.sounds.push(Sound::Menu(
                            crate::fe_sounds::Action::Back,
                            crate::fe_sounds::Control::Generic,
                        ));
                        Outcome::Closed
                    }
                    _ => Outcome::None,
                }
            }
            Page::Mailbox {
                mailbox,
                first,
                question,
            } => {
                if let Some(yes) = question {
                    // The prompt is the generic question (`0x558790` into
                    // `0x54C050`, `generic_dialog`): LEFT to Yes and RIGHT
                    // to No with no wrap, each press its sound; UP and DOWN
                    // nothing with two buttons; X the focused button with
                    // SELECT; CIRCLE BACK and the prompt's BACK message, the
                    // cancel (`0x4CCE89`).
                    use crate::fe_screen_sounds::Press;
                    use crate::generic_dialog::{Buttons, Dialog, Outcome as Answer};
                    let press = match input {
                        Input::Left => Press::Left,
                        Input::Right => Press::Right,
                        Input::Up => Press::Up,
                        Input::Down => Press::Down,
                        Input::Accept => Press::Accept,
                        Input::Back => Press::Back,
                        Input::Delete => return Outcome::None,
                    };
                    let mut dialog = Dialog {
                        buttons: Buttons::YES_NO,
                        focus: if *yes { 0 } else { 1 },
                    };
                    if let Some(crate::fe_screen_sounds::Sound::Menu(action, control)) =
                        dialog.sound(press)
                    {
                        self.sounds.push(Sound::Menu(action, control));
                    }
                    let hash = match dialog.press(press) {
                        Answer::Open => {
                            *yes = dialog.focus == 0;
                            return Outcome::None;
                        }
                        Answer::First => event::DELETE_CONFIRM,
                        Answer::Second | Answer::Back => event::DELETE_CANCEL,
                    };
                    *question = None;
                    mailbox.handle(hash, false, manager, data);
                    keep_in_view(first, mailbox);
                    drain_sounds(&mut self.sounds, mailbox);
                    return self.after(manager, data, now);
                }
                let hash = match input {
                    Input::Up => event::LIST_UP,
                    Input::Down => event::LIST_DOWN,
                    Input::Left => event::FOLDER_BACK[0],
                    Input::Right => event::FOLDER_FORWARD[0],
                    Input::Accept => event::ACCEPT,
                    Input::Back => event::BACK,
                    Input::Delete => event::DELETE_PROMPT,
                };
                match mailbox.handle(hash, suppressed, manager, data) {
                    Action::DeletePrompt => {
                        // The cancel is the prompt's default (`0x4CCE89`).
                        *question = Some(false);
                    }
                    Action::Rebuild => *first = 0,
                    Action::Sound(action, control) => {
                        self.sounds.push(Sound::Menu(action, control))
                    }
                    _ => {}
                }
                keep_in_view(first, mailbox);
                drain_sounds(&mut self.sounds, mailbox);
                self.after(manager, data, now)
            }
        }
    }

    /// The finished event (`0xC98356BA`) after an exit script: the mailbox
    /// closes or opens its selected message.
    fn after(&mut self, manager: &mut Manager, data: &MessageData, now: u32) -> Outcome {
        let Page::Mailbox { mailbox, .. } = &mut self.page else {
            return Outcome::None;
        };
        if !matches!(mailbox.state, 1..=3) {
            return Outcome::None;
        }
        match mailbox.handle(event::FINISHED, false, manager, data) {
            Action::Close(Finish::Close) => {
                close(manager);
                Outcome::Closed
            }
            Action::Close(Finish::OpenSelected) => {
                // `0x497810`: the folder and the entry kept for the way back.
                let folder = mailbox.folder;
                match mailbox.selected() {
                    Some(entry) => {
                        self.folder = folder;
                        self.page_built(now);
                        self.dialog(entry, manager)
                    }
                    None => Outcome::None,
                }
            }
            _ => Outcome::None,
        }
    }
}

/// The mailbox's own sounds (its steps and the delete prompt's opening)
/// into the screen's.
fn drain_sounds(sounds: &mut Vec<Sound>, mailbox: &mut Mailbox) {
    sounds.extend(
        mailbox
            .sounds
            .drain(..)
            .map(|(action, control)| Sound::Menu(action, control)),
    );
}

/// `0x4977C0`'s messages: the mode cleared and the read ones filed.
fn close(manager: &mut Manager) {
    sms_mailbox::close(manager);
}

/// The list's window: the selection kept in view a row at a time.
fn keep_in_view(first: &mut usize, mailbox: &Mailbox) {
    let rows = sms_mailbox::VISIBLE_ROWS;
    if mailbox.selection < *first {
        *first = mailbox.selection;
    } else if mailbox.selection >= *first + rows {
        *first = mailbox.selection + 1 - rows;
    }
    *first = (*first).min(mailbox.list.len().saturating_sub(rows));
}

/// The subject's line (`0x497760`), the mailbox row's and the dialog's:
/// the line `SUBJECT_LINE` ("Subject: %s") as `0x4FFA50` reads it, the
/// default string's when a file lacks it, around the message's subject
/// (`0x5149C0`) through `0x50C960`.
pub fn subject_line(
    manager: &Manager,
    data: &MessageData,
    entry: usize,
    strings: &Strings,
) -> String {
    let format = crate::sms_data::resolve(strings, sms_display::SUBJECT_LINE);
    crate::sms_data::format_one(format, &manager.subject_text(entry, data, strings))
}

/// A mailbox row (`0x4CC7C0`, `0x4B2040`): the subject's line
/// ([`subject_line`]), the icon the read or unread mail in the sender's
/// colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub text: String,
    pub texture: u32,
    pub rgba: [u8; 4],
}

pub fn row(manager: &Manager, data: &MessageData, entry: usize, strings: &Strings) -> Row {
    let (read, class) = manager.entries.get(entry).map_or((0, 0), |e| {
        (
            e.flags.read,
            data.messages
                .get(e.definition)
                .map_or(0, |d| d.sender_class),
        )
    });
    Row {
        text: subject_line(manager, data, entry, strings),
        texture: sms_display::row_texture(read),
        rgba: sms_display::sender_rgba(class),
    }
}

/// `UI_SMS_Mailbox.fng` as the mailbox stands, the list from `first`.
pub fn mailbox_changes(
    mailbox: &Mailbox,
    first: usize,
    manager: &Manager,
    data: &MessageData,
    strings: &Strings,
) -> Changes {
    let mut changes = Changes::default();
    let title = mailbox
        .folder
        .checked_sub(1)
        .and_then(|i| mailbox::FOLDER_KEYS.get(i as usize))
        .and_then(|&key| strings.get(key))
        .unwrap_or("");
    set(&mut changes, mailbox::FOLDER_TITLE).text = Some(title.to_string());
    for slot in 0..sms_mailbox::VISIBLE_ROWS {
        let n = slot + 1;
        let at = first + slot;
        let entry = mailbox.list.get(at).copied();
        let selected = entry.is_some() && at == mailbox.selection;
        let highlight = if selected {
            script::HIGHLIGHT
        } else {
            script::UNHIGHLIGHT
        };
        let text = changes.object(&format!("MESSAGE_TEXT_{n}"));
        match entry {
            Some(entry) => {
                let row = row(manager, data, entry, strings);
                text.text = Some(row.text);
                text.hidden = Some(false);
                text.script = Some((highlight, 0.0));
                let icon = changes.object(&format!("ENGAGE_PHONE_ICON_{n}"));
                icon.hidden = Some(false);
                icon.texture = Some(row.texture);
                icon.colour = Some(row.rgba);
                let back = changes.object(&format!("HIGH_LIGHT_{n}"));
                back.hidden = Some(false);
                back.script = Some((highlight, 0.0));
            }
            None => {
                text.text = Some(String::new());
                text.hidden = Some(true);
                changes.object(&format!("ENGAGE_PHONE_ICON_{n}")).hidden = Some(true);
                changes.object(&format!("HIGH_LIGHT_{n}")).hidden = Some(true);
            }
        }
    }
    let (up, down) = sms_mailbox::arrows(mailbox.list.len(), mailbox.selection);
    changes.object("UP_ARROW").hidden = Some(!up);
    changes.object("DOWN_ARROW").hidden = Some(!down);
    let any = !mailbox.list.is_empty();
    for group in [mailbox::DELETE_GROUP, mailbox::READ_GROUP] {
        let change = set(&mut changes, group);
        change.hidden = Some(!any);
        change.script = Some((if any { script::SHOW } else { script::HIDE }, 0.0));
    }
    changes
}

/// The dialog's text (`0x497850`): the subject, the sender and the body.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DialogText {
    pub subject: String,
    pub from: String,
    pub body: String,
}

/// `0x497850`'s lines: the subject's ([`subject_line`]); the sender's, the
/// line `SENDER_LINE` ("From: %s") as `0x4FFA50` reads it around the text
/// of the definition's `+0x10` hash (`0x501470`) as `0x4FFA80` reads it,
/// each the default string's when a file lacks it; and the body.
pub fn dialog_text(
    manager: &Manager,
    data: &MessageData,
    entry: usize,
    strings: &Strings,
) -> DialogText {
    use crate::sms_data::{format_one, resolve};
    let sender = manager
        .entries
        .get(entry)
        .and_then(|e| data.messages.get(e.definition))
        .map_or("", |d| resolve(strings, d.parameters[2]));
    DialogText {
        subject: subject_line(manager, data, entry, strings),
        from: format_one(resolve(strings, sms_display::SENDER_LINE), sender),
        body: manager.body_text(entry, data, strings),
    }
}

/// `UI_EngageMessageDialog.fng` on its text, the body's rows from `start`.
pub fn dialog_changes(text: &DialogText, rows: &[String], start: usize) -> Changes {
    let mut changes = Changes::default();
    set(&mut changes, sms_display::SUBJECT_LABEL).text = Some(text.subject.clone());
    set(&mut changes, sms_display::SENDER_LABEL).text = Some(text.from.clone());
    for slot in 0..sms_display::VISIBLE_ROWS {
        let row = changes.object(&format!("Body_Text_{}", slot + 1));
        row.text = Some(rows.get(start + slot).cloned().unwrap_or_default());
    }
    changes
}

/// FEng's scroll bar widget (`0x542AC0`) as both SMS screens build it:
/// `<name>_Backing`, `_Handle`, `_Arrow_1`, `_Arrow_2`, `_Backing_End_1` and
/// `_2`, the handle a fixed size (`0x52E320`, the widget's flag 1 clear).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scrollbar {
    pub name: &'static str,
    /// Flag 0: along y.
    pub vertical: bool,
    /// The list's `+0x9F` (`0x538490`): the backing and its ends shown after
    /// every placement.
    pub ends: bool,
}

/// The mailbox's rows (`0x4E1C27`: `0x542CA0(pkg, "scrollerina_area",
/// "SideScrollBar", 1, 0, 0, 1)`), ten at once.
pub const MAILBOX_ROWS: Scrollbar = Scrollbar {
    name: "SideScrollBar",
    vertical: true,
    ends: true,
};
/// The mailbox's folders (`0x4E1C57`: `0x542CA0(pkg, "scroll_area",
/// "ScrollBar", 0, 0, 1, 1)`), one at once, five (`0x7F4438`).
pub const MAILBOX_FOLDERS: Scrollbar = Scrollbar {
    name: "ScrollBar",
    vertical: false,
    ends: true,
};
/// The message's body (`0x4978A0`: `0x542AC0(pkg, "SideScrollBar", 1, 0,
/// 0)`), placed by the text's own scroll (`0x5448F0`, `0x497A64`).
pub const DIALOG_ROWS: Scrollbar = Scrollbar {
    name: "SideScrollBar",
    vertical: true,
    ends: false,
};

/// `0x538080(visible, total, index)` with the 1-based index of the first
/// shown: nothing to scroll (`total <= visible`) hides the handle and the
/// arrows; else the backing, the arrows and the ends are shown, the handle
/// too unless the index is 0, its centre along the backing from the first
/// place (half the handle in) by `(length - handle) / (total - visible)` a
/// step, the last index at the far end (`0x52E320`), the other axis kept.
pub fn scrollbar_changes(
    package: &crate::feng::Package,
    bar: Scrollbar,
    visible: usize,
    total: usize,
    index: usize,
) -> Changes {
    let name = |part: &str| feng_hash(&format!("{}_{part}", bar.name));
    let (backing, handle) = (name("Backing"), name("Handle"));
    let arrows = [name("Arrow_1"), name("Arrow_2")];
    let ends = [name("Backing_End_1"), name("Backing_End_2")];
    let mut out = Changes::default();
    let shown = |out: &mut Changes, hash: u32, on: bool| set(out, hash).hidden = Some(!on);
    if total <= visible || total == 0 {
        for hash in [handle, arrows[0], arrows[1]] {
            shown(&mut out, hash, false);
        }
    } else {
        shown(&mut out, backing, true);
        shown(&mut out, handle, index != 0);
        for hash in arrows.into_iter().chain(ends) {
            shown(&mut out, hash, true);
        }
        let words = |hash: u32| {
            package
                .objects
                .iter()
                .find(|object| object.hash == hash)
                .map(|object| object.init_state())
        };
        if let (Some(back), Some(knob)) = (words(backing), words(handle)) {
            use crate::feng::float;
            let axis = if bar.vertical { 1 } else { 0 };
            let length = f64::from(float(&back, 14 + axis));
            let start = f64::from(float(&back, 7 + axis)) - length * 0.5;
            let size = f64::from(float(&knob, 14 + axis));
            let at = index as f64 - 1.0;
            let span = (total as f64 - visible as f64).max(1.0);
            let step = (length - size) / span;
            let place = if at == 0.0 {
                size * 0.5 + start
            } else if total as f64 - 1.0 == at {
                length + start - size * 0.5
            } else {
                size * 0.5 + step * at + start
            };
            let mut centre = [float(&knob, 7), float(&knob, 8)];
            centre[axis] = place as f32;
            set(&mut out, handle).position = Some(centre);
        }
    }
    if bar.ends {
        for hash in [backing, ends[0], ends[1]] {
            shown(&mut out, hash, true);
        }
    }
    out
}

/// The mailbox's two bars: its rows from the first shown, its folders at
/// the open one's place.
pub fn mailbox_bars(package: &crate::feng::Package, mailbox: &Mailbox, first: usize) -> Changes {
    let mut out = scrollbar_changes(
        package,
        MAILBOX_ROWS,
        sms_mailbox::VISIBLE_ROWS,
        mailbox.list.len(),
        first + 1,
    );
    let folder = sms_mailbox::FOLDERS
        .iter()
        .position(|&f| f == mailbox.folder)
        .map_or(0, |at| at + 1);
    out.by_hash.extend(
        scrollbar_changes(
            package,
            MAILBOX_FOLDERS,
            1,
            sms_mailbox::FOLDERS.len(),
            folder,
        )
        .by_hash,
    );
    out
}

/// The message's bar: its body's rows from the first shown.
pub fn dialog_bar(package: &crate::feng::Package, rows: usize, start: usize) -> Changes {
    scrollbar_changes(
        package,
        DIALOG_ROWS,
        sms_display::VISIBLE_ROWS,
        rows,
        start + 1,
    )
}

/// The prompt's title and its icon (`GenericDialog_SMALL.fng`'s "Memory
/// Card"), which the call's empty package name leaves out.
pub const PROMPT_TITLE: [u32; 2] = [0x426C_7B4D, 0xC26A_8D5C];

/// The delete prompt on the question's changes: the words on its body, Yes
/// and No objects, the title hidden. A button whose key a file lacks keeps
/// the package's own text, as the original's labels do.
pub fn delete_prompt(changes: &mut Changes, objects: [u32; 3], strings: &Strings) {
    for (hash, word) in objects.into_iter().zip(delete_words(strings)) {
        set(changes, hash).text = word;
    }
    for hash in PROMPT_TITLE {
        let title = set(changes, hash);
        title.hidden = Some(true);
        title.script = Some((script::HIDE, 0.0));
    }
}

/// The delete prompt's three lines (`0x4CCE82`'s arguments to the generic
/// question `0x558790`): the question as `0x558790` reads it (`0x4FF9D0`,
/// then the default string), and Yes and No as the dialog's labels read
/// theirs (`0x54C3D0` sets the hash, `0x512570` looks it up), `None` where
/// a file lacks one: the label then draws the package's own text
/// (`0x51D170`'s `+0x64`).
pub fn delete_words(strings: &Strings) -> [Option<String>; 3] {
    let label = |key: u32| strings.get(key).map(str::to_string);
    [
        Some(crate::sms_data::resolve(strings, mailbox::DELETE_QUESTION).to_string()),
        label(mailbox::DELETE_YES),
        label(mailbox::DELETE_NO),
    ]
}

/// The objects' hashes the names above stand for, for a probe's list.
pub fn row_hashes(n: usize) -> [u32; 3] {
    [
        feng_hash(&format!("MESSAGE_TEXT_{n}")),
        feng_hash(&format!("HIGH_LIGHT_{n}")),
        feng_hash(&format!("ENGAGE_PHONE_ICON_{n}")),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sms_manager::{Entry, Flags};
    use std::sync::OnceLock;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";
    const ENGLISH: &str = "../nfsu2/LANGUAGES/English.bin";

    fn data() -> Option<MessageData> {
        MessageData::parse(&std::fs::read(GLOBALB).ok()?)
    }

    fn strings() -> Option<Strings> {
        Some(Strings::parse(&std::fs::read(ENGLISH).ok()?))
    }

    fn entry(definition: usize, read: u8) -> Entry {
        Entry {
            definition,
            flags: Flags::from_bytes([read, 0, 0, 0]),
            body: 0,
            argument: 0,
            subject: 0,
        }
    }

    /// The sounds taken: the menu actions and the bare ids.
    fn sounds(
        screen: &mut Screen,
    ) -> (
        Vec<(crate::fe_sounds::Action, crate::fe_sounds::Control)>,
        Vec<i32>,
    ) {
        let (mut menu, mut ids) = (Vec::new(), Vec::new());
        screen.take_sounds(&mut menu, &mut ids);
        (menu, ids)
    }

    /// Both packages' Event Handler (`0x47FF4E7C`) `CALL` sends the
    /// input-ready `0x35F8620B` to the screen's code at 180 ms.
    #[test]
    fn the_input_ready_comes_at_180_ms() {
        use crate::feng::rest_check::package;
        for name in [MAILBOX_PACKAGE, DIALOG_PACKAGE] {
            let Some(package) = package("GLOBAL/InGameCommon.bun", name) else {
                return;
            };
            let ready: Vec<(u32, u32, u32)> = package
                .objects
                .iter()
                .flat_map(|object| {
                    object.scripts.iter().flat_map(move |script| {
                        script
                            .events
                            .iter()
                            .filter(|event| event.message == 0x35F8_620B)
                            .map(move |event| (object.hash, script.id, event.time))
                    })
                })
                .collect();
            let call = crate::feng::feng_hash("CALL");
            assert_eq!(ready, vec![(0x47FF_4E7C, call, 180)], "{name}");
        }
        assert_eq!(READY_TICKS, 720);
    }

    /// Each page plays 0xF at its input-ready, 180 ms after it is built
    /// (`0x4CCC83`, `0x497B4F`), once; a page built again plays it again.
    #[test]
    fn each_page_plays_its_ready_sound() {
        let Some(data) = data() else {
            return;
        };
        let mut manager = Manager {
            entries: vec![entry(0, 0), entry(1, 0)],
            ..Manager::default()
        };
        let (mut screen, _) = Screen::open(&mut manager, &data, 1_000);
        assert!(matches!(screen.page, Page::Mailbox { .. }));
        screen.update(1_000 + READY_TICKS - 1);
        assert_eq!(sounds(&mut screen), (vec![], vec![]));
        screen.update(1_000 + READY_TICKS);
        assert_eq!(sounds(&mut screen), (vec![], vec![READY_SOUND]));
        screen.update(5_000);
        assert_eq!(sounds(&mut screen), (vec![], vec![]));
        // The dialog on the first message: its own input-ready. The step
        // plays DOWN (`0x4CCBDF`).
        screen.input(Input::Down, &mut manager, &data, 5_000);
        assert_eq!(
            sounds(&mut screen),
            (
                vec![(
                    crate::fe_sounds::Action::Down,
                    crate::fe_sounds::Control::Generic
                )],
                vec![]
            )
        );
        assert!(matches!(
            screen.input(Input::Accept, &mut manager, &data, 5_001),
            Outcome::Read { .. }
        ));
        screen.update(5_001 + READY_TICKS - 1);
        assert_eq!(sounds(&mut screen), (vec![], vec![]));
        screen.update(5_001 + READY_TICKS);
        assert_eq!(sounds(&mut screen), (vec![], vec![READY_SOUND]));
        // Back to the mailbox: built again, ready again.
        screen.input(Input::Back, &mut manager, &data, 7_000);
        assert!(matches!(screen.page, Page::Mailbox { .. }));
        screen.update(7_000 + READY_TICKS);
        assert_eq!(sounds(&mut screen), (vec![], vec![READY_SOUND]));
    }

    /// The dialog's Accept closes it with BACK's sample (`0x497B41`).
    #[test]
    fn the_dialogs_accept_plays_backs_sample() {
        use crate::fe_sounds::{Action, Control};
        let Some(data) = data() else {
            return;
        };
        let mut manager = Manager {
            entries: vec![entry(0, 0), entry(1, 0)],
            ..Manager::default()
        };
        let (mut screen, _) = Screen::open(&mut manager, &data, 1_000);
        screen.update(1_000 + READY_TICKS);
        screen.input(Input::Down, &mut manager, &data, 2_000);
        assert!(matches!(
            screen.input(Input::Accept, &mut manager, &data, 2_001),
            Outcome::Read { .. }
        ));
        sounds(&mut screen);
        assert_eq!(
            screen.input(Input::Accept, &mut manager, &data, 5_000),
            Outcome::Closed
        );
        assert_eq!(
            sounds(&mut screen).0,
            vec![(Action::Back, Control::Generic)]
        );
    }

    #[test]
    fn the_object_names_are_the_packages_hashes() {
        assert_eq!(row_hashes(1), [0x0C6E_4198, 0x949F_4946, 0x6BDE_8997]);
        assert_eq!(row_hashes(10), [0x9A36_74C8, 0x2888_7236, 0xE7AF_BCA7]);
        assert_eq!(feng_hash("Body_Text_1"), 0xDE07_5B61);
        assert_eq!(feng_hash("Body_Text_10"), 0x9EF2_C7B1);
        assert_eq!(feng_hash("UP_ARROW"), 0xEDF2_E4EE);
        assert_eq!(feng_hash("DOWN_ARROW"), 0x20D7_3D01);
        assert_eq!(feng_hash("ENGAGE_SMS_MAIL"), hud::ENVELOPE);
        for (name, id) in [
            ("INIT", script::INIT),
            ("HIDE", script::HIDE),
            ("SHOW", script::SHOW),
            ("ANIMATION", script::ANIMATION),
            ("PULSE", script::PULSE),
            ("STATIC", script::STATIC),
            ("HIGHLIGHT", script::HIGHLIGHT),
            ("UNHIGHLIGHT", script::UNHIGHLIGHT),
        ] {
            assert_eq!(feng_hash(name), id, "{name}");
        }
    }

    #[test]
    fn the_envelope_animates_then_stays() {
        let mut e = Envelope::default();
        e.update(1, true, 100, 0);
        assert_eq!((e.state, e.remembered), (2, 1));
        e.update(1, true, 100 + 4000, 0);
        assert_eq!(e.state, 3);
        e.update(1, true, 100 + 16_000, 0);
        assert_eq!(e.state, 4);
        // A second message starts it over; reading both removes it.
        e.update(2, true, 20_000, 0);
        assert_eq!((e.state, e.stamp), (2, 20_000));
        e.update(0, true, 20_001, 0);
        assert_eq!((e.state, e.remembered), (0, 0));
        // Not in free roam's HUD: nothing changes.
        e.update(3, false, 20_002, 0);
        assert_eq!(e.state, 0);
    }

    #[test]
    fn one_pending_opens_the_dialog_and_back_goes_to_its_folder() {
        let Some(data) = data() else {
            return;
        };
        let filed = data
            .messages
            .iter()
            .position(|m| m.folder == 2)
            .expect("a Game Tips message");
        let mut manager = Manager {
            entries: vec![entry(filed, 0)],
            ..Manager::default()
        };
        let (mut screen, outcome) = Screen::open(&mut manager, &data, 0);
        assert_eq!(screen.mode, 1);
        assert_eq!(
            outcome,
            Outcome::Read {
                entry: 0,
                was_unread: true
            }
        );
        assert_eq!(manager.entries[0].flags.read, 1);
        // Back: filed and in its folder, selected.
        assert_eq!(
            screen.input(Input::Back, &mut manager, &data, tick()),
            Outcome::None
        );
        assert_eq!(manager.entries[0].flags.filed, 1);
        let Page::Mailbox { mailbox, .. } = &screen.page else {
            panic!("the mailbox");
        };
        assert_eq!((mailbox.folder, mailbox.selected()), (2, Some(0)));
        // Accept reopens it, read already; Accept leaves.
        assert_eq!(
            screen.input(Input::Accept, &mut manager, &data, tick()),
            Outcome::Read {
                entry: 0,
                was_unread: false
            }
        );
        assert_eq!(
            screen.input(Input::Accept, &mut manager, &data, tick()),
            Outcome::Closed
        );
    }

    /// A clock that has moved on since every earlier reading (the screens
    /// open at 0).
    fn tick() -> u32 {
        use std::sync::atomic::{AtomicU32, Ordering};
        static CLOCK: AtomicU32 = AtomicU32::new(1);
        CLOCK.fetch_add(1, Ordering::Relaxed)
    }

    /// `0x4CCC10` at the tick `0x4E1BF0` stamped: Back, Accept, the
    /// folders and Delete do nothing; the list still moves. The dialog's
    /// Back builds the mailbox at its own tick.
    #[test]
    fn the_mailbox_ignores_its_opening_tick() {
        let Some(data) = data() else {
            return;
        };
        let mut manager = Manager {
            entries: vec![entry(0, 0), entry(1, 0)],
            ..Manager::default()
        };
        let (mut screen, _) = Screen::open(&mut manager, &data, 7);
        assert_eq!(screen.opened, 7);
        for input in [Input::Accept, Input::Back, Input::Right, Input::Delete] {
            assert_eq!(screen.input(input, &mut manager, &data, 7), Outcome::None);
        }
        // The opening tick's Back is not taken, and plays nothing.
        assert_eq!(sounds(&mut screen), (vec![], vec![]));
        let Page::Mailbox {
            mailbox, question, ..
        } = &screen.page
        else {
            panic!("the mailbox");
        };
        assert_eq!((mailbox.state, mailbox.folder, *question), (0, 1, None));
        screen.input(Input::Down, &mut manager, &data, 7);
        assert_eq!(
            sounds(&mut screen).0,
            [(
                crate::fe_sounds::Action::Down,
                crate::fe_sounds::Control::Generic
            )]
        );
        let Page::Mailbox { mailbox, .. } = &screen.page else {
            panic!("the mailbox");
        };
        assert_eq!(mailbox.selected(), Some(0));
        assert_eq!(
            screen.input(Input::Accept, &mut manager, &data, 8),
            Outcome::Read {
                entry: 0,
                was_unread: true
            }
        );
        // Back from the dialog opens the mailbox at that tick; the
        // dialog's Back plays nothing (`0x497B00`).
        assert_eq!(
            screen.input(Input::Back, &mut manager, &data, 9),
            Outcome::None
        );
        assert_eq!(sounds(&mut screen), (vec![], vec![]));
        assert_eq!(screen.opened, 9);
        assert_eq!(
            screen.input(Input::Back, &mut manager, &data, 9),
            Outcome::None
        );
        assert_eq!(sounds(&mut screen), (vec![], vec![]));
        // The mailbox's Back closes with the front end's Back on its
        // Generic control (`0x4CCCE9`, `0x50D150`), taken once.
        assert_eq!(
            screen.input(Input::Back, &mut manager, &data, 10),
            Outcome::Closed
        );
        assert_eq!(
            sounds(&mut screen),
            (
                vec![(
                    crate::fe_sounds::Action::Back,
                    crate::fe_sounds::Control::Generic
                )],
                vec![]
            )
        );
        assert_eq!(sounds(&mut screen), (vec![], vec![]));
    }

    /// Accept on an empty folder: state 2, then 4 with nothing opened
    /// (`0x497810`); the mailbox stays, its folders and Back working.
    #[test]
    fn accept_on_an_empty_folder_opens_nothing() {
        let Some(data) = data() else {
            return;
        };
        let mut manager = Manager {
            entries: vec![entry(0, 0), entry(1, 0)],
            ..Manager::default()
        };
        let (mut screen, _) = Screen::open(&mut manager, &data, 0);
        screen.input(Input::Right, &mut manager, &data, tick());
        let Page::Mailbox { mailbox, .. } = &screen.page else {
            panic!("the mailbox");
        };
        assert_eq!((mailbox.folder, mailbox.selected()), (2, None));
        assert_eq!(
            screen.input(Input::Accept, &mut manager, &data, tick()),
            Outcome::None
        );
        let Page::Mailbox { mailbox, .. } = &screen.page else {
            panic!("the mailbox, still");
        };
        assert_eq!((mailbox.state, mailbox.folder), (4, 2));
        screen.input(Input::Left, &mut manager, &data, tick());
        assert_eq!(
            screen.input(Input::Accept, &mut manager, &data, tick()),
            Outcome::Read {
                entry: 1,
                was_unread: true
            }
        );
        // Back from the empty folder's Accept still leaves.
        let mut manager = Manager {
            entries: vec![entry(0, 0), entry(1, 0)],
            ..Manager::default()
        };
        let (mut screen, _) = Screen::open(&mut manager, &data, 0);
        screen.input(Input::Right, &mut manager, &data, tick());
        screen.input(Input::Accept, &mut manager, &data, tick());
        assert_eq!(
            screen.input(Input::Back, &mut manager, &data, tick()),
            Outcome::Closed
        );
    }

    #[test]
    fn the_delete_prompt_is_the_generic_question() {
        use crate::fe_sounds::{Action as A, Control::Generic};
        let Some(data) = data() else {
            return;
        };
        let mut manager = Manager {
            entries: vec![entry(0, 0), entry(1, 0)],
            ..Manager::default()
        };
        let (mut screen, _) = Screen::open(&mut manager, &data, 0);
        let take = |screen: &mut Screen| -> Vec<Sound> { screen.sounds.drain(..).collect() };
        let question = |screen: &Screen| match &screen.page {
            Page::Mailbox { question, .. } => *question,
            Page::Dialog { .. } => panic!("the mailbox"),
        };
        take(&mut screen);
        screen.input(Input::Down, &mut manager, &data, tick());
        screen.input(Input::Down, &mut manager, &data, tick());
        assert_eq!(take(&mut screen), [Sound::Menu(A::Down, Generic)]);
        screen.input(Input::Delete, &mut manager, &data, tick());
        assert_eq!(take(&mut screen), [Sound::Menu(A::Select, Generic)]);
        assert_eq!(question(&screen), Some(false));
        for input in [Input::Up, Input::Down, Input::Delete] {
            screen.input(input, &mut manager, &data, tick());
        }
        assert_eq!(
            (take(&mut screen), question(&screen)),
            (vec![], Some(false))
        );
        screen.input(Input::Right, &mut manager, &data, tick());
        screen.input(Input::Left, &mut manager, &data, tick());
        screen.input(Input::Left, &mut manager, &data, tick());
        assert_eq!(
            take(&mut screen),
            [
                Sound::Menu(A::Right, Generic),
                Sound::Menu(A::Left, Generic),
                Sound::Menu(A::Left, Generic)
            ]
        );
        assert_eq!(question(&screen), Some(true));
        screen.input(Input::Back, &mut manager, &data, tick());
        assert_eq!(take(&mut screen), [Sound::Menu(A::Back, Generic)]);
        assert_eq!(
            (question(&screen), manager.entries[0].flags.deleted),
            (None, 0)
        );
        screen.input(Input::Delete, &mut manager, &data, tick());
        screen.input(Input::Left, &mut manager, &data, tick());
        take(&mut screen);
        screen.input(Input::Accept, &mut manager, &data, tick());
        assert_eq!(take(&mut screen), [Sound::Menu(A::Select, Generic)]);
        assert_eq!(manager.entries[0].flags.deleted, 1);
    }

    #[test]
    fn two_pending_open_the_inbox_and_delete_asks_first() {
        let Some(data) = data() else {
            return;
        };
        let mut manager = Manager {
            entries: vec![entry(0, 0), entry(1, 0)],
            ..Manager::default()
        };
        let (mut screen, outcome) = Screen::open(&mut manager, &data, 0);
        assert_eq!((screen.mode, outcome), (2, Outcome::None));
        // Newest first.
        let Page::Mailbox { mailbox, .. } = &screen.page else {
            panic!("the mailbox");
        };
        assert_eq!((mailbox.folder, mailbox.list.clone()), (1, vec![1, 0]));
        screen.input(Input::Down, &mut manager, &data, tick());
        screen.input(Input::Delete, &mut manager, &data, tick());
        let Page::Mailbox { question, .. } = &screen.page else {
            panic!("the mailbox");
        };
        assert_eq!(*question, Some(false), "No by default");
        // No keeps it; Yes deletes it.
        screen.input(Input::Accept, &mut manager, &data, tick());
        assert_eq!(manager.entries[0].flags.deleted, 0);
        screen.input(Input::Delete, &mut manager, &data, tick());
        screen.input(Input::Left, &mut manager, &data, tick());
        screen.input(Input::Accept, &mut manager, &data, tick());
        assert_eq!(manager.entries[0].flags.deleted, 1);
        let Page::Mailbox { mailbox, .. } = &screen.page else {
            panic!("the mailbox");
        };
        assert_eq!(mailbox.list, vec![1]);
        // The folders stop at either end.
        screen.input(Input::Left, &mut manager, &data, tick());
        let Page::Mailbox { mailbox, .. } = &screen.page else {
            panic!("the mailbox");
        };
        assert_eq!(mailbox.folder, 1);
        assert_eq!(
            screen.input(Input::Back, &mut manager, &data, tick()),
            Outcome::Closed
        );
    }

    #[test]
    fn the_list_window_follows_the_selection() {
        let Some(data) = data() else {
            return;
        };
        let mut manager = Manager {
            entries: (0..14).map(|d| entry(d, 0)).collect(),
            ..Manager::default()
        };
        let (mut screen, _) = Screen::open(&mut manager, &data, 0);
        for _ in 0..12 {
            screen.input(Input::Down, &mut manager, &data, tick());
        }
        let Page::Mailbox { mailbox, first, .. } = &screen.page else {
            panic!("the mailbox");
        };
        assert_eq!((mailbox.selection, *first), (12, 3));
        for _ in 0..5 {
            screen.input(Input::Up, &mut manager, &data, tick());
        }
        let Page::Mailbox { mailbox, first, .. } = &screen.page else {
            panic!("the mailbox");
        };
        assert_eq!((mailbox.selection, *first), (7, 3));
    }

    /// Before and after the screens drew the rest (`feng::rest_check`):
    /// the HUD's envelope in each state, the mailbox empty and with
    /// messages, its delete prompt and the message dialog draw differently
    /// only where the rest moves or hides as the PC's and the code does not
    /// show.
    #[test]
    fn the_screens_draw_the_rest() {
        use crate::feng::rest_check::{fonts_and_strings, package, unexplained};
        let (Some((fonts, strings)), Some(data)) = (fonts_and_strings(), data()) else {
            return;
        };
        let mut failures = Vec::new();
        let mut check = |bundle: &str, name: &str, changes: Changes| {
            let package = package(bundle, name).expect(name);
            failures.extend(unexplained(&package, &changes, &fonts, &strings, &[]));
        };
        for state in [2, 3, 4] {
            for ms in [0.0, 400.0] {
                let changes = envelope_changes(state, 3, ms).expect("drawn");
                check("GLOBAL/InGameFreeRoam.bun", "HUD_SingleRace.fng", changes);
            }
        }
        for count in [0, 3] {
            let mut manager = Manager {
                entries: (0..count).map(|d| entry(d, 0)).collect(),
                ..Manager::default()
            };
            let (screen, _) = Screen::open(&mut manager, &data, 0);
            let mailbox = match &screen.page {
                Page::Mailbox { mailbox, .. } => mailbox.clone(),
                _ => continue,
            };
            let changes = mailbox_changes(&mailbox, 0, &manager, &data, &strings);
            check("GLOBAL/InGameCommon.bun", MAILBOX_PACKAGE, changes);
        }
        let mut changes = Changes::default();
        delete_prompt(
            &mut changes,
            [0x1E26_40FA, 0xDA47_3D2F, 0xDA47_3D30],
            &strings,
        );
        check(
            "GLOBAL/InGameCommon.bun",
            "IG_GenericDialog_SMALL.fng",
            changes,
        );
        let text = DialogText {
            subject: "Subject: Race".to_string(),
            from: "From: Rachel".to_string(),
            body: "Body".to_string(),
        };
        let rows = vec!["One".to_string(), "Two".to_string()];
        check(
            "GLOBAL/InGameCommon.bun",
            DIALOG_PACKAGE,
            dialog_changes(&text, &rows, 0),
        );
        assert!(failures.is_empty(), "{failures:#?}");
    }

    /// Every sender class's mailbox icon draws in the original's colour,
    /// the `FEColor` words blue first (`0x4974A0`, `0x51D860`): a special
    /// event's, class 3, a light green, red 202 over blue 138 (run 0364's
    /// mark, drawn mint until 2026-12-12). The HUD envelope's animation
    /// blinks in the same colour: whole at its start, clear at 300 ms.
    #[test]
    fn every_class_draws_in_its_colour() {
        use crate::feng::rest_check::{fonts_and_strings, package};
        let (Some((fonts, strings)), Some(data)) = (fonts_and_strings(), data()) else {
            return;
        };
        let mailbox_package = package("GLOBAL/InGameCommon.bun", MAILBOX_PACKAGE).expect("mailbox");
        let hud = package("GLOBAL/InGameFreeRoam.bun", "HUD_SingleRace.fng").expect("hud");
        let icon = feng_hash("ENGAGE_PHONE_ICON_1");
        let close = |got: [u8; 4], want: [u8; 4]| {
            got.iter()
                .zip(want)
                .all(|(&got, want)| got.abs_diff(want) <= 1)
        };
        let mut classes = std::collections::BTreeSet::new();
        for (definition, message) in data.messages.iter().enumerate() {
            if !classes.insert(message.sender_class) {
                continue;
            }
            let manager = Manager {
                entries: vec![entry(definition, 0)],
                ..Manager::default()
            };
            // A message not yet filed lists in the Inbox, folder 1.
            let mailbox = sms_mailbox::Mailbox::new(&manager, &data, 1);
            assert_eq!(mailbox.list, [0], "{}", message.name);
            let changes = mailbox_changes(&mailbox, 0, &manager, &data, &strings);
            let want = sms_display::sender_rgba(message.sender_class);
            assert_eq!(changes.by_hash[&icon].colour, Some(want));
            let index = mailbox_package
                .objects
                .iter()
                .position(|object| object.hash == icon)
                .expect("the icon");
            let drawn: Vec<[u8; 4]> =
                crate::feng::quads(&mailbox_package, &changes, &fonts, &strings)
                    .into_iter()
                    .filter(|quad| quad.object == index)
                    .map(|quad| quad.colours[0])
                    .collect();
            assert!(!drawn.is_empty(), "{}", message.name);
            for colour in drawn {
                assert!(close(colour, want), "{} {colour:?} {want:?}", message.name);
            }
            let whole = envelope_colour(&hud, message.sender_class, 0.0).expect("the envelope");
            assert_eq!(whole, want, "{}", message.name);
            let blink = envelope_colour(&hud, message.sender_class, 300.0).expect("the envelope");
            assert_eq!(blink, [want[0], want[1], want[2], 0], "{}", message.name);
            let changes = envelope_changes_on(&hud, 2, message.sender_class, 0.0).expect("drawn");
            assert_eq!(changes.by_hash[&hud::ENVELOPE].colour, Some(want));
        }
        assert!(classes.contains(&3), "{classes:?}");
        assert_eq!(sms_display::sender_rgba(3), [202, 244, 138, 255]);
    }
}
