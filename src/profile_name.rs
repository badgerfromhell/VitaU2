//! The player's profile name (`tools/research-push/NAME.md`): what the PC's
//! profile keeps at `0x83A9E0` (32 bytes, named flag `+0x20`, set by
//! `0x502F40`) and every race screen prints.
//!
//! - **The entry box** (`MC_Main.fng`'s `PC_NAME_ENTRY`, `0x556490`):
//!   `0x555F80(0x5B9D88B9, mode 6, "NAME", "Create User Name", 7, 0)`. Mode
//!   6's characters (`0x4FF310`) are letters and digits only, at most 7
//!   (`push 0x7` at `0x556516`, the box's placeholder `WWWWWWW`); an empty
//!   Accept is refused (`0x54C7F0`).
//! - **The race's player object** (`0x5F1670`) copies 15 characters of the
//!   name over its `"PLAYER"` (`strncpy(+0x30, name, 0xF)` at `0x5F17DE`),
//!   and `0x5F41B0` hands that `+0x30` to the Results' `PLAYER_DATA_n`
//!   (`0x4BF290`, `0x4C03A0`), Race Stats' `RACER_DATA` (`0x4E9C00`) and
//!   the reward's `PLAYER_NAME` (`0x4A4240`): [`race`].
//! - **The race board** (`0x4C6F30`) reads the profile itself,
//!   `0x50C960(buf, 0x20, name)`, 31 characters: [`board`]. Its rows print
//!   it through `0x537BE0`, cut at the row's buffer (`race_board::changes`):
//!   31 on free roam's HUD, 14 on Street X's and a drift's.
//! - **No name**: "No Profile" (`STRING_NO_PROFILE`), which `0x512360` writes
//!   at the language's set-up and `0x502F40` for an empty name: [`shown`].
//!
//! The port keeps the name as `save/career.txt`'s `name=` line
//! (`savegame::SaveGame::name`), read in every mode: the PC's profile file
//! holds it beside the career (the options block's `+0xDDE`). The port's
//! box and a hand-edited line both take up to [`NAME_MAX`] letters and
//! digits (ours, above the box's canon 7, the Author's ruling of
//! 2026-12-13): the race's player object keeps 15, which the Results, Race
//! Stats and the reward print whole, Street X's and a drift's board show 14
//! of them, and a longer name would only be cut there. The PC's own
//! profiles stay at 7 (`front_end_menu::LIST_NAME_MAX`). `%` and `^` never pass: the original prints the name
//! as a printf format (`0x4C6F30`'s `0x50C960`, `0x4D6D50`'s `0x537B80`),
//! and `^` breaks a FEng line.

use crate::language::Strings;

/// The entry box's maximum (`push 0x7` at `0x556516`; `MC_Main.fng`'s
/// placeholder `WWWWWWW`).
pub const ENTRY_MAX: usize = 7;
/// What the race's player object keeps (`0x5F1670`, `strncpy(+0x30, name,
/// 0xF)`).
pub const RACE_MAX: usize = 15;
/// The most the port's box and a `name=` line take (ours, the Author's
/// ruling of 2026-12-13 against the box's 7): what a race prints whole.
pub const NAME_MAX: usize = RACE_MAX;
/// The race board's buffer, `0x20` bytes with its NUL (`0x4C6F30`'s
/// `0x50C960(buf, 0x20, name)`).
pub const BOARD_MAX: usize = 31;
/// The entry box's initial text, `LABEL_NAME_CAPS` "NAME" (`0x818F0385`;
/// empty for language 8, Korean).
pub const INITIAL: &str = "NAME";
pub const INITIAL_LABEL: u32 = 0x818F_0385;
/// The box's title, `LABEL_CREATE_USER_NAME` "Create User Name"
/// (`0x3DE4EFF0`, passed to `0x555F80`; the console keyboard's title).
pub const TITLE: u32 = 0x3DE4_EFF0;
pub const TITLE_TEXT: &str = "Create User Name";
/// `STRING_NO_PROFILE` (`0xCF4F80C2`), the name of a profile with none
/// (`0x512360`, `0x502F40`).
pub const NO_PROFILE: u32 = 0xCF4F_80C2;
pub const NO_PROFILE_TEXT: &str = "No Profile";
/// `SAVELOAD_CONFIRM_SAVE_THE_PROFILE` (`0x2A9BA6F9`), `MC_Main`'s state 5
/// (`0x4A3C10`): the name in its `%s`, `^` the FEng line break.
pub const CONFIRM: u32 = 0x2A9B_A6F9;
pub const CONFIRM_TEXT: &str = "Are you sure you want to save^the profile named %s?";

