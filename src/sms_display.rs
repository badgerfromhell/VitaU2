//! What the SMS screens show and how a message body is cut into rows
//! (item 70, research note N14 step 4, `n14_display_spec.json`,
//! `n14_display_data.json`; `0x497850`, `0x4974A0`, `0x4B2040`,
//! `0x512530`, `0x50D3C0`, `0x5446F0`, `0x520070`, `0x50DBF0`,
//! `0x5397E0`).
//!
//! - **The text** is read before it is shown (`0x497850` calls `0x514DC0`:
//!   `sms_manager::Manager::read`). The subject is the language line
//!   `4B5DE3E9` ("Subject: %s") around the message's, the sender
//!   `9F29D70D` ("From: %s") around the text of the definition's `+10`
//!   hash, and the body the message's text.
//! - **The conversion** (`0x512530`): the body's bytes become 16-bit text.
//!   With the charset manager present (`0x8383DC`), `0x50D3C0` copies ASCII
//!   and maps a high byte through the language file's table (a lead byte
//!   takes a second), up to `0x604` words, the terminator written; absent,
//!   each byte is sign-extended. An invalid pair writes `_` and says so.
//! - **The rows** (`0x5446F0`, `0x520070`): the text is split at `\n` and
//!   `^` (an empty paragraph is a row, a trailing one is not), each piece
//!   wrapped at the authored width less 16 by the font's advances and
//!   kerning, backing up to the last space and keeping it. The font is
//!   `ConduitMdITC_TT21i`, the width 750, ten rows show at once
//!   (`Body_Text_1..10`) and the scroll index starts at 0. The rows are
//!   copied into a buffer with 4 bytes of pointer per row and 2 per
//!   character and terminator; a retained buffer is never resized, and a
//!   row that no longer fits is left out.
//! - **A mailbox row's icon** (`0x4974A0`, `0x4B2040`): the sender's class
//!   gives four integer colour channels, the read byte the texture.
//!
//! The icon tokens (`$NAME$`, `0x50BB10`) belong to the input runtime;
//! none of the original SMS text has one, and a token's width is a
//! caller's function here.

use crate::feng::Font;

/// The font all ten body rows use.
pub const BODY_FONT: &str = "ConduitMdITC_TT21i";
/// The authored width of `Body_Text_1..10`.
pub const BODY_WIDTH: u32 = 750;
/// Rows on screen.
pub const VISIBLE_ROWS: usize = 10;
/// `0x497850`'s conversion limit, in words.
pub const BODY_LIMIT: usize = 0x604;

/// The subject, sender and folder lines' language keys.
pub const SUBJECT_LINE: u32 = 0x4B5D_E3E9;
pub const SENDER_LINE: u32 = 0x9F29_D70D;
/// The labels' objects: the subject and the sender.
pub const SUBJECT_LABEL: u32 = 0x2C16_7533;
pub const SENDER_LABEL: u32 = 0xFECE_D617;

/// The unread and the read mail textures (`ENGAGE_SMS_MAIL`,
/// `ENGAGE_SMS_READ_MESSAGE`).
pub const TEXTURE_UNREAD: u32 = 0x4B9B_8F5A;
pub const TEXTURE_READ: u32 = 0xEE28_AC57;

/// A sender class's icon: the texture hash `0x4974A0` returns (which the
/// mailbox discards) and the four colour channels `0x505560` copies, an
/// `FEColor` as the object's data holds it, blue, green, red, alpha
/// (`0x51D860` stores them as they are; [`sender_rgba`] for the drawn
/// colour).
pub fn sender_icon(class: i8) -> (u32, [u8; 4]) {
    match class {
        1 => (0x88C9_990A, [45, 200, 200, 255]),
        2 => (0x8B2F_36EE, [43, 128, 213, 255]),
        3 => (0x4702_22FD, [138, 244, 202, 255]),
        4 => (0xA9DF_E648, [48, 48, 207, 255]),
        5 => (0x5D9B_6555, [255, 128, 128, 255]),
        6 => (0x756B_5C1B, [200, 130, 50, 255]),
        7 => (0x5547_6A96, [181, 74, 128, 255]),
        _ => (TEXTURE_UNREAD, [14, 156, 14, 255]),
    }
}

/// A sender class's colour as drawn, red, green, blue, alpha: the mailbox
/// row's icon (`0x4B2040`) and the HUD envelope's (`0x4ABAF0`). By class:
/// 1 (Rachel's folder) a yellow, 2 an orange, 3 (Special Events) a light
/// green, 4 a red, 5 (Unlocks) a light blue, 6 a blue, 7 a purple, and any
/// other the default's green (Game Tips' class 9). `GLOBALB.BUN`'s 167
/// messages use 1, 3, 5 and 9 alone. Until 2026-12-12 the rows drew the
/// words as red, green, blue: all but the default's in the wrong colour.
pub fn sender_rgba(class: i8) -> [u8; 4] {
    let [b, g, r, a] = sender_icon(class).1;
    [r, g, b, a]
}

