//! The race HUD's G meter (item 154; research note N3,
//! `tools/research-next/NEXT.md` and `n3_gmeter_spec.json`).
//!
//! Each race update (`0x6076D0` -> `0x6016A0` -> `0x5F7410`, once a frame,
//! not a physics substep) the car's acceleration is its velocity's change
//! since the last update over the frame's time (`0x604740`, the previous
//! velocity captured before the physics at `0x5FBBE0`), and the sample is
//! its component along the car's second pose row, the lateral axis, over
//! 9.8 and times a compiled 0.21 (`0x5F76AB..0x5F76E9`, `0x7A1E84`,
//! `0x7A5698`): a displayed 1.20 is 56 m/s2. The sample is taken only with
//! all four wheels down (the car's `+0x424`, the wheel count of items 67 and
//! 88) and no collision in progress (the collision proxy's counter `+0x18`),
//! and not for a finished racer. Current is the mean of the last ten samples
//! taken (`0x579F20`, `0x576970`), Max the largest Current, neither clamped
//! nor reset by a lap; a new race's racer starts both at zero (`0x5F7840`).
//!
//! Shown by the live stats panel (`0x4F89D0`, feature `0x800`), which a
//! test run's HUD carries (`0x5F34C0`): `HUD_SingleRace` on the circuit and
//! `HUD_Short_Track` on Street X, as `%$2.2f` (`0x43E950`).

/// `0x7A1E84`: 1 / 9.8 as an f32.
pub const INV_G: f32 = 0.102_040_81;
/// `0x7A5698`: the display's 0.21.
pub const SCALE: f32 = 0.21;
/// The history's slots (`0x5EDE80`).
pub const SLOTS: usize = 10;

/// One racer's G meter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GMeter {
    pub current: f32,
    pub maximum: f32,
    count: u8,
    index: u8,
    sum: f32,
    average: f32,
    slots: [f32; SLOTS],
}

impl Default for GMeter {
    fn default() -> Self {
        Self {
            current: 0.0,
            maximum: 0.0,
            count: 0,
            index: 0,
            sum: 0.0,
            average: 0.0,
            slots: [0.0; SLOTS],
        }
    }
}

/// What a race update knows of the car.
#[derive(Clone, Copy, Debug)]
pub struct Update {
    /// The world acceleration, from [`acceleration`].
    pub acceleration: [f32; 3],
    /// The car's lateral axis in the world (its pose's second row).
    pub lateral: [f32; 3],
    /// Wheels on the ground.
    pub wheels_down: u32,
    /// Collisions in progress.
    pub contacts: u32,
    /// The racer has a result in a race that keeps one (`0x89E7B0`).
    pub finished: bool,
}

/// The car's acceleration over a race update: the velocity's change over
/// `dt`, the last one kept when `dt` is not positive (`0x604749`). The x
/// difference is taken wide, y and z stored as f32 first, as the
/// instructions do.
pub fn acceleration(
    velocity: [f32; 3],
    previous: [f32; 3],
    dt: f32,
    retained: [f32; 3],
) -> [f32; 3] {
    if dt <= 0.0 {
        return retained;
    }
    let inverse = 1.0 / f64::from(dt);
    let wide = |a: f32, b: f32| f64::from(a) - f64::from(b);
    let narrow = |a: f32, b: f32| f64::from(a - b);
    [
        (wide(velocity[0], previous[0]) * inverse) as f32,
        (narrow(velocity[1], previous[1]) * inverse) as f32,
        (narrow(velocity[2], previous[2]) * inverse) as f32,
    ]
}

/// One sample: the acceleration along `lateral`, in the display's units.
pub fn sample(acceleration: [f32; 3], lateral: [f32; 3]) -> f32 {
    let [a, b] = [acceleration, lateral].map(|v| v.map(f64::from));
    let dot = a[0] * b[0] + (a[1] * b[1] + a[2] * b[2]);
    ((dot * f64::from(INV_G)).abs() * f64::from(SCALE)) as f32
}

impl GMeter {
    /// A racer bound again to its car (`0x5FC2A0`): a fresh history,
    /// Current and Max kept.
    pub fn rebind(&mut self) {
        *self = Self {
            current: self.current,
            maximum: self.maximum,
            ..Self::default()
        };
    }

