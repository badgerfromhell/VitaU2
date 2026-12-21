//! The SMS mailbox's rules (item 70, research note N14 steps 3 and 4,
//! `n14_mailbox_spec.json`; `0x4CC900`, `0x4CCC10`, `0x4976B0`, `0x497810`,
//! `0x4977C0`, `0x514D80`, `0x5014C0`).
//!
//! - **The list** (`0x4CC900`): the retained messages newest first, a
//!   deleted one skipped. An unfiled message is in folder 1; a filed one is
//!   in its definition's folder (`+3`, signed). Folders are 1 to 5
//!   (`0x7F4438`'s table).
//! - **Opening** (`0x4976B0`): the pending messages are recounted; exactly
//!   one opens `UI_EngageMessageDialog.fng` on it (mode `83632C` 1), any
//!   other count opens `UI_SMS_Mailbox.fng` (mode 2) on folder 1.
//! - **The handler** (`0x4CCC10`): events by hash, kept exactly: a guessed
//!   button name must not reverse them. A frame in which `F+4C` equals
//!   `8651AC` suppresses accept, back, the folders and the delete prompt:
//!   the constructor (`0x4E1BF0`) stamps `+0x4C` with the clock, so the
//!   tick the mailbox opens ignores them. Back plays the front end's Back
//!   (`0x50D150`, action 10, `0x4CCD0C`); Accept only sets its state
//!   (`0x4CCCDA`). The tick (`C98356BA`) then acts on the state: Accept's
//!   opens the selected message (`0x497810`), and with none selected, an
//!   empty folder's, opens nothing and leaves the mailbox up in state 4.
//! - **Closing** (`0x4977C0`): the mode is cleared, every read message is
//!   filed (`0x514D80`), and the packages are removed.
//!
//! The screen itself is FEng (`UI_SMS_Mailbox.fng`, ten visible rows,
//! `MESSAGE_TEXT_%d` and `HIGH_LIGHT_%d`); `sms_display` carries the row,
//! icon and body kernels.

use crate::sms_data::MessageData;
use crate::sms_manager::Manager;

/// `0x7F4438`: the five folders.
pub const FOLDERS: [i32; 5] = [1, 2, 3, 4, 5];
/// The rows the screen shows at once (`MESSAGE_TEXT_1..10`); not a capacity.
pub const VISIBLE_ROWS: usize = 10;

/// `0x4CC900`: the manager's indices listed in a folder, newest first.
pub fn listed(manager: &Manager, data: &MessageData, folder: i32) -> Vec<usize> {
    (0..manager.entries.len())
        .rev()
        .filter(|&i| {
            let entry = &manager.entries[i];
            if entry.flags.deleted == 1 {
                return false;
            }
            if entry.flags.filed == 0 {
                folder == 1
            } else {
                data.messages
                    .get(entry.definition)
                    .is_some_and(|d| i32::from(d.folder) == folder)
            }
        })
        .collect()
}

/// What `0x4976B0` opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    /// `UI_EngageMessageDialog.fng`, mode 1, on the one pending message.
    Dialog { entry: usize },
    /// `UI_SMS_Mailbox.fng`, mode 2, on folder 1 and no entry (`836334`).
    Mailbox { folder: i32 },
}

impl Open {
    pub fn package(&self) -> &'static str {
        match self {
            Open::Dialog { .. } => "UI_EngageMessageDialog.fng",
            Open::Mailbox { .. } => "UI_SMS_Mailbox.fng",
        }
    }

    /// `83632C`.
    pub fn mode(&self) -> u32 {
        match self {
            Open::Dialog { .. } => 1,
            Open::Mailbox { .. } => 2,
        }
    }
}

/// `0x4976B0`. The cached pending count is recounted from the flags.
pub fn open(manager: &mut Manager) -> Open {
    manager.pending = manager.pending_count();
    if manager.pending == 1 {
        if let Some(entry) = manager.entries.iter().position(|e| e.is_pending()) {
            return Open::Dialog { entry };
        }
    }
    Open::Mailbox { folder: 1 }
}

/// What the finished event (`C98356BA`) does with the state the handler
/// left (`0x4CCC10`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    /// States 1 and 3: `0x4977C0`, close.
    Close,
    /// State 2: `0x497810`, open the selected message.
    OpenSelected,
    /// Any other state is unchanged.
    Nothing,
}

