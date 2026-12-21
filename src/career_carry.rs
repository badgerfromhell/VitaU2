//! The career carried through the runtime's own starts (ours), and the
//! original's save points.
//!
//! The original's career, garage and tuning are one run of the game: the
//! profile lives in memory (`0x83A9D0`) and only a save point writes it to
//! the card. The runtime's races, test tracks, dyno and front end are each a
//! start of its own (`boot_request`), so the career as the run holds it
//! rides from one start to the next in [`FILE`], beside the save and never
//! the save: written at a relaunch, read at the next start before the save
//! file, dropped at the game's own start (no `boot_request`), when another
//! profile is loaded, and when the save itself is written (the card then
//! holds what the run holds). The shop's kept state (`shop_saves`,
//! `0x52A460`) rides with it, so a change made before a test run is still
//! compared at the garage's back-out.
//!
//! **The save points** ([`SAVE_POINTS`]): the original writes its profile
//! only through `0x4A3100` (`MC_Main.fng`), 25 calls in `.text`. The
//! career's are the post-race menu's (`0x4F39A0`, `0x441`), a shop's door
//! (`0x552C80`, `0x41`), the crib's Return to Explore (`0x4AF360`, `0x151`)
//! and its Save row (`0x4AF740`, `0xC41`), the car lot's after a purchase
//! (`0x4ED8A0`, `0x4ED9E0`, `0x141`) and tuning's Save question
//! (`0x5647E0`, `0x151` and `0x51`); My Cars' are the front end's garage
//! (`0x55BDF0`, `0x2042`), its test track (`0x55E520`, `0x1141`) and
//! Customize's way back to the main menu (`0x4B22C0`, `0x42`). The rest are
//! the options' leave (`0x4B6010`), online's, the photographs' and the front
//! end's memory card screens. Nothing else saves: not a race's start, a
//! pause, Quit, the crib's Back to Main Menu (`0x4AF3A0` on `0x30ED2368`), a
//! pickup, a message or a shoot. Every save point writes the whole profile
//! (`0x52A280`), so My Cars' write the career carried too. The port's own
//! writes beside them: the pause menu's Save Game Now (ours, the Author's
//! ask) and the Developer's new career.
//!
//! **A new career no save holds** ([`Carry::new`]): Career's Start New
//! Career with a profile named (`0x4A3100(0x21961)`, `MC_Main` state 1)
//! takes the profile's snapshot (`0x52A460(1)` at `0x4F38D9`) and resets the
//! career (`0x532830(1)` at `0x4F38F1`); the name typed is held at the
//! entry's Accept (`0x502F40`, `0xDA5B8712`); the save's question answered
//! No posts `0x8867412D`, which with the call's `0x1000` and a name held
//! (`0x4FD5FA`) posts `0x461A18EE`: the snapshot dropped (`0x5032C0` at
//! `0x4FD5CA`), into the career, nothing written. The profile on the card is
//! no longer the one in memory, so the port lets go of the active profile and
//! carries the new career at the unnamed career's path, marked new; the next
//! save writes it as the held name's new profile, its folder made from the
//! carry (a new save, `0x4D9AB0`), and the unnamed career's own save on the
//! card is never read for it, written, renamed or adopted. Profile Manager >
//! Create (`0x861`) has no `0x1000`: its No restores the snapshot
//! (`0x5347C0` at `0x4FD628`, `0x5344D0`), nothing kept.

/// The file, in the save folder (ours).
pub const FILE: &str = "career-carried.txt";

const HEADER: &str = "# The career carried through the runtime's own starts, not saved (ours)";
const SAVE_MARK: &str = "[save]";
const KEPT_MARK: &str = "[kept]";
/// The head's line marking a new career no save holds yet.
const NEW_LINE: &str = "new=1";

/// What a relaunch carries: the save it stands for (its path), the career
/// as the save would write it, and the state a shop kept at its open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Carry {
    pub path: String,
    pub save: String,
    pub kept: Option<String>,
    /// A new career no save holds yet, carried at the unnamed career's path
    /// with no profile active (Career's new career kept unsaved,
    /// `0x461A18EE`): a save makes it the held name's profile, never the
    /// unnamed career's file.
    pub new: bool,
}

impl Carry {
    /// A new career no save holds, carried at `path` (the unnamed career's).
    pub fn new_career(path: String, save: String) -> Carry {
        Carry {
            path,
            save,
            kept: None,
            new: true,
        }
    }

    /// Whether it is a new career no save holds, carried at `path`.
    pub fn new_at(&self, path: &str) -> bool {
        self.new && self.of(path)
    }

