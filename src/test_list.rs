//! The test list on the device (ours, 2026-11-30; tests to open since
//! 2026-12-14): a build's "What to test" in Developer > Test List, one row
//! a test by its short title. X opens a test's own page (Developer > Test
//! List > the title): its steps in plain words as rows to scroll, its
//! Status (Not tested, Done, Problem) and a Comment typed on the system
//! keyboard. Both are kept on the card across starts and logged, so a
//! run's results read back from its log; a SQUARE mark names the test last
//! opened or selected.
//!
//! The Author, 2026-12-14: "i want it to be items i can enter and read more
//! text about in a way i can understand and write a comment inside the
//! thing". Until then a test was a numbered line of the version history's
//! wording and its `-` lines were rows of their own, stepped in place.
//!
//! The list is the build's own (`test_list.txt` beside `Cargo.toml`) unless
//! the card carries one at [`CARD_LIST`]. A numbered line (`5. Title`)
//! starts a test; the lines under it are its text: a `-` line a step of its
//! own, a blank line the end of a paragraph, any other line the paragraph
//! going on. `#` lines are skipped. A test's status and comment are kept by
//! its title, so a list whose text changes keeps them.

/// A list on the card, read in place of the build's.
pub const CARD_LIST: &str = concat!(env!("NFSU2_DATA_ROOT"), "/test_list.txt");
/// The statuses and comments, one test a line: its key in hex, a tab, its
/// status word, a tab, its comment (none before 2026-12-14). Read and
/// written as a save is ([`TestList::open`], [`TestList::save`]).
pub const CARD_STATE: &str = concat!(env!("NFSU2_DATA_ROOT"), "/test_list_state.txt");
/// The build's own list; a public build has none (no Developer pages).
#[cfg(not(feature = "public"))]
pub const BUILT_IN: &str = include_str!("../test_list.txt");
#[cfg(feature = "public")]
pub const BUILT_IN: &str = "";

/// A comment's most characters, the mark keyboard's.
pub const COMMENT_CHARS: usize = 240;

/// The keyboard's title over a test's comment.
pub fn keyboard_title(item: &Item) -> String {
    let title: String = item.title.chars().take(30).collect();
    format!("Test {}: {title}", item.label)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Open,
    Done,
    Problem,
}

impl State {
    fn next(self) -> State {
        match self {
            State::Open => State::Done,
            State::Done => State::Problem,
            State::Problem => State::Open,
        }
    }

    fn word(self) -> &'static str {
        match self {
            State::Open => "open",
            State::Done => "done",
            State::Problem => "problem",
        }
    }

    /// The test's value in the list: nothing while it is not tested.
    pub fn value(self) -> &'static str {
        match self {
            State::Open => "",
            State::Done => "Done",
            State::Problem => "Problem",
        }
    }

    /// Its Status row's value on the test's page.
    pub fn shown(self) -> &'static str {
        match self {
            State::Open => "Not tested",
            State::Done => "Done",
            State::Problem => "Problem",
        }
    }
}

/// A paragraph of a test's text: a step (`-`) or running text.
#[derive(Clone, Debug, PartialEq)]
pub struct Para {
    pub step: bool,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// `5`.
    pub label: String,
    pub title: String,
    pub body: Vec<Para>,
    pub state: State,
    pub comment: String,
}

impl Item {
    fn key(&self) -> u32 {
        // FNV-1a over the title's words, so a re-wrapped title keeps them.
        let mut hash = 0x811C_9DC5u32;
        for byte in self
            .title
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .bytes()
        {
            hash = (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
        }
        hash
    }

    /// Its row in the list: its number and title.
    pub fn whole(&self) -> String {
        format!("{} {}", self.label, self.title)
    }

    /// Its value in the list: the status, or Note for a comment on a test
    /// not yet marked.
    pub fn list_value(&self) -> &'static str {
        match self.state {
            State::Open if !self.comment.is_empty() => "Note",
            state => state.value(),
        }
    }

    /// What the list's box shows for it: its first paragraph.
    pub fn summary(&self) -> &str {
        self.body.first().map_or("", |para| para.text.as_str())
    }
}

/// A row of a test's own page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    /// X steps the status.
    Status,
    /// X opens the keyboard.
    Comment,
    /// A line of the test's text.
    Text,
    /// A line of the Author's comment, under the text.
    Note,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageRow {
    pub kind: RowKind,
    pub name: String,
    pub value: String,
}

