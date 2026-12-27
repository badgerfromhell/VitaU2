//! Redundant saves (ours, the Author's design of 2026-12-09; the original's
//! profile is one checksummed file on the memory card).
//!
//! Every save the game writes (the career, `savegame.txt`, the settings, the
//! profiles' files, My Cars, Quick Race's choices) goes through [`write`]:
//!
//! 1. the text, [`sealed`] with [`END_LINE`] as its last line, is written
//!    whole to `<file>.new` and then renamed over `<file>`, so a write cut
//!    short (the battery gone in sleep, the card pulled, a crash) leaves the
//!    old `<file>` as it was;
//! 2. only once `<file>` is in place is the backup, `<file>.bak`, written the
//!    same way: the same bytes, so it is as readable as the file it copies.
//!
//! A load goes through [`recover`] first, which picks what to read
//! ([`choose`]): the file when it is whole and passes its check (item 207's
//! save check for a career), else `<file>.new` when a write died between
//! its two steps, else the backup; a file without the end line written by
//! an older build is still read when nothing sealed passes. When the pick is
//! not the file, the file is put aside as `<file>.refused` (never deleted)
//! and the pick written in its place, so every reader after the recovery
//! reads the file as before; the caller logs the line it returns.
//!
//! The end line is a comment to every reader of these files (`#`), and the
//! file stays the player's to edit (`save_manual`): an edit keeps the line,
//! and a file that loses it, or whose career no longer passes the check,
//! gives way to its backup.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The line [`sealed`] ends a save with. A file holding a line that starts
/// with [`END_MARK`] is whole.
pub const END_LINE: &str = "# end of file: a save without this line reads as cut short";
pub const END_MARK: &str = "# end of file";
/// A write's first step.
pub const TEMPORARY: &str = ".new";
/// The copy made once the file is in place.
pub const BACKUP: &str = ".bak";
/// A file a recovery put aside.
pub const REFUSED: &str = ".refused";
/// A file that did not read, with nothing to recover it from, put aside
/// before the game writes its own ([`read_or_set_aside`]).
pub const UNREAD: &str = ".unread";

/// `path` with `suffix` after its whole name: `career.txt.bak`.
pub fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Whether `bytes` hold the end line: a line starting with [`END_MARK`].
pub fn is_whole(bytes: &[u8]) -> bool {
    bytes
        .split(|&byte| byte == b'\n')
        .any(|line| line.trim_ascii_start().starts_with(END_MARK.as_bytes()))
}

/// `bytes` with [`END_LINE`] last, unless they hold one already.
pub fn sealed(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    if is_whole(bytes) {
        return out;
    }
    if !out.is_empty() && !out.ends_with(b"\n") {
        out.push(b'\n');
    }
    out.extend_from_slice(END_LINE.as_bytes());
    out.push(b'\n');
    out
}

/// `bytes` written to `path` and flushed to the card.
fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(bytes)?;
    // Not every card's file system takes a sync; the close flushes it.
    let _ = file.sync_all();
    Ok(())
}

/// `from` renamed over `to`. The Vita's rename refuses an existing name,
/// so the old file goes first there; elsewhere the rename replaces it.
fn replace(from: &Path, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(first) => {
            if to.exists() {
                fs::remove_file(to)?;
                fs::rename(from, to)
            } else {
                Err(first)
            }
        }
    }
}

/// `bytes` to `path` through `<path>.new`, the whole write tried twice: a
/// handle the card took back across a sleep fails the first.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = beside(path, TEMPORARY);
    let mut result = write_whole(&temporary, bytes);
    if result.is_err() {
        result = write_whole(&temporary, bytes);
    }
    result?;
    replace(&temporary, path)
}

/// Whether the save at `path` is on the card, itself or a copy a write that
/// died between its two steps left alone ([`recover`] puts it back).
pub fn is_there(path: &Path) -> bool {
    Source::ALL
        .into_iter()
        .any(|source| source.path(path).is_file())
}

/// The save `contents` written to `path`, sealed, then its backup. The
/// file's result is the write's; a backup that fails is logged by the
/// next [`recover`] that needs it, and costs nothing until then.
pub fn write(path: impl AsRef<Path>, contents: impl AsRef<[u8]>) -> io::Result<()> {
    write_reporting(path.as_ref(), contents.as_ref()).0
}

