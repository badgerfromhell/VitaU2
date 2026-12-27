//! The main menu's EA GAMES TRAX screen (Options' row, `0x4B6230` pushing
//! `EA_Trax_Jukebox.fng`; `EATraxScreen`, built by `0x553C70`, its handler
//! `0x56B1C0`, both read with `DecompAt`).
//!
//! - **The list** (`0x54B310`): the 27 rows in the options' order
//!   (`0x83ACB8`), four in view, slot `i` the package's number
//!   (`0xE454E9A5 + i`, `"0%d"` to the ninth and `"%d"` on), artist
//!   (`0x66646FC4 + i`, the song table's `+4`), title (`0x2890C8AF + i`,
//!   `+0`), album (`0x77BD189E + i`, `+8`) and flag (`0xF3EBDC4E + i`: Off,
//!   Menu, Racing or All, `0x9CCE9F86`, `0x5278C50B`, `0x5C1B351C`,
//!   `0x9CCE64C4`), with its arrows (`Left_arrow_%d` `0x7BCD6704 + i`,
//!   `Right_arrow_%d` `0x7C51B6D7 + i`). The current row runs `Highlight` on
//!   its texts, arrows and bar (`0xDE635F7C + i`), the rest `UnHighlight`.
//! - **The keys** (`0x56B1C0`): UP and DOWN the cursor, stopping at the
//!   ends (`0x550E60`); LEFT and RIGHT the row's flag round the four
//!   (`0x53DEB0`, the kernel `TraxOptions::cycle`); either trigger the
//!   order, Sequential or Random (`0x5241E0`, the top line `0xCA74A2FA`,
//!   `0x4CA36B89` and `0xA9C9C8F7`); PAD_BUTTON1 Grab on and off
//!   (`0x531630`, `0x5316B0`: `Grab`, a 1.2 s pulse, on the row's group
//!   `0x8065767B + i`, which cues its icon `0x07CD00B5 + i`), UP and DOWN
//!   while grabbing carrying the row (`0x550F10`, the kernel
//!   `TraxOptions::move_row`, the numbers by place); Accept the row's song
//!   auditioned (`0x480C10`); Back the options bound (`0x479220`) and
//!   Options again.
//! - **The flag's arrows** (`0x53DEB0`): LEFT runs `Blink` (400 ms, no
//!   chain) from its start on the current slot's left arrow (`+0x34`,
//!   `Left_arrow_%d`), RIGHT on its right (`+0x38`); the end state stays
//!   until the cursor's `Highlight` and `UnHighlight` replace it.
//! - **The sounds** (`0x458520`, [`sound`]): the screen's control is
//!   `GENERIC` (`0x551DE0` leaves `+0x30` 0). UP and DOWN their entries
//!   only when the cursor moves (`0x550E60`), but always while grabbing
//!   (`0x550F10` plays before the move, an end or not); LEFT and RIGHT
//!   `TOGGLE`'s (`0x53DEB0` reads `0x83804E` and `0x838069`, column 2
//!   whatever the screen's); the triggers `LTRIGGER` and `RTRIGGER` on
//!   `GENERIC` (`0x5241E0`: `0x8381AB`, `0x8381C6`); Grab on and off and
//!   the audition SELECT (`0x8380B8 + [+0x30]`, `0x50D150(8)`); Back BACK
//!   (`0x50D150(10)`).
//! - Every change binds the options at once (`0x479220` after each); the
//!   port keeps the rows in the settings file (`settings_store::TRAX`) and
//!   the order in Music Order.

use crate::fe_sounds::{Action, Control};
use crate::feng::{feng_hash, Changes};
use crate::music_map::SONG_TABLE;
use crate::music_playlist::TraxOptions;
use crate::pause_menu::{Key as Setting, Settings};

/// The options the settings keep: Music Order, and the rows the screen
/// left (`settings_store::TRAX`), the original's defaults without them.
pub fn options_of(settings: &Settings) -> TraxOptions {
    let mut options = TraxOptions {
        random: settings.get(Setting::MusicOrder) != 0.0,
        ..TraxOptions::default()
    };
    if let Some(rows) = settings.trax().and_then(TraxOptions::from_line) {
        options.rows = rows;
    }
    options
}

