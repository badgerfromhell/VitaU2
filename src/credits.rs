//! The main menu's Credits (Options' last row, `0x4B6230` pushing
//! `Credits.fng`; the screen `CreditsScreen`, its handler `0x4B87A0`).
//!
//! - **The text** is `CREDITS\<prefix><LANGUAGE>.TXT` (`"CREDITS\\%s%s.TXT"`,
//!   `0x4B883D`): English is `NA_ENGLISH` in North America and `UK_ENGLISH`
//!   in Britain (`0x570A30`, `0x570A40`), any other language its own name
//!   with no prefix. The files are UTF-16LE with a byte-order mark, a credit
//!   a line, CRLF between; read into a list at `+0x5C` (`0x525A30`, every
//!   CR and LF an end, empty runs passed over) and wrapped at 45 characters
//!   (`0x5113F0(0x2D)`, [`wrap`]).
//! - **The roll** is the package's own: each line is a clone of
//!   `CreditsArea` (`0x4B886C`, the package's `DEFAULT STRING` text) running
//!   `RollCredit` (5,200 ms: up from y 169 to -168, in over its first 100
//!   ms and out over its last 100, at 0.8). The script's event `0xE6E946B8`
//!   at 300 ms has the screen take the next line (`0x4B88C3`, the list
//!   started over when it runs out), and `0x29161540` at its end lets the
//!   clone go: a line every 300 ms, 17 or 18 up at once.
//! - Ours: the first line starts as the screen opens (what sends the first
//!   `0xE6E946B8` is not traced).

use crate::feng::{feng_hash, Changes};

/// The screen's package (`FRONTEND/FrontB.lzc`).
pub const PACKAGE: &str = "Credits.fng";
/// The line's template, `CreditsArea`.
pub const AREA: &str = "CreditsArea";
/// Its roll, `RollCredit`, and the roll's length.
pub const ROLL: &str = "RollCredit";
pub const ROLL_MS: f32 = 5_200.0;
/// The roll's event that takes the next line (`0xE6E946B8` at 300 ms).
pub const NEXT_MS: f32 = 300.0;

/// The credits' file for a language, `LANGUAGE` as the original names it
/// (`ENGLISH`, `GERMAN`, ...), `uk` the British region.
pub fn file_name(language: &str, uk: bool) -> String {
    let language = language.to_ascii_uppercase();
    let prefix = match (language.as_str(), uk) {
        ("ENGLISH", false) => "NA_",
        ("ENGLISH", true) => "UK_",
        _ => "",
    };
    format!("CREDITS/{prefix}{language}.TXT")
}

/// The wrap's width, characters (`0x5113F0(0x2D)`).
pub const WRAP: usize = 45;

/// The file's lines as the screen takes them: UTF-16 after its byte-order
/// mark (byte-swapped when the mark reads `0xFFFE`, `0x5113C0`), every CR
/// and LF an end (`0x525A30`), empty runs passed over (`0x511360`), so a
/// blank line is none and a line of one space a line; each wrapped at
/// [`WRAP`] ([`wrap`]).
pub fn lines(bytes: &[u8]) -> Vec<String> {
    let mut units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    if units.first() == Some(&0xFFFE) {
        for unit in &mut units {
            *unit = unit.swap_bytes();
        }
    }
    let units = units.strip_prefix(&[0xFEFF]).unwrap_or(&units);
    let (cr, lf) = (u16::from(b'\r'), u16::from(b'\n'));
    units
        .split(|&unit| unit == cr || unit == lf)
        .filter(|line| !line.is_empty())
        .flat_map(|line| wrap(line, WRAP))
        .collect()
}

