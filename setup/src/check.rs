//! The game folder against the known 1.2 install: sizes and SHA-1s.

use crate::files;
use crate::known_files::{Known, FILES, UNUSED, VERSION_FILE, VERSION_SHA1};
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

/// A known file as found.
#[derive(Clone, Debug)]
pub struct Found {
    pub size: u64,
    pub sha1: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Version {
    /// The 1.2 patch's front end.
    V12,
    /// Another front end: 1.0, or modded.
    Other,
    Missing,
}

#[derive(Clone, Debug)]
pub struct Report {
    /// Each of `FILES`, as found (`None`: missing).
    pub found: Vec<Option<Found>>,
    pub version: Version,
    /// Indices into `FILES`.
    pub differing: Vec<usize>,
    pub missing: Vec<usize>,
    /// PC-only mods found (ignored by the port).
    pub mods: Vec<String>,
    /// Files no known install has (ignored).
    pub extras: Vec<String>,
    /// Missing files the port cannot start without.
    pub fatal: Vec<String>,
    /// Bytes of the known files present.
    pub bytes: u64,
    /// The SHA-1 of every known file's path and SHA-1: names this content.
    pub source_id: String,
}

impl Report {
    /// The install matches the known 1.2 one.
    pub fn clean(&self) -> bool {
        self.version == Version::V12 && self.differing.is_empty() && self.missing.is_empty()
    }

    pub fn usable(&self) -> bool {
        self.fatal.is_empty()
    }

    /// The report as lines for the log and the console.
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        let present = self.found.iter().filter(|f| f.is_some()).count();
        let optional = FILES
            .iter()
            .zip(&self.found)
            .filter(|(k, f)| k.class == 'O' && f.is_none())
            .count();
        out.push(format!(
            "Known files: {} present ({}), {} matching, {} differing, {} missing{}.",
            present,
            files::gb(self.bytes),
            present - self.differing.len(),
            self.differing.len(),
            self.missing.len(),
            if optional > 0 {
                format!("; {optional} optional file(s) absent")
            } else {
                String::new()
            }
        ));
        out.push(match self.version {
            Version::V12 => format!("Version: 1.2 ({VERSION_FILE} matches the 1.2 patch)."),
            Version::Other => format!(
                "Version: not the known 1.2 ({VERSION_FILE} differs: version 1.0, or modded). Untested."
            ),
            Version::Missing => format!("Version: unknown ({VERSION_FILE} is missing)."),
        });
        for &i in &self.differing {
            let f = self.found[i].as_ref().unwrap();
            let k = &FILES[i];
            out.push(format!(
                "  differs: {} ({} bytes, expected {})",
                k.path, f.size, k.size
            ));
        }
        for &i in &self.missing {
            out.push(format!("  missing: {}", FILES[i].path));
        }
        if !self.mods.is_empty() {
            out.push(format!(
                "PC-only mods found, ignored by the port: {}",
                self.mods.join(", ")
            ));
        }
        if !self.extras.is_empty() {
            let shown: Vec<&str> = self.extras.iter().take(12).map(String::as_str).collect();
            out.push(format!(
                "{} file(s) no known install has, ignored: {}{}",
                self.extras.len(),
                shown.join(", "),
                if self.extras.len() > shown.len() {
                    ", ..."
                } else {
                    ""
                }
            ));
        }
        for f in &self.fatal {
            out.push(format!("Required and missing: {f}"));
        }
        out
    }
}

/// The known files present in `game`: all of them, and the played movies
/// (no hashing).
pub fn present_bytes(game: &Path) -> (u64, u64) {
    let (mut all, mut movies) = (0, 0);
    for k in FILES {
        if let Ok(m) = std::fs::metadata(files::join(game, k.path)) {
            all += m.len();
            if matches!(k.class, 'M' | 'O') {
                movies += m.len();
            }
        }
    }
    (all, movies)
}