/// The options into the settings: the order, and the rows' line unless
/// they are the defaults.
pub fn keep(options: &TraxOptions, settings: &mut Settings) {
    settings.set(Setting::MusicOrder, if options.random { 1.0 } else { 0.0 });
    let line = options.to_line();
    let defaults = TraxOptions::default().to_line();
    settings.set_trax((line != defaults).then_some(line));
}

/// The screen's package (`FRONTEND/FrontB.lzc`).
pub const PACKAGE: &str = "EA_Trax_Jukebox.fng";
/// Rows in view (`0x553C70`'s `+0x124`).
pub const SLOTS: usize = 4;

/// Each slot's objects: slot `i` is the first's hash plus `i`.
pub const NUMBER: u32 = 0xE454_E9A5;
pub const ARTIST: u32 = 0x6664_6FC4;
pub const TITLE: u32 = 0x2890_C8AF;
pub const ALBUM: u32 = 0x77BD_189E;
pub const FLAG: u32 = 0xF3EB_DC4E;
pub const LEFT_ARROW: u32 = 0x7BCD_6704;
pub const RIGHT_ARROW: u32 = 0x7C51_B6D7;
/// The row's group, which `Grab` pulses.
pub const ROW: u32 = 0x8065_767B;
/// The row's bar, which `Highlight` lights.
pub const BAR: u32 = 0xDE63_5F7C;
/// The order's line.
pub const ORDER: u32 = 0xCA74_A2FA;
/// The arrows at the ends of the order's line, and of the list's bar.
pub const ORDER_ARROWS: [u32; 2] = [0xCF6F_0439, 0xABA9_3D3F];
pub const SCROLL_ARROWS: [u32; 2] = [0x4449_69FD, 0x4449_69FE];

/// The flags' words, Off, Menu, Racing, All: fetched by `0x54B310` with
/// the default string where a file lacks one (`0x4FF9D0` at `0x54BAFB`,
/// `0x54BB09`) and copied into the row.
pub const FLAG_LABELS: [u32; 4] = [0x9CCE_9F86, 0x5278_C50B, 0x5C1B_351C, 0x9CCE_64C4];
/// The order's words, labels: `0x553C70` sets the line's label hash
/// (`+0x60` at `0x554103`, `0x50C900` inlined), a file lacking it leaving
/// the package's own.
/// Every file holds the six.
pub const SEQUENTIAL: u32 = 0x4CA3_6B89;
pub const RANDOM: u32 = 0xA9C9_C8F7;

/// The package's scripts.
pub const HIGHLIGHT: &str = "Highlight";
pub const UNHIGHLIGHT: &str = "UnHighlight";
pub const GRAB: &str = "Grab";
/// The flag's arrow on LEFT or RIGHT (`0x53DEB0`), 400 ms.
pub const BLINK: &str = "Blink";
/// `Grab`'s pulse, looping.
pub const GRAB_MS: f32 = 1_200.0;

/// The keys as the screen takes them (`0x56B1C0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    /// PAD_LTRIGGER and PAD_RTRIGGER (`0x5073EF13`, `0xD9FEEC59`): the
    /// order, either way; only their sounds differ.
    LTrigger,
    RTrigger,
    /// PAD_BUTTON1.
    Grab,
    /// Accept: the audition.
    Preview,
    Back,
}

/// What a key did, for the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    /// The cursor moved.
    Moved,
    /// The options changed: bound and kept at once.
    Changed,
    /// The song to audition.
    Preview(usize),
    /// Back to Options.
    Done,
}

/// The screen's state.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub options: TraxOptions,
    /// The current row, in the options' order.
    pub cursor: usize,
    /// The row in the first slot.
    pub first: usize,
    pub grabbing: bool,
    /// When Grab went on, for its pulse.
    pub grab_ms: f32,
    /// The current slot's arrow blinking: the right one or the left, and
    /// when (`0x53DEB0`).
    pub blink: Option<(bool, f32)>,
}

impl Page {
    pub fn new(options: TraxOptions) -> Page {
        Page {
            options,
            cursor: 0,
            first: 0,
            grabbing: false,
            grab_ms: 0.0,
            blink: None,
        }
    }

