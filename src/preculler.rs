//! The original's preculler (item 155; research note N2, `tools/research-next/NEXT.md`
//! and `n2_preculler_spec.json`).
//!
//! Every placed instance names a 1024-bit mask in its scenery container's
//! `0x34106` (word `+0x1C` of its `0x34103` record), and `0x5D6570` skips the
//! instance, before its flags, frustum, level of detail or marker flares, when
//! the mask's bit for the view's cell is set. The cell is the camera's XY on a
//! 32 by 32 grid of 32-unit cells that wraps every 1,024 units
//! (`0x5E9A30`): each coordinate truncated toward zero (`0x75BED4`), shifted
//! right by five and kept to its low five bits, `y` above `x`. Bit `c` is bit
//! `c & 7` of byte `c >> 3`, low bit first.
//!
//! `PrecullerBooBooScript.hoo` turns it off from some places: `0x5DB110`
//! reads its `BOOBOO:` rows for the loaded track and sets or clears a bit of
//! a 128 by 128 grid of the same cells, wrapping every 4,096 units, and a
//! camera in a set cell draws with no mask (`0x5E9A30`). The renderer's
//! initialisation stores mode 1 (`0x5D24F9`) over the compiled 3, so the
//! preculler is on whatever the camera's motion or the frame.
//!
//! It gates drawn geometry only: lamps, effects, collision and props are
//! untouched (N2c).

/// A mask's bytes: 1,024 cells.
pub const MASK_BYTES: usize = 128;

/// The view grid's bits a coordinate (`0x5E9B69`): 32 cells across.
const VIEW_BITS: u32 = 5;

/// The correction grid's (`0x5DB110`): 128 cells across.
const CORRECTION_BITS: u32 = 7;

/// A coordinate's cell on a grid `bits` wide: truncated toward zero, shifted
/// right arithmetically by five and wrapped.
fn axis(value: f32, bits: u32) -> u32 {
    ((value as i32) >> 5) as u32 & ((1 << bits) - 1)
}

/// The cell index of `(x, y)` on a grid `bits` cells wide a side.
fn grid_index(position: [f32; 3], bits: u32) -> usize {
    ((axis(position[1], bits) << bits) + axis(position[0], bits)) as usize
}

/// The script's corrections for one track: the cells from which nothing is
/// precullered.
#[derive(Clone)]
pub struct Corrections {
    bits: Vec<u8>,
}

impl Default for Corrections {
    fn default() -> Self {
        Self {
            bits: vec![0; 1 << (2 * CORRECTION_BITS - 3)],
        }
    }
}

impl Corrections {
    /// The script's rows for `track` (`L4RA`, `L4RG`), in order, as
    /// `0x5DB2D0` loads them with the grid cleared. Track names and commands
    /// compare with ASCII `a..z` folded up (`0x43DCC0`); the section token is
    /// read and ignored; a command other than `SET` or `CLR` changes nothing.
    pub fn parse(script: &[u8], track: &str) -> Self {
        let mut corrections = Self::default();
        let text = String::from_utf8_lossy(script);
        for line in text.lines() {
            let Some(row) = BooBoo::parse(line) else {
                continue;
            };
            if !row.track.eq_ignore_ascii_case(track) {
                continue;
            }
            let cell = grid_index(row.position, CORRECTION_BITS);
            let (byte, bit) = (cell >> 3, 1u8 << (cell & 7));
            if row.command.eq_ignore_ascii_case("SET") {
                corrections.bits[byte] |= bit;
            } else if row.command.eq_ignore_ascii_case("CLR") {
                corrections.bits[byte] &= !bit;
            }
        }
        corrections
    }

    /// Whether the camera at `position` draws with no mask.
    pub fn bypasses(&self, position: [f32; 3]) -> bool {
        let cell = grid_index(position, CORRECTION_BITS);
        self.bits[cell >> 3] & (1 << (cell & 7)) != 0
    }

    /// The set cells, for the log and the tests.
    pub fn cells(&self) -> Vec<usize> {
        (0..self.bits.len() * 8)
            .filter(|&cell| self.bits[cell >> 3] & (1 << (cell & 7)) != 0)
            .collect()
    }
}

/// One `BOOBOO:` row: `BOOBOO: <track> <section> <command> Pos = x, y, z ...`.
struct BooBoo<'a> {
    track: &'a str,
    command: &'a str,
    position: [f32; 3],
}