/// Hashes every known file of `game`. `progress` gets the fraction done
/// and the file being read; `None` when cancelled.
pub fn run(
    game: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32, &str),
) -> Result<Option<Report>, String> {
    let total: u64 = FILES
        .iter()
        .filter_map(|k| std::fs::metadata(files::join(game, k.path)).ok())
        .map(|m| m.len())
        .sum::<u64>()
        .max(1);
    let next = AtomicUsize::new(0);
    let done = AtomicU64::new(0);
    let current = Mutex::new(String::new());
    let found: Mutex<Vec<Option<Found>>> = Mutex::new(vec![None; FILES.len()]);
    let error: Mutex<Option<String>> = Mutex::new(None);
    let threads = std::thread::available_parallelism()
        .map_or(2, |n| n.get())
        .clamp(1, 4);
    let workers_left = AtomicUsize::new(threads);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= FILES.len() || cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let k: &Known = &FILES[i];
                    let path = files::join(game, k.path);
                    if !path.is_file() {
                        continue;
                    }
                    *current.lock().unwrap() = k.path.to_string();
                    match files::sha1_file(&path, cancel, &mut |n| {
                        done.fetch_add(n, Ordering::Relaxed);
                    }) {
                        Ok(Some((sha1, size))) => {
                            found.lock().unwrap()[i] = Some(Found { size, sha1 })
                        }
                        Ok(None) => break,
                        Err(e) => {
                            *error.lock().unwrap() = Some(format!("{}: {e}", path.display()));
                            cancel_local(&next);
                            break;
                        }
                    }
                }
                workers_left.fetch_sub(1, Ordering::Relaxed);
            });
        }
        while workers_left.load(Ordering::Relaxed) > 0 {
            let fraction = done.load(Ordering::Relaxed) as f32 / total as f32;
            let name = current.lock().unwrap().clone();
            progress(fraction.min(1.0), &name);
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    if let Some(e) = error.into_inner().unwrap() {
        return Err(format!("could not read {e}"));
    }
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    progress(1.0, "");
    let found = found.into_inner().unwrap();
    Ok(Some(report(game, found)))
}

/// Stops the other workers taking files.
fn cancel_local(next: &AtomicUsize) {
    next.store(usize::MAX / 2, Ordering::Relaxed);
}

fn report(game: &Path, found: Vec<Option<Found>>) -> Report {
    let mut differing = Vec::new();
    let mut missing = Vec::new();
    let mut bytes = 0;
    let mut id = String::new();
    for (i, (k, f)) in FILES.iter().zip(&found).enumerate() {
        match f {
            Some(f) => {
                bytes += f.size;
                if f.sha1 != k.sha1 || f.size != k.size {
                    differing.push(i);
                }
                id.push_str(&format!("{} {}\n", k.path.to_lowercase(), f.sha1));
            }
            None if k.class != 'O' => missing.push(i),
            None => {}
        }
    }
    let version = match FILES
        .iter()
        .position(|k| k.path.eq_ignore_ascii_case(VERSION_FILE))
        .and_then(|i| found[i].as_ref())
    {
        Some(f) if f.sha1 == VERSION_SHA1 => Version::V12,
        Some(_) => Version::Other,
        None => Version::Missing,
    };
    let known: HashSet<String> = FILES
        .iter()
        .map(|k| k.path.to_lowercase())
        .chain(UNUSED.iter().map(|u| u.to_lowercase()))
        .collect();
    let mut mods = Vec::new();
    let mut extras = Vec::new();
    let (mut scripts, mut plugins) = (0, Vec::new());
    for (rel, _) in files::walk(game) {
        let lower = rel.to_lowercase();
        if lower.starts_with("scripts/") {
            scripts += 1;
            if lower.ends_with(".asi") {
                plugins.push(rel["scripts/".len()..].to_string());
            }
            continue;
        }
        if lower == "dinput8.dll" || (!lower.contains('/') && lower.ends_with(".asi")) {
            mods.push(rel.clone());
            continue;
        }
        if !known.contains(&lower) {
            extras.push(rel);
        }
    }
    if scripts > 0 {
        let names = if plugins.is_empty() {
            String::new()
        } else {
            format!(": {}", plugins.join(", "))
        };
        mods.push(format!("scripts\\ ({scripts} files{names})"));
    }
    let fatal = crate::detect::REQUIRED
        .iter()
        .filter(|rel| !files::join(game, rel).is_file())
        .map(|rel| rel.to_string())
        .collect();
    Report {
        found,
        version,
        differing,
        missing,
        mods,
        extras,
        fatal,
        bytes,
        source_id: files::sha1_bytes(id.as_bytes()),
    }
}
