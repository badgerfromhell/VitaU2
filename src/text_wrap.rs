//! Breaking a message to a width (ours). The shops' messages carry the
//! original's `^` breaks, but some are one long line that the Vita's font at
//! the dialog's size runs off the screen: "Stock parts cannot be painted, you
//! must install aftermarket parts if you wish to paint them." (seen after
//! runs 0071 to 0078).

/// `text`'s `^` lines, each broken at its spaces so that no piece measures
/// wider than `max` by `width`; a word wider than `max` stands on its own.
pub fn wrap(text: &str, max: f32, width: impl Fn(&str) -> f32) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.split('^') {
        let mut current = String::new();
        for word in line.split_whitespace() {
            let candidate = if current.is_empty() {
                word.to_string()
            } else {
                format!("{current} {word}")
            };
            if !current.is_empty() && width(&candidate) > max {
                out.push(std::mem::replace(&mut current, word.to_string()));
            } else {
                current = candidate;
            }
        }
        out.push(current);
    }
    out
}

/// The Vita's font as the host tests measure it (ours): Arial's advance
/// widths in thousandths of an em, the em [`MODEL_EM`] pixels at scale 1.0.
/// The device's font measured 19.7 to 19.9 pixels an em on the screenshot
/// of 2026-12-12 (`vita dmp logs/shots-2026-12-12`, three lines of the Test
/// List's foot at 0.82), so what fits here fits there with 6% to spare.
/// Accented Latin letters take their base letter's width, Hangul a whole
/// em, anything else unknown 0.6 of one.
#[cfg(test)]
pub fn model_width(text: &str, scale: f32) -> f32 {
    text.chars().map(model_advance).sum::<u32>() as f32 / 1000.0 * MODEL_EM * scale
}

#[cfg(test)]
pub const MODEL_EM: f32 = 21.0;

#[cfg(test)]
fn model_advance(c: char) -> u32 {
    let base = match c {
        'À'..='Å' => 'A',
        'à'..='å' => 'a',
        'Ç' => 'C',
        'ç' => 'c',
        'È'..='Ë' => 'E',
        'è'..='ë' => 'e',
        'Ì'..='Ï' => 'I',
        'ì'..='ï' => 'i',
        'Ñ' => 'N',
        'ñ' => 'n',
        'Ò'..='Ö' | 'Ø' => 'O',
        'ò'..='ö' | 'ø' => 'o',
        'Ù'..='Ü' => 'U',
        'ù'..='ü' => 'u',
        'Ý' => 'Y',
        'ý' | 'ÿ' => 'y',
        'ß' => 'B',
        'Æ' | 'Œ' => 'W',
        'æ' | 'œ' => 'm',
        c => c,
    };
    match base {
        ' ' | '!' | ',' | '.' | '/' | ':' | ';' | '[' | ']' | '\\' | 'I' | 'f' | 't' => 278,
        '"' => 355,
        '\'' => 191,
        '(' | ')' | '-' | '`' | 'r' => 333,
        '*' => 389,
        '+' | '<' | '=' | '>' | '~' => 584,
        '#'
        | '$'
        | '0'..='9'
        | '?'
        | '_'
        | 'L'
        | 'a'
        | 'b'
        | 'd'
        | 'e'
        | 'g'
        | 'h'
        | 'n'
        | 'o'
        | 'p'
        | 'q'
        | 'u' => 556,
        '%' => 889,
        '&' | 'A' | 'B' | 'E' | 'K' | 'P' | 'S' | 'V' | 'X' | 'Y' => 667,
        '@' => 1015,
        '^' => 469,
        '{' | '}' => 334,
        '|' => 260,
        'C' | 'D' | 'H' | 'N' | 'R' | 'U' | 'w' => 722,
        'F' | 'T' | 'Z' => 611,
        'G' | 'O' | 'Q' => 778,
        'J' | 'c' | 'k' | 's' | 'v' | 'x' | 'y' | 'z' => 500,
        'M' | 'm' => 833,
        'W' => 944,
        'i' | 'j' | 'l' => 222,
        '\u{AC00}'..='\u{D7A3}' | '\u{3131}'..='\u{318E}' => 1000,
        _ => 600,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The painting refusal breaks into lines that fit; the original's own
    /// breaks stay; a lone long word is not split.
    #[test]
    fn a_long_message_breaks_at_its_spaces() {
        let width = |text: &str| text.chars().count() as f32 * 10.0;
        let lines = wrap(
            "Stock parts cannot be painted, you must install aftermarket parts if you wish to \
             paint them.",
            300.0,
            width,
        );
        assert!(lines.len() >= 3, "{lines:?}");
        assert!(lines.iter().all(|line| width(line) <= 300.0), "{lines:?}");
        assert_eq!(lines.join(" ").split_whitespace().count(), 16);
        assert_eq!(wrap("One^Two", 300.0, width), vec!["One", "Two"]);
        assert_eq!(
            wrap("Supercalifragilistic word", 100.0, width),
            vec!["Supercalifragilistic", "word"]
        );
        assert_eq!(wrap("", 100.0, width), vec![""]);
    }
}