/// [`write`] with the backup's own result: `None` when the file failed
/// and the backup was left as it was.
pub fn write_reporting(path: &Path, contents: &[u8]) -> (io::Result<()>, Option<io::Result<()>>) {
    let bytes = sealed(contents);
    if let Err(error) = write_atomic(path, &bytes) {
        return (Err(error), None);
    }
    (Ok(()), Some(write_atomic(&beside(path, BACKUP), &bytes)))
}

/// Where a load's text came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The file itself.
    File,
    /// `<file>.new`: a write that died between its two steps.
    Temporary,
    /// `<file>.bak`.
    Backup,
}

impl Source {
    pub const ALL: [Source; 3] = [Source::File, Source::Temporary, Source::Backup];

    pub fn path(self, path: &Path) -> PathBuf {
        match self {
            Source::File => path.to_path_buf(),
            Source::Temporary => beside(path, TEMPORARY),
            Source::Backup => beside(path, BACKUP),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Source::File => "the file",
            Source::Temporary => "the unfinished write's copy",
            Source::Backup => "the backup",
        }
    }
}

/// What [`choose`] picked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// `None` with nothing on the card: a new game.
    pub source: Option<Source>,
    pub bytes: Option<Vec<u8>>,
    /// Why each copy there and not picked was passed over, in order.
    pub passed: Vec<(Source, String)>,
}