/// A character the entry box takes (`0x4FF310` in mode 6, the profile
/// name's): `a-z`, `A-Z` and `0-9`. The other modes' extras (mode 4's
/// `@ . _`, mode 5's `space , @ .`, modes 0 and 3's Latin-1 `0xC0..0xFF`)
/// are not the name's.
pub fn entry_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

/// The name a box's UTF-16 buffer holds once accepted: its text up to the
/// NUL, the characters [`entry_char`] refuses dropped (`0x551270` appends
/// only what passes) and cut to [`NAME_MAX`] (ours; the original's box
/// [`ENTRY_MAX`]). `None` when nothing is left:
/// mode 6 refuses an empty Accept (`0x54C7F0`). The name is kept out of a
/// public build's log from here on (`vita_runlog::hide_profile_name`).
pub fn from_entry(units: &[u16]) -> Option<String> {
    let name: String = char::decode_utf16(units.iter().copied().take_while(|&unit| unit != 0))
        .filter_map(Result::ok)
        .filter(|&c| entry_char(c))
        .take(NAME_MAX)
        .collect();
    (!name.is_empty()).then(|| {
        crate::vita_runlog::hide_profile_name(&name);
        name
    })
}

/// A `name=` line's value: trimmed, 1 to [`NAME_MAX`] characters, every one
/// of them [`entry_char`]'s (ours, above the box's 7); `None` otherwise, and
/// the profile is asked again.
pub fn from_file(value: &str) -> Option<String> {
    let value = value.trim();
    let count = value.chars().count();
    ((1..=NAME_MAX).contains(&count) && value.chars().all(entry_char)).then(|| value.to_string())
}

/// The name a screen prints: the profile's, or `STRING_NO_PROFILE` "No
/// Profile" while it has none (`0x512360`, `0x502F40`), the literal where
/// the language file does not read.
pub fn shown(name: Option<&str>, strings: &Strings) -> String {
    match name {
        Some(name) => name.to_string(),
        None => strings
            .get(NO_PROFILE)
            .unwrap_or(NO_PROFILE_TEXT)
            .to_string(),
    }
}

/// The first `count` characters of `name`.
fn cut(name: &str, count: usize) -> &str {
    name.char_indices()
        .nth(count)
        .map_or(name, |(at, _)| &name[..at])
}

/// The race screens' name, the player object's 15 characters (`0x5F1670`).
pub fn race(name: &str) -> &str {
    cut(name, RACE_MAX)
}

/// The race board's name, 31 characters (`0x4C6F30`).
pub fn board(name: &str) -> &str {
    cut(name, BOARD_MAX)
}

/// The box's title in the language (`0x3DE4EFF0`).
pub fn title(strings: &Strings) -> String {
    strings.get(TITLE).unwrap_or(TITLE_TEXT).to_string()
}

/// The box's initial text in the language (`0x818F0385`).
pub fn initial(strings: &Strings) -> String {
    strings.get(INITIAL_LABEL).unwrap_or(INITIAL).to_string()
}

