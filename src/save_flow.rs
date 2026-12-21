//! A save point's flow in the career (`career_carry::SAVE_POINTS`): the
//! original calls `0x4A3100` with screen 1, which pushes `MC_Main.fng` over
//! the screen that called (`0x55DDA0(0x96DDA9E6)`, `0x555EB0`), and
//! `MC_Main`'s states (`0x4E8D30`) and the memory card library's own
//! question and report run there. `main.rs` draws the step on `MC_Main`
//! (`front_end_menu::mc_main_changes`), opens the system keyboard and
//! writes the save asked for; the front end's own flows are
//! `front_end_menu`'s.
//!
//! The way, by the call's flags (its mode `flags & 0xF0`):
//! - Mode `0x40` with no profile named (`0x4F33A0` on `0x502FE0`): state 2,
//!   `CREATE_NEW_PROFILE_MENU`, No focused; Yes the name's box (state 3),
//!   No out unsaved (`0x8867412D`).
//! - Mode `0x50` with none named (`0x4F3570`): out at once, unsaved
//!   (`0x461A18EE`).
//! - Mode `0x40` with a profile named: state 4 ([`Flow::begin`]), which
//!   without `0x4000` goes on to state 6 under Autosave, and with the
//!   library's `+6` and `+8` both set to state 6 unconfirmed (`0x100000`),
//!   a new save; otherwise state 5.
//! - Mode `0x50` with a profile named (`0x4F3625`), or the name just typed
//!   (`0x4FBB06`): state 5's `SAVELOAD_CONFIRM_SAVE_THE_PROFILE` with the
//!   name, No focused, which Autosave (`0x844AD9`) skips unless the call has
//!   `0x200`; Yes state 6, No out unsaved, the name typed still held.
//! - State 6: a new save where the call has no `0x4000` and Autosave is not
//!   the library's mode at its last new save, or `0x100000` is set
//!   ([`Library::save`]); the save then made by state 7 (`0x4C6500`'s
//!   `0x9854ED75`). A new save leaves the library's `0x100` clear: Prompt's
//!   clears it (`0x6FC8FE`), Autosave's sets it (`0x6FCC0D`) and state 7
//!   clears it again on the `0x100000` state 6 set (`0x4E8F17`). The
//!   library's overwrite question where the name's file is on the card and
//!   its `0x100` is clear; "Save complete." where its `0x400` is clear,
//!   Continue alone. The save done outside the Profile Manager with the
//!   library's mode Autosave sets `0x100` again (`0x4C6270`,
//!   [`Library::saved`]). So the first save of a run under Autosave asks
//!   to overwrite the profile's file, and the next ones do not.
//! - The overwrite question answered No ([`Flow::overwrite_refused`]): the
//!   library's state 10 on decision 1 (`0x6FD232`) closes with `+0x2DC` 2
//!   and `+0x2E0` 0, and the save's close (state 14, `+0x2E8` set by the
//!   save's start `0x6FCE82`) calls the client's `+0x34`, `0x4C63C0`, which
//!   for the profile's file (`+0x18` 4, state 7's `0x4D9B80`) turns Autosave
//!   off outside the Profile Manager (`0x4C6430`: `0x844AD9` cleared, Save
//!   from Autosave to Prompt) and posts `0xDC12AF2E`; `MC_Main` takes it to
//!   state 2 (`0x4FD658`), which with the name held is state 4
//!   (`0x4E8D69`): the confirm again, or the save on under Autosave where
//!   the Profile Manager kept it. The question is the same under Autosave
//!   and Prompt (string 7, Yes and No, No focused); only Autosave's
//!   turning off differs.
//! - "Unable to save %1." ([`Flow::save_done`] failed): the library's save
//!   has one failure, its state 11's `_open` of `<root>/<key>/<key>`
//!   (`O_WRONLY | O_CREAT | O_BINARY`, `0x6FD10F`) returning -1, which
//!   closes with `+0x2DC` 1 and `+0x2E0` 7 (`0x6FD1FA`): the file could
//!   not be made, its folder never made (`0x6FC496`'s result unread), the
//!   drive full or refusing. Its report (string 9, `%1` the save's name,
//!   Continue, `0x6FD061`) answered, the close calls `0x4C63C0` as for the
//!   question's No: detail 7 is neither 1 nor 5 to 6, so case 4 turns
//!   Autosave off and posts `0xDC12AF2E`, the confirm again
//!   ([`Flow::library_closed`]). A short write after the open is not
//!   reported: the close clears `+0x2DC` and `+0x2E0` (`0x6FD1EC`) and the
//!   report is "Save complete."; the port reports every write it could not
//!   finish as detail 7 (ours: a save lost is never "Save complete."). The
//!   save's close calls `+0x34` at `0x6FCFFF` alone (the load's and the
//!   delete's at `0x6FD358` and `0x6FD7D8`), with 0 or 7, so a save never
//!   brings details 1, 5 and 6 (`0x8867412D`, out).
//! - Mode `0xB0`, a photograph ([`PHOTOGRAPH`], [`Flow::photograph`]):
//!   `MC_Main`'s open saves the picture itself (`0x4F3570`'s case `0xB0`,
//!   `0x4D9C60`, the library's operation 4, `+0x18` at `0x4D9CD1`), no
//!   question of `MC_Main`'s own first: the overwrite question where its
//!   file is there and `0x100` is clear, "Save complete." unless `0x400`
//!   is set, and `0x4C6270` after (`0x100` again under Autosave). Saved, the
//!   caller's `0x172176E8` (`0x4A30A0` with `0x400`); the question's No
//!   or the report of a failure, `0x4C63C0`'s case 4 as for the profile's
//!   file: Autosave off and state 2, the profile's confirm with the held
//!   name (`MC_Main`'s `+0x6C`, which mode `0xB0` never fills: the port
//!   shows the name held), or with none `CREATE_NEW_PROFILE_MENU`; its Yes
//!   saves the profile, not the picture, and BACK leaves it (`0x4FB8F0`,
//!   the library idle). Out either way, the caller's `0x172176E8` or
//!   `0x36FAD7`, on which the shoot's screen lets its picture go and
//!   leaves (`0x4CEDDA`, `0x55B279`).
//!
//! BACK leaves `MC_Main`'s own questions only outside the modes `0x40` to
//! `0x60` or with `0x4000` (`0x4FB8F0`), never the library's: no career save
//! point has either, so BACK does nothing there; a photograph's confirm
//! (mode `0xB0`) it leaves.