/// The next whitespace-separated word of `rest`, which moves past it.
fn next_word<'a>(rest: &mut &'a str) -> Option<&'a str> {
    let trimmed = rest.trim_start();
    let end = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
    let (word, tail) = trimmed.split_at(end);
    *rest = tail;
    (!word.is_empty()).then_some(word)
}

impl<'a> BooBoo<'a> {
    fn parse(line: &'a str) -> Option<Self> {
        let line = line.trim_start();
        if !line.get(..7)?.eq_ignore_ascii_case("BOOBOO:") {
            return None;
        }
        let mut rest = &line[7..];
        let track = next_word(&mut rest)?;
        let _section = next_word(&mut rest)?;
        let command = next_word(&mut rest)?;
        // `Pos`, then `=` and three numbers split by commas, however spaced.
        let rest = rest.trim_start();
        if !rest.get(..3)?.eq_ignore_ascii_case("Pos") {
            return None;
        }
        let after = rest[3..].trim_start().strip_prefix('=')?;
        let mut numbers = after
            .split(',')
            .map(|part| part.split_whitespace().next().and_then(script_number));
        let position = [numbers.next()??, numbers.next()??, numbers.next()??];
        Some(Self {
            track,
            command,
            position,
        })
    }
}

/// A script number as `0x440260` -> `0x43DEF0` reads it: the integer digits
/// by tens, the fraction's digits summed wide at powers of the stored
/// `f32` 0.1, the fraction, if any, stored as an `f32` and raised one step,
/// an exponent's power of ten, the sign, and the whole stored as an `f32`.
pub fn script_number(token: &str) -> Option<f32> {
    let (negative, body) = match token.as_bytes().first()? {
        b'-' => (true, &token[1..]),
        b'+' => (false, &token[1..]),
        _ => (false, token),
    };
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(at) => (&body[..at], body[at + 1..].parse::<i32>().ok()?),
        None => (body, 0),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    if !whole
        .bytes()
        .chain(fraction.bytes())
        .all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let ten = 10.0f32 as f64;
    let tenth = 0.1f32 as f64;
    let integer = whole
        .bytes()
        .fold(0.0f64, |value, digit| value * ten + f64::from(digit - b'0'));
    let mut sum = 0.0f64;
    let mut multiplier = 1.0f64;
    for digit in fraction.bytes() {
        multiplier *= tenth;
        sum += f64::from(digit - b'0') * multiplier;
    }
    if sum > 0.0 {
        sum = f64::from(f32::from_bits((sum as f32).to_bits() + 1));
    }
    let mut scale = 1.0f64;
    for _ in 0..exponent.unsigned_abs() {
        scale *= if exponent > 0 { ten } else { tenth };
    }
    let value = (integer + sum) * scale;
    Some(if negative { -value } else { value } as f32)
}

/// The view's cell for a camera at `position`, `None` where the script turns
/// the preculler off (the original's `-1`).
pub fn view_cell(position: [f32; 3], corrections: &Corrections) -> Option<u16> {
    if !position[0].is_finite() || !position[1].is_finite() || corrections.bypasses(position) {
        return None;
    }
    Some(grid_index(position, VIEW_BITS) as u16)
}

