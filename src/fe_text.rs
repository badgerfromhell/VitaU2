//! The words the port puts on the original's screens by hand, and the test
//! that keeps them few.
//!
//! Every word the original draws comes out of the language files by its
//! key (`language`), in the language shown, with its English as the
//! stand-in when a file lacks it; numbers, times and money are printed as
//! the original prints them in that language (`race_hud::time_text`,
//! `g_meter::text_places`, `feng::money`). What is left is the port's own
//! text, which the original has no string for: the Developer pages, the
//! port's key lines over screens that have no help bar, the runtime's own
//! lists where an original package is missing, and the few notes of its
//! own. Those stay English and are listed in [`PORT_OWN`]; the test
//! `no_new_hand_typed_words_are_drawn` fails when a word is drawn that is
//! neither a key's stand-in nor on that list.

/// The installed part's mark after its name in a browser's name line
/// (ours: the original shows the fitted part by its price line,
/// `INSTALLED`): the original's word for it, in the language shown; the
/// name alone where a file lacks the word.
pub fn installed_mark(name: &str, installed: &str) -> String {
    if installed.is_empty() {
        name.to_string()
    } else {
        format!("{name} ({installed})")
    }
}

/// A package row's mark when some of its parts are fitted (ours), the
/// count before the original's word: "Street  (2/3 Installed)"; the
/// count alone where a file lacks the word.
pub fn installed_count_mark(name: &str, on: usize, of: usize, installed: &str) -> String {
    match (on == of, installed.is_empty()) {
        (true, true) => name.to_string(),
        (true, false) => format!("{name}  ({installed})"),
        (false, true) => format!("{name}  ({on}/{of})"),
        (false, false) => format!("{name}  ({on}/{of} {installed})"),
    }
}

/// The original's words for the marks, by hash: `INSTALLED` (a label,
/// `0x53B7DA`), `WHITE` (the colour's name on the paint and neon pages)
/// and `NONE` (a label, `0x53B936`). Every language file holds the three;
/// [`word`] reads one, nothing where a file lacks it.
pub const INSTALLED: u32 = 0xED56_BE1F;
pub const WHITE: u32 = 0x03F9_E820;
pub const NONE: u32 = 0x001A_076F;

/// The package screen's "Package Contents"
/// (`PERFORMANCE_PARTS_PACKAGE_CONTENTS`): the label of its heading,
/// `#507E6A40` in `UI_ChoosePerformancePackage.fng`, which the runtime's
/// own list draws where the package is missing.
pub const PACKAGE_CONTENTS: u32 = 0xB58F_C812;

/// A word's text in `strings`, nothing where the file lacks it (a label's
/// read: the original leaves the object's own text).
pub fn word(strings: &crate::language::Strings, hash: u32) -> &str {
    strings.get(hash).unwrap_or_default()
}

/// A part's or a vinyl's name in a browser's name line, as the original's
/// browsers write it (`0x547250`, `0x547F30`, `0x548D20`): one carrying
/// `LANGUAGEHASH` its label (`0x495460`; nothing where a file lacks it,
/// for the package's own text), one without it its database name printed
/// (`0x610000`, `0x537B80`), which is data, not a stand-in.
pub fn part_name<'a>(
    strings: &'a crate::language::Strings,
    label: Option<u32>,
    name: &'a str,
) -> &'a str {
    match label {
        Some(hash) => strings.get(hash).unwrap_or_default(),
        None => name,
    }
}

/// [`part_name`] of a part of the database.
pub fn database_name<'a>(
    strings: &'a crate::language::Strings,
    parts: &'a crate::car_parts_db::PartsDatabase,
    part: &crate::car_parts_db::Part,
) -> &'a str {
    let label = parts.attribute(part, crate::car_parts_db::attr::LANGUAGEHASH);
    part_name(strings, label, parts.name(part))
}

/// The port's own text drawn on screen, by module and the literal as the
/// source writes it: no original string says these. The Developer pages
/// and overlays; the port's key lines (the PC's help bar names keys the
/// Vita does not have); the runtime's own lists drawn where an original
/// package is missing; the port's own rows, notes and refusals.
pub const PORT_OWN: &[(&str, &str)] = &[
    // The Developer pages and overlays: the Races and Teleport rows, the frame-rate line, the menu's timing line.
    ("main", "sprint"),
    ("main", "{} laps"),
    ("main", " back"),
    ("main", "{measured_fps:.1} FPS"),
    ("main", "{}  {:.1} FPS  {}{}{}  {}  LOG:{}{}  {}"),
    ("main", "RET"),
    ("main", "OFF"),
    ("main", "ON"),
    ("main", "  TUNED"),
    ("main", "rec {}{}"),
    ("main", " loaded"),
    ("main", "Menu {:.1}s   total {:.1}s   changes are logged"),
    ("main", "rec {}"),
    // The port's own rows and notes: Save Game Now (`0x4C38F0` has no such row), the tuned count, a car switch's loading line, the car lot's garage note, a question's key line.
    ("main", "Save Game Now"),
    ("main", "LOADING {name}"),
    ("main", "TUNED {tuned_count}"),
    ("main", "   garage {}"),
    ("main", "   driving"),
    // The port's key lines under screens whose PC help bar names keyboard keys, and the World Map's buttons.
    (
        "main",
        "LEFT/RIGHT select   X enter   CIRCLE back   START resume",
    ),
    ("main", "LEFT/RIGHT choose   X fit   CIRCLE skip"),
    ("main", "LEFT/RIGHT brand   X choose   CIRCLE back"),
    (
        "main",
        "LEFT/RIGHT style   UP/DOWN size   X install   CIRCLE back",
    ),
    ("main", "UP/DOWN change part   X install   CIRCLE back"),
    ("main", "LEFT/RIGHT category   X choose   CIRCLE leave"),
    ("main", "LEFT/RIGHT colour   X next   CIRCLE back"),
    ("main", "UP/DOWN change gauges   X colours   CIRCLE back"),
    (
        "main",
        "LEFT/RIGHT layer   L/R reorder   X choose   CIRCLE back",
    ),
    ("main", "LEFT/RIGHT category   X choose   CIRCLE back"),
    ("main", "UP/DOWN vinyl   X add to setup   CIRCLE back"),
    (
        "main",
        "L/R colour slot   D-pad colour   X choose   CIRCLE back",
    ),
    ("main", "LEFT/RIGHT area   X choose   CIRCLE back"),
    (
        "main",
        "D-pad colour   L/R finish   X add to setup   CIRCLE back",
    ),
    ("main", "D-pad colour   X add to setup   CIRCLE back"),
    (
        "main",
        "UP/DOWN decal   SQUARE colour or white   X choose   CIRCLE back",
    ),
    (
        "main",
        "LEFT/RIGHT choose   X select   SQUARE remove all   CIRCLE back",
    ),
    ("main", "LEFT/RIGHT car   X trade this one in   CIRCLE back"),
    (
        "main",
        "LEFT/RIGHT car   X take this stock car   CIRCLE back",
    ),
    ("main", "LEFT/RIGHT car   X select car   CIRCLE back"),
    ("main", "UP/DOWN part   LEFT/RIGHT brand   X continue"),
    (
        "main",
        "LEFT/RIGHT package   X install or choose   CIRCLE back",
    ),
    ("main", "UP/DOWN part   X install   CIRCLE back"),
    ("main", "X GPS or Teleport"),
    // The button word before the original's DEACTIVATE_GPS.
    ("main", "SQUARE"),
    ("main", "Sticks: cursor, zoom"),
    ("main", "CIRCLE Back"),
    // The runtime's own gauges, drawn only when the HUD package is missing.
    ("main", "{:03.0} {}   G:{}   {:04.0} rpm"),
    ("main", "km/h"),
    ("main", "mph"),
    ("main", "NOS"),
    // The runtime's own pause lists, drawn only when an original package is missing.
    ("main", "  (locked)"),
    ("main", "{name}   garage {}"),
    ("main", "driving"),
    ("main", "{}   style {} of {}"),
    ("main", "installed"),
    ("main", "Default {}: {}"),
    ("main", "{discount}% Discount   Total Cost: {}"),
    (
        "main",
        "No engine voice: see the engine_audio line in the run log",
    ),
    (
        "main",
        "None offered: the parts database did not list this car's",
    ),
    (
        "main",
        "No car in the career's garage yet: the car lot gives the first",
    ),
    ("main", "No cars: GLOBALB.BUN's car table did not read"),
    // The runtime's own pause lists' columns where the original has no
    // word: a category's state (its stock, its count of parts, the shop
    // not read), a body part's level, a body slot or a Specialties row the
    // car's database offers nothing for, a row the port has not built.
    ("main", "Stock"),
    ("main", "{} parts"),
    ("main", "not read"),
    ("main", "stock"),
    ("main", "level 1"),
    ("main", "level 2"),
    ("main", "level 3"),
    ("main", "unique"),
    ("main", "none offered"),
    // The runtime's own pause lists' key lines, under a list drawn where
    // the menu's package is missing (the original's help is its package's
    // button bar), and the binding pages' capture and help.
    ("main", "UP/DOWN select   X choose"),
    ("main", "CIRCLE back to the race"),
    (
        "main",
        "UP/DOWN select   X race it (the save keeps where the car is)",
    ),
    ("main", "CIRCLE back   START resume"),
    (
        "main",
        "UP/DOWN select   X play it, or switch the source (X or START skips after half a second)",
    ),
    (
        "main",
        "UP/DOWN select   X Done, Problem, Open   SQUARE marks name the row",
    ),
    ("main", "CIRCLE decline"),
    ("main", "UP/DOWN select   X go (green means already loaded)"),
    ("main", "UP/DOWN select   X drive this car here"),
    ("main", "UP/DOWN select   X see the parts"),
    ("main", "UP/DOWN the car shows it   X install"),
    ("main", "UP/DOWN select   X see its packages"),
    ("main", "UP/DOWN select   X install or see the parts"),
    (
        "main",
        "UP/DOWN select   X install (a part replaces what it excludes)",
    ),
    (
        "main",
        "Press a button, or hold one and press a second for the two together",
    ),
    ("main", "START leaves it as it was"),
    (
        "main",
        "UP/DOWN select   X change its button (a taken one swaps)",
    ),
    (
        "main",
        "The pause menu, the shops and the World Map   START resume",
    ),
    ("main", "A drag test run reads these   CIRCLE back"),
    ("main", "UP/DOWN select   X or LEFT/RIGHT switch"),
    ("main", "UP/DOWN select   LEFT/RIGHT adjust   X reset item"),
    (
        "main",
        "UP/DOWN select   LEFT/RIGHT level   X back to stock",
    ),
    ("main", "SQUARE page defaults   CIRCLE back   START resume"),
    ("main", "CIRCLE resume   START resume"),
    ("main", "UP/DOWN select   X enter"),
    // The binding pages' unbound action (the port's own pages, their
    // own words: not routed here).
    ("main", "none"),
    // A career race's finish panel, drawn only where the post-race
    // screens did not open (ours: the place and what it paid).
    ("main", "1st"),
    ("main", "2nd"),
    ("main", "3rd"),
    ("main", "4th"),
    ("main", "won before"),
    ("main", "no reward"),
    // The runtime's own Car Select's drive column, each car's off its
    // stock gearbox's rear bias (no such word in the original's lists).
    ("main", "RWD"),
    ("main", "FWD"),
    ("main", "AWD"),
    // A controller's own button set, named under the runtime's own lists
    // (ours, `pad_bindings`).
    ("main", "{}'s own buttons, kept for it   CIRCLE back"),
    // Developer > Streaming's lines, Developer > Movies' source row, and
    // the Developer status line's streaming state.
    ("main", "Resident records {}  drawn {}  here {}"),
    ("main", "Resident GPU {} MiB  physics {} MiB  cap {} MiB"),
    ("main", "Free user {} MiB  CDRAM {} MiB  contiguous {} MiB"),
    (
        "main",
        "Cooked files {} of {}  hits {}  misses {}  ready est {:.2}s",
    ),
    ("main", "Load {}  cone {:.0} m"),
    ("main", "Cooked"),
    ("main", "Original"),
    ("main", "LD:{} V{}/{}K"),
    ("main", "LD:{} T{}/{}"),
    ("main", "LD:{} {}"),
    ("main", "read"),
    ("main", "phys"),
    ("main", "LD:-"),
    // The port's own pages' names (`pause_menu::Page::name`, drawn through
    // `Page::text`): the Vita's controls pages (the PC's Controls is one
    // screen of keys, `UI_Options_PC_Controller.fng`) and the Developer
    // pages.
    ("pause_menu", "Driving Buttons"),
    ("pause_menu", "Menu Buttons"),
    ("pause_menu", "Drag Buttons"),
    ("pause_menu", "Left Stick"),
    ("pause_menu", "Right Stick"),
    ("pause_menu", "Developer"),
    ("pause_menu", "Teleport"),
    ("pause_menu", "Races"),
    ("pause_menu", "Movies"),
    ("pause_menu", "Test List"),
    ("pause_menu", "Test"),
    // The Cheats page (the Author's ask of 2026-12-15).
    ("pause_menu", "Cheats"),
    (
        "main",
        "UP/DOWN select   X turn on or off, or type the amount",
    ),
    ("main", "CIRCLE or START resume"),
    ("pause_menu", "Car lights"),
    ("pause_menu", "Car look"),
    ("pause_menu", "Handling model"),
    ("pause_menu", "World light"),
    ("pause_menu", "Streaming"),
    ("pause_menu", "Sound Levels"),
    ("pause_menu", "Screen"),
    // Developer > Test List's row states (`test_list::State::value`) and
    // a test's own page (`test_list::page_rows`).
    ("test_list", "Done"),
    ("test_list", "Problem"),
    ("test_list", "Note"),
    // The port's own driving switches on the binding pages
    // (`pad_bindings::Action::own_name`): the original has no headlamp
    // switch (its lamps always lit, `0x5F6190`), no test mark, overlay or
    // developer view, so no string names them.
    ("pad_bindings", "Headlights"),
    ("pad_bindings", "Test mark"),
    ("pad_bindings", "Overlay"),
    ("pad_bindings", "Developer view"),
    // The authored Controls menu, the Author's request (2026-12-11): the
    // port's own switches, the menus' buttons, the modes, the sticks' pages,
    // the help words and the right stick's two uses, which no original
    // string names (the original's functions are its keys,
    // `controls_menu::action_key`).
    ("controls_menu", "Headlights"),
    ("controls_menu", "Test mark"),
    ("controls_menu", "Overlay"),
    ("controls_menu", "Developer view"),
    ("controls_menu", "Up"),
    ("controls_menu", "Down"),
    ("controls_menu", "Left"),
    ("controls_menu", "Right"),
    ("controls_menu", "Accept"),
    ("controls_menu", "Back"),
    ("controls_menu", "Option"),
    ("controls_menu", "Previous"),
    ("controls_menu", "Next"),
    ("controls_menu", "Driving"),
    ("controls_menu", "Drag Racing"),
    ("controls_menu", "Menus & Map"),
    ("controls_menu", "Left Stick"),
    ("controls_menu", "Right Stick"),
    ("controls_menu", "Change"),
    ("controls_menu", "Clear"),
    ("controls_menu", "Reset to Default"),
    ("controls_menu", "Look Around"),
    ("controls_menu", "Accelerate / Brake"),
    ("controls_menu", "Unassigned:"),
    ("main", "{}+ ... or let go"),
    ("main", "press a button"),
    ("controls_menu", "{name}: {}+ ... or let go"),
    ("controls_menu", "{name}: press a button  {}"),
    (
        "controls_menu",
        "{name}: {button}   {other_name}: Unassigned",
    ),
    ("controls_menu", "START: Cancel"),
    ("controls_menu", "{}: Reset to Default?"),
    // The Rear Touch page (the Author's request of 2026-12-13).
    ("controls_menu", "Rear Touch"),
    ("controls_menu", "The rear touchpad, as seen from the front"),
    ("controls_menu", "Drag a zone or its edges on the picture."),
    (
        "controls_menu",
        "A finger on the rear outside every zone presses nothing.",
    ),
    // Its split, two zones or four (2026-12-17).
    ("controls_menu", "Split: 2 zones"),
    ("controls_menu", "Split: 4 zones"),
    ("controls_menu", "Rear zones 3 and 4:"),
    ("controls_menu", "Move"),
    ("controls_menu", "Size"),
    ("controls_menu", "{} {}   {} Done   {} Cancel"),
    (
        "controls_menu",
        "Zone {}: the D-pad or the left stick sizes it",
    ),
    (
        "controls_menu",
        "Zone {}: the D-pad or the left stick moves it",
    ),
];