use crate::front_end_menu::{Card, Input, Keyboard, ProfileStep};

/// The memory card library's state a save reads (`0x836498`): `+0x6C`'s
/// `0x100` (the overwrite question answered Yes unasked) and `0x400`
/// ("Save complete." unshown), `+6`, Autosave at its last new save, and
/// `+8`. It lives the original's whole run (all clear at its making,
/// `0x4D9990`), so the port carries it through its own starts
/// (`boot_request::Carried::card`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Library {
    pub auto_yes: bool,
    pub quiet: bool,
    pub mode: bool,
    /// `+8`, which sends state 4 to a new save unconfirmed with `+6`: set
    /// by `MC_Main`'s Autosave question answered No (kind `0x2000000`,
    /// `0x4F381D`, Autosave off) and by the client's `+0x40`
    /// (`0x4A9B50`); cleared by a new save's result (`0x4C6500`) and by a
    /// save done under Autosave outside the Profile Manager (`0x4C6270`).
    /// Nothing on PC sets it: no dialog of kind `0x2000000` is ever asked
    /// and nothing calls `+0x40`, so it stays clear here too.
    pub asked_off: bool,
}

impl Library {
    /// State 6 (`0x4E8D30`): a new save (`0x4D9AB0`, the library's mode
    /// Autosave as `0x844AD9`) where the call has no `0x4000` and either
    /// Autosave is not the mode at its last or `first` (`0x100000`, from
    /// state 4) is set; the mode follows and `+8` clears (`0x4C6500`).
    /// `0x400` is set under Autosave (`0x6FCC0D`) and cleared without
    /// (`0x6FC8FE`); `0x100` is left clear either way, Autosave's set then
    /// cleared by state 7 on the `0x100000` state 6 sets with `+6` clear
    /// (`0x4E8ED4`, `0x4E8F17`). Otherwise the profile's file is saved
    /// (state 7, `0x4D9B80`), the bits as they stand. Whether it was new.
    pub fn save(&mut self, flags: u32, autosave: bool, first: bool) -> bool {
        let new = flags & 0x4000 == 0 && (first || autosave != self.mode);
        if new {
            self.auto_yes = false;
            self.quiet = autosave;
            self.mode = autosave;
            self.asked_off = false;
        }
        new
    }

    /// The save done (`0x4C6270`): outside the Profile Manager (the
    /// library's `+0xB`, which `0x4C58B0` sets and `0x4D9800` clears) with
    /// the mode Autosave, `+8` cleared and `0x100` set again.
    pub fn saved(&mut self, in_manager: bool) {
        if self.mode && !in_manager {
            self.asked_off = false;
            self.auto_yes = true;
        }
    }

    /// Its bits for the carry: 1 `0x100`, 2 `0x400`, 4 the mode, 8 `+8`.
    pub fn bits(self) -> u8 {
        u8::from(self.auto_yes)
            | u8::from(self.quiet) << 1
            | u8::from(self.mode) << 2
            | u8::from(self.asked_off) << 3
    }

    pub fn from_bits(bits: u8) -> Library {
        Library {
            auto_yes: bits & 1 != 0,
            quiet: bits & 2 != 0,
            mode: bits & 4 != 0,
            asked_off: bits & 8 != 0,
        }
    }
}

/// `0x4A3100`'s flags for a photograph's save (`0x4B59D0` at `0x4B5A5D`,
/// `0x523EF0` at `0x523F49`): mode `0xB0`, `0x400` (the caller's own
/// messages, `0x172176E8` saved and `0x36FAD7` not), `0x800`, screen 1.
pub const PHOTOGRAPH: u32 = 0xCB1;

/// Whether BACK leaves `MC_Main`'s own questions (`0x4FB8F0` on
/// `0x911AB364`): not in the modes `0x40`, `0x50` and `0x60` unless
/// `0x4000` is set.
pub const fn back_leaves(flags: u32) -> bool {
    !matches!(flags & 0xF0, 0x40 | 0x50 | 0x60) || flags & 0x4000 != 0
}

/// What the flow asks of `main.rs` since its last call.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Requests {
    /// Open the system keyboard over the name's box (`0x556490`).
    pub keyboard: bool,
    /// The name typed, held for the run (`0x502F40` at the entry's Accept).
    pub hold: Option<String>,
    /// Write the save under this name; `true` where a profile of the name
    /// is on the card and is written over.
    pub save: Option<(String, bool)>,
    /// The flow is over: whether it saved. The caller's message follows
    /// (`0x4A3100`'s last two arguments).
    pub leave: Option<bool>,
    /// Gameplay > Save from Autosave to Prompt (`0x844AD9` cleared by
    /// `0x4C63C0` at the overwrite question's No, [`Flow::
    /// overwrite_refused`]): the settings' to change and keep.
    pub autosave_off: bool,
    /// Write the photograph held (mode `0xB0`, `0x4D9C60`) to its file;
    /// [`Flow::save_done`] follows.
    pub picture: bool,
}

/// One run of `MC_Main` from a save point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flow {
    /// The call's flags (`+0x836514`).
    pub flags: u32,
    pub step: ProfileStep,
    /// The focused button: 0 Yes, 1 No.
    pub focus: usize,
    /// The profile's name, or the one typed.
    pub name: Option<String>,
    /// The name was typed in this flow: the profile is made by its save.
    pub typed: bool,
    /// `0x844AD9` as the flow found the profile (clear for an unnamed one,
    /// `0x49B170`).
    autosave: bool,
    /// State 2 was asked (`0x200000`): a cancelled name asks it again.
    asked: bool,
    /// `0x100000`: state 4 sent the flow to a new save unconfirmed.
    first: bool,
    /// Asked for a save and waiting on [`Flow::save_done`].
    pub saving: bool,
    /// The library's save under way is a photograph's (mode `0xB0`'s open,
    /// [`Flow::photograph`]) until its close, and `%1` of its reports.
    picture: Option<String>,
}

