//! What a start that cannot go on tells its player (ours, item 70's start):
//! which of the game's files are missing or were copied only in part, in
//! which folder, and what to do. A start without a file stood on a black
//! screen or the loading screen for ever, its reason in the log alone
//! (runs 0241 and 0242), and a first start with half a copy is where a new
//! player meets it.
//!
//! The words are the setup's README's (`setup/src/notes.rs`), which is what
//! the player copied the files by.

use std::io::{Read, Seek, SeekFrom};

/// A file the start reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Need {
    pub path: String,
    /// What is read in its place, and copied in its place by the setup: a
    /// region's stream's excerpt in the cook.
    pub instead: Option<String>,
    /// Whether it is a bundle, whose chunks tell a copy cut short.
    pub chunks: bool,
}

/// How a file stands on the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Whole,
    Missing,
    /// Its last chunk runs past its end, or it is empty or blank.
    Cut,
}

/// How many empty chunks in a row a bundle may hold: none of the game's has
/// over two, and a copy left blank is nothing else.
const EMPTY_CHUNKS: usize = 64;

/// The state of the file at `path`: a bundle's chunks walked by their
/// headers alone, any other file only looked for.
pub fn state(path: &str, chunks: bool) -> State {
    let Ok(mut file) = std::fs::File::open(path) else {
        return State::Missing;
    };
    let length = file.metadata().map_or(0, |metadata| metadata.len());
    if length == 0 {
        return State::Cut;
    }
    if !chunks {
        return State::Whole;
    }
    let (mut at, mut empty) = (0u64, 0usize);
    while at + 8 <= length {
        let mut header = [0u8; 8];
        if file
            .seek(SeekFrom::Start(at))
            .and_then(|_| file.read_exact(&mut header))
            .is_err()
        {
            return State::Cut;
        }
        let size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        empty = if size == 0 { empty + 1 } else { 0 };
        if empty > EMPTY_CHUNKS {
            return State::Cut;
        }
        at += 8 + u64::from(size);
    }
    if at == length {
        State::Whole
    } else {
        State::Cut
    }
}

/// What [`look`] found on the card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The game's folder is not there at all.
    pub no_folder: bool,
    /// It is one folder too deep, where it was found.
    pub too_deep: Option<String>,
    pub missing: Vec<String>,
    pub cut: Vec<String>,
}

impl Report {
    /// The run log's line.
    pub fn line(&self) -> String {
        if self.no_folder {
            return match &self.too_deep {
                Some(found) => format!("the game's folder is not there but at {found}"),
                None => "the game's folder is not there".to_string(),
            };
        }
        if self.missing.is_empty() && self.cut.is_empty() {
            return "every file looked for is there and whole".to_string();
        }
        format!(
            "missing [{}] cut short [{}]",
            self.missing.join(" "),
            self.cut.join(" ")
        )
    }
}

/// Looks for the game's folder `root`, then at `needs` in their order;
/// `too_deep` is where a copy one folder too deep would have put it.
pub fn look(root: &str, too_deep: &str, needs: &[Need]) -> Report {
    let mut report = Report::default();
    if std::fs::metadata(root).is_err() {
        report.no_folder = true;
        report.too_deep = std::fs::metadata(too_deep)
            .is_ok()
            .then(|| too_deep.to_string());
        return report;
    }
    for need in needs {
        let mut path = &need.path;
        let mut found = state(path, need.chunks);
        if found == State::Missing {
            if let Some(instead) = &need.instead {
                path = instead;
                found = state(path, false);
            }
        }
        match found {
            State::Whole => {}
            State::Missing => report.missing.push(path.clone()),
            State::Cut => report.cut.push(path.clone()),
        }
    }
    report
}

/// How a line of the page is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Title,
    Text,
    File,
    /// For whoever reads a report: the start's own words.
    Detail,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub kind: Kind,
    pub text: String,
}

/// The most files a page names, as many as its screen has room for; the
/// rest are counted. Where some are missing and some cut, two of the cut
/// are named at least.
const NAMED: usize = 5;