/// The English the port still types in a key's place, by module and the
/// literal as the source writes it: each a fallback the original does not
/// have (it reads the default string, `0xC01A6F63`, through `0x4FFA80` and
/// `0x4FFA50`, or leaves a label's package text), left from before those
/// were read; each group's comment says whose words they are and why they
/// stay. Typed in a lookup's call, beside its key in a tuple, in a
/// `fn fallback`, or reached by a lookup's default through a function, a
/// constant or a `let` (the walk widened on 2026-12-11 from 16 to 296; 235
/// after the outrun's, the race messages', the post-race menu's, Race
/// Stats', the race pause's, the crib's and the rewards' words were read;
/// 226 after MC_Main's and the card's words; 119 to 25 after the shops',
/// the Controls', Quick Race's, EA Trax's and the drag's words were read,
/// each pinned beside its module; widened again on 2026-12-12, to a
/// struct's key beside its English, a closure's parameter, the value of a
/// `let`, a `for` or a constant drawn by name and a default whose receiver
/// asks no strings, with the front end's, the start's, the profiles' and
/// Quick Race's mode rows, the track screen's name and type, the runtime's
/// own pause lists, the package screen's header and the results' car read
/// as the original's: 25 to 26, the paint's name line the one found and
/// left; 26 to 25 the same day, that line not drawn on a vinyl's colours,
/// as the original hides its bar, `feng::paint_screen::NAME_BAR`). The
/// list only shrinks: a new
/// stand-in fails
/// `no_new_english_stand_ins`; read the original's fallback instead
/// (`language::Strings::resolve`, or `None` for a label).
pub const STAND_INS: &[(&str, &str)] = &[
    // The profiles' screens, MC_Main and the Profile Manager
    // (2026-12-11).
    ("front_end_menu", "Creating a new profile will result in any unsaved changes to the current profile to be lost. Are you sure you want to create a new profile?"),
    ("front_end_menu", "Loading a profile will result in the loss of any unsaved changes to the current profile. Are you sure you want to load a profile?"),
    ("front_end_menu", "No profiles were found."),
    ("front_end_menu", "Load"),
    ("front_end_menu", "Delete"),
    ("front_end_menu", "Profile Manager"),
    // The profile name screen.
    ("profile_name", "NAME"),
    ("profile_name", "Create User Name"),
    ("profile_name", "No Profile"),
    ("profile_name", "Are you sure you want to save^the profile named %s?"),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// A source's text before its tests.
    fn before_tests(text: &str) -> &str {
        text.find("#[cfg(test)]\nmod tests")
            .map_or(text, |at| &text[..at])
    }

    /// The string literals of `text` outside comments: (start, the
    /// literal's body), raw strings included, byte strings and characters
    /// skipped.
    fn literals(text: &str) -> Vec<(usize, &str)> {
        let bytes = text.as_bytes();
        let mut out = Vec::new();
        let mut at = 0;
        while at < bytes.len() {
            let rest = &text[at..];
            if rest.starts_with("//") {
                at += rest.find('\n').unwrap_or(rest.len());
                continue;
            }
            if rest.starts_with("/*") {
                at += rest.find("*/").map_or(rest.len(), |end| end + 2);
                continue;
            }
            let ident_before =
                at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_');
            if !ident_before && (rest.starts_with("r\"") || rest.starts_with("r#")) {
                let hashes = rest[1..].bytes().take_while(|&b| b == b'#').count();
                if rest.as_bytes().get(1 + hashes) == Some(&b'"') {
                    let start = at + 2 + hashes;
                    let close = format!("\"{}", "#".repeat(hashes));
                    let end = start + text[start..].find(&close).unwrap_or(text.len() - start);
                    out.push((at, &text[start..end]));
                    at = end + close.len();
                    continue;
                }
            }
            match bytes[at] {
                b'\'' => {
                    // A character, or a lifetime.
                    let tail = &bytes[at + 1..];
                    let len = match tail {
                        [b'\\', b'u', ..] => tail.iter().position(|&b| b == b'}').map(|p| p + 2),
                        [b'\\', b'x', ..] => Some(4),
                        [b'\\', _, b'\'', ..] => Some(3),
                        [_, b'\'', ..] => Some(2),
                        _ => None,
                    };
                    at += 1 + len.unwrap_or(0);
                    continue;
                }
                b'"' => {
                    let byte_string = ident_before && bytes[at - 1] == b'b';
                    let mut end = at + 1;
                    while end < bytes.len() && bytes[end] != b'"' {
                        end += if bytes[end] == b'\\' { 2 } else { 1 };
                    }
                    if !byte_string {
                        out.push((at, &text[at + 1..end.min(text.len())]));
                    }
                    at = end + 1;
                    continue;
                }
                _ => {}
            }
            at += text[at..].chars().next().map_or(1, char::len_utf8);
        }
        out
    }

    /// The index of the bracket closing the one at `open`, strings and
    /// comments skipped.
    fn closing(text: &str, open: usize, literals: &[(usize, &str)]) -> usize {
        let bytes = text.as_bytes();
        let mut depth = 0i32;
        let mut at = open;
        let mut next_literal = literals.partition_point(|&(start, _)| start < open);
        while at < bytes.len() {
            if let Some(&(start, body)) = literals.get(next_literal) {
                if start == at {
                    // Past the literal's closing quote (raw strings' hashes
                    // are not in the shapes walked).
                    at = body.as_ptr() as usize - text.as_ptr() as usize + body.len() + 1;
                    next_literal += 1;
                    continue;
                }
            }
            match bytes[at] {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return at;
                    }
                }
                _ => {}
            }
            at += 1;
        }
        bytes.len()
    }

    /// The spans the screens draw text from: what a `Change`'s text is set
    /// to (`.text = Some(..)`, `text: Some(..)`), `draw_text`'s sixth
    /// argument, and the feng views' rows and screens built in place.
    fn sinks(text: &str, literals: &[(usize, &str)]) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let bytes = text.as_bytes();
        let ident_before =
            |at: usize| at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_');
        // `text = Some(` and `text: Some(`, rustfmt's line break between
        // them allowed.
        for needle in ["text =", "text:"] {
            for (at, _) in text.match_indices(needle) {
                if ident_before(at) {
                    continue;
                }
                let rest = text[at + needle.len()..].trim_start();
                if rest.starts_with("Some(") {
                    let open = text.len() - rest.len() + "Some".len();
                    out.push((open, closing(text, open, literals)));
                }
            }
        }
        for view in [
            "IconRow {",
            "ListRow {",
            "PackagePart {",
            "PackageScreen {",
            "LegendLine {",
            "WorldMapScreen {",
            "PaintScreen {",
            "BrandScreenRow {",
            "PartsBrowser {",
        ] {
            for (at, _) in text.match_indices(view) {
                if !ident_before(at) {
                    let open = at + view.len() - 1;
                    out.push((open, closing(text, open, literals)));
                }
            }
        }
        // `draw_text`'s sixth argument, and `shop_foot`'s seventh (main.rs's
        // wrapper, a help-bar flag before `draw_text`'s six).
        for (call, text_commas) in [("draw_text(", 5), ("shop_foot(", 6)] {
            for (at, _) in text.match_indices(call) {
                if ident_before(at) {
                    continue;
                }
                let open = at + call.len() - 1;
                let close = closing(text, open, literals);
                // The text argument: past its commas at the call's depth.
                let mut depth = 0i32;
                let mut commas = 0;
                let mut index = open + 1;
                let mut next_literal = literals.partition_point(|&(start, _)| start < index);
                while index < close {
                    if let Some(&(start, body)) = literals.get(next_literal) {
                        if start == index {
                            index =
                                body.as_ptr() as usize - text.as_ptr() as usize + body.len() + 1;
                            next_literal += 1;
                            continue;
                        }
                    }
                    match bytes[index] {
                        b'(' | b'[' | b'{' => depth += 1,
                        b')' | b']' | b'}' => depth -= 1,
                        b',' if depth == 0 => {
                            commas += 1;
                            if commas == text_commas {
                                out.push((index, close));
                            }
                        }
                        _ => {}
                    }
                    index += 1;
                }
            }
        }
        out
    }

    /// Whether a literal holds words: two letters together once its
    /// `{..}` placeholders are gone, and not a name (one token holding an
    /// `_`, or all capitals and digits: a label, an object or a script).
    fn has_words(literal: &str) -> bool {
        let mut plain = String::new();
        let mut depth = 0;
        for c in literal.chars() {
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ if depth == 0 => plain.push(c),
                _ => {}
            }
        }
        let token = !plain.contains(' ');
        if token && plain.contains('_') {
            return false;
        }
        let letters = plain
            .as_bytes()
            .windows(2)
            .any(|pair| pair[0].is_ascii_alphabetic() && pair[1].is_ascii_alphabetic());
        letters || plain.chars().any(|c| c as u32 > 0x7F && c.is_alphabetic())
    }

    /// `text` with its comments and its literals' bodies blanked, so that
    /// brackets and commas are the code's own.
    fn code_only(text: &str, literals: &[(usize, &str)]) -> Vec<u8> {
        let mut code = text.as_bytes().to_vec();
        for &(_, body) in literals {
            let start = body.as_ptr() as usize - text.as_ptr() as usize;
            code[start..start + body.len()].fill(b' ');
        }
        let mut at = 0;
        let mut next = 0;
        while at < code.len() {
            if let Some(&(start, body)) = literals.get(next) {
                if start <= at {
                    at = at.max(body.as_ptr() as usize - text.as_ptr() as usize + body.len() + 1);
                    next += 1;
                    continue;
                }
            }
            let end = if code[at..].starts_with(b"//") {
                code[at..]
                    .iter()
                    .position(|&b| b == b'\n')
                    .map_or(code.len(), |p| at + p)
            } else if code[at..].starts_with(b"/*") {
                code[at..]
                    .windows(2)
                    .position(|w| w == b"*/")
                    .map_or(code.len(), |p| at + p + 2)
            } else {
                at += 1;
                continue;
            };
            code[at..end].fill(b' ');
            at = end;
        }
        code
    }

    /// Whether the literal at `at` is a key or a key's English stand-in:
    /// inside a call to `word`, `label`, `text` or the like (the key the
    /// first argument, the English a later one, through an `if` or a
    /// `match` too), or the default of an `unwrap_or`, `map_or` or their
    /// `_else`s. The walk goes out through at most four brackets and stops
    /// at the statement's start. A default counts only where its receiver
    /// asks the strings ([`reads_language`]): a `map_or("none", ..)` on a
    /// rim or a binding is drawn by hand (widened 2026-12-11; it was
    /// neither before).
    fn stand_in(code: &[u8], at: usize) -> bool {
        stand_in_callee(code, at).is_some_and(|(callee, named, argument)| {
            !matches!(
                callee.as_str(),
                "unwrap_or" | "unwrap_or_else" | "map_or" | "map_or_else"
            ) || reads_language(code, &callee, named, argument, at)
        })
    }

    /// [`stand_in`]'s call: its callee, where its name starts and the
    /// literal's argument (0 the first).
    fn stand_in_callee(code: &[u8], at: usize) -> Option<(String, usize, usize)> {
        let words = [
            "word",
            "label",
            "text",
            "memcard_word",
            "shop_text",
            "words",
            "fallback",
            "get",
        ];
        // `map_or`'s and `map_or_else`'s default is their first argument.
        let defaults = ["unwrap_or", "unwrap_or_else"];
        let firsts = ["map_or", "map_or_else"];
        let mut depth = 0i32;
        let mut levels = 0;
        let mut commas = 0;
        let mut index = at;
        while index > 0 && levels < 4 {
            index -= 1;
            match code[index] {
                b')' | b']' | b'}' => depth += 1,
                b'(' | b'[' | b'{' if depth > 0 => depth -= 1,
                b'(' => {
                    let callee: Vec<u8> = code[..index]
                        .iter()
                        .rev()
                        .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
                        .copied()
                        .collect();
                    let named = callee.len();
                    let callee: String = callee.iter().rev().map(|&b| b as char).collect();
                    if words.contains(&callee.as_str())
                        || defaults.contains(&callee.as_str())
                        || (firsts.contains(&callee.as_str()) && commas == 0)
                    {
                        return Some((callee, index - named, commas));
                    }
                    levels += 1;
                    commas = 0;
                }
                b'[' | b'{' => {
                    levels += 1;
                    commas = 0;
                }
                b',' if depth == 0 => commas += 1,
                b';' if depth == 0 => return None,
                _ => {}
            }
        }
        None
    }

    /// Whether a stand-in's call reads the language: a default
    /// (`unwrap_or`, `map_or` and their `_else`s) whose receiver, the
    /// method chain it ends, asks the strings (`strings`, `.label(`,
    /// `language`), or a helper of [`stand_in`]'s (`word`, `label`, ...),
    /// the literal past its first argument (the first is the key).
    fn reads_language(code: &[u8], callee: &str, named: usize, argument: usize, at: usize) -> bool {
        // A lookup closure's or helper's call counts too (`label(&key)`,
        // `word(hash)`: the front end's, widened 2026-12-11).
        let asks = |text: &[u8]| {
            ["strings", ".label(", "language", "Strings"]
                .iter()
                .any(|needle| String::from_utf8_lossy(text).contains(needle))
                || ["label(", "word("]
                    .iter()
                    .any(|needle| !found(text, needle.as_bytes()).is_empty())
        };
        if matches!(
            callee,
            "unwrap_or" | "unwrap_or_else" | "map_or" | "map_or_else"
        ) {
            return asks(&code[receiver_start(code, named)..named]);
        }
        let _ = at;
        argument > 0
    }

    /// Where the method chain ending just before `named` starts: back over
    /// names, paths, dots, `?`, white space and whole brackets.
    fn receiver_start(code: &[u8], named: usize) -> usize {
        let mut index = named;
        while index > 0 {
            let b = code[index - 1];
            if b.is_ascii_alphanumeric()
                || b"_.:?& 	
"
                .contains(&b)
            {
                index -= 1;
            } else if matches!(b, b')' | b']' | b'}') {
                // Whole brackets, a `match`'s or an `if`'s block too.
                let mut depth = 0i32;
                while index > 0 {
                    index -= 1;
                    match code[index] {
                        b')' | b']' | b'}' => depth += 1,
                        b'(' | b'[' | b'{' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
            } else {
                break;
            }
        }
        index
    }

    /// Every English stand-in the port types in a key's place, drawn or
    /// not: (module, line, literal), a literal with words that is
    /// - the fallback of a language lookup ([`stand_in_callee`],
    ///   [`reads_language`]);
    /// - typed beside its key in a tuple ([`key_tuples`]): `(KEY,
    ///   "English")`, the key a number, a constant, a hash call or a
    ///   label's name, however many elements the tuple has;
    /// - typed beside its key in a struct ([`key_structs`]): `Row {
    ///   label: 0x5E7E_1192, text: "Career" }` (the front end's rows,
    ///   widened 2026-12-11);
    /// - returned by a `fn fallback` ([`fallback_fns`]);
    /// - reached by a lookup's default through a name
    ///   ([`named_defaults`]): a function's or a constant's, a `let`
    ///   bound to one, or a lookup closure's parameter, followed to the
    ///   closure's calls (`word(row.label, row.text)`, widened
    ///   2026-12-11).
    fn english_stand_ins(sources: &[(String, String)]) -> Vec<(String, usize, String)> {
        let mut out = Vec::new();
        let parsed: Vec<Parsed> = sources.iter().map(|(m, t)| Parsed::new(m, t)).collect();
        for source in &parsed {
            let (module, text) = (&source.module, source.text);
            for &(start, body) in &source.literals {
                if !has_words(body) {
                    continue;
                }
                let Some((callee, named, argument)) = stand_in_callee(&source.code, start) else {
                    continue;
                };
                if !reads_language(&source.code, &callee, named, argument, start) {
                    continue;
                }
                let line = text[..start].matches('\n').count() + 1;
                out.push((module.clone(), line, body.to_string()));
            }
            out.extend(key_tuples(source));
            out.extend(key_structs(source));
            out.extend(fallback_fns(source));
        }
        out.extend(named_defaults(&parsed));
        out.sort();
        out.dedup();
        out
    }

    /// A source read for the walk: its literals and its code with them
    /// and the comments blanked.
    struct Parsed<'a> {
        module: String,
        text: &'a str,
        literals: Vec<(usize, &'a str)>,
        code: Vec<u8>,
    }

    impl<'a> Parsed<'a> {
        fn new(module: &str, text: &'a str) -> Self {
            let literals = literals(text);
            let code = code_only(text, &literals);
            Parsed {
                module: module.to_string(),
                text,
                literals,
                code,
            }
        }

        fn line(&self, at: usize) -> usize {
            self.text[..at].matches('\n').count() + 1
        }

        /// The literals with words in `from..to`, files' names left out:
        /// (module, line, literal).
        fn words_in(&self, from: usize, to: usize) -> Vec<(String, usize, String)> {
            self.literals
                .iter()
                .filter(|&&(start, body)| {
                    from <= start && start < to && has_words(body) && !file_name(body)
                })
                .map(|&(start, body)| (self.module.clone(), self.line(start), body.to_string()))
                .collect()
        }

        /// Whether a literal starts in `from..to`.
        fn has_literal(&self, from: usize, to: usize) -> bool {
            self.literals
                .iter()
                .any(|&(start, _)| from <= start && start < to)
        }
    }

    /// Methods the walk through calls does not enter, by type and name,
    /// and why.
    const NOT_FOLLOWED: &[(&str, &str, &str)] = &[(
        "Key",
        "spec",
        "the settings table: the port's own rows' names, their notes and log          names; the original's rows read their labels and named values          through options_canon::row_text and value_text, nothing where a          file lacks them",
    )];

    /// Modules whose key-shaped tuples are not screen text, and why.
    const NO_SCREEN_TUPLES: &[(&str, &str)] = &[
        (
            "speed2_symbols",
            "the physics record's offsets described for the reader",
        ),
        (
            "sleep_wake",
            "the power callback's bits named for the run log",
        ),
        (
            "career_speech",
            "the speech classes' names, matched against the event files",
        ),
    ];

    /// The top-level elements of the bracket at `open` (to `close`), as
    /// spans, literals and nested brackets skipped.
    fn elements(code: &[u8], open: usize, close: usize) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut depth = 0i32;
        let mut from = open + 1;
        let mut in_literal = false;
        for (at, &b) in code.iter().enumerate().take(close).skip(open + 1) {
            if b == b'"' {
                in_literal = !in_literal;
                continue;
            }
            if in_literal {
                continue;
            }
            match b {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth -= 1,
                b',' if depth == 0 => {
                    out.push((from, at));
                    from = at + 1;
                }
                _ => {}
            }
        }
        if code[from..close].iter().any(|b| !b.is_ascii_whitespace()) {
            out.push((from, close));
        }
        out
    }

    /// Whether an element is a key: a number, a constant (a capitals
    /// path), a hash call (`hash`, `bstring_hash`, `feng_hash`) or a
    /// label's name in a literal (capitals, digits and `_`).
    fn is_key(element: &str) -> bool {
        let element = element.trim();
        let element = element.strip_suffix(".0").unwrap_or(element);
        if let Some(name) = element
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
        {
            return name.chars().any(|c| c.is_ascii_uppercase())
                && name
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
        }
        if element.starts_with(|c: char| c.is_ascii_digit()) {
            // A hash, written in hex; a decimal is a count or an index.
            return element.starts_with("0x")
                && element[2..]
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() || c == '_');
        }
        if let Some(open) = element.find('(') {
            let callee = element[..open].rsplit("::").next().unwrap_or("");
            return element.ends_with(')')
                && matches!(callee, "hash" | "bstring_hash" | "feng_hash");
        }
        let last = element.rsplit("::").next().unwrap_or("");
        !last.is_empty()
            && last.starts_with(|c: char| c.is_ascii_uppercase())
            && last
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    }

    /// Whether the `(` at `open` starts a tuple, not a call's arguments:
    /// not after a name (bar a keyword), a macro's `!`, a call's or an
    /// index's close, or a turbofish.
    fn tuple_open(code: &[u8], open: usize) -> bool {
        let mut at = open;
        while at > 0 && code[at - 1].is_ascii_whitespace() {
            at -= 1;
        }
        if at == 0 {
            return true;
        }
        let before = code[at - 1];
        if before.is_ascii_alphanumeric() || before == b'_' {
            let start = code[..at]
                .iter()
                .rposition(|b| !(b.is_ascii_alphanumeric() || *b == b'_'))
                .map_or(0, |p| p + 1);
            let word = &code[start..at];
            return matches!(
                word,
                b"match" | b"return" | b"in" | b"if" | b"while" | b"else" | b"break"
            );
        }
        if before == b'>' {
            return at >= 2 && code[at - 2] == b'=';
        }
        !matches!(before, b'!' | b')' | b']')
    }

    /// Whether a tuple's literal reads as screen words beside its key: not
    /// a file's name (a dot, no space); and beside a constant or a label's
    /// name rather than a hash, a capital or a space (a thread's or a
    /// port's name beside the SDK's constant is not).
    fn screen_words(literal: &str, elements: &[&str]) -> bool {
        let body = &literal[1..literal.len() - 1];
        if file_name(body) {
            return false;
        }
        let hashed = elements
            .iter()
            .any(|element| element.starts_with("0x") && is_key(element));
        // A name in one token: a capital past its first letter, or a digit
        // (`CareerNis1`).
        let named = !body.contains(' ')
            && body
                .chars()
                .skip(1)
                .any(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
        hashed
            || body.contains(' ')
            || (body.starts_with(|c: char| c.is_ascii_uppercase()) && !named)
    }

    /// Whether a literal is a file's name or path: one token with a dot
    /// before a short lower-case extension, or a path (a drive's `:` or a
    /// `/` between two words of three letters or more, not `km/h`); or a
    /// name of capitals and digits holding a digit (`240SX`, `L4RA`: a
    /// car's or a region's).
    fn file_name(body: &str) -> bool {
        let path = body.split('/').count() > 1
            && (body.contains(':')
                || body
                    .split('/')
                    .all(|part| part.chars().filter(|c| c.is_ascii_alphanumeric()).count() >= 3));
        !body.contains(' ')
            && (body.rsplit_once('.').is_some_and(|(stem, extension)| {
                !stem.is_empty()
                    && (1..=6).contains(&extension.len())
                    && extension
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            }) || path
                || (body.chars().any(|c| c.is_ascii_digit())
                    && body
                        .chars()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())))
    }

    /// The literals with words typed beside their key in a tuple.
    fn key_tuples(source: &Parsed) -> Vec<(String, usize, String)> {
        if NO_SCREEN_TUPLES
            .iter()
            .any(|&(module, _)| module == source.module)
        {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (open, _) in source.code.iter().enumerate().filter(|&(_, &b)| b == b'(') {
            if !tuple_open(&source.code, open) {
                continue;
            }
            let close = closing(source.text, open, &source.literals);
            let elements = elements(&source.code, open, close.min(source.code.len()));
            if elements.len() < 2 {
                continue;
            }
            let texts: Vec<&str> = elements
                .iter()
                .map(|&(from, to)| source.text[from..to].trim())
                .collect();
            if !texts.iter().any(|text| is_key(text)) {
                continue;
            }
            for (&(from, to), text) in elements.iter().zip(&texts) {
                let whole_literal = text.starts_with('"') && text.ends_with('"') && text.len() >= 2;
                if whole_literal && !is_key(text) && screen_words(text, &texts) {
                    out.extend(source.words_in(from, to));
                }
            }
        }
        out
    }

    /// Whether a struct field's name holds a key: `label`, `key`, `hash`,
    /// or one ending `_label`, `_key` or `_hash`.
    fn key_field(name: &str) -> bool {
        matches!(name, "label" | "key" | "hash")
            || ["_label", "_key", "_hash"]
                .iter()
                .any(|suffix| name.ends_with(suffix))
    }

    /// The literals with words typed beside their key in a struct
    /// literal: `Name { label: KEY, text: "English", .. }`, a key field
    /// ([`key_field`], its value [`is_key`]) and another field's whole
    /// literal that reads as screen words ([`screen_words`]).
    fn key_structs(source: &Parsed) -> Vec<(String, usize, String)> {
        if NO_SCREEN_TUPLES
            .iter()
            .any(|&(module, _)| module == source.module)
        {
            return Vec::new();
        }
        let code = &source.code;
        let mut out = Vec::new();
        for (open, _) in code.iter().enumerate().filter(|&(_, &b)| b == b'{') {
            // `Name {` or `path::Name {`, the name a type's.
            let mut end = open;
            while end > 0 && code[end - 1].is_ascii_whitespace() {
                end -= 1;
            }
            let start = code[..end]
                .iter()
                .rposition(|b| !(b.is_ascii_alphanumeric() || *b == b'_'))
                .map_or(0, |p| p + 1);
            if start == end || !code[start].is_ascii_uppercase() {
                continue;
            }
            // Not a type's definition or an impl's block.
            let mut before = start;
            while before > 0
                && (code[before - 1] == b':'
                    || code[before - 1].is_ascii_alphanumeric()
                    || code[before - 1] == b'_')
            {
                before -= 1;
            }
            let previous: String = String::from_utf8_lossy(&code[..before])
                .split_whitespace()
                .next_back()
                .unwrap_or("")
                .to_string();
            if matches!(
                previous.as_str(),
                "struct" | "enum" | "impl" | "trait" | "union" | "for" | "mod" | "fn" | "type"
            ) || previous.ends_with('>')
            {
                continue;
            }
            let close = closing(source.text, open, &source.literals).min(code.len());
            let fields: Vec<(String, usize, usize)> = elements(code, open, close)
                .into_iter()
                .filter_map(|(from, to)| {
                    let field = String::from_utf8_lossy(&code[from..to]).to_string();
                    let (name, _) = field.split_once(':')?;
                    let name = name.trim();
                    if name.is_empty()
                        || !name
                            .chars()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
                    {
                        return None;
                    }
                    let colon = from + field.find(':')? + 1;
                    Some((name.to_string(), colon, to))
                })
                .collect();
            let texts: Vec<&str> = fields
                .iter()
                .map(|&(_, from, to)| source.text[from..to].trim())
                .collect();
            let keyed = fields
                .iter()
                .zip(&texts)
                .any(|((name, _, _), text)| key_field(name) && is_key(text));
            if !keyed {
                continue;
            }
            for (&(_, from, to), text) in fields.iter().zip(&texts) {
                let whole_literal = text.starts_with('"') && text.ends_with('"') && text.len() >= 2;
                if whole_literal && !is_key(text) && screen_words(text, &texts) {
                    out.extend(source.words_in(from, to));
                }
            }
        }
        out
    }

    /// The body of the function whose `fn` keyword is at `at`: its braces.
    fn fn_body(source: &Parsed, at: usize) -> Option<(usize, usize)> {
        let code = &source.code;
        let mut index = at;
        let mut depth = 0i32;
        while index < code.len() {
            match code[index] {
                b'(' | b'[' => depth += 1,
                b')' | b']' => depth -= 1,
                b';' if depth == 0 => return None,
                b'{' if depth == 0 => {
                    return Some((index, closing(source.text, index, &source.literals)));
                }
                _ => {}
            }
            index += 1;
        }
        None
    }

    /// The bodies of the functions named `name` in a source.
    fn fns_named(source: &Parsed, name: &str) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for needle in [format!("fn {name}("), format!("fn {name}<")] {
            for at in found(&source.code, needle.as_bytes()) {
                out.extend(fn_body(source, at));
            }
        }
        out
    }

    /// The words of the methods `name` of the types `owner`: `fn name`
    /// inside an `impl owner` or `impl .. for owner`, in the sources that
    /// have one; where several do, those whose path the 2000 bytes before
    /// the call at `at` in source `index` name (`pause_menu::`), if any.
    fn methods_of(
        parsed: &[Parsed],
        index: usize,
        at: usize,
        owner: &str,
        name: &str,
    ) -> Vec<(String, usize, String)> {
        let mut by_source: Vec<(usize, Vec<(String, usize, String)>)> = Vec::new();
        for (number, source) in parsed.iter().enumerate() {
            let mut out = Vec::new();
            let mut has_impl = false;
            for at in found(&source.code, b"impl") {
                let Some((open, close)) = fn_body(source, at) else {
                    continue;
                };
                let header = String::from_utf8_lossy(&source.code[at + 4..open]);
                let target = header.rsplit(" for ").next().unwrap_or(&header);
                let target = target.split('<').next().unwrap_or("").trim();
                let target = target.rsplit("::").next().unwrap_or("");
                if target != owner {
                    continue;
                }
                for (from, to) in fns_named(source, name) {
                    if open < from && to < close {
                        has_impl = true;
                        out.extend(source.words_in(from, to));
                    }
                }
            }
            if has_impl {
                by_source.push((number, out));
            }
        }
        if by_source.len() > 1 {
            let caller = &parsed[index];
            let before = String::from_utf8_lossy(&caller.code[at.saturating_sub(2000)..at]);
            let named: Vec<_> = by_source
                .iter()
                .filter(|(number, _)| {
                    number == &index || before.contains(&format!("{}::", parsed[*number].module))
                })
                .cloned()
                .collect();
            if !named.is_empty() {
                by_source = named;
            }
        }
        by_source.into_iter().flat_map(|(_, out)| out).collect()
    }

    /// Every `fn fallback`'s literals with words.
    fn fallback_fns(source: &Parsed) -> Vec<(String, usize, String)> {
        fns_named(source, "fallback")
            .into_iter()
            .flat_map(|(open, close)| source.words_in(open, close))
            .collect()
    }

    /// The words a lookup's default reaches through a name, not typed in
    /// the call: `unwrap_or`, `map_or` and their `_else`s on a receiver
    /// that asks the strings, the default followed by [`follow`].
    fn named_defaults(parsed: &[Parsed]) -> Vec<(String, usize, String)> {
        let mut out = Vec::new();
        for (index, source) in parsed.iter().enumerate() {
            let code = &source.code;
            for callee in ["unwrap_or", "unwrap_or_else", "map_or", "map_or_else"] {
                let needle = format!("{callee}(");
                for at in found(code, needle.as_bytes()) {
                    if !reads_language(code, callee, at, 0, at) {
                        continue;
                    }
                    let open = at + callee.len();
                    let close = closing(source.text, open, &source.literals);
                    let Some(&(from, to)) = elements(code, open, close.min(code.len())).first()
                    else {
                        continue;
                    };
                    if source.has_literal(from, to) {
                        continue;
                    }
                    let expression = source.text[from..to].to_string();
                    let words = follow(parsed, index, &expression, from, 0);
                    // A default through a field (`row.brand`, `||
                    // row.track.name.clone()`) the walk cannot follow to
                    // its literals is named by itself.
                    let field = bare(&expression);
                    if words.is_empty() && is_field(field) {
                        out.push((
                            source.module.clone(),
                            source.line(from),
                            field.trim().to_string(),
                        ));
                    }
                    out.extend(words);
                }
            }
        }
        out
    }

    /// An expression without a closure's bars before it or a copy after
    /// it: `|| row.track.name.clone()` is `row.track.name`.
    fn bare(expression: &str) -> &str {
        let mut expression = expression.trim();
        for prefix in ["||", "|_|"] {
            expression = expression.strip_prefix(prefix).unwrap_or(expression).trim();
        }
        loop {
            let before = expression;
            for suffix in [
                ".to_string()",
                ".to_owned()",
                ".into()",
                ".as_str()",
                ".clone()",
            ] {
                expression = expression.strip_suffix(suffix).unwrap_or(expression);
            }
            if before == expression {
                return expression;
            }
        }
    }

    /// Whether an expression is a field of a binding: `spec.label`,
    /// `row.brand`; not a path, a call or a constant.
    fn is_field(expression: &str) -> bool {
        let expression = expression.trim().trim_start_matches(['&', '*']);
        let segments: Vec<&str> = expression.split('.').collect();
        segments.len() >= 2
            && segments.iter().all(|segment| {
                !segment.is_empty()
                    && segment
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            })
            && !segments[0].starts_with(|c: char| c.is_ascii_digit())
            && !segments[segments.len() - 1].starts_with(|c: char| c.is_ascii_digit())
    }

    /// The words an expression names: a call's function (the path's
    /// module, else the source's own, else every source's), a constant's
    /// definition, or a `let` binding's initializer before `at`, followed
    /// again.
    fn follow(
        parsed: &[Parsed],
        index: usize,
        expression: &str,
        at: usize,
        depth: usize,
    ) -> Vec<(String, usize, String)> {
        if depth > 3 {
            return Vec::new();
        }
        let source = &parsed[index];
        let mut expression = expression.trim();
        for prefix in ["||", "|_|", "&", "*"] {
            expression = expression.strip_prefix(prefix).unwrap_or(expression).trim();
        }
        loop {
            let before = expression;
            for suffix in [
                ".to_string()",
                ".to_owned()",
                ".into()",
                ".as_str()",
                ".clone()",
                ".0",
                ".1",
                ".2",
            ] {
                expression = expression.strip_suffix(suffix).unwrap_or(expression);
            }
            if before == expression {
                break;
            }
        }
        let module_of = |path: &str| -> Option<usize> {
            path.split("::")
                .filter(|segment| !segment.is_empty() && *segment != "crate")
                .find_map(|segment| parsed.iter().position(|p| p.module == segment))
        };
        if expression.ends_with(')') {
            // The last call's own bracket.
            let mut depth = 0i32;
            let mut open = None;
            for (at, b) in expression.bytes().enumerate().rev() {
                match b {
                    b')' | b']' | b'}' => depth += 1,
                    b'(' | b'[' | b'{' => {
                        depth -= 1;
                        if depth == 0 {
                            open = Some(at);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let Some(open) = open else {
                return Vec::new();
            };
            let head = &expression[..open];
            let name_start = head
                .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .map_or(0, |p| p + 1);
            let name = &head[name_start..];
            let path = &head[..name_start];
            if path.ends_with("::") {
                // A path's function: its module's, or a type's in any.
                let owner = path
                    .trim_end_matches("::")
                    .rsplit("::")
                    .next()
                    .unwrap_or("");
                if owner.starts_with(|c: char| c.is_ascii_uppercase()) {
                    return methods_of(parsed, index, at, owner, name);
                }
                return module_of(path)
                    .into_iter()
                    .flat_map(|m| {
                        fns_named(&parsed[m], name)
                            .into_iter()
                            .flat_map(move |(open, close)| parsed[m].words_in(open, close))
                    })
                    .collect();
            }
            // A method of a type named after its receiver's last word
            // (`icon_page.label()`, `Page`), in any source.
            if let Some(receiver) = path.strip_suffix('.') {
                let receiver = receiver
                    .trim_end_matches("()")
                    .rsplit(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .next()
                    .unwrap_or("");
                let word = receiver.rsplit('_').next().unwrap_or("");
                let mut owner: String = word.chars().take(1).flat_map(char::to_uppercase).collect();
                owner.push_str(word.get(1..).unwrap_or(""));
                if !owner.is_empty() {
                    return methods_of(parsed, index, at, &owner, name);
                }
                return Vec::new();
            }
            // A free function of the source's own.
            return fns_named(source, name)
                .into_iter()
                .flat_map(|(open, close)| source.words_in(open, close))
                .collect();
        }
        let last = expression.rsplit("::").next().unwrap_or("");
        if !last.is_empty() && is_key(last) && !last.starts_with(|c: char| c.is_ascii_digit()) {
            let path = &expression[..expression.len() - last.len()];
            let modules: Vec<usize> = match module_of(path) {
                Some(m) => vec![m],
                None => vec![index],
            };
            let mut out = Vec::new();
            for m in modules {
                let target = &parsed[m];
                for keyword in ["const", "static"] {
                    let needle = format!("{keyword} {last}:");
                    for at in found(&target.code, needle.as_bytes()) {
                        let end = target.code[at..]
                            .iter()
                            .position(|&b| b == b';')
                            .map_or(target.code.len(), |p| at + p);
                        out.extend(target.words_in(at, end));
                    }
                }
            }
            return out;
        }
        if !last.is_empty()
            && last
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            && last == expression
        {
            // The nearest `let` before `at` binding the name, in scope
            // there (its block not closed before `at`) and not shadowed by
            // a closure's parameter after it.
            let code = &source.code[..at];
            let mut best = None;
            for start in found(code, b"let ") {
                let end = code[start..]
                    .iter()
                    .position(|&b| b == b'=')
                    .map_or(code.len(), |p| start + p);
                let pattern = String::from_utf8_lossy(&code[start + 4..end]);
                let binds = pattern
                    .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .any(|word| word == last);
                if binds && end < code.len() {
                    best = Some((start, end + 1));
                }
            }
            let Some((start, from)) = best else {
                return closure_arguments(parsed, index, last, at, depth);
            };
            let mut nesting = 0i32;
            for &b in &code[start..] {
                match b {
                    b'(' | b'[' | b'{' => nesting += 1,
                    b')' | b']' | b'}' => nesting -= 1,
                    _ => {}
                }
                if nesting < 0 {
                    return Vec::new();
                }
            }
            let between = String::from_utf8_lossy(&code[start..]);
            let shadowed = between.lines().any(|line| {
                let mut bars = line.match_indices('|').map(|(at, _)| at);
                match (bars.next(), bars.next()) {
                    (Some(open), Some(close)) => line[open..close]
                        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                        .any(|word| word == last),
                    _ => false,
                }
            });
            if shadowed {
                return Vec::new();
            }
            let to = source.code[from..]
                .iter()
                .position(|&b| b == b';')
                .map_or(source.code.len(), |p| from + p);
            let words = source.words_in(from, to);
            if !words.is_empty() {
                return words;
            }
            let initializer = source.text[from..to].to_string();
            return follow(parsed, index, &initializer, from, depth + 1);
        }
        Vec::new()
    }

    /// The words a lookup closure's parameter `name` takes, the closure
    /// holding `at`: `let word = |hash: u32, english: &str| ..` and its
    /// calls after it in its block, `word(row.label, row.text)`, each
    /// call's argument in the parameter's place followed again; a field
    /// the walk cannot follow (`row.text`) named by itself.
    fn closure_arguments(
        parsed: &[Parsed],
        index: usize,
        name: &str,
        at: usize,
        depth: usize,
    ) -> Vec<(String, usize, String)> {
        let source = &parsed[index];
        let code = &source.code;
        // The nearest `let closure = |params|` before `at` whose statement
        // holds `at` and whose parameters bind `name`.
        let mut best = None;
        for start in found(&code[..at.min(code.len())], b"let ") {
            let Some(equals) = code[start..].iter().position(|&b| b == b'=') else {
                continue;
            };
            let equals = start + equals;
            let closure = String::from_utf8_lossy(&code[start + 4..equals])
                .trim()
                .trim_start_matches("mut ")
                .trim()
                .to_string();
            if closure.is_empty()
                || !closure
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                continue;
            }
            let rest = String::from_utf8_lossy(&code[equals + 1..]);
            let trimmed = rest.trim_start();
            let trimmed = trimmed.strip_prefix("move").unwrap_or(trimmed).trim_start();
            let Some(params) = trimmed.strip_prefix('|') else {
                continue;
            };
            let Some(bar) = params.find('|') else {
                continue;
            };
            let place = params[..bar].split(',').position(|param| {
                param
                    .split(':')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_start_matches("mut ")
                    == name
            });
            let Some(place) = place else {
                continue;
            };
            // The statement's end, past the closure's body.
            let mut nesting = 0i32;
            let mut end = code.len();
            for (offset, &b) in code[equals..].iter().enumerate() {
                match b {
                    b'(' | b'[' | b'{' => nesting += 1,
                    b')' | b']' | b'}' => nesting -= 1,
                    b';' if nesting == 0 => {
                        end = equals + offset;
                        break;
                    }
                    _ => {}
                }
                if nesting < 0 {
                    end = equals + offset;
                    break;
                }
            }
            if at < end {
                best = Some((closure, place, end));
            }
        }
        let Some((closure, place, end)) = best else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let block = block_end(code, end);
        for call in found(&code[end..block], format!("{closure}(").as_bytes()) {
            let call = end + call;
            if call > 0 && code[call - 1] == b'.' {
                continue;
            }
            let open = call + closure.len();
            let close = closing(source.text, open, &source.literals).min(code.len());
            let Some(&(from, to)) = elements(code, open, close).get(place) else {
                continue;
            };
            let words = source.words_in(from, to);
            if !words.is_empty() {
                out.extend(words);
                continue;
            }
            let argument = &source.text[from..to];
            let followed = follow(parsed, index, argument, from, depth + 1);
            let field = bare(argument);
            if followed.is_empty() && is_field(field) {
                out.push((source.module.clone(), source.line(from), field.to_string()));
            }
            out.extend(followed);
        }
        out
    }

    /// The byte offsets of `needle` in `code`, not after an identifier's
    /// character (`format!(`, not `my_format!(`).
    fn found(code: &[u8], needle: &[u8]) -> Vec<usize> {
        code.windows(needle.len())
            .enumerate()
            .filter(|&(at, window)| {
                window == needle
                    && (at == 0 || !(code[at - 1].is_ascii_alphanumeric() || code[at - 1] == b'_'))
            })
            .map(|(at, _)| at)
            .collect()
    }

    /// The name a `let` binds when the expression at `at` is its whole
    /// initialiser (`let [mut] name[: Type] = <at>`), else `None`.
    fn bound_name(code: &[u8], at: usize) -> Option<String> {
        let mut index = at;
        while index > 0 && code[index - 1].is_ascii_whitespace() {
            index -= 1;
        }
        if index < 2 || code[index - 1] != b'=' || b"=!<>+-*/%&|^".contains(&code[index - 2]) {
            return None;
        }
        let start = code[..index - 1]
            .iter()
            .rposition(|&b| matches!(b, b';' | b'{' | b'}'))
            .map_or(0, |p| p + 1);
        let statement = std::str::from_utf8(&code[start..index - 1]).ok()?.trim();
        let rest = statement.strip_prefix("let ")?.trim_start();
        let rest = rest.strip_prefix("mut ").unwrap_or(rest).trim_start();
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        let after = rest[name.len()..].trim_start();
        (!name.is_empty() && (after.is_empty() || after.starts_with(':'))).then_some(name)
    }

    /// The end of the block holding `at`: its closing brace.
    fn block_end(code: &[u8], at: usize) -> usize {
        let mut depth = 0i32;
        for (index, &b) in code.iter().enumerate().skip(at) {
            match b {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => {
                    depth -= 1;
                    if depth < 0 {
                        return index;
                    }
                }
                _ => {}
            }
        }
        code.len()
    }

    /// The `format!` and `format_args!` templates drawn through a name: a
    /// `let` bound to one whose name a sink then takes in the rest of its
    /// block (bare, or captured in a sink's own template as `{name}`), each
    /// macro's span added to the sinks', until no more are found.
    fn bound_templates(
        text: &str,
        code: &[u8],
        literals: &[(usize, &str)],
        spans: &mut Vec<(usize, usize)>,
    ) {
        let mut bound = Vec::new();
        for needle in [&b"format!("[..], &b"format_args!("[..]] {
            for at in found(code, needle) {
                let Some(name) = bound_name(code, at) else {
                    continue;
                };
                let open = at + needle.len() - 1;
                let close = closing(text, open, literals);
                bound.push((name, open, close, block_end(code, close + 1)));
            }
        }
        loop {
            let mut added = false;
            for (name, open, close, end) in &bound {
                if spans.contains(&(*open, *close)) {
                    continue;
                }
                let inside = |at: usize| spans.iter().any(|&(o, c)| o < at && at < c);
                let bare = found(&code[*close..*end], name.as_bytes())
                    .into_iter()
                    .map(|at| close + at)
                    .any(|at| {
                        let next = code.get(at + name.len()).copied().unwrap_or(b' ');
                        !(next.is_ascii_alphanumeric() || next == b'_') && inside(at)
                    });
                let captured = literals.iter().any(|&(start, body)| {
                    *close < start
                        && start < *end
                        && inside(start)
                        && (body.contains(&format!("{{{name}}}"))
                            || body.contains(&format!("{{{name}:")))
                });
                if bare || captured {
                    spans.push((*open, *close));
                    added = true;
                }
            }
            if !added {
                break;
            }
        }
    }

    /// The names a `let`'s or a `for`'s pattern binds: its identifiers
    /// before a type's `:`, bar `mut`, `ref`, `_` and the variants' and
    /// types' capitals.
    fn pattern_names(pattern: &str) -> Vec<String> {
        let mut depth = 0i32;
        let mut cut = pattern.len();
        for (at, c) in pattern.char_indices() {
            match c {
                '(' | '[' | '{' | '<' => depth += 1,
                ')' | ']' | '}' | '>' => depth -= 1,
                ':' if depth == 0
                    && !pattern[at..].starts_with("::")
                    && !pattern[..at].ends_with(':') =>
                {
                    cut = at;
                    break;
                }
                _ => {}
            }
        }
        pattern[..cut]
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .filter(|word| {
                !word.is_empty()
                    && !matches!(*word, "mut" | "ref" | "_")
                    && word.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
            })
            .map(str::to_string)
            .collect()
    }

    /// Every `let` and `for` of a source: the names bound, the value's span
    /// (a `let`'s initialiser, a `for`'s iterator) and where the names can
    /// be used, to the end of the block (a `for`'s body).
    fn bindings(code: &[u8]) -> Vec<(Vec<String>, usize, usize, usize)> {
        let mut out = Vec::new();
        for start in found(code, b"let ") {
            // `if let` and `while let`: a condition, its names the body's.
            let word_before = String::from_utf8_lossy(&code[start.saturating_sub(8)..start])
                .split_whitespace()
                .next_back()
                .unwrap_or("")
                .to_string();
            let condition = word_before.ends_with("if") || word_before.ends_with("while");
            let mut depth = 0i32;
            let mut equals = None;
            for (offset, &b) in code[start + 4..].iter().enumerate() {
                let at = start + 4 + offset;
                match b {
                    b'(' | b'[' | b'{' | b'<' => depth += 1,
                    b')' | b']' | b'}' | b'>' => depth -= 1,
                    b';' => break,
                    b'=' if depth == 0
                        && code.get(at + 1) != Some(&b'=')
                        && !b"=!<>".contains(&code[at - 1]) =>
                    {
                        equals = Some(at);
                        break;
                    }
                    _ => {}
                }
            }
            let Some(equals) = equals else {
                continue;
            };
            let names = pattern_names(&String::from_utf8_lossy(&code[start + 4..equals]));
            let mut nesting = 0i32;
            let mut end = code.len();
            for (offset, &b) in code[equals..].iter().enumerate() {
                match b {
                    b'{' if nesting == 0 && condition => {
                        end = equals + offset;
                        break;
                    }
                    b'(' | b'[' | b'{' => nesting += 1,
                    b')' | b']' | b'}' => nesting -= 1,
                    b';' if nesting == 0 => {
                        end = equals + offset;
                        break;
                    }
                    _ => {}
                }
                if nesting < 0 {
                    end = equals + offset;
                    break;
                }
            }
            let scope = if condition {
                block_end(code, end + 1)
            } else {
                block_end(code, end)
            };
            if !names.is_empty() {
                out.push((names, equals + 1, end, scope));
            }
        }
        for start in found(code, b"for ") {
            // Not `found`: its needle's leading space follows a name.
            let Some(within) = code[start..]
                .windows(4)
                .position(|window| window == b" in ")
                .map(|at| start + at)
            else {
                continue;
            };
            if code[start + 4..within]
                .iter()
                .any(|&b| b == b';' || b == b'{')
            {
                continue;
            }
            // The body's brace, the iterator's own brackets passed over.
            let mut depth = 0i32;
            let mut body = None;
            for (offset, &b) in code[within + 4..].iter().enumerate() {
                match b {
                    b'(' | b'[' => depth += 1,
                    b')' | b']' => depth -= 1,
                    b'{' if depth == 0 => {
                        body = Some(within + 4 + offset);
                        break;
                    }
                    b'{' => depth += 1,
                    b'}' => depth -= 1,
                    b';' => break,
                    _ => {}
                }
            }
            let Some(body) = body else {
                continue;
            };
            let names = pattern_names(&String::from_utf8_lossy(&code[start + 4..within]));
            if !names.is_empty() {
                out.push((names, within + 4, body, block_end(code, body + 1)));
            }
        }
        out
    }

    /// The values drawn through a name: a `let` or a `for` whose name a
    /// sink then takes in the rest of its block (bare, or captured in a
    /// sink's own template as `{name}`), each value's span added to the
    /// sinks', until no more are found: `let label = if .. { "Accept" }
    /// else { "Decline" }`, `let (text, tint) = match ..`, `for line in
    /// lines.iter()` (widened 2026-12-11, the runtime's own pause lists').
    fn bound_values(
        bound: &[(Vec<String>, usize, usize, usize)],
        names: &Names,
        spans: &[(usize, usize)],
        values: &mut Vec<(usize, usize)>,
    ) {
        loop {
            let mut added = false;
            for (bound_names, from, to, end) in bound {
                if values.contains(&(*from - 1, *to)) {
                    continue;
                }
                let inside = |at: usize| {
                    spans
                        .iter()
                        .chain(values.iter())
                        .any(|&(o, c)| o < at && at < c)
                };
                let taken = bound_names.iter().any(|name| {
                    names
                        .uses(name, *to, *end)
                        .chain(names.captures(name, *to, *end))
                        .any(inside)
                });
                if taken {
                    values.push((*from - 1, *to));
                    added = true;
                }
            }
            if !added {
                break;
            }
        }
    }

    /// A source's names, indexed once for [`bound_values`]: each bare use
    /// (not a field, `.name`, nor a field's label, `name:`), and each
    /// literal capturing it (`{name}`, `{name:..}`), by where it starts.
    struct Names {
        uses: std::collections::HashMap<String, Vec<usize>>,
        captures: std::collections::HashMap<String, Vec<usize>>,
    }

    impl Names {
        fn new(code: &[u8], literals: &[(usize, &str)]) -> Names {
            let mut uses: std::collections::HashMap<String, Vec<usize>> =
                std::collections::HashMap::new();
            let mut at = 0;
            while at < code.len() {
                let b = code[at];
                if b.is_ascii_alphabetic() || b == b'_' {
                    let start = at;
                    while at < code.len() && (code[at].is_ascii_alphanumeric() || code[at] == b'_')
                    {
                        at += 1;
                    }
                    let mut next = at;
                    while next < code.len() && code[next] == b' ' {
                        next += 1;
                    }
                    let label = code.get(next) == Some(&b':') && code.get(next + 1) != Some(&b':');
                    let field = start > 0 && code[start - 1] == b'.';
                    // `name.cars`, `name.len()`: a field or a method of the
                    // value, not the value; its text's own (`.to_string()`,
                    // `.as_str()`, a tuple's `.0`, ..) is.
                    let mut dot = at;
                    while dot < code.len() && code[dot].is_ascii_whitespace() {
                        dot += 1;
                    }
                    let member: String = if code.get(dot) == Some(&b'.') {
                        code[dot + 1..]
                            .iter()
                            .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
                            .map(|&b| b as char)
                            .collect()
                    } else {
                        String::new()
                    };
                    let text = member.is_empty()
                        || member.starts_with(|c: char| c.is_ascii_digit())
                        || [
                            "to_string",
                            "to_owned",
                            "clone",
                            "as_str",
                            "as_ref",
                            "as_deref",
                            "into",
                            "trim",
                            "to_uppercase",
                            "to_lowercase",
                            "replace",
                            "unwrap",
                            "unwrap_or",
                            "unwrap_or_default",
                            "unwrap_or_else",
                            "map_or",
                            "map_or_else",
                            "iter",
                            "into_iter",
                            "get",
                            "first",
                            "last",
                            "join",
                            "concat",
                        ]
                        .contains(&member.as_str());
                    if !label && !field && text {
                        let name = String::from_utf8_lossy(&code[start..at]).into_owned();
                        uses.entry(name).or_default().push(start);
                    }
                } else if b.is_ascii_digit() {
                    while at < code.len() && (code[at].is_ascii_alphanumeric() || code[at] == b'_')
                    {
                        at += 1;
                    }
                } else {
                    at += 1;
                }
            }
            let mut captures: std::collections::HashMap<String, Vec<usize>> =
                std::collections::HashMap::new();
            for &(start, body) in literals {
                for piece in body.split('{').skip(1) {
                    let name: String = piece
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                        .collect();
                    let rest = &piece[name.len()..];
                    if !name.is_empty()
                        && !name.starts_with(|c: char| c.is_ascii_digit())
                        && (rest.starts_with('}') || rest.starts_with(':'))
                    {
                        captures.entry(name).or_default().push(start);
                    }
                }
            }
            Names { uses, captures }
        }

        fn within(
            list: Option<&Vec<usize>>,
            from: usize,
            to: usize,
        ) -> impl Iterator<Item = usize> + '_ {
            let list = list.map_or(&[][..], Vec::as_slice);
            let first = list.partition_point(|&at| at <= from);
            list[first..].iter().copied().take_while(move |&at| at < to)
        }

        /// The name's bare uses between `from` and `to`.
        fn uses(&self, name: &str, from: usize, to: usize) -> impl Iterator<Item = usize> + '_ {
            Names::within(self.uses.get(name), from, to)
        }

        /// The literals capturing the name between `from` and `to`.
        fn captures(&self, name: &str, from: usize, to: usize) -> impl Iterator<Item = usize> + '_ {
            Names::within(self.captures.get(name), from, to)
        }
    }

    /// Whether the code at `at` is a value of the expression starting at
    /// `from`, not an argument of a call made in it or a statement of a
    /// block: out through tuples, arrays, a block's tail (an `if`'s or a
    /// `match`'s arm), a struct's field, `format!` and the default and
    /// value makers (`Some`, `unwrap_or`, `map_or`, `then`, ..) only.
    fn value_position(code: &[u8], from: usize, at: usize) -> bool {
        let mut depth = 0i32;
        // The brackets passed on the way out, still open at `at`.
        let mut opened = 0i32;
        let mut index = at;
        while index > from {
            index -= 1;
            match code[index] {
                b')' | b']' | b'}' => depth += 1,
                b'(' | b'[' | b'{' if depth > 0 => depth -= 1,
                b'(' => {
                    let mut end = index;
                    while end > 0 && code[end - 1].is_ascii_whitespace() {
                        end -= 1;
                    }
                    let end = if end > 0 && code[end - 1] == b'!' {
                        end - 1
                    } else {
                        end
                    };
                    let start = code[..end]
                        .iter()
                        .rposition(|b| !(b.is_ascii_alphanumeric() || *b == b'_'))
                        .map_or(0, |p| p + 1);
                    let callee = String::from_utf8_lossy(&code[start..end]);
                    let keyword = matches!(
                        callee.as_ref(),
                        "" | "if" | "match" | "return" | "in" | "else" | "break"
                    );
                    if !keyword
                        && !matches!(
                            callee.as_ref(),
                            "Some"
                                | "Ok"
                                | "format"
                                | "format_args"
                                | "vec"
                                | "from"
                                | "unwrap_or"
                                | "unwrap_or_else"
                                | "map_or"
                                | "map_or_else"
                                | "map"
                                | "and_then"
                                | "or_else"
                                | "then"
                                | "then_some"
                        )
                    {
                        return false;
                    }
                    opened += 1;
                }
                b'[' => {
                    let mut end = index;
                    while end > 0 && code[end - 1].is_ascii_whitespace() {
                        end -= 1;
                    }
                    let word_start = code[..end]
                        .iter()
                        .rposition(|b| !(b.is_ascii_alphanumeric() || *b == b'_'))
                        .map_or(0, |p| p + 1);
                    let keyword = matches!(
                        &code[word_start..end],
                        b"in" | b"return" | b"break" | b"else" | b"match" | b"if"
                    );
                    if end > 0
                        && !keyword
                        && (code[end - 1].is_ascii_alphanumeric()
                            || matches!(code[end - 1], b'_' | b')' | b']'))
                    {
                        // An index's brackets.
                        return false;
                    }
                    opened += 1;
                }
                b'{' => {
                    // A block: the value its tail, no `;` after the
                    // element holding `at` at the block's own level.
                    let mut nesting = 0i32;
                    for &b in &code[at..] {
                        match b {
                            b'(' | b'[' | b'{' => nesting += 1,
                            b')' | b']' | b'}' => {
                                nesting -= 1;
                                if nesting < -opened {
                                    break;
                                }
                            }
                            b';' if nesting == -opened => return false,
                            _ => {}
                        }
                    }
                    opened += 1;
                }
                _ => {}
            }
        }
        true
    }

    /// The constants a span names (`PERF_PACKAGE_ROWS[index]`,
    /// `car_upgrades::LEVEL_NAMES[level]`): each capitals path not called,
    /// with its start.
    fn constants_in(code: &[u8], from: usize, to: usize) -> Vec<(usize, String)> {
        let mut out = Vec::new();
        let mut at = from;
        while at < to.min(code.len()) {
            let b = code[at];
            let starts = (b.is_ascii_alphabetic() || b == b'_')
                && (at == 0 || !(code[at - 1].is_ascii_alphanumeric() || code[at - 1] == b'_'));
            if !starts {
                at += 1;
                continue;
            }
            let end = code[at..to]
                .iter()
                .position(|b| !(b.is_ascii_alphanumeric() || b"_:".contains(b)))
                .map_or(to, |p| at + p);
            let path = String::from_utf8_lossy(&code[at..end]).to_string();
            let last = path.rsplit("::").next().unwrap_or("");
            let called = code.get(end) == Some(&b'(') || code.get(end) == Some(&b'!');
            let field = at > 0 && code[at - 1] == b'.';
            if !called
                && !field
                && last.len() > 1
                && last.starts_with(|c: char| c.is_ascii_uppercase())
                && last
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
            {
                out.push((at, path));
            }
            at = end.max(at + 1);
        }
        out
    }

    /// Every hand-typed literal with words in a drawing sink: (module,
    /// line, literal); a `let`'s or a `for`'s value a sink takes by name
    /// ([`bound_values`]) and a constant a sink names ([`constants_in`],
    /// its definition's words) too.
    fn drawn_by_hand(sources: &[(String, String)]) -> Vec<(String, usize, String)> {
        let parsed: Vec<Parsed> = sources.iter().map(|(m, t)| Parsed::new(m, t)).collect();
        let mut out = Vec::new();
        for (index, source) in parsed.iter().enumerate() {
            let (module, text) = (&source.module, source.text);
            let literals = &source.literals;
            let mut spans = sinks(text, literals);
            let code = &source.code;
            // The values a sink takes by name: a literal there counts where
            // it is the value ([`value_position`]).
            let mut values = Vec::new();
            let bound = bindings(code);
            let names = Names::new(code, literals);
            loop {
                let before = (spans.len(), values.len());
                bound_templates(text, code, literals, &mut spans);
                bound_values(&bound, &names, &spans, &mut values);
                if (spans.len(), values.len()) == before {
                    break;
                }
            }
            for &(start, body) in literals {
                let in_sink = spans
                    .iter()
                    .any(|&(open, close)| open < start && start < close);
                let in_value = values.iter().any(|&(open, close)| {
                    open < start && start < close && value_position(code, open + 1, start)
                });
                if !in_sink && !in_value {
                    continue;
                }
                if !has_words(body) || file_name(body) || stand_in(code, start) {
                    continue;
                }
                let line = text[..start].matches('\n').count() + 1;
                out.push((module.clone(), line, body.to_string()));
            }
            for &(from, to) in spans.iter().chain(&values) {
                for (at, path) in constants_in(code, from, to) {
                    if value_position(code, from + 1, at) {
                        out.extend(follow(&parsed, index, &path, at, 0));
                    }
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// The impls of a source: (the type's name, the body's braces).
    fn impls(source: &Parsed) -> Vec<(String, usize, usize)> {
        let mut out = Vec::new();
        for at in found(&source.code, b"impl") {
            let Some((open, close)) = fn_body(source, at) else {
                continue;
            };
            let header = String::from_utf8_lossy(&source.code[at + 4..open]);
            let target = header.rsplit(" for ").next().unwrap_or(&header);
            let target = target.split('<').next().unwrap_or("").trim();
            let target = target.rsplit("::").next().unwrap_or("").trim();
            out.push((target.to_string(), open, close));
        }
        out
    }

    /// The bodies of the methods `name` of the type `owner`, in every
    /// source with one: (source, braces); where several sources do, those
    /// the 2000 bytes before `at` in source `index` name by their path, if
    /// any.
    fn method_bodies(
        parsed: &[Parsed],
        index: usize,
        at: usize,
        owner: &str,
        name: &str,
    ) -> Vec<(usize, usize, usize)> {
        let mut by_source: Vec<(usize, Vec<(usize, usize)>)> = Vec::new();
        for (number, source) in parsed.iter().enumerate() {
            let mut bodies = Vec::new();
            for (target, open, close) in impls(source) {
                if target != owner {
                    continue;
                }
                for (from, to) in fns_named(source, name) {
                    if open < from && to < close {
                        bodies.push((from, to));
                    }
                }
            }
            if !bodies.is_empty() {
                by_source.push((number, bodies));
            }
        }
        if by_source.len() > 1 {
            let caller = &parsed[index];
            let before = String::from_utf8_lossy(&caller.code[at.saturating_sub(2000)..at]);
            let named: Vec<_> = by_source
                .iter()
                .filter(|(number, _)| {
                    number == &index || before.contains(&format!("{}::", parsed[*number].module))
                })
                .cloned()
                .collect();
            if !named.is_empty() {
                by_source = named;
            }
        }
        by_source
            .into_iter()
            .flat_map(|(number, bodies)| bodies.into_iter().map(move |(o, c)| (number, o, c)))
            .collect()
    }

    /// The function bodies the calls in `from..to` of source `index` reach:
    /// `receiver.method(` (the type named after the receiver's last word,
    /// `page.text(..)` to `Page`'s; `self.` the enclosing impl's),
    /// `Type::method(`, `module::function(` and a free `function(` of the
    /// source's own.
    fn called_bodies(
        parsed: &[Parsed],
        index: usize,
        from: usize,
        to: usize,
    ) -> Vec<(usize, usize, usize)> {
        let source = &parsed[index];
        let code = &source.code;
        let mut out = Vec::new();
        let to = to.min(code.len());
        for open in (from..to).filter(|&at| code[at] == b'(') {
            let name_start = code[..open]
                .iter()
                .rposition(|b| !(b.is_ascii_alphanumeric() || *b == b'_'))
                .map_or(0, |p| p + 1);
            if name_start == open || name_start < from {
                continue;
            }
            let name = String::from_utf8_lossy(&code[name_start..open]).to_string();
            if name.starts_with(|c: char| c.is_ascii_digit() || c.is_ascii_uppercase())
                || matches!(
                    name.as_str(),
                    "if" | "match" | "while" | "for" | "return" | "in" | "fn" | "Some" | "Ok"
                )
            {
                continue;
            }
            if name_start > 0 && code[name_start - 1] == b'.' {
                // A method: its receiver's last word names the type.
                let receiver_end = name_start - 1;
                let mut receiver_start = receiver_end;
                while receiver_start > 0
                    && (code[receiver_start - 1].is_ascii_alphanumeric()
                        || code[receiver_start - 1] == b'_')
                {
                    receiver_start -= 1;
                }
                let receiver = String::from_utf8_lossy(&code[receiver_start..receiver_end]);
                let owner = if receiver == "self" {
                    impls(source)
                        .into_iter()
                        .filter(|&(_, o, c)| o < open && open < c)
                        .map(|(target, _, _)| target)
                        .next_back()
                        .unwrap_or_default()
                } else {
                    let word = receiver.rsplit('_').next().unwrap_or("");
                    let mut owner: String =
                        word.chars().take(1).flat_map(char::to_uppercase).collect();
                    owner.push_str(word.get(1..).unwrap_or(""));
                    owner
                };
                let skipped = NOT_FOLLOWED
                    .iter()
                    .any(|&(o, n, _)| o == owner && n == name);
                if !owner.is_empty() && !skipped {
                    out.extend(method_bodies(parsed, index, open, &owner, &name));
                }
            } else if name_start >= 2 && &code[name_start - 2..name_start] == b"::" {
                let path_start = code[..name_start]
                    .iter()
                    .rposition(|b| !(b.is_ascii_alphanumeric() || b"_:".contains(b)))
                    .map_or(0, |p| p + 1);
                let path = String::from_utf8_lossy(&code[path_start..name_start - 2]);
                let last = path.rsplit("::").next().unwrap_or("");
                if last.starts_with(|c: char| c.is_ascii_uppercase()) {
                    out.extend(method_bodies(parsed, index, open, last, &name));
                } else if let Some(m) = path
                    .split("::")
                    .filter(|segment| !segment.is_empty() && *segment != "crate")
                    .find_map(|segment| parsed.iter().position(|p| p.module == segment))
                {
                    out.extend(
                        fns_named(&parsed[m], &name)
                            .into_iter()
                            .map(|(o, c)| (m, o, c)),
                    );
                }
            } else if name_start == 0 || !matches!(code[name_start - 1], b'!' | b'.' | b':' | b'#')
            {
                out.extend(
                    fns_named(source, &name)
                        .into_iter()
                        .map(|(o, c)| (index, o, c)),
                );
            }
        }
        out
    }

    /// The text a sink takes, as spans of expressions: a `Change`'s text
    /// (`Some(..)`'s inside), `draw_text`'s sixth argument, and a view's
    /// text fields (`name`, `value`, `label`, `text`, `title`).
    fn sink_values(source: &Parsed) -> Vec<(usize, usize)> {
        let code = &source.code;
        let mut out = Vec::new();
        for (open, close) in sinks(source.text, &source.literals) {
            let close = close.min(code.len());
            match code[open] {
                b'(' if code[..open].ends_with(b"Some") => out.push((open + 1, close)),
                b',' => out.push((open + 1, close)),
                b'{' => {
                    for (from, to) in elements(code, open, close) {
                        let field = String::from_utf8_lossy(&code[from..to]);
                        let Some((name, _)) = field.split_once(':') else {
                            continue;
                        };
                        if matches!(name.trim(), "name" | "value" | "label" | "text" | "title") {
                            let colon = from + field.find(':').unwrap_or(0);
                            out.push((colon + 1, to));
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// The call an expression's value is (`&page.title(&strings)`,
    /// `page.text(strings).to_uppercase()`): the span from its name to its
    /// bracket, the text methods after it passed over; none for a lookup's
    /// default (`unwrap_or`, `map_or` and their `_else`s, the stand-in
    /// walk's).
    fn value_call(code: &[u8], from: usize, to: usize) -> Option<(usize, usize)> {
        let mut end = to;
        loop {
            while end > from && code[end - 1].is_ascii_whitespace() {
                end -= 1;
            }
            if end <= from || code[end - 1] != b')' {
                return None;
            }
            let mut depth = 0i32;
            let mut open = None;
            for at in (from..end).rev() {
                match code[at] {
                    b')' | b']' | b'}' => depth += 1,
                    b'(' | b'[' | b'{' => {
                        depth -= 1;
                        if depth == 0 {
                            open = Some(at);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let open = open?;
            let name_start = code[from..open]
                .iter()
                .rposition(|b| !(b.is_ascii_alphanumeric() || *b == b'_'))
                .map_or(from, |p| from + p + 1);
            let name = &code[name_start..open];
            match name {
                b"to_string" | b"to_owned" | b"to_uppercase" | b"into" | b"clone" | b"as_str"
                | b"unwrap_or_default" | b"unwrap" => {
                    if name_start == from || code[name_start - 1] != b'.' {
                        return None;
                    }
                    end = name_start - 1;
                }
                b"unwrap_or" | b"unwrap_or_else" | b"map_or" | b"map_or_else" => return None,
                b"" | b"Some" | b"format" => return None,
                _ => return Some((name_start, open + 1)),
            }
        }
    }

    /// The calls a sink's text is one of, chosen by an `if` or a `match`
    /// in the sink itself (`label: if trunk { row.trunk_label() } else {
    /// row.label().to_string() }`): each from its name to its bracket,
    /// where [`value_call`] sees no one call.
    fn chosen_calls(code: &[u8], from: usize, to: usize) -> Vec<(usize, usize)> {
        let start = code[from..to]
            .iter()
            .position(|b| !b.is_ascii_whitespace())
            .map_or(to, |p| from + p);
        if !(code[start..to].starts_with(b"if ") || code[start..to].starts_with(b"match ")) {
            return Vec::new();
        }
        let mut out = Vec::new();
        for open in (start..to).filter(|&at| code[at] == b'(') {
            let name = code[start..open]
                .iter()
                .rposition(|b| !(b.is_ascii_alphanumeric() || *b == b'_'))
                .map_or(start, |p| start + p + 1);
            // In a branch's block, not in the condition.
            let braces = code[start..name].iter().fold(0i32, |n, b| match b {
                b'{' => n + 1,
                b'}' => n - 1,
                _ => n,
            });
            if name < open && braces > 0 && value_position(code, start, name) {
                out.push((name, open + 1));
            }
        }
        out
    }

    /// The words the drawing sinks take through a call, not typed in them
    /// (`name: page.text(&strings)`, `draw_text(.., &page.title(..))`):
    /// the call a sink's text is ([`sink_values`], [`value_call`])
    /// followed into its body ([`called_bodies`]) and the calls there,
    /// four deep; the literals with words there that are not a lookup's
    /// key or stand-in.
    fn drawn_through_calls(sources: &[(String, String)]) -> Vec<(String, usize, String)> {
        let parsed: Vec<Parsed> = sources.iter().map(|(m, t)| Parsed::new(m, t)).collect();
        let mut out = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        let mut queue: Vec<(usize, usize, usize, usize)> = Vec::new();
        for (index, source) in parsed.iter().enumerate() {
            for (from, to) in sink_values(source) {
                let calls = value_call(&source.code, from, to)
                    .map_or_else(|| chosen_calls(&source.code, from, to), |call| vec![call]);
                for (call_from, call_to) in calls {
                    for body in called_bodies(&parsed, index, call_from, call_to) {
                        queue.push((body.0, body.1, body.2, 0));
                    }
                }
            }
        }
        while let Some((index, open, close, depth)) = queue.pop() {
            if !seen.insert((index, open)) {
                continue;
            }
            let source = &parsed[index];
            for &(start, body) in &source.literals {
                if open < start
                    && start < close
                    && has_words(body)
                    && !file_name(body)
                    && !stand_in(&source.code, start)
                {
                    out.push((source.module.clone(), source.line(start), body.to_string()));
                }
            }
            if depth < 3 {
                for body in called_bodies(&parsed, index, open + 1, close) {
                    queue.push((body.0, body.1, body.2, depth + 1));
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    fn sources() -> Vec<(String, String)> {
        let mut sources: Vec<(String, String)> = std::fs::read_dir("src")
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
            .map(|path| {
                let module = path.file_stem().unwrap().to_string_lossy().into_owned();
                let text = std::fs::read_to_string(&path).unwrap();
                (module, before_tests(&text).to_string())
            })
            .collect();
        sources.sort();
        sources
    }

    /// No word is drawn by hand that the original has a string for: every
    /// literal with words in a drawing sink (`sinks`) is a key's English
    /// stand-in or on [`PORT_OWN`]; and every entry there is still drawn,
    /// so the list does not outlive its text. A `format!` or
    /// `format_args!` template bound by a `let` is followed to the sinks
    /// that take its name in the rest of its block (`bound_templates`);
    /// text a sink takes through a call (`page.text(strings)`) is followed
    /// into the call's body (`drawn_through_calls`), where a key's
    /// stand-in may be on [`STAND_INS`] instead.
    #[test]
    fn no_new_hand_typed_words_are_drawn() {
        let sources = sources();
        assert!(sources.iter().any(|(module, _)| module == "main"));
        let typed = drawn_by_hand(&sources);
        let through = drawn_through_calls(&sources);
        let listed = |list: &[(&str, &str)], module: &str, literal: &str| {
            list.iter()
                .any(|&(own_module, own)| own_module == module && own == literal)
        };
        // Through a call or a name, a key's stand-in is on [`STAND_INS`]
        // instead (a `for`'s tuple with the English beside its key).
        let new: Vec<String> = typed
            .iter()
            .filter(|(module, _, literal)| {
                !listed(PORT_OWN, module, literal) && !listed(STAND_INS, module, literal)
            })
            .chain(through.iter().filter(|(module, _, literal)| {
                !listed(PORT_OWN, module, literal) && !listed(STAND_INS, module, literal)
            }))
            .map(|(module, line, literal)| format!("{module}.rs:{line} {literal:?}"))
            .collect();
        let drawn: Vec<_> = typed.iter().chain(&through).cloned().collect();
        assert!(
            new.is_empty(),
            "drawn by hand, neither a key's stand-in nor the port's own (fe_text::PORT_OWN):\n{}",
            new.join("\n")
        );
        let stale: Vec<String> = PORT_OWN
            .iter()
            .filter(|&&(module, own)| {
                !drawn
                    .iter()
                    .any(|(drawn_module, _, literal)| drawn_module == module && literal == own)
            })
            .map(|(module, own)| format!("{module}: {own:?}"))
            .collect();
        assert!(stale.is_empty(), "no longer drawn:\n{}", stale.join("\n"));
    }

    /// No new English is typed in a key's place: every stand-in the walk
    /// finds ([`english_stand_ins`]), drawn or not, is on [`STAND_INS`],
    /// the ones left from before the original's fallbacks were read (the
    /// default string through `0x4FFA80`/`0x4FFA50`, `Strings::resolve`, or
    /// the package's own text for a label); and every entry there is still
    /// found, so the list only shrinks.
    #[test]
    fn no_new_english_stand_ins() {
        let sources = sources();
        let mut found = english_stand_ins(&sources);
        // A default through a field that is not English the port typed.
        let mut unread: Vec<String> = FIELD_DEFAULTS
            .iter()
            .filter(|&&(module, field, _)| {
                !found
                    .iter()
                    .any(|(found_module, _, literal)| found_module == module && literal == field)
            })
            .map(|(module, field, _)| format!("{module}: {field:?}"))
            .collect();
        found.retain(|(module, _, literal)| {
            !FIELD_DEFAULTS
                .iter()
                .any(|&(field_module, field, _)| field_module == module && field == literal)
        });
        // And what a sink takes through a call, not the port's own
        // ([`drawn_through_calls`], checked by
        // `no_new_hand_typed_words_are_drawn`).
        let through: Vec<_> = drawn_through_calls(&sources)
            .into_iter()
            .filter(|(module, _, literal)| {
                !PORT_OWN
                    .iter()
                    .any(|&(own_module, own)| own_module == module && own == literal)
            })
            .collect();
        let new: Vec<String> = found
            .iter()
            .filter(|(module, _, literal)| {
                !STAND_INS
                    .iter()
                    .any(|&(own_module, own)| own_module == module && own == literal)
            })
            .map(|(module, line, literal)| format!("{module}.rs:{line} {literal:?}"))
            .collect();
        assert!(
            new.is_empty(),
            "English typed in a key's place (read the original's fallback: \
             `Strings::resolve` or the package's own text for a label):\n{}",
            new.join("\n")
        );
        found.extend(through);
        let mut stale: Vec<String> = STAND_INS
            .iter()
            .filter(|&&(module, own)| {
                !found
                    .iter()
                    .any(|(found_module, _, literal)| found_module == module && literal == own)
            })
            .map(|(module, own)| format!("{module}: {own:?}"))
            .collect();
        stale.append(&mut unread);
        assert!(stale.is_empty(), "no longer found:\n{}", stale.join("\n"));
    }

    /// The defaults through a field ([`is_field`]) that are not English
    /// the port typed, by module, and what they are.
    const FIELD_DEFAULTS: &[(&str, &str, &str)] = &[(
        "feng",
        "&object.text",
        "the package's own text, the original's where a file lacks a label",
    )];

    /// The stand-in walk: a language lookup's English default or a
    /// helper's English is found, a key is not, nor a default whose
    /// receiver asks no strings.
    #[test]
    fn the_stand_in_walk_reads_each_shape() {
        let text = r#"fn f() {
            let a = strings.get(KEY).unwrap_or("Retry");
            let b = strings.label("SMS_FROM_HEADER").unwrap_or("From: %s").replace("%s", x);
            let c = word(strings, KEY, "Stand in");
            let d = boot.active.as_deref().unwrap_or("none at all");
            let e = strings.resolve(KEY);
            let f = strings.get(KEY).map_or("Mapped default", |s| s);
            let g = strings.get(KEY).unwrap_or("");
        }"#;
        let found = english_stand_ins(&[("m".to_string(), text.to_string())]);
        let words: Vec<&str> = found.iter().map(|(_, _, l)| l.as_str()).collect();
        assert_eq!(words, ["Retry", "From: %s", "Stand in", "Mapped default"]);
    }

    /// The widened walk: English beside its key in a tuple (a hash, a
    /// constant, a hash call, a label's name), a `fn fallback`'s, and a
    /// lookup's default reached through a method of the receiver's type, a
    /// path's function, a constant and a `let`; not a call's arguments, a
    /// decimal's, a file's name, a thread's name beside the SDK's constant,
    /// a `let` out of scope or a closure's parameter.
    #[test]
    fn the_widened_walk_reads_tuples_and_names() {
        let module = r#"pub const WON: (u32, &str) = (0xDC08_9C64, "You Won");
            pub const UNIT: (u32, &str) = (FEET, "Feet");
            const ROWS: [(&str, &str, &str); 1] = [("ICON", "PAINT_LABEL", "Paint")];
            const HASHED: (u32, &str) = (hash("LABEL"), "Hashed words");
            const IDS: (u8, &str) = (3, "Decimal id");
            const FILES: (u32, &str) = (0xE5FE_9776, "Credits.fng");
            const THREADS: (&str, u32) = ("movie-read", MOVIE_PRIORITY);
            fn called() { stems(MOVIES_DIR, "Not a tuple"); }
            enum Choice { A }
            impl Choice {
                fn fallback(self) -> &'static str { "Fallback words" }
                fn name(self) -> &'static str { "Method words" }
            }
            pub fn free(label: &str) -> String { "Path words".to_string() }
            pub const ENGLISH: &str = "Constant words";
            fn other() -> &'static str { "Never a default" }
            fn g(strings: &Strings, choice: Choice, key: u32) {
                let a = strings.get(key).unwrap_or(choice.name());
                let fallback = m::free(label);
                let b = strings.label(key).unwrap_or(&fallback);
                let c = strings.get(key).unwrap_or(ENGLISH);
                let d = strings.label(row.label).unwrap_or(row.brand);
                let word = |key: u32, english: &str| strings.get(key).unwrap_or(english);
            }
            fn h() { let english = other(); }"#;
        let found = english_stand_ins(&[("m".to_string(), module.to_string())]);
        let mut words: Vec<&str> = found.iter().map(|(_, _, l)| l.as_str()).collect();
        words.sort();
        assert_eq!(
            words,
            [
                "Constant words",
                "Fallback words",
                "Feet",
                "Hashed words",
                "Method words",
                "Paint",
                "Path words",
                "You Won",
                "row.brand"
            ]
        );
        assert!(is_field("spec.label") && is_field("&row.brand"));
        assert!(!is_field("ENGLISH") && !is_field("fe_text::INSTALLED.1") && !is_field("x.0"));
        assert!(!file_name("Sec.") && file_name("Credits.fng") && !file_name("km/h"));
        assert!(is_key("0xF770") && is_key("crate::x::YES_LABEL") && is_key("\"IG_PREV\""));
        assert!(!is_key("3") && !is_key("\"Paint\"") && !is_key("name"));
    }

    /// The walk through calls: a sink's text that is a call (a method of
    /// the receiver's type, `self`'s in its body, a path's function) is
    /// followed into its body and the calls there; not a lookup's default,
    /// a key's stand-in in the body, nor a call that is only an argument.
    #[test]
    fn the_walk_follows_a_sink_s_call() {
        let text = r#"enum Page { A, B }
            impl Page {
                fn name(self) -> &'static str { match self { Page::A => "Own words", Page::B => "PAGE_LABEL" } }
                pub fn text(self, strings: &Strings) -> String { self.name().to_string() }
                fn title(self, strings: &Strings) -> String { word(strings, KEY, "Stand in") }
                fn count(self) -> usize { let _ = "Not drawn"; 3 }
            }
            pub fn heading() -> &'static str { "Path words" }
            fn f(page: Page, strings: &Strings) {
                let row = feng::ListRow { name: page.text(strings), value: format!("{}", page.count()), ..Default::default() };
                draw_text(font, 1, 2, white, 0.5, &page.title(strings).to_uppercase());
                draw_text(font, 1, 2, white, 0.5, m::heading());
                draw_text(font, 1, 2, white, 0.5, strings.get(KEY).unwrap_or(page.text(strings)));
                let row = feng::IconRow { icon: 1, label: if page.is(first("Not chosen")) { page.other().to_string() } else { third(strings) } };
                let row = feng::IconRow { icon: 1, label: { let kept = log("Not a branch"); kept } };
            }
            fn first(name: &str) -> &'static str { "Not drawn either" }
            fn third(strings: &Strings) -> &'static str { "A branch's words" }
            impl Page { fn other(self) -> &'static str { "Other words" } }"#;
        let found = drawn_through_calls(&[("m".to_string(), text.to_string())]);
        let words: Vec<&str> = found.iter().map(|(_, _, l)| l.as_str()).collect();
        assert_eq!(
            words,
            ["Own words", "Path words", "A branch's words", "Other words"]
        );
    }

    /// The walk reads each shape: a sink's literal, a stand-in, a name.
    /// The values a sink takes by name (widened 2026-12-11): a `let`'s and
    /// a `for`'s, through an `if`, a `match` and a tuple, a constant's,
    /// and a default whose receiver asks no strings; not a call's
    /// argument, a statement, a key nor a name.
    #[test]
    fn the_walk_follows_bound_values() {
        let text = r#"fn f() {
            let label = if yes { "Accept" } else { "Decline" };
            draw_text(font, 1, 2, white, 0.5, &label);
            let (name, tint) = match k { 0 => ("Stock", 1), _ => ("Unique", 2) };
            let row = feng::ListRow { name: name.to_string(), ..Default::default() };
            for line in ["Line one", "Line two"] {
                draw_text(font, 1, 2, white, 0.5, line);
            }
            let path = load("Not a value");
            draw_text(font, 1, 2, white, 0.5, &path);
            let block = { log("Not a tail"); "Tail" };
            draw_text(font, 1, 2, white, 0.5, block);
            let career_label = "Never drawn";
            let unused = "Never drawn either";
            draw_text(font, 1, 2, white, 0.5, strings.label("YES").unwrap_or_default());
            draw_text(font, 1, 2, white, 0.5, &binding.map_or("none", |b| b.name()));
            draw_text(font, 1, 2, white, 0.5, &strings.get(KEY).map_or("Stand in", |s| s));
            draw_text(font, 1, 2, white, 0.5, "PathsFreeRoam.bin");
            draw_text(font, 1, 2, white, 0.5, BOOT);
            draw_text(font, 1, 2, white, 0.5, WORDS);
        }
        const BOOT: &str = "240SX";
        const WORDS: &str = "Constant words";"#;
        let drawn = drawn_by_hand(&[("m".to_string(), text.to_string())]);
        let words: Vec<&str> = drawn
            .iter()
            .map(|(_, _, literal)| literal.as_str())
            .collect();
        assert_eq!(
            words,
            [
                "Accept",
                "Decline",
                "Stock",
                "Unique",
                "Line one",
                "Line two",
                "Tail",
                "none",
                "Constant words"
            ]
        );
        assert!(file_name("ux0:data/nfsu2/TRACKS/L4RA.BUN") && file_name("L4RA"));
        assert!(file_name("TRACKS/ROUTESL4RA") && !file_name("km/h") && !file_name("YES"));
    }

    #[test]
    fn the_walk_reads_each_sink() {
        let text = r#"fn f() {
            changes.object("TITLE").text = Some(format!("{} laps", n));
            row.text = Some(word(KEY, "Stand In").to_string());
            draw_text(font, 1, 2, white, 0.5, "Hand typed");
            draw_text(font, 1, 2, white, 0.5, strings.get(0x10).unwrap_or("Fallback"));
            let row = feng::ListRow { name: "Row name".into(), value: format!("{}", "RANKING_DATA_{n}") };
            let x = "Not drawn";
            changes.object("A").text = Some(label("LABEL_KEY", "Label stand in"));
            m.text = Some(word(key, match key { A => "Arm one", _ => "Arm two" }));
            m.text = Some(word(hash, if hash == MILES { "mi" } else { "km" }));
            // draw_text(font, 1, 2, white, 0.5, "In a comment");
            draw_text(font, 1, 2, white, 0.5, &slot.map_or(String::new(), |s| format!("slot {s}")));
            draw_text(font, 1, 2, white, 0.5, &slot.map_or("Default", |s| s.name()));
            let title = format!("{} wins", name);
            changes.object("TITLE").text = Some(title);
            let note: String = format!("Not drawn {}", n);
            let line = format_args!("Captured {y}");
            draw_text(font, 1, 2, white, 0.5, &format!("{line}!"));
            let total = format!("{} points", n);
            let both = format!("{total} {}", m);
            row.text = Some(both.clone());
        }"#;
        let drawn = drawn_by_hand(&[("m".to_string(), text.to_string())]);
        let words: Vec<&str> = drawn
            .iter()
            .map(|(_, _, literal)| literal.as_str())
            .collect();
        assert_eq!(
            words,
            [
                "{} laps",
                "Hand typed",
                "Row name",
                "slot {s}",
                "Default",
                "{} wins",
                "Captured {y}",
                "{} points"
            ]
        );
        assert!(has_words("{} laps") && !has_words("{}:{}") && !has_words("TRACK_NAME_{}"));
        assert!(!has_words("Car_Data_{n}") && has_words("Quit Game"));
    }
}