impl Flow {
    /// The flow from a save point's call: `named` the profile's name,
    /// `autosave` `0x844AD9` (Gameplay > Save at Autosave with a profile
    /// named), `on_card` whether a profile of a name is on the card.
    pub fn begin(
        flags: u32,
        named: Option<&str>,
        autosave: bool,
        on_card: &dyn Fn(&str) -> bool,
        library: &mut Library,
    ) -> (Flow, Requests) {
        let mut flow = Flow {
            flags,
            step: ProfileStep::Ask,
            focus: 1,
            name: named.map(str::to_string),
            typed: false,
            autosave: autosave && named.is_some(),
            asked: false,
            first: false,
            saving: false,
            picture: None,
        };
        let mut out = Requests::default();
        match (flags & 0xF0, named) {
            (0x40, Some(_)) => flow.state_4(on_card, library, &mut out),
            (_, Some(_)) => flow.confirm(on_card, library, &mut out),
            (0x50, None) => out.leave = Some(false),
            _ => flow.asked = true,
        }
        (flow, out)
    }

    /// `MC_Main` in mode `0xB0`, a photograph's save ([`PHOTOGRAPH`]): its
    /// open saves the picture (`0x4F3570`'s case `0xB0`, `0x4D9C60`), no
    /// question of `MC_Main`'s first. The library's overwrite question
    /// where the picture's file is there (`there`) and `0x100` is clear
    /// (`0x6FCC65`), else the write ([`Requests::picture`]). `named` and
    /// `autosave` as [`Flow::begin`]'s, for the profile's confirm a No or a
    /// failure leads to; `card` the reports' `%1` (`cover_photo::
    /// card_name`).
    pub fn photograph(
        named: Option<&str>,
        autosave: bool,
        there: bool,
        card: String,
        library: &Library,
    ) -> (Flow, Requests) {
        let mut flow = Flow {
            flags: PHOTOGRAPH,
            step: ProfileStep::Overwrite,
            focus: 1,
            name: named.map(str::to_string),
            typed: false,
            autosave: autosave && named.is_some(),
            asked: false,
            first: false,
            saving: false,
            picture: Some(card),
        };
        let mut out = Requests::default();
        if !there || library.auto_yes {
            flow.saving = true;
            out.picture = true;
        }
        (flow, out)
    }

    /// The name `MC_Main` shows: the library's `%1` (`0x8ADA40`, the
    /// save's own name) while a photograph is its save, else the
    /// profile's.
    pub fn shown_name(&self) -> Option<&str> {
        self.picture.as_deref().or(self.name.as_deref())
    }

    /// State 4 (`0x4F348B`, mode `0x40` with a profile named): with
    /// `0x4000` state 5. Without it, the library's `+6` and `+8` both set
    /// go to the save unconfirmed with `0x100000` (a new save, `0x400`
    /// as Autosave has it); under Prompt that is state 6, and under
    /// Autosave the original sets the bit and stays in state 4 with
    /// nothing shown (`0x4E8F71`), where the port saves as state 6 would.
    /// `+8` is never set on PC ([`Library::asked_off`]). Otherwise
    /// Autosave goes on to state 6, whatever `0x200` holds, and Prompt to
    /// state 5's confirm.
    fn state_4(
        &mut self,
        on_card: &dyn Fn(&str) -> bool,
        library: &mut Library,
        out: &mut Requests,
    ) {
        if self.flags & 0x4000 != 0 {
            self.confirm(on_card, library, out);
        } else if library.mode && library.asked_off {
            self.first = true;
            self.write(false, on_card, library, out);
        } else if self.autosave {
            self.write(false, on_card, library, out);
        } else {
            self.focus = 1;
            self.step = ProfileStep::Confirm;
        }
    }

    /// State 5: the confirm, or under Autosave without `0x200` on unasked.
    fn confirm(
        &mut self,
        on_card: &dyn Fn(&str) -> bool,
        library: &mut Library,
        out: &mut Requests,
    ) {
        if self.autosave && self.flags & 0x200 == 0 {
            self.write(false, on_card, library, out);
        } else {
            self.focus = 1;
            self.step = ProfileStep::Confirm;
        }
    }

    /// State 6, then the library: its overwrite question first where the
    /// name's file is on the card and `0x100` is clear (`0x6FD2D5`). State
    /// 6 under Autosave with the library's `+6` clear sets `0x100000`
    /// (`0x4E8ED4`), which stays with the call: a second pass after the
    /// question's No is a new save again.
    fn write(
        &mut self,
        asked_over: bool,
        on_card: &dyn Fn(&str) -> bool,
        library: &mut Library,
        out: &mut Requests,
    ) {
        if self.flags & 0x4000 == 0 && self.autosave && !library.mode {
            self.first = true;
        }
        library.save(self.flags, self.autosave, self.first);
        let name = self.name.clone().unwrap_or_default();
        let exists = on_card(&name);
        if exists && !library.auto_yes && !asked_over {
            self.focus = 1;
            self.step = ProfileStep::Overwrite;
            return;
        }
        self.saving = true;
        out.save = Some((name, exists));
    }

    /// The library's overwrite question answered No: decision 1 in its
    /// state 10 (`0x6FD232`: `+0x2DC` 2, `+0x2E0` 0), the close (state 14)
    /// calling the client's `+0x34` (`0x4C63C0`) for the profile's file
    /// (operation 4): Autosave off outside the Profile Manager (`0x4C6430`,
    /// a save point never is in it), then `0xDC12AF2E` (detail 0), which
    /// `MC_Main` takes to state 2 (`0x4FD658`) and, the name held, state 4
    /// (`0x4E8D69`): under Prompt the confirm again, No focused.
    pub fn overwrite_refused(
        &mut self,
        on_card: &dyn Fn(&str) -> bool,
        library: &mut Library,
        out: &mut Requests,
    ) {
        self.library_closed(on_card, library, out);
    }