/// The state after the finished event, and what it did.
pub fn finish(state: u8) -> (u8, Finish) {
    match state {
        1 | 3 => (4, Finish::Close),
        2 => (4, Finish::OpenSelected),
        other => (other, Finish::Nothing),
    }
}

/// The handler's events (`0x4CCC10`).
pub mod event {
    pub const BACK: u32 = 0x911A_B364;
    pub const ACCEPT: u32 = 0x4064_15E3;
    pub const ACCEPT_ALT: u32 = 0x0C40_7210;
    pub const FINISHED: u32 = 0xC983_56BA;
    pub const DELETE_PROMPT: u32 = 0xC519_BFC0;
    pub const DELETE_CONFIRM: u32 = 0x01F2_3C75;
    pub const DELETE_CANCEL: u32 = 0x34DC_1BCF;
    pub const LIST_UP: u32 = 0x7261_9778;
    pub const LIST_DOWN: u32 = 0x911C_0A4B;
    pub const FOLDER_BACK: [u32; 2] = [0x5073_EF13, 0x9120_409E];
    pub const FOLDER_FORWARD: [u32; 2] = [0xB597_1BF1, 0xD9FE_EC59];
    pub const SELECTION: u32 = 0x9803_F6E2;
}

/// What the handler asks the screen for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    /// The front end's sound for an action on the screen's control
    /// (`0x50D150(F+4, action, F+0x30)`): Back on the mailbox's control 0,
    /// Generic (its base constructor `0x551DE0` clears `+0x30` and
    /// `0x4E1BF0` leaves it).
    Sound(crate::fe_sounds::Action, crate::fe_sounds::Control),
    /// The list is rebuilt and its rows redrawn.
    Rebuild,
    /// The confirmation (`0x558790`) opens, with its two callbacks.
    DeletePrompt,
    /// The selection moved: arrows and icons refresh.
    Refresh,
    /// The finished event closes the mailbox.
    Close(Finish),
}

/// The up and down arrows shown (`0x4B2190`): neither for an empty list;
/// at the first row (the list's head, `+0x60`) the up hidden and the down
/// shown, a single row's too, the first's test coming before the last's;
/// at the last row (`+0x64`) the up shown and the down hidden; both
/// between.
pub fn arrows(len: usize, selection: usize) -> (bool, bool) {
    if len == 0 {
        return (false, false);
    }
    if selection == 0 {
        return (false, true);
    }
    if selection + 1 >= len {
        return (true, false);
    }
    (true, true)
}

/// A front end sound the mailbox asks for (`0x50D150(F+4, action, 0)`).
pub type Sound = (crate::fe_sounds::Action, crate::fe_sounds::Control);

/// The mailbox screen's state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mailbox {
    pub folder: i32,
    /// The listed entries, newest first.
    pub list: Vec<usize>,
    /// The selected row of `list`.
    pub selection: usize,
    /// The handler's state: 0 running, 1 backed out, 2 accepted, 3 emptied,
    /// 4 finishing.
    pub state: u8,
    /// Byte `1AC`: selection updates on; off while the confirmation is up.
    pub updates: bool,
    /// The row that was current at the last refresh.
    last_shown: Option<usize>,
    /// `0x836334`: the message last opened, which a rebuild selects when
    /// the folder lists it.
    pub remembered: Option<usize>,
    /// The sounds the handler asked for since the screen last took them:
    /// the list's and the folders' steps and the delete prompt's opening.
    pub sounds: Vec<Sound>,
}

impl Mailbox {
    /// A mailbox opened on a folder (the constructor `0x4E1BF0`).
    pub fn new(manager: &Manager, data: &MessageData, folder: i32) -> Self {
        let list = listed(manager, data, folder);
        Self {
            folder,
            list,
            selection: 0,
            state: 0,
            updates: true,
            last_shown: None,
            remembered: None,
            sounds: Vec::new(),
        }
    }

    /// The selected message, as a manager index.
    pub fn selected(&self) -> Option<usize> {
        self.list.get(self.selection).copied()
    }

    /// `0x4CC900`, which a delete (`0x4CCB10`) and a folder's step run:
    /// the list rebuilt for the folder, its window back at the first row
    /// (`0x543470(1)`) and stepped down to the remembered message
    /// (`0x836334`, `0x51F440`, `0x54EDD0`) when the folder lists it, else
    /// the first row selected.
    pub fn rebuild(&mut self, manager: &Manager, data: &MessageData) {
        self.list = listed(manager, data, self.folder);
        self.selection = self
            .remembered
            .and_then(|entry| self.list.iter().position(|&i| i == entry))
            .unwrap_or(0);
        self.last_shown = None;
    }