/// The page: `app` the port's name, `root` the game's folder, `log` the
/// log's path and `message` what the start stopped on.
pub fn page(app: &str, root: &str, log: &str, report: &Report, message: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut add = |kind: Kind, text: String| lines.push(Line { kind, text });
    let data = root.rsplit_once('/').map_or(root, |(data, _)| data);
    let name = root.rsplit_once('/').map_or(root, |(_, name)| name);
    let missing_named = report.missing.len().min(NAMED - report.cut.len().min(2));
    let files = |list: &[String], named: usize| -> Vec<String> {
        let mut out: Vec<String> = list
            .iter()
            .take(named)
            .map(|path| match path.rsplit_once('/') {
                Some((folder, file)) => format!("{file}  in  {folder}"),
                None => path.clone(),
            })
            .collect();
        if list.len() > named {
            out.push(format!("and {} more", list.len() - named));
        }
        out
    };
    add(Kind::Title, format!("{app} cannot start"));
    if let Some(found) = &report.too_deep {
        add(
            Kind::Text,
            format!("The game's folder was copied one folder too deep: it is {found}."),
        );
        add(
            Kind::Text,
            format!(
                "What to do: in VitaShell, move what is inside that data folder into {data}, \
                 so that {root} is there. Then start the game again."
            ),
        );
    } else if report.no_folder {
        add(
            Kind::Text,
            format!(
                "The folder {root} is not on the memory card. It holds the files of the PC \
                 game, which {app} plays from."
            ),
        );
        add(
            Kind::Text,
            format!(
                "What to do: open the folder the setup made on your PC and copy what is \
                 inside its ux0 folder onto the memory card, so that the card's data folder \
                 holds {name}. Then start the game again."
            ),
        );
    } else if !(report.missing.is_empty() && report.cut.is_empty()) {
        for (list, named, what) in [
            (
                &report.missing,
                missing_named,
                "missing from the memory card",
            ),
            (&report.cut, NAMED - missing_named, "only partly copied"),
        ] {
            if list.is_empty() {
                continue;
            }
            add(
                Kind::Text,
                if list.len() == 1 {
                    format!("One of the game's files is {what}:")
                } else {
                    format!("{} of the game's files are {what}:", list.len())
                },
            );
            for file in files(list, named) {
                add(Kind::File, file);
            }
        }
        add(
            Kind::Text,
            "What to do: copy them again from the ux0 folder the setup made on your PC into \
             the same folders on the memory card, and check that the card has room for them. \
             Then start the game again."
                .to_string(),
        );
    } else {
        add(
            Kind::Text,
            "The game's files are on the memory card, but the game could not be loaded.".into(),
        );
        add(
            Kind::Text,
            format!(
                "What to do: start the game again. If this comes back, restart the Vita, and \
                 send the file {log} with a report."
            ),
        );
    }
    add(
        Kind::Text,
        "To leave: press the PS button and close the game.".to_string(),
    );
    add(
        Kind::Detail,
        format!(
            "For a report: {}",
            message.split_whitespace().collect::<Vec<_>>().join(" ")
        ),
    );
    lines
}