/// The texture a row shows (`0x4B2040`): read, else unread.
pub fn row_texture(read: u8) -> u32 {
    if read == 1 {
        TEXTURE_READ
    } else {
        TEXTURE_UNREAD
    }
}

/// The language file's charset (`0x5125B0` installs it): the table that
/// follows the chunk's 16-byte header, 256 lead-in words and then 128 per
/// lead byte.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Charset {
    pub words: Vec<u16>,
}

impl Charset {
    /// From a language file (`0x39000`'s payload): the words between the
    /// header and the hash table, after the leading count word.
    pub fn parse(language: &[u8]) -> Option<Self> {
        let u32_at = |b: &[u8], at: usize| -> Option<u32> {
            Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
        };
        let mut at = 0usize;
        while at + 8 <= language.len() {
            let id = u32_at(language, at)?;
            let size = u32_at(language, at + 4)? as usize;
            let body = language.get(at + 8..at + 8 + size)?;
            if id == 0x0003_9000 {
                let header = u32_at(body, 0)? as usize;
                let table = u32_at(body, 8)? as usize;
                let from = header + 4;
                let words = body
                    .get(from..table)?
                    .chunks_exact(2)
                    .map(|w| u16::from_le_bytes([w[0], w[1]]))
                    .collect();
                return Some(Self { words });
            }
            at += 8 + size;
        }
        None
    }

    fn word(&self, index: usize) -> u16 {
        self.words.get(index).copied().unwrap_or(0)
    }
}

/// A conversion's result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Converted {
    pub words: Vec<u16>,
    /// False once an invalid pair has written an underscore.
    pub valid: bool,
    pub source_consumed: usize,
    pub terminator_written: bool,
    /// Without the charset the limit is not looked at.
    pub capacity_ignored: bool,
}

/// `0x512530`: the bytes of a body as 16-bit text. `charset` is the
/// manager (`None` absent); `bypass` is `838530`, which keeps high bytes.
pub fn convert(raw: &[u8], charset: Option<&Charset>, limit: usize, bypass: bool) -> Converted {
    let at = |i: usize| raw.get(i).copied().unwrap_or(0);
    let mut words = Vec::new();
    let mut i = 0;
    let mut valid = true;
    while charset.is_none() || words.len() < limit {
        let b = at(i);
        i += 1;
        let v: u16 = match charset {
            None => {
                if b < 128 {
                    u16::from(b)
                } else {
                    u16::from(b) + 0xFF00
                }
            }
            Some(_) if b < 128 || bypass => u16::from(b),
            Some(table) => {
                let mut v = table.word(usize::from(b));
                if v == 0 {
                    v = u16::from(b);
                } else if v < 128 {
                    let b2 = at(i);
                    i += 1;
                    v = if b2 < 128 {
                        0
                    } else {
                        table.word((usize::from(v) << 7) + usize::from(b2) - 128)
                    };
                    if v == 0 {
                        v = 0x5F;
                        valid = false;
                    }
                }
                v
            }
        };
        words.push(v);
        if v == 0 {
            break;
        }
    }
    Converted {
        terminator_written: words.last() == Some(&0),
        capacity_ignored: charset.is_none(),
        words,
        valid,
        source_consumed: i,
    }
}

/// One row's cut: where it starts in its piece, how many characters, and
/// the sum of advances (the retained x87 value, stored as a float).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub start: usize,
    pub characters: usize,
    pub accumulated: f32,
}

/// How a split ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Complete,
    /// A nonempty piece with a width of 16 or less makes no progress
    /// natively; no fallback is invented.
    NoProgress,
    /// No font or no input.
    NoFontOrInput,
}

struct Segment {
    rows: Vec<Vec<u16>>,
    trace: Vec<Cut>,
    status: Status,
}