    /// One event. `suppressed` is the frame test (`F+4C == 8651AC`): the
    /// tick the mailbox was built.
    pub fn handle(
        &mut self,
        hash: u32,
        suppressed: bool,
        manager: &mut Manager,
        data: &MessageData,
    ) -> Action {
        use event::*;
        match hash {
            // `0x4CCCE9`: the state, then the Back sound (action 10).
            BACK if !suppressed => {
                self.state = 1;
                Action::Sound(
                    crate::fe_sounds::Action::Back,
                    crate::fe_sounds::Control::Generic,
                )
            }
            ACCEPT | ACCEPT_ALT if !suppressed => {
                self.state = 2;
                Action::None
            }
            // `0x4CCE5C`: with a row selected, updates off, the prompt
            // (`0x558790`), then SELECT on the mailbox's control
            // (`0x4CCEBE`, `0x50D150(F+4, 8, F+0x30)`).
            DELETE_PROMPT if !suppressed => {
                if self.selected().is_none() {
                    return Action::None;
                }
                self.updates = false;
                self.sounds.push((
                    crate::fe_sounds::Action::Select,
                    crate::fe_sounds::Control::Generic,
                ));
                Action::DeletePrompt
            }
            DELETE_CONFIRM => {
                if let Some(index) = self.selected() {
                    manager.delete(index);
                }
                self.rebuild(manager, data);
                if self.list.is_empty() {
                    self.state = 3;
                }
                self.updates = true;
                Action::Rebuild
            }
            DELETE_CANCEL => {
                self.updates = true;
                Action::None
            }
            LIST_UP => self.step(-1),
            LIST_DOWN => self.step(1),
            h if FOLDER_BACK.contains(&h) && !suppressed => self.move_folder(-1, manager, data),
            h if FOLDER_FORWARD.contains(&h) && !suppressed => self.move_folder(1, manager, data),
            SELECTION if self.updates => {
                let current = self.selected();
                if current != self.last_shown {
                    self.last_shown = current;
                    Action::Refresh
                } else {
                    Action::None
                }
            }
            FINISHED => {
                let (state, finish) = finish(self.state);
                self.state = state;
                Action::Close(finish)
            }
            _ => Action::None,
        }
    }

    /// `0x4CCB40`: nothing on an empty list. Up short of the first row
    /// plays UP (`0x50D150(F+4, 6, 0)`) and steps; Down short of the last
    /// plays DOWN (action 7) when the next row's `+0x14` is set, which
    /// `0x4CC7C0` sets on every row, and steps. At either end, no sound.
    fn step(&mut self, by: isize) -> Action {
        if self.list.is_empty() {
            return Action::None;
        }
        let (sound, to) = if by < 0 {
            if self.selection == 0 {
                return Action::None;
            }
            (crate::fe_sounds::Action::Up, self.selection - 1)
        } else {
            if self.selection + 1 >= self.list.len() {
                return Action::None;
            }
            (crate::fe_sounds::Action::Down, self.selection + 1)
        };
        self.sounds
            .push((sound, crate::fe_sounds::Control::Generic));
        self.selection = to;
        Action::Refresh
    }

    /// The folders' step (`0x4B2110(-1)` back, `0x4CCDD1` forward): short
    /// of its end the folder steps with action 6, UP's, either way
    /// (`0x50D150(F+4, 6, 0)`); then, moved or not, `0x4CC900` rebuilds the
    /// list.
    fn move_folder(&mut self, by: i32, manager: &Manager, data: &MessageData) -> Action {
        let to = self.folder + by;
        if FOLDERS.contains(&to) {
            self.folder = to;
            self.sounds.push((
                crate::fe_sounds::Action::Up,
                crate::fe_sounds::Control::Generic,
            ));
        }
        self.rebuild(manager, data);
        Action::Rebuild
    }
}

