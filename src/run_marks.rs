//! The tester's marks on a run: SQUARE drops one where the car is and opens
//! the system keyboard for a comment, and both go to the run log.
//!
//! Until v51 a mark was the `overlay` event SELECT happens to log, pressed
//! twice so the overlay ends up as it began, and what the tester saw at each
//! one had to be recalled afterwards. Run 0035 carried 95 of them. A `mark`
//! row carries the car's pose like every event; the `mark_comment` row that
//! follows carries the same id and the tester's words.
//!
//! The keyboard itself is the system's IME dialog and only exists on the
//! device, so it lives in `main.rs`. What is here is what can be tested: the
//! numbering, the log lines, and turning the dialog's UTF-16 into one field of
//! one CSV row.

/// The longest comment the keyboard accepts, in UTF-16 units.
pub const COMMENT_MAX_UNITS: usize = 240;

/// Marks are numbered from 1 in the order they are dropped.
#[derive(Debug, Default)]
pub struct Marks {
    dropped: u32,
}

impl Marks {
    /// Drops the next mark and returns its id.
    pub fn drop_mark(&mut self) -> u32 {
        self.dropped += 1;
        self.dropped
    }

    pub fn count(&self) -> u32 {
        self.dropped
    }
}

/// How a mark's comment ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Comment {
    Text(String),
    /// Entered with nothing typed.
    Empty,
    /// Closed with CIRCLE or the close button.
    Cancelled,
    /// The keyboard would not open, with the dialog's error code.
    Failed(i32),
}

/// The `mark` row's message. The row itself carries the pose.
pub fn mark_message(id: u32, record: Option<usize>) -> String {
    match record {
        Some(record) => format!("id={id} record={record}"),
        None => format!("id={id} record=none"),
    }
}

/// The `mark_comment` row's message. A public build logs nothing a player
/// typed (`vita_runlog::typed`): its comment only by its length.
pub fn comment_message(id: u32, comment: &Comment) -> String {
    match comment {
        Comment::Text(text) if cfg!(feature = "public") => format!(
            "id={id} text=({} characters, not logged)",
            text.chars().count()
        ),
        Comment::Text(text) => format!("id={id} text={text}"),
        Comment::Empty => format!("id={id} empty"),
        Comment::Cancelled => format!("id={id} cancelled"),
        Comment::Failed(code) => format!("id={id} keyboard_error=0x{:08X}", *code as u32),
    }
}

/// What the dialog handed back, as one field of one CSV row: up to the
/// terminator, a lone surrogate replaced rather than the comment lost, a
/// comma kept as `;` because the run log's own separator is the comma, and
/// any line break or control character folded into a single space.
pub fn comment_from_utf16(buffer: &[u16]) -> Comment {
    let end = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    let text = char::decode_utf16(buffer[..end].iter().copied())
        .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
        .map(|character| match character {
            ',' => ';',
            character if character.is_control() => ' ',
            character => character,
        })
        .collect::<String>();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        Comment::Empty
    } else {
        Comment::Text(text)
    }
}

/// Writes `text` into `out` as NUL-terminated UTF-16, cut short to fit.
pub fn utf16_terminated(text: &str, out: &mut [u16]) {
    let Some(last) = out.len().checked_sub(1) else {
        return;
    };
    let mut written = 0;
    for unit in text.encode_utf16() {
        if written == last {
            break;
        }
        out[written] = unit;
        written += 1;
    }
    out[written] = 0;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0, 0x41, 0x42]).collect()
    }

    #[test]
    fn marks_count_from_one() {
        let mut marks = Marks::default();
        assert_eq!(marks.drop_mark(), 1);
        assert_eq!(marks.drop_mark(), 2);
        assert_eq!(marks.count(), 2);
    }

    #[test]
    fn a_comment_keeps_its_punctuation_on_one_line() {
        assert_eq!(
            comment_from_utf16(&utf16("median, lamp post\nin the middle\t ok")),
            Comment::Text("median; lamp post in the middle ok".to_string())
        );
    }

    #[test]
    fn a_comment_stops_at_the_terminator() {
        assert_eq!(
            comment_from_utf16(&utf16("kerb")),
            Comment::Text("kerb".to_string())
        );
    }

    #[test]
    fn nothing_typed_is_empty() {
        assert_eq!(comment_from_utf16(&utf16("  \n ")), Comment::Empty);
        assert_eq!(comment_from_utf16(&[]), Comment::Empty);
    }

    #[test]
    fn letters_outside_ascii_survive() {
        assert_eq!(
            comment_from_utf16(&utf16("kantsten vid lyktstolpe åäö")),
            Comment::Text("kantsten vid lyktstolpe åäö".to_string())
        );
    }

    #[test]
    fn a_lone_surrogate_does_not_lose_the_comment() {
        let mut units = "wall ".encode_utf16().collect::<Vec<_>>();
        units.push(0xD800);
        units.push(0);
        assert_eq!(
            comment_from_utf16(&units),
            Comment::Text("wall \u{FFFD}".to_string())
        );
    }

    #[test]
    fn the_title_is_terminated_and_cut_to_fit() {
        let mut out = [0xFFFFu16; 6];
        utf16_terminated("Mark 12", &mut out);
        assert_eq!(&out, &[0x4D, 0x61, 0x72, 0x6B, 0x20, 0]);
        let mut empty: [u16; 0] = [];
        utf16_terminated("x", &mut empty);
    }

    #[test]
    fn the_log_lines_carry_the_id() {
        assert_eq!(mark_message(3, Some(56)), "id=3 record=56");
        assert_eq!(mark_message(4, None), "id=4 record=none");
        assert_eq!(
            comment_message(3, &Comment::Text("median; lamp".to_string())),
            if cfg!(feature = "public") {
                "id=3 text=(12 characters, not logged)"
            } else {
                "id=3 text=median; lamp"
            }
        );
        assert_eq!(comment_message(3, &Comment::Cancelled), "id=3 cancelled");
        assert_eq!(
            comment_message(5, &Comment::Failed(0x8010_2001u32 as i32)),
            "id=5 keyboard_error=0x80102001"
        );
    }
}