    /// One key at `ms`.
    pub fn input(&mut self, key: Key, ms: f32) -> Outcome {
        let rows = self.options.rows.len();
        match key {
            Key::Up | Key::Down => {
                let down = key == Key::Down;
                if self.grabbing {
                    if !self.options.move_row(self.cursor, down) {
                        return Outcome::Nothing;
                    }
                    self.step(down);
                    return Outcome::Changed;
                }
                if (down && self.cursor + 1 >= rows) || (!down && self.cursor == 0) {
                    return Outcome::Nothing;
                }
                self.step(down);
                Outcome::Moved
            }
            Key::Left | Key::Right => match self.options.cycle(self.cursor, key == Key::Right) {
                Some(_) => {
                    self.blink = Some((key == Key::Right, ms));
                    Outcome::Changed
                }
                None => Outcome::Nothing,
            },
            Key::LTrigger | Key::RTrigger => {
                self.options.random = !self.options.random;
                Outcome::Changed
            }
            Key::Grab => {
                self.grabbing = !self.grabbing;
                self.grab_ms = ms;
                if self.grabbing {
                    Outcome::Nothing
                } else {
                    Outcome::Changed
                }
            }
            Key::Preview => match self.options.rows.get(self.cursor) {
                Some(row) => Outcome::Preview(usize::from(row.song)),
                None => Outcome::Nothing,
            },
            Key::Back => {
                self.grabbing = false;
                Outcome::Done
            }
        }
    }

    /// The front touch's targets on the screen as [`Page::changes`] drew it
    /// (item 197), the PC's mouse (`0x565D90`): a press on a row auditions
    /// its song, the pointer having made it current; one on the current
    /// row's arrows steps its flag; one beside the order's line
    /// (`+0x10C`, `+0x110`: [`ORDER_ARROWS`]) turns the order. While a row
    /// is grabbed the pointer carries it, so a tap walks it to the row
    /// tapped. Another row's arrows only make it current (ours: the PC's
    /// pointer has by then), and the bar's arrows step the cursor.
    pub fn touch_rows(
        &self,
        package: &crate::feng::Package,
        quads: &[crate::feng::Quad],
    ) -> crate::fe_touch::Rows {
        use crate::fe_touch::{hash_targets, hashes_rect, Axis, Rows, Tap};
        use crate::pad_bindings::MenuAction;
        let key = |action: MenuAction| Tap::Key(action.button());
        let mut targets = hash_targets(
            package,
            quads,
            &[
                (&[ORDER_ARROWS[0]], key(MenuAction::Previous)),
                (&[ORDER_ARROWS[1]], key(MenuAction::Next)),
                (&[SCROLL_ARROWS[0]], key(MenuAction::Up)),
                (&[SCROLL_ARROWS[1]], key(MenuAction::Down)),
            ],
        );
        let shown = (0..SLOTS as u32)
            .map(|slot| (slot, self.first + slot as usize))
            .filter(|&(_, index)| index < self.options.rows.len());
        for (slot, index) in shown.clone() {
            let arrow = |step| {
                if index == self.cursor {
                    step
                } else {
                    Tap::Row {
                        index,
                        accept: false,
                    }
                }
            };
            targets.extend(hash_targets(
                package,
                quads,
                &[
                    (&[LEFT_ARROW + slot], arrow(Tap::Left)),
                    (&[RIGHT_ARROW + slot], arrow(Tap::Right)),
                ],
            ));
        }
        for (slot, index) in shown {
            if let Some(rect) = hashes_rect(package, quads, &[BAR + slot]) {
                let accept = !self.grabbing;
                targets.push((rect, Tap::Row { index, accept }));
            }
        }
        Rows {
            targets,
            selected: self.cursor,
            axis: Axis::Down,
        }
    }

    /// The cursor a row on, the view following it.
    fn step(&mut self, down: bool) {
        self.blink = None;
        if down {
            self.cursor += 1;
        } else {
            self.cursor -= 1;
        }
        if self.cursor < self.first {
            self.first = self.cursor;
        } else if self.cursor >= self.first + SLOTS {
            self.first = self.cursor + 1 - SLOTS;
        }
    }