/// `0x4977C0`'s message half: the mailbox closes and every read message is
/// filed (`0x514D80`).
pub fn close(manager: &mut Manager) {
    manager.file_read();
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    fn data() -> Option<MessageData> {
        MessageData::parse(&std::fs::read(GLOBALB).ok()?)
    }

    fn seeded(n: usize) -> Manager {
        let mut manager = Manager::default();
        for i in 0..n {
            manager.append_plain(i);
        }
        manager
    }

    /// The handler's hash transitions, as the finding states them.
    #[test]
    fn the_handler_keeps_the_native_hash_transitions() {
        let Some(data) = data() else {
            return;
        };
        let mut manager = seeded(3);
        let mut mailbox = Mailbox::new(&manager, &data, 1);
        assert_eq!(mailbox.list, vec![2, 1, 0]);
        // A suppressed frame blocks accept, back, the folders and the prompt.
        for hash in [
            event::BACK,
            event::ACCEPT,
            event::ACCEPT_ALT,
            event::DELETE_PROMPT,
            event::FOLDER_BACK[0],
            event::FOLDER_FORWARD[1],
        ] {
            assert_eq!(
                mailbox.handle(hash, true, &mut manager, &data),
                Action::None
            );
        }
        assert_eq!(
            (mailbox.state, mailbox.folder, mailbox.updates),
            (0, 1, true)
        );
        // Accept and back set states 2 and 1; back plays its sound.
        assert_eq!(
            mailbox.handle(event::ACCEPT_ALT, false, &mut manager, &data),
            Action::None
        );
        assert_eq!(mailbox.state, 2);
        assert_eq!(
            mailbox.handle(event::FINISHED, false, &mut manager, &data),
            Action::Close(Finish::OpenSelected)
        );
        assert_eq!(mailbox.state, 4);
        // Finished again: state 4 is left alone.
        assert_eq!(
            mailbox.handle(event::FINISHED, false, &mut manager, &data),
            Action::Close(Finish::Nothing)
        );
        mailbox.state = 0;
        assert_eq!(
            mailbox.handle(event::BACK, false, &mut manager, &data),
            Action::Sound(
                crate::fe_sounds::Action::Back,
                crate::fe_sounds::Control::Generic
            )
        );
        assert_eq!(mailbox.state, 1);
        assert_eq!(
            mailbox.handle(event::FINISHED, false, &mut manager, &data),
            Action::Close(Finish::Close)
        );
        // The list moves one row and stops at its ends, silent there.
        mailbox.state = 0;
        mailbox.sounds.clear();
        assert_eq!(
            mailbox.handle(event::LIST_UP, false, &mut manager, &data),
            Action::None
        );
        assert!(mailbox.sounds.is_empty());
        assert_eq!(
            mailbox.handle(event::LIST_DOWN, false, &mut manager, &data),
            Action::Refresh
        );
        assert_eq!(mailbox.selected(), Some(1));
        assert_eq!(arrows(3, 0), (false, true));
        assert_eq!(arrows(3, 1), (true, true));
        assert_eq!(arrows(3, 2), (true, false));
        assert_eq!(arrows(0, 0), (false, false));
        // One row: the first's test first, the down arrow shown.
        assert_eq!(arrows(1, 0), (false, true));
        // The selection refresh happens only when the row changed, and only
        // while updates are on.
        assert_eq!(
            mailbox.handle(event::SELECTION, false, &mut manager, &data),
            Action::Refresh
        );
        assert_eq!(
            mailbox.handle(event::SELECTION, false, &mut manager, &data),
            Action::None
        );
        // Delete: the prompt switches updates off, either callback back on.
        assert_eq!(
            mailbox.handle(event::DELETE_PROMPT, false, &mut manager, &data),
            Action::DeletePrompt
        );
        assert!(!mailbox.updates);
        assert_eq!(
            mailbox.handle(event::SELECTION, false, &mut manager, &data),
            Action::None
        );
        mailbox.handle(event::DELETE_CANCEL, false, &mut manager, &data);
        assert!(mailbox.updates);
        mailbox.handle(event::DELETE_PROMPT, false, &mut manager, &data);
        assert_eq!(
            mailbox.handle(event::DELETE_CONFIRM, false, &mut manager, &data),
            Action::Rebuild
        );
        assert!(mailbox.updates);
        assert_eq!(mailbox.list, vec![2, 0]);
        // `0x4CC900`: back to the first row, nothing remembered.
        assert_eq!(mailbox.selection, 0);
        assert_eq!(manager.entries[1].flags.deleted, 1);
        assert_eq!(mailbox.state, 0);
        // The last row deleted leaves state 3.
        for _ in 0..2 {
            mailbox.handle(event::DELETE_PROMPT, false, &mut manager, &data);
            mailbox.handle(event::DELETE_CONFIRM, false, &mut manager, &data);
        }
        assert!(mailbox.list.is_empty());
        assert_eq!(mailbox.state, 3);
        // An empty mailbox has nothing to delete.
        assert_eq!(
            mailbox.handle(event::DELETE_PROMPT, false, &mut manager, &data),
            Action::None
        );
        assert_eq!(
            mailbox.handle(event::FINISHED, false, &mut manager, &data),
            Action::Close(Finish::Close)
        );
    }

    #[test]
    fn the_folders_move_and_close_files_the_read() {
        let Some(data) = data() else {
            return;
        };
        let mut manager = seeded(2);
        let mut mailbox = Mailbox::new(&manager, &data, 1);
        assert_eq!(
            mailbox.handle(event::FOLDER_FORWARD[0], false, &mut manager, &data),
            Action::Rebuild
        );
        assert_eq!(mailbox.folder, 2);
        for _ in 0..4 {
            mailbox.handle(event::FOLDER_FORWARD[1], false, &mut manager, &data);
        }
        assert_eq!(mailbox.folder, 5);
        // At the last folder: no step and no sound, the list rebuilt all
        // the same (`0x4CCE11`).
        mailbox.sounds.clear();
        assert_eq!(
            mailbox.handle(event::FOLDER_FORWARD[0], false, &mut manager, &data),
            Action::Rebuild
        );
        assert_eq!(mailbox.folder, 5);
        assert!(mailbox.sounds.is_empty());
        // Closing files the read ones only.
        manager.read(0, 0);
        close(&mut manager);
        assert_eq!(manager.entries[0].flags.filed, 1);
        assert_eq!(manager.entries[1].flags.filed, 0);
        // A filed message lists in its definition's folder.
        let folder = i32::from(data.messages[0].folder);
        assert!(listed(&manager, &data, folder).contains(&0));
        assert_eq!(listed(&manager, &data, 1), vec![1]);
    }

    /// The steps' sounds: the list's UP short of its first row and DOWN
    /// short of its last, the folders' action 6 both ways, SELECT as the
    /// delete prompt opens; a rebuild selecting the remembered message.
    #[test]
    fn the_steps_sound_as_the_original_and_a_rebuild_keeps_the_opened() {
        use crate::fe_sounds::{Action as A, Control::Generic};
        let Some(data) = data() else {
            return;
        };
        let mut manager = seeded(3);
        let mut mailbox = Mailbox::new(&manager, &data, 1);
        mailbox.handle(event::LIST_DOWN, false, &mut manager, &data);
        mailbox.handle(event::LIST_DOWN, false, &mut manager, &data);
        mailbox.handle(event::LIST_DOWN, false, &mut manager, &data);
        mailbox.handle(event::LIST_UP, false, &mut manager, &data);
        assert_eq!(
            mailbox.sounds,
            [(A::Down, Generic), (A::Down, Generic), (A::Up, Generic)]
        );
        mailbox.sounds.clear();
        mailbox.handle(event::DELETE_PROMPT, false, &mut manager, &data);
        assert_eq!(mailbox.sounds, [(A::Select, Generic)]);
        mailbox.handle(event::DELETE_CANCEL, false, &mut manager, &data);
        mailbox.sounds.clear();
        mailbox.handle(event::FOLDER_FORWARD[1], false, &mut manager, &data);
        mailbox.handle(event::FOLDER_BACK[1], false, &mut manager, &data);
        mailbox.handle(event::FOLDER_BACK[0], false, &mut manager, &data);
        assert_eq!(mailbox.sounds, [(A::Up, Generic), (A::Up, Generic)]);
        assert_eq!(mailbox.folder, 1);
        // The remembered message selected after a rebuild, the first row
        // once it is gone.
        mailbox.remembered = Some(0);
        mailbox.rebuild(&manager, &data);
        assert_eq!(mailbox.selected(), Some(0));
        manager.delete(0);
        mailbox.rebuild(&manager, &data);
        assert_eq!((mailbox.selection, mailbox.selected()), (0, Some(2)));
        // An empty folder: the list's steps silent.
        mailbox.sounds.clear();
        mailbox.folder = 4;
        mailbox.rebuild(&manager, &data);
        mailbox.handle(event::LIST_DOWN, false, &mut manager, &data);
        mailbox.handle(event::LIST_UP, false, &mut manager, &data);
        assert!(mailbox.sounds.is_empty());
    }
}
