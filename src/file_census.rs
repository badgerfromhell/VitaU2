//! The game files a run opens (ours), for the run log's `files` lines:
//! every path under the game's folder, once a run, lower-cased and relative
//! to it. The runs' lines together say which of the original's files the
//! port reads at all, which a release's copy of the game folder keeps (the
//! rest it can leave out).
//!
//! The device's link wraps the C library's `open` (`build.rs`), which every
//! `std::fs` open goes through; the wrapper notes the path here before it
//! opens. `stat` and directory reads are not opens and are not noted.
//!
//! And the files opened to be read and closed without a byte of them
//! ([`Unread`]), for the `files_unread` lines. A whole-file read the heap has
//! no block for ends that way, and most callers go on without the file and
//! say nothing: run 0449 opened the spinners' 11.7 MB bundle at each preview
//! and drew the stock wheels.

use std::collections::BTreeSet;
use std::sync::Mutex;

/// The game's folder on the card.
pub const ROOT: &str = "ux0:data/nfsu2/";

#[derive(Default)]
pub struct Census {
    seen: BTreeSet<String>,
    new: Vec<String>,
}

impl Census {
    pub const fn new() -> Self {
        Self {
            seen: BTreeSet::new(),
            new: Vec::new(),
        }
    }

    /// `path` opened: true the first time a game file is.
    pub fn note(&mut self, path: &str) -> bool {
        let Some(rest) = relative(path) else {
            return false;
        };
        let key = rest.replace('\\', "/").to_ascii_lowercase();
        if self.seen.contains(&key) {
            return false;
        }
        self.seen.insert(key.clone());
        self.new.push(key);
        true
    }

    /// The files first opened since the last call, in order.
    pub fn take(&mut self) -> Vec<String> {
        std::mem::take(&mut self.new)
    }

    pub fn seen(&self) -> usize {
        self.seen.len()
    }
}

/// `path` relative to [`ROOT`], matched without case; none outside it.
pub fn relative(path: &str) -> Option<&str> {
    let head = path.get(..ROOT.len())?;
    head.eq_ignore_ascii_case(ROOT)
        .then(|| path[ROOT.len()..].trim_start_matches('/'))
        .filter(|rest| !rest.is_empty())
}

/// The paths in lines of at most `per_line`.
pub fn lines(paths: &[String], per_line: usize) -> Vec<String> {
    paths
        .chunks(per_line.max(1))
        .map(|chunk| chunk.join(" "))
        .collect()
}

/// The game files closed unread since the last line. Kept in place: it is
/// noted as the heap refuses, so it asks the heap for nothing.
pub struct Unread {
    paths: [[u8; Unread::BYTES]; Unread::KEPT],
    lens: [usize; Unread::KEPT],
    count: usize,
}

impl Unread {
    /// The paths kept for a line, the first of them; the rest are counted.
    pub const KEPT: usize = 8;
    /// A path's bytes kept, its last.
    const BYTES: usize = 64;

    pub const fn new() -> Self {
        Self {
            paths: [[0; Self::BYTES]; Self::KEPT],
            lens: [0; Self::KEPT],
            count: 0,
        }
    }

    /// `path` closed unread, one of the game's.
    pub fn note(&mut self, path: &[u8]) {
        let inside =
            path.len() > ROOT.len() && path[..ROOT.len()].eq_ignore_ascii_case(ROOT.as_bytes());
        if !inside {
            return;
        }
        if self.count < Self::KEPT {
            let rest = &path[ROOT.len()..];
            let rest = &rest[rest.len().saturating_sub(Self::BYTES)..];
            self.paths[self.count][..rest.len()].copy_from_slice(rest);
            self.lens[self.count] = rest.len();
        }
        self.count += 1;
    }