    /// One race update; the sample taken, if any.
    pub fn update(&mut self, update: &Update) -> Option<f32> {
        if update.finished || update.wheels_down != 4 || update.contacts != 0 {
            return None;
        }
        let value = sample(update.acceleration, update.lateral);
        self.count = (self.count + 1).min(SLOTS as u8);
        let index = usize::from(self.index);
        // `0x576992` stores the running sum as an f32 and keeps the wide one.
        self.sum = ((f64::from(value) + f64::from(self.sum)) - f64::from(self.slots[index])) as f32;
        self.slots[index] = value;
        self.average = (f64::from(self.sum) / f64::from(self.count)) as f32;
        self.current = self.average;
        if self.current > self.maximum {
            self.maximum = self.current;
        }
        self.index = ((index + 1) % SLOTS) as u8;
        Some(value)
    }
}

/// `%$2.2f` as `0x43E950` prints a positive value: two decimals, the next
/// digit 5 or more rounding up (`0x43EF92`), thousands grouped and the
/// point by the language shown (`0x7EB3F0..0x7EB3F2`, which the switch
/// `0x512360` sets: English's `,` and `.`, [`crate::language::Language::separators`]).
pub fn text(value: f32) -> String {
    text_places(value, 2)
}

/// `%$w.pf` as `0x43E950` prints a positive value at `places` decimals
/// (`test_panel`'s rows and notices) in the language shown.
pub fn text_places(value: f32, places: usize) -> String {
    text_places_in(value, places, crate::language::current())
}

/// [`text_places`] in `language`: `$` groups by its separator and points
/// by its decimal (`0x43EEC8`: `0x7EB3F0`, `.` without `$`).
pub fn text_places_in(value: f32, places: usize, language: crate::language::Language) -> String {
    let (grouping, decimal) = language.separators();
    text_in(value, decimal, grouping, 3, places)
}

/// `%w.pf` (no `$`) as `0x43E950` prints a positive value: no grouping,
/// the point `.` whatever the language (`0x43EED4`'s `0x2E`).
pub fn text_plain(value: f32, places: usize) -> String {
    text_in(value, '.', ',', 0, places)
}

fn text_in(value: f32, decimal: char, grouping: char, group: usize, places: usize) -> String {
    let value = f64::from(value.max(0.0));
    let (ten, tenth, half) = (10.0f64, 0.1f64, 5.0f64);
    let mut residual = value;
    let mut power = 1.0f64;
    while power < value {
        power *= ten;
    }
    if value < power {
        power *= tenth;
    }
    let mut digits = String::new();
    while power >= 1.0 {
        let digit = (residual / power).trunc();
        digits.push(char::from(b'0' + digit as u8));
        residual -= digit * power;
        power *= tenth;
    }
    if digits.is_empty() {
        digits.push('0');
    }
    let mut fraction = String::new();
    for _ in 0..places {
        residual *= ten;
        let digit = residual.trunc();
        fraction.push(char::from(b'0' + digit as u8));
        residual -= digit;
    }
    let mut combined = digits + &fraction;
    if residual * ten >= half {
        let width = combined.len();
        let rounded = combined.parse::<u64>().unwrap_or(0) + 1;
        combined = format!("{rounded:0width$}");
    }
    let (whole, fraction) = combined.split_at(combined.len() - places);
    let whole = if whole.is_empty() { "0" } else { whole };
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if group > 0 && index > 0 && (whole.len() - index) % group == 0 {
            grouped.push(grouping);
        }
        grouped.push(digit);
    }
    if places == 0 {
        return grouped;
    }
    format!("{grouped:>1}{decimal}{fraction}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_displayed_one_point_two_is_fifty_six_metres_a_second_squared() {
        let mut meter = GMeter::default();
        let update = Update {
            acceleration: [0.0, 56.0, 0.0],
            lateral: [0.0, 1.0, 0.0],
            wheels_down: 4,
            contacts: 0,
            finished: false,
        };
        assert_eq!(meter.update(&update), Some(1.199_999_9));
        assert_eq!(text(meter.current), "1.20");
        assert_eq!(
            meter.update(&Update {
                wheels_down: 3,
                ..update
            }),
            None
        );
        meter.rebind();
        assert_eq!(text(meter.maximum), "1.20");
    }

    /// `%$` points and groups by the language (`0x43EEC8` reads `0x7EB3F0`,
    /// `0x43EED4` puts `.` without `$`): French's space and comma, German's
    /// full stop and comma.
    #[test]
    fn grouped_floats_take_the_language_s_separators() {
        use crate::language::Language;
        assert_eq!(text_places_in(1234.5, 2, Language::English), "1,234.50");
        assert_eq!(text_places_in(1234.5, 2, Language::French), "1 234,50");
        assert_eq!(text_places_in(1234.5, 1, Language::German), "1.234,5");
        assert_eq!(text_places_in(12.345, 2, Language::Danish), "12,35");
        assert_eq!(text_places_in(1234.5, 2, Language::Korean), "1,234.50");
        assert_eq!(text_plain(1234.5, 2), "1234.50");
    }
}