/// The save's question (`0x4A3C10`, state 5): `0x2A9BA6F9` printed with
/// the name, its `^` kept as the FEng line break.
pub fn confirm_text(name: &str, strings: &Strings) -> String {
    strings
        .get(CONFIRM)
        .unwrap_or(CONFIRM_TEXT)
        .replacen("%s", name, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGLISH: &str = "../nfsu2/LANGUAGES/English.bin";

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// `0x4FF310` in mode 6: letters and digits in, everything else out,
    /// mode 4's and 5's extras and Latin-1's `0xE9` included.
    #[test]
    fn the_box_takes_letters_and_digits() {
        for c in ['a', 'z', 'A', 'Z', '0', '9', 'm', 'Q', '5'] {
            assert!(entry_char(c), "{c:?}");
        }
        for c in [
            ' ', '@', '.', '_', ',', '%', '^', '!', '-', '\u{E9}', '\u{C0}', '\n',
        ] {
            assert!(!entry_char(c), "{c:?}");
        }
        // The bytes around each range's ends.
        for byte in [0x2Fu8, 0x3A, 0x40, 0x5B, 0x60, 0x7B] {
            assert!(!entry_char(byte as char), "{byte:#X}");
        }
    }

    /// An accepted box: up to the NUL, the refused characters dropped, cut
    /// to 15 (ours; the original's box takes 7); nothing left is no name
    /// (`0x54C7F0`).
    #[test]
    fn an_entry_is_cut_to_fifteen() {
        assert_eq!(
            from_entry(&units("ABCDEFGHIJKLMNOPQR")).as_deref(),
            Some("ABCDEFGHIJKLMNO")
        );
        assert_eq!(
            from_entry(&units("ABCDEFGHIJ")).as_deref(),
            Some("ABCDEFGHIJ")
        );
        assert_eq!(from_entry(&units("Player")).as_deref(), Some("Player"));
        let mut buffer = units("Play er!");
        buffer.extend([0, u16::from(b'X'), u16::from(b'Y')]);
        assert_eq!(from_entry(&buffer).as_deref(), Some("Player"));
        assert_eq!(from_entry(&units("a%sb^c")).as_deref(), Some("asbc"));
        assert_eq!(from_entry(&units("\u{E9}t\u{E9}")).as_deref(), Some("t"));
        assert_eq!(from_entry(&[]), None);
        assert_eq!(from_entry(&[0, u16::from(b'A')]), None);
        assert_eq!(from_entry(&units("!!")), None);
        // A lone surrogate is dropped, not read as a character.
        assert_eq!(from_entry(&[0xD800, u16::from(b'A')]).as_deref(), Some("A"));
    }

    /// The box's name is out of a public build's log as soon as it is
    /// taken; a development build logs it.
    #[test]
    fn an_entered_name_is_hidden_in_a_public_build() {
        assert_eq!(from_entry(&units("Qwhl ent!")).as_deref(), Some("Qwhlent"));
        assert_eq!(
            crate::vita_runlog::is_hidden("Qwhlent"),
            cfg!(feature = "public")
        );
    }

    /// A hand-edited line: 1 to 15 letters and digits, trimmed.
    #[test]
    fn a_file_name_is_fifteen_letters_and_digits() {
        assert_eq!(
            from_file("ABCDEFGHIJKLMNO").as_deref(),
            Some("ABCDEFGHIJKLMNO")
        );
        assert_eq!(from_file("  Player ").as_deref(), Some("Player"));
        assert_eq!(from_file("7").as_deref(), Some("7"));
        for bad in [
            "ABCDEFGHIJKLMNOP",
            "Play er",
            "",
            "   ",
            "a%s",
            "a^b",
            "B\u{E9}a",
        ] {
            assert_eq!(from_file(bad), None, "{bad:?}");
        }
    }

    /// No name is "No Profile", English.bin's or the literal.
    #[test]
    fn no_name_is_no_profile() {
        assert_eq!(shown(None, &Strings::default()), "No Profile");
        assert_eq!(shown(Some("Player"), &Strings::default()), "Player");
        let Ok(bytes) = std::fs::read(ENGLISH) else {
            return;
        };
        let strings = Strings::parse(&bytes);
        assert_eq!(strings.label("STRING_NO_PROFILE"), Some(NO_PROFILE_TEXT));
        assert_eq!(shown(None, &strings), "No Profile");
        assert_eq!(strings.label("LABEL_NAME_CAPS"), Some(INITIAL));
        assert_eq!(initial(&strings), "NAME");
        assert_eq!(strings.label("LABEL_CREATE_USER_NAME"), Some(TITLE_TEXT));
        assert_eq!(title(&strings), "Create User Name");
        assert_eq!(
            strings.label("SAVELOAD_CONFIRM_SAVE_THE_PROFILE"),
            Some(CONFIRM_TEXT)
        );
        assert_eq!(
            confirm_text("Player", &strings),
            "Are you sure you want to save^the profile named Player?"
        );
    }

    /// The screens' cuts: 15 for the race's, 31 for the board's.
    #[test]
    fn the_screens_cut_their_own() {
        let long = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
        assert_eq!(race(long), "ABCDEFGHIJKLMNO");
        assert_eq!(board(long), "ABCDEFGHIJKLMNOPQRSTUVWXYZ01234");
        assert_eq!(race("Player"), "Player");
        assert_eq!(board("No Profile"), "No Profile");
        assert_eq!(race(""), "");
        assert_eq!(
            confirm_text("Player", &Strings::default()),
            "Are you sure you want to save^the profile named Player?"
        );
    }
}