/// `0x5113F0`: a line walked a character at a time; past its first, a
/// space after a non-space is the break; at `width` characters with a break
/// the run of spaces there ends the line, the count going on from the run's
/// end. The pieces, empty ones passed over.
pub fn wrap(line: &[u16], width: usize) -> Vec<String> {
    let space = u16::from(b' ');
    let mut units = line.to_vec();
    let mut count = 0i64;
    let mut brk: Option<usize> = None;
    for at in 0..units.len() {
        if units[at] == 0 {
            break;
        }
        count += 1;
        if count > 1 && units[at] == space && at > 0 && units[at - 1] != space {
            brk = Some(at);
        }
        if count >= width as i64 {
            if let Some(mut end) = brk.take() {
                while end < units.len() && units[end] == space {
                    units[end] = 0;
                    end += 1;
                }
                count = at as i64 - end as i64;
            }
        }
    }
    units
        .split(|&unit| unit == 0)
        .filter(|piece| !piece.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// The lines rolling `ms` after the screen opened: each line's index in
/// the list (started over at its end) and its roll's time, the newest last.
pub fn rolling(count: usize, ms: f32) -> Vec<(usize, f32)> {
    if count == 0 || ms < 0.0 {
        return Vec::new();
    }
    let newest = (ms / NEXT_MS) as usize;
    let oldest = ((ms - ROLL_MS) / NEXT_MS).floor().max(-1.0) as i64 + 1;
    (oldest.max(0) as usize..=newest)
        .map(|n| (n % count, ms - n as f32 * NEXT_MS))
        .filter(|&(_, age)| age < ROLL_MS)
        .collect()
}

/// One line's changes: the template alone, its text the line's and its roll
/// at `age` ms.
pub fn line_changes(text: &str, age: f32) -> Changes {
    let mut changes = Changes::default();
    let area = feng_hash(AREA);
    let change = changes.by_hash.entry(area).or_default();
    change.text = Some(text.to_string());
    change.script = Some((feng_hash(ROLL), age));
    changes.only = Some([area].into());
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_the_languages() {
        assert_eq!(file_name("English", false), "CREDITS/NA_ENGLISH.TXT");
        assert_eq!(file_name("ENGLISH", true), "CREDITS/UK_ENGLISH.TXT");
        assert_eq!(file_name("German", false), "CREDITS/GERMAN.TXT");
    }

    /// NA_ENGLISH's first lines, as the file holds them.
    #[test]
    fn the_lines_read() {
        let Ok(bytes) = std::fs::read("../nfsu2/CREDITS/NA_ENGLISH.TXT") else {
            return;
        };
        let lines = lines(&bytes);
        assert_eq!(lines[0], "Developed at EA Black Box - WWW.EACANADA.COM");
        assert_eq!(lines[1], " ");
        assert_eq!(lines[2], "ELECTRONIC ARTS - BLACK BOX ");
        assert!(lines.len() > 500, "{}", lines.len());
        assert!(lines
            .iter()
            .all(|line| !line.is_empty() && !line.contains(['\r', '\n'])));
        assert!(lines
            .iter()
            .all(|line| line.encode_utf16().count() < 2 * WRAP));
    }

    /// The wrap: at 45 the line ends at the last space seen, its run of
    /// spaces dropped; a short line, a space alone, kept whole.
    #[test]
    fn a_long_line_wraps_at_its_last_space() {
        let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        let long = "Special thanks to everyone who worked late nights on this game";
        assert_eq!(
            wrap(&units(long), WRAP),
            [
                "Special thanks to everyone who worked late",
                "nights on this game"
            ]
        );
        assert_eq!(wrap(&units(" "), WRAP), [" "]);
        assert_eq!(wrap(&units("Programming Team"), WRAP), ["Programming Team"]);
        // No space to break at: kept whole however long.
        let word = "x".repeat(60);
        assert_eq!(wrap(&units(&word), WRAP), [word.clone()]);
        // Blank lines are none; CR and LF each an end.
        let mut file = vec![0xFF, 0xFE];
        for unit in units("A\r\n\r\n \r\nB") {
            file.extend(unit.to_le_bytes());
        }
        assert_eq!(lines(&file), ["A", " ", "B"]);
    }

    /// A line every 300 ms, each up for 5.2 s, the list started over.
    #[test]
    fn a_line_every_300_ms() {
        assert_eq!(rolling(10, 0.0), [(0, 0.0)]);
        assert_eq!(rolling(10, 650.0), [(0, 650.0), (1, 350.0), (2, 50.0)]);
        let up = rolling(1000, 10_000.0);
        assert_eq!(up.len(), 17);
        assert_eq!(rolling(1000, 5_100.0).len(), 18);
        assert!(up.iter().all(|&(_, age)| (0.0..ROLL_MS).contains(&age)));
        assert_eq!(up.last(), Some(&(33, 100.0)));
        assert_eq!(rolling(3, 1_000.0).last(), Some(&(0, 100.0)));
        assert!(rolling(0, 1_000.0).is_empty());
    }

    /// The package's template and its roll: the line's text, the roll's
    /// time, only the template drawn.
    #[test]
    fn a_line_is_the_template_rolling() {
        let changes = line_changes("Programming Team", 1_000.0);
        let change = &changes.by_hash[&feng_hash(AREA)];
        assert_eq!(change.text.as_deref(), Some("Programming Team"));
        assert_eq!(change.script, Some((feng_hash(ROLL), 1_000.0)));
        assert_eq!(changes.only, Some([feng_hash(AREA)].into()));
    }
}