    /// The package's changes at `ms`: the slots' texts and scripts, the
    /// order's line. `label` reads the language's string by hash.
    pub fn changes(&self, label: &dyn Fn(u32) -> Option<String>, ms: f32) -> Changes {
        let mut changes = Changes::default();
        // `0x4FF9D0`, the default string where the file lacks the hash.
        let resolve = |hash: u32| {
            label(hash)
                .or_else(|| label(crate::language::DEFAULT_STRING))
                .unwrap_or_default()
        };
        let (highlight, unhighlight) = (feng_hash(HIGHLIGHT), feng_hash(UNHIGHLIGHT));
        // Past each script's end: its end state.
        const END: f32 = 100_000.0;
        for slot in 0..SLOTS {
            let index = self.first + slot;
            let offset = slot as u32;
            let shown = self
                .options
                .rows
                .get(index)
                .and_then(|row| Some((row, SONG_TABLE.get(usize::from(row.song))?)));
            let Some((row, song)) = shown else {
                for base in [
                    NUMBER,
                    ARTIST,
                    TITLE,
                    ALBUM,
                    FLAG,
                    LEFT_ARROW,
                    RIGHT_ARROW,
                    BAR,
                ] {
                    changes.by_hash.entry(base + offset).or_default().hidden = Some(true);
                }
                continue;
            };
            let texts = [
                (NUMBER, number(index)),
                (ARTIST, song.artist.to_string()),
                (TITLE, song.title.to_string()),
                (ALBUM, song.album.to_string()),
                (FLAG, resolve(FLAG_LABELS[usize::from(row.flag.min(3))])),
            ];
            let current = index == self.cursor;
            let script = if current { highlight } else { unhighlight };
            for (base, text) in texts {
                let change = changes.by_hash.entry(base + offset).or_default();
                change.text = Some(text);
                change.script = Some((script, END));
            }
            for base in [LEFT_ARROW, RIGHT_ARROW, BAR] {
                changes.by_hash.entry(base + offset).or_default().script = Some((script, END));
            }
            if let Some((right, at)) = self.blink.filter(|_| current) {
                let arrow = if right { RIGHT_ARROW } else { LEFT_ARROW };
                changes.by_hash.entry(arrow + offset).or_default().script =
                    Some((feng_hash(BLINK), (ms - at).max(0.0)));
            }
            if current && self.grabbing {
                let pulse = (ms - self.grab_ms).max(0.0) % GRAB_MS;
                for base in [ROW, GRAB_ICON] {
                    changes.by_hash.entry(base + offset).or_default().script =
                        Some((feng_hash(GRAB), pulse));
                }
            }
        }
        changes.by_hash.entry(ORDER).or_default().text = label(if self.options.random {
            RANDOM
        } else {
            SEQUENTIAL
        });
        changes
    }
}

/// The sample a key plays (`0x458520`, the module's list): `grabbing` as
/// the key found it, `outcome` what it did.
pub fn sound(key: Key, grabbing: bool, outcome: Outcome) -> Option<(Action, Control)> {
    let moved = outcome != Outcome::Nothing;
    Some(match key {
        Key::Up if grabbing || moved => (Action::Up, Control::Generic),
        Key::Down if grabbing || moved => (Action::Down, Control::Generic),
        Key::Up | Key::Down => return None,
        Key::Left => (Action::Left, Control::Toggle),
        Key::Right => (Action::Right, Control::Toggle),
        Key::LTrigger => (Action::LTrigger, Control::Generic),
        Key::RTrigger => (Action::RTrigger, Control::Generic),
        Key::Grab | Key::Preview => (Action::Select, Control::Generic),
        Key::Back => (Action::Back, Control::Generic),
    })
}

/// The row's grab icon, cued by the group's `Grab` (`0x07CD00B5 + i`).
pub const GRAB_ICON: u32 = 0x07CD_00B5;