/// A copy read: its bytes, or why it could not be.
fn read_copy(path: &Path) -> Option<Result<Vec<u8>, String>> {
    match fs::read(path) {
        Ok(bytes) => Some(Ok(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => Some(Err(error.to_string())),
    }
}

/// The copy of the save at `path` a load reads: the first of the file, its
/// unfinished write's copy and its backup that is whole and passes `check`;
/// else the file without an end line that passes (written before backups
/// were); else, so that item 207's check names what is wrong rather than a
/// new game writing over it, the first copy there at all.
pub fn choose(path: &Path, check: &dyn Fn(&str) -> Result<(), String>) -> Choice {
    let copies: Vec<(Source, Option<Result<Vec<u8>, String>>)> = Source::ALL
        .into_iter()
        .map(|source| (source, read_copy(&source.path(path))))
        .collect();
    let verdict = |bytes: &[u8]| check(&String::from_utf8_lossy(bytes));
    let mut passed = Vec::new();
    let mut unsealed_file = None;
    for (source, copy) in &copies {
        match copy {
            None => {
                if *source == Source::File {
                    passed.push((Source::File, "missing".to_string()));
                }
            }
            Some(Err(error)) => passed.push((*source, format!("unreadable: {error}"))),
            Some(Ok(bytes)) => {
                let checked = verdict(bytes);
                match (is_whole(bytes), checked) {
                    (true, Ok(())) => {
                        return Choice {
                            source: Some(*source),
                            bytes: Some(bytes.clone()),
                            passed,
                        };
                    }
                    (false, Ok(())) => {
                        if *source == Source::File {
                            unsealed_file = Some(bytes.clone());
                        }
                        passed.push((*source, "no end line: cut short".to_string()));
                    }
                    (_, Err(why)) => passed.push((*source, format!("refused by its check: {why}"))),
                }
            }
        }
    }
    if let Some(bytes) = unsealed_file {
        passed.retain(|(source, _)| *source != Source::File);
        return Choice {
            source: Some(Source::File),
            bytes: Some(bytes),
            passed,
        };
    }
    let first = copies
        .into_iter()
        .find_map(|(source, copy)| Some((source, copy?.ok()?)));
    match first {
        Some((source, bytes)) => {
            passed.retain(|(passed, _)| *passed != source);
            Choice {
                source: Some(source),
                bytes: Some(bytes),
                passed,
            }
        }
        None => Choice {
            source: None,
            bytes: None,
            passed: Vec::new(),
        },
    }
}

/// The save at `path` made the copy [`choose`] picks, before anything
/// reads it: a pick other than the file is written over it, the file put
/// aside as `<file>.refused` first. The run log's line when anything was
/// done; `None` when the file was read as it is.
pub fn recover(
    path: impl AsRef<Path>,
    check: &dyn Fn(&str) -> Result<(), String>,
) -> Option<String> {
    let path = path.as_ref();
    let choice = choose(path, check);
    let (Some(source), Some(bytes)) = (choice.source, choice.bytes) else {
        return None;
    };
    if source == Source::File {
        return None;
    }
    let why = choice
        .passed
        .iter()
        .map(|(source, why)| format!("{} {why}", source.label()))
        .collect::<Vec<_>>()
        .join("; ");
    let refused = beside(path, REFUSED);
    let aside = if path.exists() {
        let _ = fs::remove_file(&refused);
        match fs::rename(path, &refused) {
            Ok(()) => format!(", the file kept as {}", refused.display()),
            Err(error) => format!(", the file not put aside ({error})"),
        }
    } else {
        String::new()
    };
    let restored = match write_atomic(path, &bytes) {
        Ok(()) => "restored".to_string(),
        Err(error) => format!("not restored ({error})"),
    };
    Some(format!(
        "{}: {why}; {} {restored}{aside}",
        path.display(),
        source.label()
    ))
}

/// A check that takes anything: the file only has to be whole.
pub fn any(_: &str) -> Result<(), String> {
    Ok(())
}

/// The check of a save its readers take as text (`fs::read_to_string`; the
/// career's reader takes any bytes): one byte that is not UTF-8, and they
/// read none of it, so its backup is the better copy.
pub fn text(text: &str) -> Result<(), String> {
    if text.contains(char::REPLACEMENT_CHARACTER) {
        return Err("not UTF-8 text".to_string());
    }
    Ok(())
}

/// The text at `path`; `None` only when there is no such file.
pub fn read_if_there(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{} does not read ({error})", path.display())),
    }
}

/// The save at `path` read to be changed and written back; `None` when the
/// card has none. An error when it is there and does not read, or when only
/// a copy of it is (a write that died between its two steps, which the next
/// start's [`recover`] finishes): taken as empty, the write after it would
/// go over the file and its backup both, so its writer writes nothing.
pub fn read_for_change(path: &Path) -> Result<Option<String>, String> {
    let read = read_if_there(path)?;
    if read.is_none() {
        for source in [Source::Temporary, Source::Backup] {
            if source.path(path).is_file() {
                return Err(format!(
                    "{} is missing, {} there for the next start",
                    path.display(),
                    source.label()
                ));
            }
        }
    }
    Ok(read)
}

/// The file at `path` renamed to the first free `<file>.unread`,
/// `<file>.unread-1` and so on: the name it has now.
pub fn set_aside(path: &Path) -> io::Result<PathBuf> {
    let to = (0..)
        .map(|n| match n {
            0 => beside(path, UNREAD),
            n => beside(path, &format!("{UNREAD}-{n}")),
        })
        .find(|to| !to.exists())
        .expect("a free name");
    fs::rename(path, &to)?;
    Ok(to)
}

/// The text at `path` for a reader that goes on with its defaults when
/// there is none, and later writes the whole file from what it holds (the
/// settings, the test list's state): recovered first ([`recover`]), and a
/// file that still does not read set aside, so that the defaults never go
/// over what was not read. The run log's lines beside it.
pub fn read_or_set_aside(path: &Path) -> (Option<String>, Vec<String>) {
    let mut lines: Vec<String> = recover(path, &text).into_iter().collect();
    let error = match read_if_there(path) {
        Ok(text) => return (text, lines),
        Err(error) => error,
    };
    lines.push(match set_aside(path) {
        Ok(to) => format!("{error}: kept as {}", to.display()),
        Err(refused) => format!("{error}, not set aside ({refused})"),
    });
    (None, lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh folder of its own for each test.
    fn folder(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("nfsu2-save-file-{name}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    const CAREER: &str = "version=2\nbank=500\nwon=A,B\n";

    /// The career check's stand-in: a bank line that reads.
    fn bank_reads(text: &str) -> Result<(), String> {
        text.lines()
            .find_map(|line| line.strip_prefix("bank="))
            .and_then(|bank| bank.parse::<u32>().ok())
            .map(|_| ())
            .ok_or_else(|| "line 2: bank: its value does not read".to_string())
    }

    #[test]
    fn a_write_seals_the_file_and_copies_it() {
        let root = folder("write");
        let path = root.join("career.txt");
        write(&path, CAREER).unwrap();
        let file = fs::read(&path).unwrap();
        assert!(file.starts_with(CAREER.as_bytes()));
        assert!(is_whole(&file));
        assert_eq!(fs::read(beside(&path, BACKUP)).unwrap(), file);
        assert!(!beside(&path, TEMPORARY).exists(), "renamed into place");
        // Written again over both, sealed once.
        write(&path, "version=2\nbank=600\n").unwrap();
        let again = String::from_utf8(fs::read(&path).unwrap()).unwrap();
        assert!(again.contains("bank=600"));
        assert_eq!(again.matches(END_MARK).count(), 1);
        assert_eq!(fs::read(beside(&path, BACKUP)).unwrap(), again.as_bytes());
    }

    #[test]
    fn sealing_keeps_a_seal_and_ends_a_line() {
        assert_eq!(sealed(b""), format!("{END_LINE}\n").into_bytes());
        assert_eq!(sealed(b"a=1"), format!("a=1\n{END_LINE}\n").into_bytes());
        let once = sealed(b"a=1\n");
        assert_eq!(sealed(&once), once);
        // A line added after the end line by hand still reads whole.
        let edited = [once.as_slice(), b"b=2\n"].concat();
        assert!(is_whole(&edited));
        assert!(!is_whole(b"a=1\n# end"));
    }

    #[test]
    fn both_good_reads_the_file() {
        let root = folder("both-good");
        let path = root.join("career.txt");
        write(&path, CAREER).unwrap();
        write(&path, "version=2\nbank=700\n").unwrap();
        // The backup made older by hand: the file is still the one read.
        fs::write(beside(&path, BACKUP), sealed(CAREER.as_bytes())).unwrap();
        let choice = choose(&path, &bank_reads);
        assert_eq!(choice.source, Some(Source::File));
        assert!(String::from_utf8_lossy(&choice.bytes.unwrap()).contains("bank=700"));
        assert!(choice.passed.is_empty());
        assert_eq!(recover(&path, &bank_reads), None);
    }

    #[test]
    fn a_file_cut_short_mid_write_falls_back_to_the_backup() {
        let root = folder("cut-short");
        let path = root.join("career.txt");
        write(&path, CAREER).unwrap();
        // The next write died a third of the way into the file itself (a
        // build before this one, or a card that lost its last blocks).
        let whole = sealed(b"version=2\nbank=900\nwon=A,B,C\n");
        fs::write(&path, &whole[..whole.len() / 3]).unwrap();
        let choice = choose(&path, &bank_reads);
        assert_eq!(choice.source, Some(Source::Backup));
        assert_eq!(
            choice.bytes.as_deref(),
            Some(sealed(CAREER.as_bytes()).as_slice())
        );
        let line = recover(&path, &bank_reads).expect("logged");
        assert!(line.contains("the backup restored"), "{line}");
        assert!(
            line.contains("refused by its check") || line.contains("cut short"),
            "{line}"
        );
        // The file is the backup's again, the cut one kept aside.
        assert_eq!(fs::read(&path).unwrap(), sealed(CAREER.as_bytes()));
        assert_eq!(
            fs::read(beside(&path, REFUSED)).unwrap(),
            &whole[..whole.len() / 3]
        );
        assert_eq!(recover(&path, &bank_reads), None, "whole now");
    }

    #[test]
    fn a_file_cut_at_a_line_falls_back_too() {
        let root = folder("cut-at-line");
        let path = root.join("settings.txt");
        write(&path, "version=1\nclocks=1\nmsaa=2\n").unwrap();
        // Every line that is there reads: only the missing end line tells.
        fs::write(&path, "version=1\nclocks=0\n").unwrap();
        let choice = choose(&path, &any);
        assert_eq!(choice.source, Some(Source::Backup));
        assert_eq!(
            choice.passed,
            vec![(Source::File, "no end line: cut short".to_string())]
        );
    }

    #[test]
    fn a_missing_file_reads_the_unfinished_write_then_the_backup() {
        let root = folder("missing");
        let path = root.join("career.txt");
        write(&path, CAREER).unwrap();
        // The newer write whole in `.new`, the file gone between the two
        // steps where a rename will not replace.
        let newer = sealed(b"version=2\nbank=800\n");
        fs::write(beside(&path, TEMPORARY), &newer).unwrap();
        fs::remove_file(&path).unwrap();
        let choice = choose(&path, &bank_reads);
        assert_eq!(choice.source, Some(Source::Temporary));
        assert_eq!(choice.bytes.as_deref(), Some(newer.as_slice()));
        assert_eq!(choice.passed, vec![(Source::File, "missing".to_string())]);
        // The unfinished copy cut short too: the backup.
        fs::write(beside(&path, TEMPORARY), &newer[..5]).unwrap();
        assert_eq!(choose(&path, &bank_reads).source, Some(Source::Backup));
        assert!(recover(&path, &bank_reads).is_some());
        assert_eq!(fs::read(&path).unwrap(), sealed(CAREER.as_bytes()));
        assert!(!beside(&path, REFUSED).exists(), "nothing to put aside");
    }

    #[test]
    fn a_file_its_check_refuses_falls_back_to_the_backup() {
        let root = folder("refused");
        let path = root.join("career.txt");
        write(&path, CAREER).unwrap();
        // Whole, but item 207's check refuses a line.
        fs::write(&path, sealed(b"version=2\nbank=lots\n")).unwrap();
        let choice = choose(&path, &bank_reads);
        assert_eq!(choice.source, Some(Source::Backup));
        assert!(choice.passed[0]
            .1
            .starts_with("refused by its check: line 2"));
    }

    #[test]
    fn nothing_passing_keeps_the_file_for_the_check_to_name() {
        let root = folder("nothing-passes");
        let path = root.join("career.txt");
        fs::write(&path, sealed(b"version=2\nbank=lots\n")).unwrap();
        fs::write(beside(&path, BACKUP), sealed(b"version=2\nbank=none\n")).unwrap();
        let choice = choose(&path, &bank_reads);
        assert_eq!(choice.source, Some(Source::File));
        assert_eq!(recover(&path, &bank_reads), None, "left as it is");
        // With the file gone the backup is put in its place, so the check
        // names its lines rather than a new game writing over them.
        fs::remove_file(&path).unwrap();
        assert_eq!(choose(&path, &bank_reads).source, Some(Source::Backup));
    }

    #[test]
    fn an_older_builds_file_without_an_end_line_still_reads() {
        let root = folder("legacy");
        let path = root.join("career.txt");
        fs::write(&path, CAREER).unwrap();
        let choice = choose(&path, &bank_reads);
        assert_eq!(choice.source, Some(Source::File));
        assert!(choice.passed.is_empty());
        assert_eq!(recover(&path, &bank_reads), None);
        // Nothing at all: a new game.
        let empty = folder("none");
        let choice = choose(&empty.join("career.txt"), &any);
        assert_eq!(choice.source, None);
        assert_eq!(recover(empty.join("career.txt"), &any), None);
    }

    /// What a writer that changes a save starts from: the file, or nothing
    /// only when the card holds none of it.
    #[test]
    fn a_save_that_does_not_read_is_not_taken_as_none() {
        let root = folder("for-change");
        let path = root.join("records.txt");
        assert_eq!(read_for_change(&path), Ok(None));
        write(&path, "record=1\n").unwrap();
        let read = read_for_change(&path).unwrap().unwrap();
        assert!(read.starts_with("record=1\n"));
        // Not text.
        fs::write(&path, b"record=1 \xE9\n").unwrap();
        assert!(read_for_change(&path).is_err());
        assert!(read_if_there(&path).is_err());
        // Something there that no read opens.
        fs::remove_file(&path).unwrap();
        fs::create_dir_all(&path).unwrap();
        assert!(read_for_change(&path).is_err());
        // Missing with its backup there, and with a write's copy alone.
        fs::remove_dir_all(&path).unwrap();
        assert!(read_for_change(&path).is_err());
        assert_eq!(read_if_there(&path), Ok(None));
        fs::rename(beside(&path, BACKUP), beside(&path, TEMPORARY)).unwrap();
        assert!(read_for_change(&path).is_err());
        // The next start's recovery, and it reads again.
        assert!(recover(&path, &text).is_some());
        assert!(read_for_change(&path).unwrap().is_some());
    }

    /// A file its readers cannot take as text gives way to its backup and
    /// is kept beside it.
    #[test]
    fn a_file_that_is_not_text_gives_way_to_its_backup() {
        let root = folder("not-text");
        let path = root.join("settings.txt");
        write(&path, "units=1\n").unwrap();
        assert_eq!(recover(&path, &text), None);
        let edited = sealed(b"units=1\n# caf\xE9\n");
        fs::write(&path, &edited).unwrap();
        assert_eq!(choose(&path, &any).source, Some(Source::File));
        let line = recover(&path, &text).unwrap();
        assert!(line.contains("not UTF-8 text"), "{line}");
        assert!(fs::read_to_string(&path).unwrap().starts_with("units=1\n"));
        assert_eq!(fs::read(beside(&path, REFUSED)).unwrap(), edited);
    }

    /// The settings' read: a file that does not read and has no good copy
    /// is kept beside the one written over its name, each one of them.
    #[test]
    fn what_did_not_read_is_kept_before_the_defaults_are_written() {
        let root = folder("aside");
        let path = root.join("settings.txt");
        assert_eq!(read_or_set_aside(&path), (None, Vec::new()));
        write(&path, "units=1\n").unwrap();
        let (text, lines) = read_or_set_aside(&path);
        assert!(text.unwrap().starts_with("units=1\n"));
        assert!(lines.is_empty());
        // Its backup is good: read, the file put aside by the recovery.
        fs::write(&path, b"units=2 \xE9\n").unwrap();
        let (text, lines) = read_or_set_aside(&path);
        assert!(text.unwrap().starts_with("units=1\n"));
        assert_eq!(lines.len(), 1, "{lines:?}");
        // No backup, from a build before them.
        let broken: [&[u8]; 2] = [b"units=2 \xE9\n", b"units=3 \xE9\n"];
        for (n, bytes) in broken.into_iter().enumerate() {
            let _ = fs::remove_file(beside(&path, BACKUP));
            fs::write(&path, bytes).unwrap();
            let (text, lines) = read_or_set_aside(&path);
            assert_eq!(text, None);
            assert_eq!(lines.len(), 1, "{lines:?}");
            assert!(!path.exists());
            write(&path, "units=0\n").unwrap();
            let kept = [UNREAD.to_string(), format!("{UNREAD}-1")];
            assert_eq!(fs::read(beside(&path, &kept[n])).unwrap(), bytes);
        }
        // Nothing that opens at all, its backup not text either.
        fs::remove_file(&path).unwrap();
        fs::create_dir_all(&path).unwrap();
        fs::write(beside(&path, BACKUP), b"\xFF").unwrap();
        assert_eq!(read_or_set_aside(&path).0, None);
        assert!(!path.exists());
        assert_eq!(
            fs::read(beside(&path, &format!("{UNREAD}-2"))).unwrap(),
            b"\xFF"
        );
    }

    #[test]
    fn a_failed_write_leaves_the_file_and_backup() {
        let root = folder("failed");
        let path = root.join("career.txt");
        write(&path, CAREER).unwrap();
        // `.new` a folder: the write's first step cannot be made.
        fs::create_dir_all(beside(&path, TEMPORARY)).unwrap();
        let (file, backup) = write_reporting(&path, b"version=2\nbank=1\n");
        assert!(file.is_err());
        assert!(backup.is_none());
        assert_eq!(fs::read(&path).unwrap(), sealed(CAREER.as_bytes()));
        assert_eq!(
            fs::read(beside(&path, BACKUP)).unwrap(),
            sealed(CAREER.as_bytes())
        );
    }
}