/// `0x520070`'s wrap of one piece (no `\n` or `^` in it).
fn segment_rows(
    words: &[u16],
    width: i64,
    font: &Font,
    token_width: &dyn Fn(&str) -> i32,
) -> Segment {
    let mut rows = Vec::new();
    let mut trace = Vec::new();
    let mut pos = 0usize;
    let limit = (width - 16) as f64;
    let stop = |rows, trace, status| Segment {
        rows,
        trace,
        status,
    };
    while pos < words.len() {
        let mut consumed = 0usize;
        let mut cursor = pos;
        let mut acc = 0f32;
        let mut neighbour = 0u16;
        if limit <= 0.0 {
            return stop(rows, trace, Status::NoProgress);
        }
        while cursor < words.len() {
            let ch = words[cursor];
            if ch == 10 || ch == 94 {
                break;
            }
            let advance: i32;
            if ch == 36 && cursor + 1 < words.len() && words[cursor + 1] != 36 {
                let mut end = cursor + 1;
                while end < words.len() && words[end] != 36 {
                    end += 1;
                }
                let token: String = words[cursor + 1..end]
                    .iter()
                    .map(|&v| char::from_u32(u32::from(v)).unwrap_or('?'))
                    .collect();
                if !token.is_empty() {
                    advance = token_width(&token);
                    let old = cursor;
                    cursor = end + 1;
                    consumed += cursor - old;
                    neighbour = 0;
                } else {
                    advance = 0;
                    cursor += 1;
                    consumed += 1;
                }
            } else {
                let mut code = if ch >= 0xFF80 { ch & 255 } else { ch };
                code = match code {
                    0x99 => 0x2122,
                    0x9C => 0x153,
                    other => other,
                };
                advance = match font.glyphs.get(&code) {
                    Some(g) => {
                        i32::from(g.advance)
                            + if neighbour != 0 {
                                font.kern(g, neighbour)
                            } else {
                                0
                            }
                    }
                    None => 0,
                };
                cursor += 1;
                consumed += 1;
                // The native reads the NEXT word into the neighbour: the
                // following glyph's kerning neighbour is itself.
                neighbour = words.get(cursor).copied().unwrap_or(0);
            }
            let exact = f64::from(acc) + f64::from(advance);
            acc = exact as f32;
            if exact >= limit {
                break;
            }
        }
        let rem = words.len() - pos;
        if consumed < rem {
            let mut j = consumed as isize - 1;
            while j > 0 && words[pos + j as usize] != 32 {
                j -= 1;
            }
            if j > 0 {
                consumed = j as usize + 1;
            }
        }
        if consumed == 0 {
            return stop(rows, trace, Status::NoProgress);
        }
        let mut row: Vec<u16> = words[pos..(pos + consumed).min(words.len())].to_vec();
        if consumed > rem {
            // A token scan that ran past the end copies one NUL.
            row.extend(std::iter::repeat(0).take(consumed - rem));
        }
        rows.push(row);
        trace.push(Cut {
            start: pos,
            characters: consumed,
            accumulated: acc,
        });
        pos += consumed;
    }
    stop(rows, trace, Status::Complete)
}

/// The rows of a body and the buffer that holds them.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyRows {
    /// The rows the buffer holds.
    pub rows: Vec<Vec<u16>>,
    /// What the count pass found (the buffer may hold fewer).
    pub counted_rows: usize,
    pub buffer_capacity: usize,
    pub used_bytes: usize,
    /// Each stored row's byte offset in the buffer.
    pub row_byte_offsets: Vec<usize>,
    pub scroll_index: usize,
    pub trace: Vec<Cut>,
    pub status: Status,
}

impl BodyRows {
    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// `0x5397E0`: the ten visible slots from the scroll index, an empty
    /// string past the last row.
    pub fn visible(&self, start: usize) -> Vec<&[u16]> {
        (0..VISIBLE_ROWS)
            .map(|i| self.rows.get(start + i).map_or(&[][..], |r| r.as_slice()))
            .collect()
    }
}

/// `0x5446F0`: the text (words, the terminator ends it) into rows at a
/// width. `capacity` is a retained buffer's size; `None` allocates exactly
/// what the count pass needs.
pub fn body_rows(
    words: Option<&[u16]>,
    width: u32,
    font: Option<&Font>,
    token_width: &dyn Fn(&str) -> i32,
    capacity: Option<usize>,
) -> BodyRows {
    let empty = |status| BodyRows {
        rows: Vec::new(),
        counted_rows: 0,
        buffer_capacity: 0,
        used_bytes: 0,
        row_byte_offsets: Vec::new(),
        scroll_index: 0,
        trace: Vec::new(),
        status,
    };
    let (Some(words), Some(font)) = (words, font) else {
        return empty(Status::NoFontOrInput);
    };
    let words = match words.iter().position(|&w| w == 0) {
        Some(end) => &words[..end],
        None => words,
    };
    let mut rows: Vec<Vec<u16>> = Vec::new();
    let mut trace = Vec::new();
    let mut start = 0usize;
    while start < words.len() {
        let mut end = start;
        while end < words.len() && words[end] != 10 && words[end] != 94 {
            end += 1;
        }
        if start == end {
            rows.push(Vec::new());
        } else {
            let segment = segment_rows(&words[start..end], i64::from(width), font, token_width);
            rows.extend(segment.rows);
            trace.extend(segment.trace);
            if segment.status != Status::Complete {
                return BodyRows {
                    rows,
                    trace,
                    status: segment.status,
                    ..empty(segment.status)
                };
            }
        }
        start = end + 1;
    }
    let counted = rows.len();
    let buffer_capacity = capacity
        .unwrap_or_else(|| 4 * counted + 2 * rows.iter().map(|r| r.len() + 1).sum::<usize>());
    let mut used = 4 * counted;
    let mut stored = Vec::new();
    let mut offsets = Vec::new();
    for row in rows {
        let required = 2 * (row.len() + 1);
        if used + required <= buffer_capacity {
            offsets.push(used);
            stored.push(row);
            used += required;
        }
    }
    BodyRows {
        rows: stored,
        counted_rows: counted,
        buffer_capacity,
        used_bytes: used,
        row_byte_offsets: offsets,
        scroll_index: 0,
        trace,
        status: Status::Complete,
    }
}