/// A row's number as `0x54B310` prints it: `"0%d"` to the ninth.
pub fn number(index: usize) -> String {
    if index < 9 {
        format!("0{}", index + 1)
    } else {
        format!("{}", index + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music_playlist::{FLAG_ALL, FLAG_MENU};

    fn page() -> Page {
        Page::new(TraxOptions::default())
    }

    #[test]
    fn the_numbers_are_the_originals() {
        assert_eq!(number(0), "01");
        assert_eq!(number(8), "09");
        assert_eq!(number(9), "10");
        assert_eq!(number(26), "27");
    }

    /// UP and DOWN stop at the ends; the view keeps the cursor in its four.
    #[test]
    fn the_cursor_stops_at_the_ends_and_the_view_follows() {
        let mut page = page();
        assert_eq!(page.input(Key::Up, 0.0), Outcome::Nothing);
        for _ in 0..5 {
            assert_eq!(page.input(Key::Down, 0.0), Outcome::Moved);
        }
        assert_eq!((page.cursor, page.first), (5, 2));
        for _ in 0..30 {
            page.input(Key::Down, 0.0);
        }
        assert_eq!((page.cursor, page.first), (26, 23));
        assert_eq!(page.input(Key::Down, 0.0), Outcome::Nothing);
        for _ in 0..4 {
            page.input(Key::Up, 0.0);
        }
        assert_eq!((page.cursor, page.first), (22, 22));
    }

    /// LEFT and RIGHT step the row's flag round the four; a trigger the
    /// order; each a change.
    #[test]
    fn the_flags_and_the_order_change() {
        let mut page = page();
        let first = page.options.rows[0].flag;
        assert_eq!(page.input(Key::Right, 0.0), Outcome::Changed);
        assert_eq!(page.options.rows[0].flag, (first + 1) % 4);
        page.input(Key::Left, 0.0);
        page.input(Key::Left, 0.0);
        assert_eq!(page.options.rows[0].flag, (first + 3) % 4);
        let random = page.options.random;
        assert_eq!(page.input(Key::RTrigger, 0.0), Outcome::Changed);
        assert_eq!(page.options.random, !random);
        assert_eq!(page.input(Key::LTrigger, 0.0), Outcome::Changed);
        assert_eq!(page.options.random, random);
    }

    /// Each key's sample as `0x56B1C0` plays it: a move only when the
    /// cursor moves, but every carry while grabbing; the flag's on
    /// `TOGGLE`; the ids the original's table holds.
    #[test]
    fn each_key_plays_the_originals_sample() {
        let id = |key, grabbing, outcome| {
            let (action, control) = sound(key, grabbing, outcome)?;
            crate::fe_sounds::sample(action, control).map(|(_, _, id)| id)
        };
        assert_eq!(id(Key::Up, false, Outcome::Moved), Some(0));
        assert_eq!(id(Key::Down, false, Outcome::Moved), Some(1));
        assert_eq!(id(Key::Up, false, Outcome::Nothing), None);
        assert_eq!(id(Key::Down, true, Outcome::Nothing), Some(1));
        assert_eq!(id(Key::Left, false, Outcome::Changed), Some(2));
        assert_eq!(id(Key::Right, false, Outcome::Changed), Some(3));
        assert_eq!(id(Key::LTrigger, false, Outcome::Changed), Some(2));
        assert_eq!(id(Key::RTrigger, false, Outcome::Changed), Some(3));
        assert_eq!(id(Key::Grab, false, Outcome::Nothing), Some(4));
        assert_eq!(id(Key::Grab, true, Outcome::Changed), Some(4));
        assert_eq!(id(Key::Preview, false, Outcome::Preview(3)), Some(4));
        assert_eq!(id(Key::Back, false, Outcome::Done), Some(5));
    }

    /// LEFT blinks the current slot's left arrow from its start, RIGHT its
    /// right; a cursor move puts both back to the highlight.
    #[test]
    fn a_flag_change_blinks_its_arrow() {
        let mut page = page();
        page.input(Key::Down, 0.0);
        page.input(Key::Left, 1_000.0);
        let label = |_| None;
        let script = |changes: &Changes, hash: u32| changes.by_hash[&hash].script.unwrap();
        let changes = page.changes(&label, 1_150.0);
        assert_eq!(script(&changes, LEFT_ARROW + 1), (feng_hash(BLINK), 150.0));
        assert_eq!(script(&changes, RIGHT_ARROW + 1).0, feng_hash(HIGHLIGHT));
        page.input(Key::Right, 2_000.0);
        let changes = page.changes(&label, 2_000.0);
        assert_eq!(script(&changes, RIGHT_ARROW + 1), (feng_hash(BLINK), 0.0));
        assert_eq!(script(&changes, LEFT_ARROW + 1).0, feng_hash(HIGHLIGHT));
        page.input(Key::Up, 2_100.0);
        let changes = page.changes(&label, 2_100.0);
        assert_eq!(script(&changes, RIGHT_ARROW + 1).0, feng_hash(UNHIGHLIGHT));
        assert_eq!(script(&changes, LEFT_ARROW).0, feng_hash(HIGHLIGHT));
    }

    /// Grab on, DOWN carries the row with the cursor; Grab off is the
    /// change kept; Accept auditions the row's song.
    #[test]
    fn a_grabbed_row_moves_with_the_cursor() {
        let mut page = page();
        let song = page.options.rows[0].song;
        assert_eq!(page.input(Key::Grab, 100.0), Outcome::Nothing);
        assert!(page.grabbing);
        assert_eq!(page.input(Key::Down, 200.0), Outcome::Changed);
        assert_eq!(page.input(Key::Down, 300.0), Outcome::Changed);
        assert_eq!(page.options.rows[2].song, song);
        assert_eq!(page.cursor, 2);
        assert_eq!(
            page.input(Key::Preview, 0.0),
            Outcome::Preview(usize::from(song))
        );
        assert_eq!(page.input(Key::Grab, 400.0), Outcome::Changed);
        assert!(!page.grabbing);
        assert_eq!(page.input(Key::Back, 0.0), Outcome::Done);
    }

    /// The slots' texts from the song table in the options' order, the
    /// current row highlighted and the rest not, the grabbed row pulsing.
    #[test]
    fn the_slots_show_the_rows() {
        let mut page = page();
        page.options.rows[1].flag = FLAG_ALL;
        page.options.rows[0].flag = FLAG_MENU;
        page.input(Key::Down, 0.0);
        page.input(Key::Grab, 0.0);
        let words = [
            (FLAG_LABELS[1], "Menu"),
            (FLAG_LABELS[3], "ALL"),
            (RANDOM, "Random"),
            (SEQUENTIAL, "Sequential"),
        ];
        let changes = page.changes(
            &|hash| {
                words
                    .iter()
                    .find(|(key, _)| *key == hash)
                    .map(|(_, text)| text.to_string())
            },
            500.0,
        );
        let text = |hash: u32| changes.by_hash[&hash].text.clone().unwrap();
        let song = &SONG_TABLE[usize::from(page.options.rows[1].song)];
        assert_eq!(text(NUMBER + 1), "02");
        assert_eq!(text(TITLE + 1), song.title);
        assert_eq!(text(ARTIST + 1), song.artist);
        assert_eq!(text(ALBUM + 1), song.album);
        assert_eq!(text(FLAG + 1), "ALL");
        assert_eq!(text(FLAG), "Menu");
        let script = |hash: u32| changes.by_hash[&hash].script.unwrap().0;
        assert_eq!(script(TITLE + 1), feng_hash(HIGHLIGHT));
        assert_eq!(script(BAR + 1), feng_hash(HIGHLIGHT));
        assert_eq!(script(TITLE), feng_hash(UNHIGHLIGHT));
        assert_eq!(
            changes.by_hash[&(ROW + 1)].script,
            Some((feng_hash(GRAB), 500.0))
        );
        assert!(!changes.by_hash.contains_key(&ROW));
        assert_eq!(
            text(ORDER),
            if page.options.random {
                "Random"
            } else {
                "Sequential"
            }
        );
    }

    /// The options through the settings and back; the defaults keep no
    /// line.
    #[test]
    fn the_options_are_kept_in_the_settings() {
        let mut settings = Settings::new();
        assert_eq!(options_of(&settings), TraxOptions::default());
        let mut options = TraxOptions::default();
        keep(&options, &mut settings);
        assert_eq!(settings.trax(), None);
        options.cycle(3, true);
        options.move_row(3, false);
        options.random = !options.random;
        keep(&options, &mut settings);
        assert!(settings.trax().is_some());
        assert_eq!(options_of(&settings), options);
    }

    /// Every object the screen writes is the package's.
    #[test]
    fn the_objects_are_the_packages() {
        let Some(package) = crate::feng::rest_check::package("FRONTEND/FrontB.lzc", PACKAGE) else {
            return;
        };
        let has = |hash: u32| package.objects.iter().any(|object| object.hash == hash);
        for slot in 0..SLOTS as u32 {
            for base in [
                NUMBER,
                ARTIST,
                TITLE,
                ALBUM,
                FLAG,
                LEFT_ARROW,
                RIGHT_ARROW,
                ROW,
                BAR,
                GRAB_ICON,
            ] {
                assert!(has(base + slot), "{:08X}", base + slot);
            }
            // Each arrow's Blink, 400 ms and no chain (`0x53DEB0`).
            for base in [LEFT_ARROW, RIGHT_ARROW] {
                let blink = package
                    .objects
                    .iter()
                    .filter(|object| object.hash == base + slot)
                    .flat_map(|object| &object.scripts)
                    .find(|script| script.id == feng_hash(BLINK))
                    .map(|script| (script.length, script.chain));
                assert_eq!(blink, Some((400, None)), "{:08X}", base + slot);
            }
        }
        assert!(has(ORDER));
    }
}