    /// The library's save closed unsaved, the overwrite question's No
    /// (detail 0) or the report of its failure (detail 7): `0x4C63C0`'s
    /// case 4, for the profile's file and a photograph alike, turns Autosave
    /// off outside the Profile Manager (`0x4C6430`) and posts `0xDC12AF2E`,
    /// `MC_Main`'s state 2 (`0x4FD658`): with a name held state 4
    /// (`0x4E8D69`), else `CREATE_NEW_PROFILE_MENU` (`0x4E8E96`,
    /// `0x200000`). The library is idle again: a photograph's own save is
    /// over, and what follows is the profile's.
    pub fn library_closed(
        &mut self,
        on_card: &dyn Fn(&str) -> bool,
        library: &mut Library,
        out: &mut Requests,
    ) {
        self.picture = None;
        if self.autosave {
            self.autosave = false;
            out.autosave_off = true;
        }
        if self.name.is_some() {
            self.state_4(on_card, library, out);
        } else {
            self.focus = 1;
            self.asked = true;
            self.step = ProfileStep::Ask;
        }
    }

    /// The save written or not, the profile's or a photograph's: "Save
    /// complete." unless `0x400`, `0x4C6270` after; a failure "Unable to
    /// save %1." always (no `0x800` is ever set, `0x6FCC75`), the library's
    /// detail 7 ([`Flow::library_closed`] at its Continue).
    pub fn save_done(&mut self, ok: bool, library: &mut Library) -> Requests {
        let mut out = Requests::default();
        self.saving = false;
        if ok {
            library.saved(false);
            if library.quiet {
                out.leave = Some(true);
                return out;
            }
        }
        self.focus = 0;
        self.step = ProfileStep::Done(if ok { Card::Saved } else { Card::SaveFailed });
        out
    }

    /// A press on the step shown.
    pub fn input(
        &mut self,
        input: Input,
        on_card: &dyn Fn(&str) -> bool,
        library: &mut Library,
    ) -> Requests {
        let mut out = Requests::default();
        if self.saving || self.step == ProfileStep::Entry {
            return out;
        }
        let library_step = matches!(self.step, ProfileStep::Overwrite | ProfileStep::Done(_));
        let one_button = matches!(self.step, ProfileStep::Done(_));
        let yes = match input {
            Input::Up | Input::Down | Input::Left | Input::Right => {
                if !one_button {
                    self.focus = 1 - self.focus.min(1);
                }
                return out;
            }
            Input::Accept => one_button || self.focus == 0,
            Input::Back if !library_step && back_leaves(self.flags) => false,
            _ => return out,
        };
        match self.step {
            ProfileStep::Ask if yes => {
                self.step = ProfileStep::Entry;
                out.keyboard = true;
            }
            ProfileStep::Confirm if yes => self.write(false, on_card, library, &mut out),
            // A photograph's question: Yes writes the picture (decision 2).
            ProfileStep::Overwrite if yes && self.picture.is_some() => {
                self.saving = true;
                out.picture = true;
            }
            ProfileStep::Overwrite if yes => self.write(true, on_card, library, &mut out),
            ProfileStep::Overwrite => self.overwrite_refused(on_card, library, &mut out),
            // Saved: `0x461A18EE`, out. Unable to save: detail 7.
            ProfileStep::Done(Card::Saved) => out.leave = Some(true),
            ProfileStep::Done(_) => self.library_closed(on_card, library, &mut out),
            _ => out.leave = Some(false),
        }
        out
    }