    /// The line for those noted since the last call, if any.
    pub fn take(&mut self) -> Option<String> {
        let count = std::mem::take(&mut self.count);
        if count == 0 {
            return None;
        }
        let paths = self
            .paths
            .iter()
            .zip(self.lens)
            .take(count)
            .map(|(path, len)| String::from_utf8_lossy(&path[..len]).to_ascii_lowercase())
            .collect::<Vec<_>>();
        Some(format!(
            "{count} opened and closed with nothing read: {}",
            paths.join(" ")
        ))
    }
}

static UNREAD: Mutex<Unread> = Mutex::new(Unread::new());

/// [`Unread::note`] on the run's; the close wrapper's call.
pub fn closed_unread(path: &[u8]) {
    if let Ok(mut unread) = UNREAD.lock() {
        unread.note(path);
    }
}

/// [`Unread::take`] on the run's.
pub fn take_unread() -> Option<String> {
    UNREAD.lock().ok()?.take()
}

static CENSUS: Mutex<Census> = Mutex::new(Census::new());

/// The wrapper's call: never panics, as it runs inside the C library's
/// `open` on any thread.
pub fn note(path: &str) {
    if relative(path).is_none() {
        return;
    }
    if let Ok(mut census) = CENSUS.lock() {
        census.note(path);
    }
}

/// The new files since the last call, and how many the run has opened.
pub fn take() -> (Vec<String>, usize) {
    match CENSUS.lock() {
        Ok(mut census) => {
            let new = census.take();
            (new, census.seen())
        }
        Err(_) => (Vec::new(), 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file closed with nothing read is named, one of ours or a ninth is
    /// not, and each line starts anew.
    #[test]
    fn a_file_closed_unread_is_named() {
        let mut unread = Unread::new();
        assert_eq!(unread.take(), None);
        unread.note(b"ux0:data/nfsu2/CARS/WHEELS/GEOMETRY_SPINNER.BIN");
        unread.note(concat!(env!("NFSU2_DATA_ROOT"), "/settings.txt").as_bytes());
        assert_eq!(
            unread.take().as_deref(),
            Some("1 opened and closed with nothing read: cars/wheels/geometry_spinner.bin")
        );
        assert_eq!(unread.take(), None);
        for _ in 0..Unread::KEPT + 3 {
            unread.note(b"ux0:data/nfsu2/A.BIN");
        }
        let line = unread.take().expect("a line");
        assert!(line.starts_with("11 opened"), "{line}");
        assert_eq!(line.matches("a.bin").count(), Unread::KEPT);
        let long = [ROOT.as_bytes(), &[b'x'; 200], b".BIN"].concat();
        unread.note(&long);
        assert!(unread.take().expect("a line").ends_with("xx.bin"));
    }

    #[test]
    fn a_game_file_is_noted_once_and_nothing_outside_the_folder() {
        let mut census = Census::new();
        assert!(census.note("ux0:data/nfsu2/GLOBAL/GlobalB.lzc"));
        assert!(!census.note("UX0:DATA/NFSU2/global/globalb.LZC"));
        assert!(!census.note(concat!(env!("NFSU2_DATA_ROOT"), "/settings.txt")));
        assert!(!census.note("ux0:data/nfsu2"));
        assert!(!census.note("ux0:data/nfsu2/"));
        assert!(census.note("ux0:data/nfsu2/CARS\\MIATA/GEOMETRY.BIN"));
        assert_eq!(
            census.take(),
            ["global/globalb.lzc", "cars/miata/geometry.bin"]
        );
        assert!(census.take().is_empty());
        assert_eq!(census.seen(), 2);
        assert!(census.note("ux0:data/nfsu2/TRACKS/STREAML4RA.BUN"));
        assert_eq!(
            lines(&census.take(), 2),
            ["tracks/streaml4ra.bun".to_string()]
        );
        let many: Vec<String> = (0..5).map(|n| n.to_string()).collect();
        assert_eq!(lines(&many, 2), ["0 1", "2 3", "4"]);
    }
}