/// The rows of `item`'s page, every line no wider than `max` by `measure`:
/// Status and Comment, then the text, a step's lines under its dash, then
/// the comment if there is one.
pub fn page_rows(item: &Item, max: f32, measure: &dyn Fn(&str) -> f32) -> Vec<PageRow> {
    let row = |kind, name: &str, value: &str| PageRow {
        kind,
        name: name.to_string(),
        value: value.to_string(),
    };
    let mut rows = vec![
        row(RowKind::Status, "Status", item.state.shown()),
        row(
            RowKind::Comment,
            "Comment",
            if item.comment.is_empty() {
                "Write"
            } else {
                "Edit"
            },
        ),
    ];
    let indent = "   ";
    for para in &item.body {
        if para.step {
            let room = max - measure("- ").max(measure(indent));
            for (k, line) in crate::dev_list::lines(&para.text, room, measure)
                .into_iter()
                .enumerate()
            {
                let lead = if k == 0 { "- " } else { indent };
                rows.push(row(RowKind::Text, &format!("{lead}{line}"), ""));
            }
        } else {
            for line in crate::dev_list::lines(&para.text, max, measure) {
                rows.push(row(RowKind::Text, &line, ""));
            }
        }
    }
    if !item.comment.is_empty() {
        rows.push(row(RowKind::Note, "Your comment:", ""));
        for line in crate::dev_list::lines(&item.comment, max, measure) {
            rows.push(row(RowKind::Note, &line, ""));
        }
    }
    rows
}

/// The box's words under a row of a test's page.
pub fn page_detail(kind: RowKind) -> Option<&'static str> {
    match kind {
        RowKind::Status => Some(
            "X changes it: Not tested, Done, Problem, then Not tested again. \
             Done: it worked as the text says. Problem: it did not; write \
             what you saw in a comment.",
        ),
        RowKind::Comment => Some(
            "X opens the keyboard. Write what you saw in your own words; it \
             is kept on the card and in the run log. Clear it and press \
             Enter to remove it.",
        ),
        RowKind::Text | RowKind::Note => None,
    }
}

#[derive(Clone, Debug, Default)]
pub struct TestList {
    pub items: Vec<Item>,
    /// The test last selected or opened, which a mark names.
    pub current: Option<usize>,
    /// Whether the list came from the card.
    pub from_card: bool,
}

/// The tests of a list's text, all not tested.
pub fn parse(text: &str) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    // Whether a line goes on with the paragraph before it.
    let mut going_on = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        if line.is_empty() {
            going_on = false;
            continue;
        }
        let number = line
            .split_once(". ")
            .filter(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if let Some((n, rest)) = number {
            items.push(Item {
                label: n.to_string(),
                title: rest.trim().to_string(),
                body: Vec::new(),
                state: State::Open,
                comment: String::new(),
            });
            going_on = false;
            continue;
        }
        let Some(item) = items.last_mut() else {
            continue;
        };
        if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            item.body.push(Para {
                step: true,
                text: rest.trim().to_string(),
            });
            going_on = true;
        } else if let (true, Some(last)) = (going_on, item.body.last_mut()) {
            last.text.push(' ');
            last.text.push_str(line);
        } else {
            item.body.push(Para {
                step: false,
                text: line.to_string(),
            });
            going_on = true;
        }
    }
    items
}

/// A comment as the card keeps it: one line, no tabs, at most
/// [`COMMENT_CHARS`].
pub fn clean_comment(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    flat.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(COMMENT_CHARS)
        .collect()
}

impl TestList {
    /// The list from the card's text if there is one, else the build's, with
    /// the card's statuses and comments on it.
    pub fn load(card_list: Option<&str>, card_state: Option<&str>) -> Self {
        let from_card = card_list.is_some_and(|text| !parse(text).is_empty());
        let mut items = parse(if from_card {
            card_list.unwrap_or_default()
        } else {
            BUILT_IN
        });
        for line in card_state.unwrap_or_default().lines() {
            let mut fields = line.trim_end_matches(['\r', '\n']).splitn(3, '\t');
            let (Some(key), Some(word)) = (fields.next(), fields.next()) else {
                continue;
            };
            let Ok(key) = u32::from_str_radix(key.trim(), 16) else {
                continue;
            };
            let state = match word.trim() {
                "open" => State::Open,
                "done" => State::Done,
                "problem" => State::Problem,
                _ => continue,
            };
            let comment = clean_comment(fields.next().unwrap_or_default());
            for item in items.iter_mut().filter(|item| item.key() == key) {
                item.state = state;
                item.comment = comment.clone();
            }
        }
        Self {
            items,
            current: None,
            from_card,
        }
    }

    /// [`load`](Self::load) with the state file at `state`, recovered from
    /// its backup or set aside when it does not read
    /// (`save_file::read_or_set_aside`), so that the next status written
    /// never goes over the ones that were not read; the run log's lines.
    pub fn open(card_list: Option<&str>, state: &std::path::Path) -> (Self, Vec<String>) {
        let (text, lines) = crate::save_file::read_or_set_aside(state);
        (Self::load(card_list, text.as_deref()), lines)
    }