/// `text` in lines that `fits` takes, broken between words, or inside one
/// that is too long alone.
pub fn wrap(text: &str, fits: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        let with = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if fits(&with) {
            line = with;
            continue;
        }
        if !line.is_empty() {
            out.push(std::mem::take(&mut line));
        }
        for letter in word.chars() {
            line.push(letter);
            if line.chars().count() > 1 && !fits(&line) {
                line.pop();
                out.push(std::mem::replace(&mut line, letter.to_string()));
            }
        }
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(lines: &[Line]) -> String {
        lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn chunk(id: u32, bytes: usize) -> Vec<u8> {
        let mut out = id.to_le_bytes().to_vec();
        out.extend((bytes as u32).to_le_bytes());
        out.resize(8 + bytes, 7);
        out
    }

    /// A folder of its own under the system's temporary one.
    struct Folder(std::path::PathBuf);
    impl Folder {
        fn new(name: &str) -> Folder {
            let path =
                std::env::temp_dir().join(format!("start_fault_{name}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Folder(path)
        }
        fn at(&self, name: &str) -> String {
            self.0.join(name).to_string_lossy().replace('\\', "/")
        }
        fn write(&self, name: &str, bytes: &[u8]) -> String {
            let path = self.at(name);
            std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
            std::fs::write(&path, bytes).unwrap();
            path
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A bundle whole, cut inside a chunk, cut inside a header, blank and
    /// empty; a file of no chunks only looked for.
    #[test]
    fn a_copy_cut_short_is_told_from_a_whole_one() {
        let folder = Folder::new("states");
        let mut bundle = chunk(1, 40);
        bundle.extend(chunk(0, 0));
        bundle.extend(chunk(2, 100));
        let state_of = |name: &str, bytes: &[u8]| state(&folder.write(name, bytes), true);
        assert_eq!(state_of("whole", &bundle), State::Whole);
        assert_eq!(state_of("inside", &bundle[..100]), State::Cut);
        assert_eq!(state_of("header", &bundle[..52]), State::Cut);
        assert_eq!(state_of("blank", &vec![0; 100_000]), State::Cut);
        assert_eq!(state_of("empty", &[]), State::Cut);
        assert_eq!(state(&folder.at("none"), true), State::Missing);
        assert_eq!(
            state(&folder.write("other", &[1, 2, 3]), false),
            State::Whole
        );
    }

    /// Every bundle the start looks at is whole in the original's install:
    /// its chunks end where it does.
    #[test]
    fn the_games_own_bundles_are_whole() {
        const ROOT: &str = "../nfsu2";
        if std::fs::metadata(ROOT).is_err() {
            return;
        }
        let mut paths = vec![
            format!("{ROOT}/GLOBAL/GLOBALA.BUN"),
            format!("{ROOT}/GLOBAL/GLOBALB.BUN"),
            format!("{ROOT}/CARS/SKYLINE/GEOMETRY.BIN"),
            format!("{ROOT}/CARS/SKYLINE/TEXTURES.BIN"),
        ];
        for region in ["A", "B", "C", "D", "F", "G"] {
            paths.push(format!("{ROOT}/TRACKS/L4R{region}.BUN"));
            paths.push(format!("{ROOT}/TRACKS/STREAML4R{region}.BUN"));
        }
        for path in paths {
            assert_eq!(state(&path, true), State::Whole, "{path}");
        }
    }

    /// The looked-for files by what is wrong with them, a stream's excerpt
    /// taken for it, and named where it is the one the setup copies.
    #[test]
    fn the_card_is_looked_over() {
        let folder = Folder::new("look");
        let bundle = chunk(1, 40);
        let need = |path: &str, instead: Option<String>| Need {
            path: folder.at(path),
            instead,
            chunks: true,
        };
        folder.write("nfsu2/TRACKS/A.BUN", &bundle);
        folder.write("nfsu2/TRACKS/B.BUN", &bundle[..20]);
        let excerpt = folder.write("cooked/STREAMA.vsx", &[1]);
        let absent = folder.at("cooked/STREAMB.vsx");
        let needs = [
            need("nfsu2/TRACKS/A.BUN", None),
            need("nfsu2/TRACKS/B.BUN", None),
            need("nfsu2/TRACKS/C.BUN", None),
            need("nfsu2/TRACKS/STREAMA.BUN", Some(excerpt)),
            need("nfsu2/TRACKS/STREAMB.BUN", Some(absent.clone())),
        ];
        let report = look(&folder.at("nfsu2"), &folder.at("ux0"), &needs);
        assert_eq!(
            report,
            Report {
                missing: vec![folder.at("nfsu2/TRACKS/C.BUN"), absent],
                cut: vec![folder.at("nfsu2/TRACKS/B.BUN")],
                ..Report::default()
            }
        );
        let none = look(&folder.at("other"), &folder.at("ux0"), &needs);
        assert!(none.no_folder && none.too_deep.is_none() && none.missing.is_empty());
        folder.write("ux0/x", &[1]);
        let deep = look(&folder.at("other"), &folder.at("ux0"), &needs);
        assert_eq!(deep.too_deep, Some(folder.at("ux0")));
    }

    /// The page says what is missing, where, and what to do, for each kind
    /// of fault; the start's own words come last.
    #[test]
    fn the_page_says_what_where_and_what_to_do() {
        const ROOT: &str = "ux0:data/nfsu2";
        let page = |report: &Report| {
            page(
                "VitaU2",
                ROOT,
                "ux0:data/NFSU2PORT/log.csv",
                report,
                "L4RA READ FAIL\nno such file",
            )
        };
        let missing = page(&Report {
            missing: vec![format!("{ROOT}/TRACKS/L4RA.BUN")],
            ..Report::default()
        });
        assert_eq!(missing[0].text, "VitaU2 cannot start");
        assert_eq!(
            missing[1].text,
            "One of the game's files is missing from the memory card:"
        );
        assert_eq!(missing[2].kind, Kind::File);
        assert_eq!(missing[2].text, "L4RA.BUN  in  ux0:data/nfsu2/TRACKS");
        assert!(missing[3].text.starts_with("What to do: copy them again"));
        assert_eq!(
            missing.last().unwrap().text,
            "For a report: L4RA READ FAIL no such file"
        );
        let many = page(&Report {
            missing: (0..9).map(|k| format!("{ROOT}/CARS/C{k}.BIN")).collect(),
            cut: vec![format!("{ROOT}/GLOBAL/GLOBALB.BUN")],
            ..Report::default()
        });
        let named = many.iter().filter(|line| line.kind == Kind::File).count();
        assert_eq!(named, 4 + 1 + 1);
        let many = text(&many);
        assert!(many.contains("9 of the game's files are missing"));
        assert!(many.contains("and 5 more"));
        assert!(many.contains("One of the game's files is only partly copied:"));
        let none = text(&page(&Report {
            no_folder: true,
            ..Report::default()
        }));
        assert!(none.contains("The folder ux0:data/nfsu2 is not on the memory card."));
        assert!(none.contains("the card's data folder holds nfsu2."));
        let deep = text(&page(&Report {
            no_folder: true,
            too_deep: Some("ux0:ux0/data/nfsu2".to_string()),
            ..Report::default()
        }));
        assert!(deep.contains("one folder too deep: it is ux0:ux0/data/nfsu2."));
        assert!(deep.contains("into ux0:data,"));
        let whole = text(&page(&Report::default()));
        assert!(whole.contains("send the file ux0:data/NFSU2PORT/log.csv"));
    }

    /// Lines break between words, a long path inside itself, and nothing
    /// is lost.
    #[test]
    fn a_long_line_wraps() {
        let fits = |line: &str| line.chars().count() <= 12;
        assert_eq!(
            wrap("copy them again from the PC", &fits),
            ["copy them", "again from", "the PC"]
        );
        assert_eq!(
            wrap("in ux0:data/nfsu2/TRACKS now", &fits),
            ["in", "ux0:data/nfs", "u2/TRACKS", "now"]
        );
        // Nothing fits: a letter a line, never a loop.
        assert_eq!(wrap("abc", &|_| false), ["a", "b", "c"]);
        assert!(wrap("", &fits).is_empty());
    }
}