    /// The file's text.
    pub fn format(&self) -> String {
        let new = if self.new {
            format!("{NEW_LINE}\n")
        } else {
            String::new()
        };
        let mut text = format!(
            "{HEADER}\npath={}\n{new}{SAVE_MARK}\n{}",
            self.path, self.save
        );
        if !text.ends_with('\n') {
            text.push('\n');
        }
        if let Some(kept) = &self.kept {
            text.push_str(KEPT_MARK);
            text.push('\n');
            text.push_str(kept);
        }
        text
    }

    /// The file read back; none without its path and save.
    pub fn parse(text: &str) -> Option<Carry> {
        let (head, rest) = split_at_mark(text, SAVE_MARK)?;
        let path = head
            .lines()
            .find_map(|line| line.trim().strip_prefix("path="))?
            .trim()
            .to_string();
        if path.is_empty() {
            return None;
        }
        let (save, kept) = match split_at_mark(rest, KEPT_MARK) {
            Some((save, kept)) => (save, Some(kept.to_string())),
            None => (rest, None),
        };
        Some(Carry {
            path,
            save: save.to_string(),
            kept,
            new: head.lines().any(|line| line.trim() == NEW_LINE),
        })
    }

    /// Whether it stands for the save at `path`.
    pub fn of(&self, path: &str) -> bool {
        self.path == path
    }
}

/// `text` split around its line `mark`: what is before and what is after.
fn split_at_mark<'a>(text: &'a str, mark: &str) -> Option<(&'a str, &'a str)> {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if line.trim_end_matches(['\r', '\n']) == mark {
            return Some((&text[..at], &text[at + line.len()..]));
        }
        at += line.len();
    }
    None
}

/// Whether a start drops the carry: the game's own (no request), as
/// quitting the original drops what it never saved.
pub fn dropped_at_start(request: bool) -> bool {
    !request
}

/// What a call of `0x4A3100` saves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saves {
    /// The career's progress: a save point of the port's.
    Career,
    /// My Cars, the front end's garage (`my_cars`, `shop_saves`).
    MyCars,
    /// The options (the port's are `settings_store`'s own file).
    Options,
    /// Online, the photographs, the front end's memory card screens: not
    /// the career's flow.
    Other,
}

/// A call of `0x4A3100`: where, its flags (`+0x836514`: the low nibble the
/// screen, `0x40` and `0x50` a save), what it saves and whose it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavePoint {
    pub call: u32,
    pub flags: u32,
    pub saves: Saves,
    pub what: &'static str,
}

const fn point(call: u32, flags: u32, saves: Saves, what: &'static str) -> SavePoint {
    SavePoint {
        call,
        flags,
        saves,
        what,
    }
}