    /// The card's statuses and comments written, whole or not at all
    /// (`save_file::write`; its end line has no tab, so no reader of the
    /// file takes it for a test).
    pub fn save(&self, state: &std::path::Path) -> std::io::Result<()> {
        crate::save_file::write(state, self.state_text())
    }

    /// Steps a test's status; the run log's line for it.
    pub fn step(&mut self, index: usize) -> Option<String> {
        let item = self.items.get_mut(index)?;
        item.state = item.state.next();
        self.current = Some(index);
        Some(format!(
            "{} {}: {}",
            item.label,
            item.state.word(),
            item.title
        ))
    }

    /// Sets a test's comment, an empty one removing it; the run log's line.
    pub fn set_comment(&mut self, index: usize, text: &str) -> Option<String> {
        let item = self.items.get_mut(index)?;
        item.comment = clean_comment(text);
        self.current = Some(index);
        Some(if item.comment.is_empty() {
            format!("{} comment removed: {}", item.label, item.title)
        } else {
            format!("{} comment: {} ({})", item.label, item.comment, item.title)
        })
    }

    /// The card's statuses and comments.
    pub fn state_text(&self) -> String {
        self.items
            .iter()
            .filter(|item| item.state != State::Open || !item.comment.is_empty())
            .map(|item| {
                format!(
                    "{:08x}\t{}\t{}\n",
                    item.key(),
                    item.state.word(),
                    item.comment
                )
            })
            .collect()
    }

    /// The counts, for the run log.
    pub fn summary(&self) -> String {
        let count = |state| self.items.iter().filter(|item| item.state == state).count();
        format!(
            "{} tests from the {}: {} done, {} problem, {} not tested, {} with a comment",
            self.items.len(),
            if self.from_card { "card" } else { "build" },
            count(State::Done),
            count(State::Problem),
            count(State::Open),
            self.items
                .iter()
                .filter(|item| !item.comment.is_empty())
                .count()
        )
    }