/// Whether `mask` hides its instances from `cell`.
pub fn hides(mask: &[u8], cell: u16) -> bool {
    mask.get(usize::from(cell) >> 3)
        .is_some_and(|byte| byte & (1 << (cell & 7)) != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grids_truncate_toward_zero_and_wrap() {
        // `n2_preculler_spec.json`'s grid families, the view grid and the
        // correction grid.
        let cases: [([f32; 3], usize, usize); 7] = [
            ([0.0, 0.0, 0.0], 0, 0),
            ([31.999, 32.0, 0.0], 32, 128),
            ([-0.75, -0.75, 0.0], 0, 0),
            ([-32.25, -32.25, 0.0], 1023, 16383),
            ([-33.0, -33.0, 0.0], 990, 16254),
            ([1024.0, -1024.0, 0.0], 0, 12320),
            ([4096.0, -4096.0, 0.0], 0, 0),
        ];
        for (position, view, correction) in cases {
            assert_eq!(grid_index(position, VIEW_BITS), view, "{position:?}");
            assert_eq!(
                grid_index(position, CORRECTION_BITS),
                correction,
                "{position:?}"
            );
        }
        // N2c's two camera places: the underpass and the tunnel.
        let none = Corrections::default();
        assert_eq!(
            view_cell([-76.89269, 125.85101, 11.29039], &none),
            Some(125)
        );
        assert_eq!(
            view_cell([-1690.52, 2230.6863, 221.89476], &none),
            Some(171)
        );
    }

    #[test]
    fn a_correction_wraps_every_4096_units() {
        let mut corrections = Corrections::default();
        corrections.bits[0] = 1;
        assert_eq!(view_cell([0.0, 0.0, 0.0], &corrections), None);
        assert_eq!(view_cell([1024.0, 0.0, 99.0], &corrections), Some(0));
        assert_eq!(view_cell([4096.0, 0.0, -99.0], &corrections), None);
    }

    #[test]
    fn a_mask_is_read_low_bit_first() {
        let mut mask = [0u8; MASK_BYTES];
        mask[0] = 0x01;
        assert!(hides(&mask, 0));
        assert!(!hides(&mask, 1));
        mask[0] = 0x80;
        assert!(hides(&mask, 7));
        assert!(!hides(&mask, 8));
        mask[0] = 0;
        mask[1] = 0x01;
        assert!(hides(&mask, 8));
        assert!(!hides(&mask, 9));
        mask[1] = 0;
        mask[127] = 0x80;
        assert!(hides(&mask, 1023));
        assert!(!hides(&mask, 0));
    }

    #[test]
    fn script_numbers_take_the_originals_fraction_step() {
        // `decimal_*` in the spec.
        assert_eq!(script_number("31.999999"), Some(32.0));
        assert_eq!(script_number("32.0"), Some(32.0));
        assert_eq!(script_number("32.000001"), Some(32.0));
        assert_eq!(script_number("-.5"), Some(-0.5000000596046448));
        assert_eq!(script_number("-32.25"), Some(-32.25));
        assert_eq!(script_number("-33.0"), Some(-33.0));
        assert_eq!(script_number("1e2"), Some(100.0));
        assert_eq!(script_number("1e-2"), Some(0.010000000707805157));
        assert_eq!(script_number("+1.25"), Some(1.25));
        assert_eq!(script_number("-1085.43"), Some(-1085.4300537109375));
    }

    #[test]
    fn the_shipped_script_corrects_nine_cells_of_bayview() {
        let script = b"//\r\n// Bug 11484\r\n\
BOOBOO:  L4RA B4   SET  Pos =-1085.43, 1407.98, 112.86   Dir=-0.71,-0.70,-0.12   User=X\r\n\
BOOBOO:  l4ra P14  set  Pos =  704.98, -225.79,  19.39   Angle=0x5cff   User=X\r\n\
BOOBOO:  L4RD D5   SET  Pos = -333.13,  660.66,  39.82   Angle=0xd6c1   User=X\r\n\
BOOBOO:  L4RA P14  NOP  Pos =    0.00,    0.00,   0.00   User=X\r\n";
        let corrections = Corrections::parse(script, "L4RA");
        // Row 0's (-1085.43, 1407.98): x 94, y 43, 43 * 128 + 94; row 1's
        // (704.98, -225.79): x 22, y 120, 120 * 128 + 22. Both are in the
        // spec's `script_L4RA` cells.
        assert_eq!(corrections.cells(), vec![5598, 15382]);
        assert!(corrections.bypasses([-1085.43, 1407.98, 112.86]));
        assert_eq!(
            view_cell([-1085.43005, 1407.97998, 112.86], &corrections),
            None
        );
        assert!(Corrections::parse(script, "L4RG").cells().is_empty());

        let mut clear = script.to_vec();
        clear.extend_from_slice(b"BOOBOO: L4RA B4 CLR Pos = -1085.43, 1407.98, 0\r\n");
        assert_eq!(Corrections::parse(&clear, "L4RA").cells(), vec![15382]);
    }

    #[test]
    fn the_installed_script_matches_the_spec() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../nfsu2/TRACKS/PrecullerBooBooScript.hoo"
        );
        let Ok(script) = std::fs::read(path) else {
            return;
        };
        assert_eq!(
            Corrections::parse(&script, "L4RA").cells(),
            vec![1529, 1530, 1531, 1532, 5598, 14210, 14211, 14339, 15382]
        );
        assert_eq!(Corrections::parse(&script, "L4RD").cells().len(), 22);
        assert!(Corrections::parse(&script, "L4RG").cells().is_empty());
    }
}