/// Every call of `0x4A3100` in `.text`, in address order.
pub const SAVE_POINTS: [SavePoint; 25] = [
    point(
        0x4AF0AD,
        0x21961,
        Saves::Other,
        "a front end row (0x4AF090)",
    ),
    point(0x4AF103, 0xC11, Saves::Other, "a front end row (0x4AF0E0)"),
    point(
        0x4AF383,
        0x151,
        Saves::Career,
        "the crib's Return to Explore on a change (0x4AF360)",
    ),
    point(
        0x4AF76D,
        0xC41,
        Saves::Career,
        "the crib's Save row (0x4AF740)",
    ),
    point(
        0x4B22DD,
        0x42,
        Saves::MyCars,
        "Customize back to the main menu, latched (0x4B22C0)",
    ),
    point(0x4B5A5D, 0xCB1, Saves::Other, "a photograph (0x4B59D0)"),
    point(
        0x4B6049,
        0x2042,
        Saves::Options,
        "the options left changed (0x4B6010)",
    ),
    point(
        0x4C5235,
        0x121,
        Saves::Other,
        "the memory card screens (0x4C50C0)",
    ),
    point(
        0x4C5261,
        0x121,
        Saves::Other,
        "the memory card screens (0x4C50C0)",
    ),
    point(
        0x4C580D,
        0x4A51,
        Saves::Other,
        "the memory card screens (0x4C57C0)",
    ),
    point(
        0x4C5843,
        0xC11,
        Saves::Other,
        "the memory card screens (0x4C57C0)",
    ),
    point(
        0x4C586D,
        0x831,
        Saves::Other,
        "the memory card screens (0x4C57C0)",
    ),
    point(
        0x4C589D,
        0x861,
        Saves::Other,
        "the memory card screens (0x4C57C0)",
    ),
    point(
        0x4ED965,
        0x141,
        Saves::Career,
        "the car lot's purchase (0x4ED8A0)",
    ),
    point(
        0x4EDD97,
        0x141,
        Saves::Career,
        "the car lot's purchase (0x4ED9E0)",
    ),
    point(0x4F059D, 0x12141, Saves::Other, "online (0x4F0370)"),
    point(
        0x4F3AD4,
        0x441,
        Saves::Career,
        "the post-race menu's Explore and Quit after a race (0x4F39A0)",
    ),
    point(
        0x4FCBA0,
        0x971,
        Saves::Other,
        "online's car screen (0x4FC1F0)",
    ),
    point(0x523F49, 0xCB1, Saves::Other, "a photograph (0x523EF0)"),
    point(
        0x552CA3,
        0x41,
        Saves::Career,
        "a shop's door on a change (0x552C80)",
    ),
    point(
        0x55BF2C,
        0x2042,
        Saves::MyCars,
        "Quick Race's garage left changed (0x55BDF0)",
    ),
    point(
        0x55E520 + 0xA0,
        0x1141,
        Saves::MyCars,
        "the front end's garage to the test track (0x55E520)",
    ),
    point(
        0x5648DB,
        0x151,
        Saves::Career,
        "tuning's Save question (0x5647E0)",
    ),
    point(
        0x5649D1,
        0x51,
        Saves::Career,
        "tuning's Save question (0x5647E0)",
    ),
    point(0x565C16, 0xCC1, Saves::Other, "a photograph (0x565AB0)"),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The carry reads back as written, with or without a kept state, the
    /// save's text whole; a file without its path or save is none.
    #[test]
    fn the_carry_reads_back() {
        let save = crate::savegame::write(&crate::savegame::SaveGame {
            bank: Some(12_345),
            won: vec![0x1234_5678],
            ..Default::default()
        });
        assert!(
            save.lines().all(|line| !line.starts_with('[')),
            "no line of the save is a mark"
        );
        let carry = Carry {
            path: concat!(env!("NFSU2_DATA_ROOT"), "/save/profiles/A/career.txt").to_string(),
            save: save.clone(),
            kept: None,
            new: false,
        };
        let read = Carry::parse(&carry.format()).unwrap();
        assert_eq!(read, carry);
        assert!(read.of(&carry.path));
        assert!(!read.of(concat!(env!("NFSU2_DATA_ROOT"), "/save/career.txt")));
        assert_eq!(crate::savegame::parse(&read.save).0.bank, Some(12_345));
        let kept = Carry {
            kept: Some(save.clone()),
            ..carry.clone()
        };
        assert_eq!(Carry::parse(&kept.format()).unwrap(), kept);
        // A save without its last newline keeps its text.
        let short = Carry {
            save: "version=2\nbank=5".to_string(),
            ..carry.clone()
        };
        assert_eq!(
            Carry::parse(&short.format()).unwrap().save,
            "version=2\nbank=5\n"
        );
        assert!(Carry::parse("path=x\nbank=5\n").is_none());
        assert!(Carry::parse("[save]\nbank=5\n").is_none());
        assert!(Carry::parse("path=\n[save]\nbank=5\n").is_none());
        assert!(dropped_at_start(false));
        assert!(!dropped_at_start(true));
    }

    /// A new career no save holds (Career's Start New Career, the save's
    /// question answered No): carried at the unnamed career's path, marked
    /// new, and only there; a file of before the mark reads as not new. A
    /// save line `new=1` after the mark is the save's, not the carry's.
    #[test]
    fn a_new_career_is_carried_apart_from_the_unnamed_one() {
        const ROOT: &str = concat!(env!("NFSU2_DATA_ROOT"), "/save/career.txt");
        const NAMED: &str = concat!(env!("NFSU2_DATA_ROOT"), "/save/profiles/Ace/career.txt");
        let carry = Carry::new_career(ROOT.to_string(), "version=2\nname=Ace\n".to_string());
        let text = carry.format();
        assert!(text.contains("\nnew=1\n[save]\n"));
        let read = Carry::parse(&text).unwrap();
        assert_eq!(read, carry);
        assert!(read.new_at(ROOT) && read.of(ROOT));
        assert!(!read.new_at(NAMED));
        let old = Carry {
            new: false,
            ..carry.clone()
        };
        assert!(!Carry::parse(&old.format()).unwrap().new_at(ROOT));
        let in_save = Carry {
            save: "version=2\nnew=1\n".to_string(),
            ..old.clone()
        };
        assert!(!Carry::parse(&in_save.format()).unwrap().new);
        let kept = Carry {
            kept: Some("version=2\n".to_string()),
            ..carry
        };
        assert_eq!(Carry::parse(&kept.format()).unwrap(), kept);
    }
}
