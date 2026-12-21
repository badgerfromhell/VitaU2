//! The game files a run opens (ours), for the run log's `files` lines:
//! every path under the game's folder, once a run, lower-cased and relative
//! to it. The runs' lines together say which of the original's files the
//! port reads at all, which a release's copy of the game folder keeps (the
//! rest it can leave out).
//!
//! The device's link wraps the C library's `open` (`build.rs`), which every
//! `std::fs` open goes through; the wrapper notes the path here before it
//! opens. `stat` and directory reads are not opens and are not noted.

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