    /// What a mark adds: the test last selected or opened.
    pub fn mark_note(&self) -> String {
        self.current
            .and_then(|index| self.items.get(index))
            .map_or_else(String::new, |item| format!(" test {}", item.label))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_wrap::model_width;

    const LIST: &str = "# v80\n\
        1. Main menu showroom\n\
        The car behind the icons.\n\
        \n\
        2. Magazine shoot\n   Accept one.\n   - The GPS clears.\n   - The countdown\n     blinks.\n\
        After it, the shoot.\n\
        3. Shop icon\n";

    fn measure(text: &str) -> f32 {
        model_width(text, crate::dev_list::SCALE)
    }

    #[test]
    fn titles_are_tests_and_the_lines_under_them_their_text() {
        let items = parse(LIST);
        let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
        assert_eq!(labels, ["1", "2", "3"]);
        assert_eq!(items[1].title, "Magazine shoot");
        assert_eq!(
            items[1].body,
            [
                Para {
                    step: false,
                    text: "Accept one.".into()
                },
                Para {
                    step: true,
                    text: "The GPS clears.".into()
                },
                Para {
                    step: true,
                    text: "The countdown blinks. After it, the shoot.".into()
                },
            ]
        );
        assert!(items[2].body.is_empty());
        assert_eq!(items[0].whole(), "1 Main menu showroom");
        assert_eq!(items[0].summary(), "The car behind the icons.");
    }

    #[test]
    fn statuses_and_comments_survive_a_reload_and_a_rewrite() {
        let mut list = TestList::load(Some(LIST), None);
        assert!(list.from_card);
        assert_eq!(list.step(1).as_deref(), Some("2 done: Magazine shoot"));
        list.step(2);
        list.step(2);
        assert_eq!(
            list.set_comment(2, "  the icon\tis\nmissing ").as_deref(),
            Some("3 comment: the icon is missing (Shop icon)")
        );
        list.set_comment(0, "seen");
        let state = list.state_text();
        let rewritten = LIST.replace("The countdown\n     blinks.", "It blinks.");
        let again = TestList::load(Some(&rewritten), Some(&state));
        assert_eq!(again.items[1].state, State::Done);
        assert_eq!(again.items[2].state, State::Problem);
        assert_eq!(again.items[2].comment, "the icon is missing");
        assert_eq!(again.items[0].state, State::Open);
        assert_eq!(again.items[0].list_value(), "Note");
        assert_eq!(
            again.summary(),
            "3 tests from the card: 1 done, 1 problem, 1 not tested, 2 with a comment"
        );
        // An empty comment removes it, and a test with neither is not kept.
        let mut cleared = again.clone();
        assert_eq!(
            cleared.set_comment(0, "").as_deref(),
            Some("1 comment removed: Main menu showroom")
        );
        assert_eq!(cleared.state_text().lines().count(), 2);
    }

    #[test]
    fn the_old_cards_two_field_lines_still_read() {
        let list = TestList::load(Some(LIST), None);
        let key = list.items[2].key();
        let again = TestList::load(Some(LIST), Some(&format!("{key:08x}\tdone\n")));
        assert_eq!(again.items[2].state, State::Done);
        assert_eq!(again.items[2].comment, "");
    }

    /// The Author's statuses and comments through the card: kept by a cut
    /// or broken file, from its backup or beside the new one.
    #[test]
    fn a_state_that_does_not_read_is_not_wiped() {
        use crate::save_file::{beside, BACKUP, UNREAD};
        let root = std::env::temp_dir().join("nfsu2-test-list-state");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let state = root.join("test_list_state.txt");
        let (mut list, lines) = TestList::open(Some(LIST), &state);
        assert!(lines.is_empty());
        list.step(0);
        list.set_comment(1, "the timer is late");
        list.save(&state).unwrap();
        let same = |list: &TestList| {
            assert_eq!(list.items[0].state, State::Done);
            assert_eq!(list.items[1].comment, "the timer is late");
        };
        let (again, lines) = TestList::open(Some(LIST), &state);
        same(&again);
        assert!(lines.is_empty());
        // Cut short, then not text: the backup's.
        let whole = std::fs::read(&state).unwrap();
        for broken in [whole[..12].to_vec(), b"\xFF\xFE".to_vec()] {
            std::fs::write(&state, &broken).unwrap();
            let (again, lines) = TestList::open(Some(LIST), &state);
            same(&again);
            assert_eq!(lines.len(), 1, "{lines:?}");
        }
        // An older build's file, no end line and no backup.
        std::fs::remove_file(beside(&state, BACKUP)).unwrap();
        std::fs::write(&state, list.state_text()).unwrap();
        same(&TestList::open(Some(LIST), &state).0);
        // Not text and no backup: kept beside the next one written.
        let broken = [list.state_text().as_bytes(), b"\xE9"].concat();
        std::fs::write(&state, &broken).unwrap();
        let (mut again, lines) = TestList::open(Some(LIST), &state);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(again.items[0].state, State::Open);
        again.step(2);
        again.save(&state).unwrap();
        assert_eq!(std::fs::read(beside(&state, UNREAD)).unwrap(), broken);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_status_steps_not_tested_done_problem_not_tested() {
        let mut list = TestList::load(Some(LIST), None);
        assert_eq!(list.mark_note(), "");
        list.step(0);
        list.step(0);
        assert_eq!(list.items[0].state, State::Problem);
        list.step(0);
        assert_eq!(list.items[0].state, State::Open);
        assert_eq!(list.mark_note(), " test 1");
    }

    #[test]
    fn a_tests_page_is_its_status_comment_text_and_note() {
        let mut list = TestList::load(Some(LIST), None);
        list.set_comment(1, "ok");
        let rows = page_rows(&list.items[1], 600.0, &measure);
        let kinds: Vec<RowKind> = rows.iter().map(|row| row.kind).collect();
        assert_eq!(
            kinds,
            [
                RowKind::Status,
                RowKind::Comment,
                RowKind::Text,
                RowKind::Text,
                RowKind::Text,
                RowKind::Note,
                RowKind::Note
            ]
        );
        assert_eq!(rows[0].value, "Not tested");
        assert_eq!(rows[1].value, "Edit");
        assert_eq!(rows[3].name, "- The GPS clears.");
        assert_eq!(rows[6].name, "ok");
        // A step's second line hangs under its words, not its dash.
        let lead = measure("- ").max(measure("   "));
        let narrow = page_rows(
            &list.items[1],
            lead + measure("The countdown blinks.") + 0.5,
            &measure,
        );
        let step: Vec<&str> = narrow[4..]
            .iter()
            .take_while(|row| row.kind == RowKind::Text)
            .map(|row| row.name.as_str())
            .collect();
        assert_eq!(step[0], "- The countdown blinks.");
        assert!(step[1].starts_with("   After"), "{step:?}");
        assert!(page_detail(RowKind::Status).is_some());
        assert!(page_detail(RowKind::Text).is_none());
    }

    #[test]
    #[cfg(not(feature = "public"))] // the development build's pages or bindings
    fn no_card_list_is_the_builds() {
        let list = TestList::load(None, Some("zz\tdone\n"));
        assert!(!list.from_card);
        assert!(!list.items.is_empty());
        assert!(list.items.iter().all(|item| item.state == State::Open));
        // Every test of the build's list has a title and some text.
        for item in &list.items {
            assert!(!item.title.is_empty(), "{}", item.label);
            assert!(!item.body.is_empty(), "{} {}", item.label, item.title);
            assert!(item.title.chars().count() <= 48, "{}", item.whole());
        }
    }
}