    /// The system keyboard closed over the name's box: a name of the box's
    /// characters held at once (`0x502F40`), then state 4 and 5 (the
    /// confirm: Autosave is clear for a profile that had no name); nothing
    /// left after the filter, the box again (`0x54C7F0`). Cancelled
    /// (`0xC9D30688`): the question again (`0x200000`). Failed (ours) as
    /// cancelled.
    pub fn keyboard_closed(
        &mut self,
        result: Keyboard,
        on_card: &dyn Fn(&str) -> bool,
        library: &mut Library,
    ) -> Requests {
        let mut out = Requests::default();
        if self.step != ProfileStep::Entry {
            return out;
        }
        match result {
            Keyboard::Accepted(text) => match crate::profile_name::from_entry(&text) {
                Some(name) => {
                    out.hold = Some(name.clone());
                    self.name = Some(name);
                    self.typed = true;
                    self.confirm(on_card, library, &mut out);
                }
                None => out.keyboard = true,
            },
            Keyboard::Cancelled | Keyboard::Failed => {
                self.focus = 1;
                if self.asked {
                    self.step = ProfileStep::Ask;
                } else {
                    out.leave = Some(false);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::savegame::Point;

    fn none(_: &str) -> bool {
        false
    }

    fn all(_: &str) -> bool {
        true
    }

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// Prompt with no profile named at a save point of mode `0x40`: the
    /// question, its Yes the name's box, the name held and the confirm with
    /// it; Yes saves (no file of the name: no overwrite question), "Save
    /// complete." and Continue out. No at the question leaves unsaved; a
    /// cancelled name asks again.
    #[test]
    fn an_unnamed_profile_is_asked_to_make_one() {
        let mut library = Library::default();
        let (mut flow, out) = Flow::begin(Point::Raced.flags(), None, false, &none, &mut library);
        assert_eq!(out, Requests::default());
        assert_eq!(flow.step, ProfileStep::Ask);
        assert_eq!(flow.focus, 1, "No focused (0x52CEA0)");
        // BACK does nothing in mode 0x40.
        assert_eq!(
            flow.input(Input::Back, &none, &mut library),
            Requests::default()
        );
        flow.input(Input::Left, &none, &mut library);
        let out = flow.input(Input::Accept, &none, &mut library);
        assert!(out.keyboard);
        assert_eq!(flow.step, ProfileStep::Entry);
        // Cancelled: the question again.
        flow.keyboard_closed(Keyboard::Cancelled, &none, &mut library);
        assert_eq!(flow.step, ProfileStep::Ask);
        flow.focus = 0;
        flow.input(Input::Accept, &none, &mut library);
        // Nothing the box takes: the box again.
        let out = flow.keyboard_closed(Keyboard::Accepted(units("  ")), &none, &mut library);
        assert!(out.keyboard);
        let out = flow.keyboard_closed(Keyboard::Accepted(units("Ace 1")), &none, &mut library);
        assert_eq!(out.hold.as_deref(), Some("Ace1"));
        assert_eq!(flow.step, ProfileStep::Confirm);
        assert!(flow.typed);
        flow.focus = 0;
        let out = flow.input(Input::Accept, &none, &mut library);
        assert_eq!(out.save, Some(("Ace1".to_string(), false)));
        assert!(flow.saving);
        let out = flow.save_done(true, &mut library);
        assert_eq!(out.leave, None);
        assert_eq!(flow.step, ProfileStep::Done(Card::Saved));
        let out = flow.input(Input::Accept, &none, &mut library);
        assert_eq!(out.leave, Some(true));
        // No at the question: out, unsaved.
        let (mut flow, _) = Flow::begin(Point::ShopLeft.flags(), None, false, &none, &mut library);
        assert_eq!(
            flow.input(Input::Accept, &none, &mut library).leave,
            Some(false)
        );
    }

    /// Mode `0x50` with none named leaves at once (`0x461A18EE`); named, the
    /// confirm.
    #[test]
    fn mode_0x50_unnamed_leaves_unasked() {
        let mut library = Library::default();
        let (_, out) = Flow::begin(Point::CribLeft.flags(), None, false, &none, &mut library);
        assert_eq!(out.leave, Some(false));
        let (flow, out) = Flow::begin(
            Point::CribLeft.flags(),
            Some("A"),
            false,
            &all,
            &mut library,
        );
        assert_eq!(out, Requests::default());
        assert_eq!(flow.step, ProfileStep::Confirm);
    }

    /// The crib's Save row on Prompt (`0xC41`): the confirm, the overwrite
    /// question (the profile's file is on the card), "Save complete.". On
    /// Autosave: no confirm, the run's first save a new one (`0x400` set,
    /// `0x100` clear: the overwrite question, then no report) and the next
    /// the profile's file (state 7) with `0x100` set again, unasked. No at
    /// the overwrite leaves unsaved; a failed save shows "Unable to save".
    #[test]
    fn the_crib_s_save_row_asks_then_reports() {
        let mut library = Library::default();
        let flags = Point::CribSave.flags();
        let (mut flow, _) = Flow::begin(flags, Some("ME"), false, &all, &mut library);
        assert_eq!(flow.step, ProfileStep::Confirm);
        flow.focus = 0;
        flow.input(Input::Accept, &all, &mut library);
        assert_eq!(flow.step, ProfileStep::Overwrite);
        assert_eq!(flow.focus, 1);
        // The library's question ignores BACK.
        assert_eq!(
            flow.input(Input::Back, &all, &mut library),
            Requests::default()
        );
        flow.input(Input::Right, &all, &mut library);
        let out = flow.input(Input::Accept, &all, &mut library);
        assert_eq!(out.save, Some(("ME".to_string(), true)));
        flow.save_done(true, &mut library);
        assert_eq!(flow.step, ProfileStep::Done(Card::Saved));
        assert_eq!(library, Library::default());
        // Overwrite No: the confirm again (state 2, 4, 5), whose No leaves
        // unsaved.
        let (mut flow, _) = Flow::begin(flags, Some("ME"), false, &all, &mut library);
        flow.focus = 0;
        flow.input(Input::Accept, &all, &mut library);
        assert_eq!(
            flow.input(Input::Accept, &all, &mut library),
            Requests::default()
        );
        assert_eq!((flow.step, flow.focus), (ProfileStep::Confirm, 1));
        assert_eq!(
            flow.input(Input::Accept, &all, &mut library).leave,
            Some(false)
        );
        // A failure is reported, its Continue the confirm again (detail 7,
        // 0x4C63C0's case 4), whose No leaves unsaved.
        let (mut flow, _) = Flow::begin(flags, Some("ME"), false, &none, &mut library);
        flow.focus = 0;
        flow.input(Input::Accept, &none, &mut library);
        flow.save_done(false, &mut library);
        assert_eq!(flow.step, ProfileStep::Done(Card::SaveFailed));
        assert_eq!(
            flow.input(Input::Accept, &none, &mut library),
            Requests::default()
        );
        assert_eq!((flow.step, flow.focus), (ProfileStep::Confirm, 1));
        assert_eq!(
            flow.input(Input::Accept, &none, &mut library).leave,
            Some(false)
        );
        // Autosave: no confirm (state 4 to 6), the run's first save a new
        // one: 0x400 set and 0x100 clear (0x6FCC0D, then 0x4E8F17 on
        // 0x100000), so the file on the card asks the overwrite question;
        // its Yes saves with no report, and 0x4C6270 sets 0x100 again.
        let (mut flow, out) = Flow::begin(flags, Some("ME"), true, &all, &mut library);
        assert_eq!(out, Requests::default());
        assert_eq!(flow.step, ProfileStep::Overwrite);
        assert_eq!(
            library,
            Library {
                auto_yes: false,
                quiet: true,
                mode: true,
                asked_off: false,
            }
        );
        flow.focus = 0;
        let out = flow.input(Input::Accept, &all, &mut library);
        assert_eq!(out.save, Some(("ME".to_string(), true)));
        assert_eq!(flow.save_done(true, &mut library).leave, Some(true));
        assert!(library.auto_yes, "0x4C6270");
        // The next: the profile's file (state 7), unasked and unreported.
        let (mut flow, out) = Flow::begin(flags, Some("ME"), true, &all, &mut library);
        assert_eq!(out.save, Some(("ME".to_string(), true)));
        assert_eq!(flow.save_done(true, &mut library).leave, Some(true));
        // A new profile's first save (no file of the name): unasked.
        let mut fresh = Library::default();
        let (_, out) = Flow::begin(flags, Some("NEW"), true, &none, &mut fresh);
        assert_eq!(out.save, Some(("NEW".to_string(), false)));
        // The Profile Manager cleared 0x100 (0x4C58B0): Autosave's next
        // save is the profile's file and asks to overwrite, then 0x4C6270
        // sets 0x100 again.
        library.auto_yes = false;
        let (mut flow, _) = Flow::begin(flags, Some("ME"), true, &all, &mut library);
        assert_eq!(flow.step, ProfileStep::Overwrite);
        flow.focus = 0;
        flow.input(Input::Accept, &all, &mut library);
        assert_eq!(flow.save_done(true, &mut library).leave, Some(true));
        assert!(library.auto_yes, "0x4C6270");
        // Back on Prompt: a new save clears both, the report shows again.
        let (mut flow, _) = Flow::begin(flags, Some("ME"), false, &none, &mut library);
        flow.focus = 0;
        flow.input(Input::Accept, &none, &mut library);
        assert_eq!(library, Library::default());
        flow.save_done(true, &mut library);
        assert_eq!(flow.step, ProfileStep::Done(Card::Saved));
        // Autosave unnamed is no Autosave (`0x49B170`): the question.
        let (flow, _) = Flow::begin(flags, None, true, &none, &mut library);
        assert_eq!(flow.step, ProfileStep::Ask);
    }

    /// The overwrite question's No at every kind of save point: the
    /// confirm with the name again, No focused, whose Yes asks to
    /// overwrite again and whose No leaves unsaved. Under Autosave the No
    /// turns it off (`0x4C6430`): the confirm, now asked, and a new save
    /// under Prompt (Autosave no longer the library's mode), so "Save
    /// complete." shows. A name typed in the flow is asked again as typed.
    #[test]
    fn the_overwrite_s_no_asks_the_confirm_again() {
        for point in [
            Point::ShopLeft,
            Point::CribLeft,
            Point::CribSave,
            Point::CarChanged,
            Point::Raced,
        ] {
            let flags = point.flags();
            let mut library = Library::default();
            let (mut flow, out) = Flow::begin(flags, Some("ME"), false, &all, &mut library);
            assert_eq!(out, Requests::default());
            flow.focus = 0;
            flow.input(Input::Accept, &all, &mut library);
            assert_eq!(flow.step, ProfileStep::Overwrite, "{point:?}");
            let out = flow.input(Input::Accept, &all, &mut library);
            assert_eq!(out, Requests::default(), "{point:?}: Prompt stays");
            assert_eq!((flow.step, flow.focus), (ProfileStep::Confirm, 1));
            flow.focus = 0;
            flow.input(Input::Accept, &all, &mut library);
            assert_eq!(flow.step, ProfileStep::Overwrite, "{point:?}");
            flow.focus = 0;
            let out = flow.input(Input::Accept, &all, &mut library);
            assert_eq!(out.save, Some(("ME".to_string(), true)));
        }
        // Autosave, the run's first save: unconfirmed, the overwrite
        // question; No turns Autosave off and asks the confirm.
        let mut library = Library::default();
        let flags = Point::ShopLeft.flags();
        let (mut flow, _) = Flow::begin(flags, Some("ME"), true, &all, &mut library);
        assert_eq!(flow.step, ProfileStep::Overwrite);
        assert!(library.mode && library.quiet);
        let out = flow.input(Input::Accept, &all, &mut library);
        assert!(out.autosave_off);
        assert_eq!(out.save, None);
        assert_eq!((flow.step, flow.focus), (ProfileStep::Confirm, 1));
        // Its Yes: a new save under Prompt (0x100000 kept from the first
        // pass, and Autosave no longer the mode), the question again.
        flow.focus = 0;
        let out = flow.input(Input::Accept, &all, &mut library);
        assert!(!out.autosave_off);
        assert_eq!(flow.step, ProfileStep::Overwrite);
        assert_eq!(library, Library::default());
        flow.focus = 0;
        let out = flow.input(Input::Accept, &all, &mut library);
        assert_eq!(out.save, Some(("ME".to_string(), true)));
        assert_eq!(flow.save_done(true, &mut library).leave, None);
        assert_eq!(flow.step, ProfileStep::Done(Card::Saved));
        assert!(!library.auto_yes, "0x4C6270 under Prompt");
        // A second No, then the confirm's No: out unsaved, Autosave turned
        // off once.
        let mut library = Library::default();
        let (mut flow, _) = Flow::begin(flags, Some("ME"), true, &all, &mut library);
        assert!(flow.input(Input::Accept, &all, &mut library).autosave_off);
        flow.focus = 0;
        flow.input(Input::Accept, &all, &mut library);
        let out = flow.input(Input::Accept, &all, &mut library);
        assert!(!out.autosave_off);
        assert_eq!(flow.step, ProfileStep::Confirm);
        assert_eq!(
            flow.input(Input::Accept, &all, &mut library).leave,
            Some(false)
        );
        // A name typed (no profile named): its confirm again.
        let mut library = Library::default();
        let (mut flow, _) = Flow::begin(flags, None, false, &all, &mut library);
        flow.focus = 0;
        flow.input(Input::Accept, &all, &mut library);
        flow.keyboard_closed(Keyboard::Accepted(units("Ace")), &all, &mut library);
        flow.focus = 0;
        flow.input(Input::Accept, &all, &mut library);
        assert_eq!(flow.step, ProfileStep::Overwrite);
        flow.input(Input::Accept, &all, &mut library);
        assert_eq!(flow.step, ProfileStep::Confirm);
        assert_eq!((flow.name.as_deref(), flow.typed), (Some("Ace"), true));
    }

    /// "Unable to save %1." (detail 7) under Autosave: the report, whose
    /// Continue turns Autosave off and asks the confirm (`0x4C63C0`'s case
    /// 4, then state 2 and 4); its Yes saves again under Prompt, a new
    /// save, so the overwrite question and "Save complete." show.
    #[test]
    fn a_failure_s_continue_asks_the_confirm_again() {
        let mut library = Library::default();
        let flags = Point::Raced.flags();
        let (mut flow, out) = Flow::begin(flags, Some("ME"), true, &none, &mut library);
        assert_eq!(out.save, Some(("ME".to_string(), false)));
        assert!(library.quiet, "a new save under Autosave");
        let out = flow.save_done(false, &mut library);
        assert_eq!(out, Requests::default(), "the failure always shows");
        assert_eq!(
            (flow.step, flow.focus),
            (ProfileStep::Done(Card::SaveFailed), 0)
        );
        assert_eq!(flow.shown_name(), Some("ME"), "%1, the save's name");
        // BACK and the arrows do nothing on the library's report.
        assert_eq!(
            flow.input(Input::Back, &none, &mut library),
            Requests::default()
        );
        let out = flow.input(Input::Accept, &none, &mut library);
        assert!(out.autosave_off);
        assert_eq!((out.save, out.leave), (None, None));
        assert_eq!((flow.step, flow.focus), (ProfileStep::Confirm, 1));
        flow.focus = 0;
        let out = flow.input(Input::Accept, &all, &mut library);
        assert_eq!(flow.step, ProfileStep::Overwrite, "0x100 cleared");
        assert!(!out.autosave_off);
        assert!(!library.mode && !library.quiet);
        flow.focus = 0;
        let out = flow.input(Input::Accept, &all, &mut library);
        assert_eq!(out.save, Some(("ME".to_string(), true)));
        assert_eq!(flow.save_done(true, &mut library).leave, None);
        assert_eq!(flow.step, ProfileStep::Done(Card::Saved));
        assert_eq!(
            flow.input(Input::Accept, &all, &mut library).leave,
            Some(true)
        );
    }

    /// A photograph (mode `0xB0`): no file, the picture written at once,
    /// "Save complete." under Prompt's library, Continue out saved; under
    /// Autosave's (`0x400`) out at once, `0x100` set again (`0x4C6270`).
    /// A file there asks the library's question unless `0x100`; its Yes
    /// writes the picture, its No and a failure's Continue turn Autosave
    /// off and ask the profile's confirm with the name held (its Yes the
    /// profile's save, its No and BACK out unsaved), or with none
    /// `CREATE_NEW_PROFILE_MENU`.
    #[test]
    fn a_photograph_saves_itself_then_asks_for_the_profile() {
        let card = || "ME Magazine 3".to_string();
        // No file: written, reported, out.
        let mut library = Library::default();
        let (mut flow, out) = Flow::photograph(Some("ME"), false, false, card(), &library);
        assert!(out.picture && flow.saving);
        assert_eq!(out.save, None);
        assert_eq!(flow.flags, PHOTOGRAPH);
        assert_eq!(
            flow.input(Input::Accept, &all, &mut library),
            Requests::default(),
            "nothing while it writes"
        );
        assert_eq!(flow.save_done(true, &mut library), Requests::default());
        assert_eq!(flow.step, ProfileStep::Done(Card::Saved));
        assert_eq!(flow.shown_name(), Some("ME Magazine 3"));
        assert_eq!(
            flow.input(Input::Accept, &all, &mut library).leave,
            Some(true)
        );
        // The library's mode Autosave: no report, 0x100 set again.
        let mut library = Library {
            quiet: true,
            mode: true,
            ..Library::default()
        };
        let (mut flow, _) = Flow::photograph(Some("ME"), true, false, card(), &library);
        assert_eq!(flow.save_done(true, &mut library).leave, Some(true));
        assert!(library.auto_yes);
        // 0x100 set: a file there is written over unasked.
        let (flow, out) = Flow::photograph(Some("ME"), true, true, card(), &library);
        assert!(out.picture && flow.saving);
        // 0x100 clear: the question, No focused; BACK does nothing; Yes
        // writes the picture.
        let mut library = Library::default();
        let (mut flow, out) = Flow::photograph(Some("ME"), false, true, card(), &library);
        assert_eq!(out, Requests::default());
        assert_eq!((flow.step, flow.focus), (ProfileStep::Overwrite, 1));
        assert_eq!(
            flow.input(Input::Back, &all, &mut library),
            Requests::default()
        );
        flow.input(Input::Left, &all, &mut library);
        let out = flow.input(Input::Accept, &all, &mut library);
        assert!(out.picture && flow.saving);
        assert_eq!(out.save, None);
        // A failure: "Unable to save %1." with the picture's name, then the
        // profile's confirm.
        flow.save_done(false, &mut library);
        assert_eq!(flow.step, ProfileStep::Done(Card::SaveFailed));
        assert_eq!(flow.shown_name(), Some("ME Magazine 3"));
        flow.input(Input::Accept, &all, &mut library);
        assert_eq!((flow.step, flow.focus), (ProfileStep::Confirm, 1));
        assert_eq!(flow.shown_name(), Some("ME"));
        // No under Autosave: Autosave off, the confirm; its Yes saves the
        // profile (a new save under Prompt: its overwrite question), not
        // the picture.
        let mut library = Library::default();
        let (mut flow, _) = Flow::photograph(Some("ME"), true, true, card(), &library);
        let out = flow.input(Input::Accept, &all, &mut library);
        assert!(out.autosave_off && !out.picture);
        assert_eq!((flow.step, flow.focus), (ProfileStep::Confirm, 1));
        flow.focus = 0;
        assert_eq!(
            flow.input(Input::Accept, &all, &mut library),
            Requests::default()
        );
        assert_eq!(flow.step, ProfileStep::Overwrite);
        flow.focus = 0;
        let out = flow.input(Input::Accept, &all, &mut library);
        assert_eq!(out.save, Some(("ME".to_string(), true)));
        assert!(!out.picture);
        // The confirm's No, and BACK (mode 0xB0 with the library idle),
        // leave unsaved.
        for input in [Input::Accept, Input::Back] {
            let mut library = Library::default();
            let (mut flow, _) = Flow::photograph(Some("ME"), false, true, card(), &library);
            flow.input(Input::Accept, &all, &mut library);
            assert_eq!(flow.step, ProfileStep::Confirm);
            assert_eq!(
                flow.input(input, &all, &mut library).leave,
                Some(false),
                "{input:?}"
            );
        }
        // No profile named: state 2's question, its Yes the name's box.
        let mut library = Library::default();
        let (mut flow, _) = Flow::photograph(None, false, true, card(), &library);
        flow.input(Input::Accept, &none, &mut library);
        assert_eq!((flow.step, flow.focus), (ProfileStep::Ask, 1));
        flow.focus = 0;
        assert!(flow.input(Input::Accept, &none, &mut library).keyboard);
        flow.keyboard_closed(Keyboard::Cancelled, &none, &mut library);
        assert_eq!(flow.step, ProfileStep::Ask, "0x200000: asked again");
    }

    /// Mode `0xB0` in the executable: both photographs' calls, `MC_Main`'s
    /// open saving the picture (`0x4F3570`'s case `0xB0`, `0x4D9C60`), its
    /// `%1` the held name, a space and the description, 16 characters
    /// (`0x835BB8` by `0x4C65F0`'s `+0x58`, `0x8ADA40` at the save's start);
    /// the library's state 11 (`_open`'s failure alone detail 7, the
    /// writes' cleared at the close), state 12's reports and 13's Continue,
    /// state 14's success (`+0x10`, `0x4C6270`); `+0x34` called by the
    /// library's three closes alone, its case 4 for detail 7; "Unable to
    /// save" never skipped
    /// (`0x800` set by none); state 2 without a name; `0x4A30A0`'s
    /// messages with `0x400`, and both shoot screens taking them.
    #[test]
    fn the_photograph_s_way_is_the_executables() {
        use crate::career_carry::SAVE_POINTS;
        for call in [0x4B_5A5D, 0x52_3F49] {
            let found = SAVE_POINTS.iter().find(|p| p.call == call).unwrap();
            assert_eq!(found.flags, PHOTOGRAPH, "{call:X}");
        }
        assert_eq!(Point::Photograph.flags(), PHOTOGRAPH);
        assert!(back_leaves(PHOTOGRAPH));
    }

    /// State 4's `+6` and `+8` both set (never on PC, [`Library::
    /// asked_off`]): a mode `0x40` save point goes to a new save
    /// unconfirmed (`0x100000`), `0x100` clear and `+8` cleared, the
    /// overwrite question where the file is on the card; under Autosave a
    /// new save too, `0x400` set. Mode `0x50` (state 5) and `0x4000` (state
    /// 5, then 7) do not read them; a save done under Autosave clears `+8`.
    #[test]
    fn state_4_saves_unconfirmed_after_autosave_refused() {
        let set = Library {
            auto_yes: true,
            quiet: true,
            mode: true,
            asked_off: true,
        };
        let flags = Point::CribSave.flags();
        let mut library = set;
        let (flow, out) = Flow::begin(flags, Some("ME"), false, &none, &mut library);
        assert_eq!(out.save, Some(("ME".to_string(), false)));
        assert!(flow.saving);
        assert_eq!(library, Library::default());
        let mut library = set;
        let (flow, _) = Flow::begin(flags, Some("ME"), false, &all, &mut library);
        assert_eq!(flow.step, ProfileStep::Overwrite);
        let mut library = set;
        let (_, out) = Flow::begin(flags, Some("ME"), true, &none, &mut library);
        assert!(out.save.is_some());
        assert_eq!(
            library,
            Library {
                quiet: true,
                mode: true,
                ..Library::default()
            }
        );
        let mut library = set;
        let (flow, _) = Flow::begin(
            Point::CribLeft.flags(),
            Some("ME"),
            false,
            &none,
            &mut library,
        );
        assert_eq!(flow.step, ProfileStep::Confirm);
        let mut library = set;
        let (mut flow, _) = Flow::begin(0x4041, Some("ME"), false, &all, &mut library);
        assert_eq!(flow.step, ProfileStep::Confirm);
        flow.focus = 0;
        let out = flow.input(Input::Accept, &all, &mut library);
        assert_eq!(library, set, "state 7: the bits as they stand");
        assert_eq!(out.save, Some(("ME".to_string(), true)), "0x100: unasked");
        let mut library = set;
        library.saved(false);
        assert!(!library.asked_off && library.auto_yes);
    }

    /// The library's bits ride the carry.
    #[test]
    fn the_library_reads_back() {
        for bits in 0..16 {
            assert_eq!(Library::from_bits(bits).bits(), bits);
        }
        let mut library = Library::from_bits(4);
        library.saved(true);
        assert!(!library.auto_yes, "inside the Profile Manager");
        library.saved(false);
        assert!(library.auto_yes);
        assert!(!back_leaves(0x441) && !back_leaves(0x151) && back_leaves(0x121));
        assert!(back_leaves(0x4A51));
    }

    /// Each save point's flags are its call's in `.text`
    /// (`career_carry::SAVE_POINTS`), and the flow's way is the
    /// executable's: `0x4F33A0`'s mode `0x40` state 2 with none named (4
    /// with one), `0x4F3570`'s mode `0x50` `0x461A18EE` with none (5 with
    /// one), `0x4C6270`'s `0x100` on `+6` outside `+0xB`, state 5's
    /// confirm by `0x4A3890` with its text through `0x4FFA80`.
    #[test]
    fn the_flow_is_the_executables() {
        use crate::career_carry::SAVE_POINTS;
        for (point, call) in [
            (Point::ShopLeft, 0x552CA3),
            (Point::CribLeft, 0x4AF383),
            (Point::CribSave, 0x4AF76D),
            (Point::CarChanged, 0x4ED965),
            (Point::Raced, 0x4F3AD4),
            (Point::TestTrack, 0x55E5C0),
            (Point::Customized, 0x55BF2C),
            (Point::CustomizeCars, 0x4B22DD),
        ] {
            let found = SAVE_POINTS.iter().find(|p| p.call == call).unwrap();
            assert_eq!(point.flags(), found.flags, "{point:?}");
        }
    }
}
