//! The run: copy, cook, the app, saves, notes and the manifest, into the
//! output folder only. Every step can be stopped between (and inside)
//! files; what was finished stays in the manifest, so the next run resumes.

use crate::check;
use crate::cook::{self, Cook};
use crate::files;
use crate::known_files::FILES;
use crate::manifest::Manifest;
use crate::notes;
use crate::saves::{self, Profile};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

pub const BUILD: &str = env!("SETUP_BUILD_LABEL");
pub const COOK_DIR: &str = env!("SETUP_COOK_DIR");
pub const MOVIE_DIR: &str = env!("SETUP_MOVIE_DIR");
pub const GAME_DIR: &str = "ux0/data/nfsu2";
/// The port's own data folder (`build.rs`): `ux0/data/NFSU2PORT` in the
/// public build, `ux0/data/NFSU2VITA` in the development one.
pub const DATA_DIR: &str = env!("SETUP_DATA_DIR");
pub const SAVE_DIR: &str = concat!(env!("SETUP_DATA_DIR"), "/save");
pub const IMAGE_DIR: &str = concat!(env!("SETUP_DATA_DIR"), "/image");
/// The public build keeps one log, its last run's, with the user's folder
/// written as `%USERPROFILE%`; the development build appends every run.
pub const PUBLIC: bool = cfg!(feature = "public");
/// The app's name as players read it, and the setup's file names' stem:
/// the public build's are VitaU2.
pub const APP_NAME: &str = env!("NFSU2_APP_NAME");
pub const APP_FILE: &str = env!("NFSU2_APP_FILE");
pub const VPK_NAME: &str = concat!(env!("NFSU2_APP_FILE"), ".vpk");
pub const LOG: &str = "setup-log.txt";
const TMP: &str = ".setup-tmp";

pub static VPK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/app.vpk"));
static FFMPEG_ZST: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ffmpeg.exe.zst"));
static FFMPEG_LICENSE: &str = include_str!(concat!(env!("OUT_DIR"), "/ffmpeg-LICENSE.txt"));
static FFMPEG_SOURCE: &str = include_str!(concat!(env!("OUT_DIR"), "/ffmpeg-SOURCE.txt"));
/// The port's licence (the GPL) and the app's third-party notices, empty
/// in a development build without them (`build.rs`).
pub static PORT_LICENSE: &str = include_str!(concat!(env!("OUT_DIR"), "/LICENSE.txt"));
pub static VPK_NOTICES: &str = include_str!(concat!(env!("OUT_DIR"), "/vpk-third-party.txt"));

/// The reference cook's sizes (regions A, B, C, F, G; then D) and the
/// movies', for the space estimate.
pub const COOK_BYTES: u64 = 853_575_990 + 487_086_111;
pub const MOVIE_BYTES: u64 = 248_157_672;
pub const MARGIN: u64 = 256 << 20;
/// The stream excerpts' bytes (`STREAML4R*.vsx`, 144 MiB on the reference
/// install), with room.
pub const EXCERPT_BYTES: u64 = 160 << 20;

/// A region stream the cook's excerpt stands in for (`vita_stream`): left
/// out of the copy when the world is cooked.
pub fn is_excerpted_stream(path: &str) -> bool {
    ["A", "B", "C", "D", "F", "G"]
        .iter()
        .any(|r| path.eq_ignore_ascii_case(&format!("TRACKS/STREAML4R{r}.BUN")))
}

/// The six excerpted streams' bytes on the reference install.
pub fn stream_bytes() -> u64 {
    FILES
        .iter()
        .filter(|k| is_excerpted_stream(k.path))
        .map(|k| k.size)
        .sum()
}

pub fn has_ffmpeg() -> bool {
    !FFMPEG_ZST.is_empty()
}

/// The bytes the output needs: what is not already there.
pub fn space_needed(
    game_bytes: u64,
    movie_source: u64,
    game_files: bool,
    movies: bool,
    present: u64,
) -> u64 {
    // The streams and the played movies are left out of the copy when
    // their cooks stand in for them.
    let left_out = stream_bytes() + if movies { movie_source } else { 0 };
    let total = if game_files {
        game_bytes.saturating_sub(left_out)
    } else {
        0
    } + COOK_BYTES
        + EXCERPT_BYTES
        + if movies { movie_bytes(movie_source) } else { 0 }
        + VPK.len() as u64;
    total.saturating_sub(present) + MARGIN
}

/// The played VP6s' bytes on the reference install; the cook's output
/// scales with them (FMVOpening, on a retail install, adds about 14 MB).
pub const MOVIE_SOURCE_BYTES: u64 = 238_979_948;

/// The movie cook's size for `source` bytes of played VP6, with 5% to spare.
pub fn movie_bytes(source: u64) -> u64 {
    let scaled = (MOVIE_BYTES as u128 * source.max(MOVIE_SOURCE_BYTES) as u128
        / MOVIE_SOURCE_BYTES as u128) as u64;
    scaled + scaled / 20
}

#[derive(Clone, Debug)]
pub struct Options {
    pub game: PathBuf,
    pub out: PathBuf,
    pub game_files: bool,
    pub movies: bool,
    pub saves_dir: Option<PathBuf>,
    pub profiles: Vec<Profile>,
    /// Tests: stop as if cancelled after this many files written.
    pub stop_after_files: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StepState {
    Pending,
    Running,
    Done(String),
    Skipped(String),
    Failed(String),
}

/// What a run reports as it goes.
pub trait Reporter: Send + Sync {
    fn steps(&self, titles: &[String]);
    fn step(&self, index: usize, state: StepState);
    /// Overall fraction, this step's fraction, what is being done.
    fn progress(&self, overall: f32, step: f32, text: &str);
    fn log(&self, line: &str);
}

#[derive(Debug)]
pub enum Stop {
    Cancelled,
    Failed(String),
}

impl From<std::io::Error> for Stop {
    fn from(e: std::io::Error) -> Stop {
        Stop::Failed(e.to_string())
    }
}

impl From<String> for Stop {
    fn from(e: String) -> Stop {
        Stop::Failed(e)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub lines: Vec<String>,
    pub readme: String,
    pub card_bytes: u64,
    pub written: usize,
    pub skipped: usize,
}

const STEPS: [&str; 7] = [
    "Game files",
    "World cook",
    "Movies",
    "The app",
    "PC saves",
    "Notes and licences",
    "Manifest",
];

struct Run<'a> {
    opts: &'a Options,
    rep: &'a dyn Reporter,
    cancel: &'a AtomicBool,
    manifest: Manifest,
    log: Mutex<Option<fs::File>>,
    total: u64,
    done_bytes: u64,
    step: usize,
    step_total: u64,
    step_done: u64,
    step_started: std::time::Instant,
    written: usize,
    skipped: usize,
}

pub fn run(
    opts: &Options,
    report: &check::Report,
    cook: &dyn Cook,
    rep: &dyn Reporter,
    cancel: &AtomicBool,
) -> Result<Summary, Stop> {
    // The folders come from the port's sources at build time; the cook
    // compiled in must agree.
    #[cfg(not(test))]
    if COOK_DIR != crate::record_cook::COOKED_RECORD_DIRECTORY.replacen(':', "/", 1)
        || MOVIE_DIR != crate::movie_mvh::COOKED_MOVIE_DIRECTORY.replacen(':', "/", 1)
    {
        return Err(Stop::Failed(
            "this setup build's card folders disagree with its cook".into(),
        ));
    }
    if let Some(problem) =
        crate::detect::output_problem(&opts.game, &opts.out, opts.saves_dir.as_deref())
    {
        return Err(Stop::Failed(problem));
    }
    fs::create_dir_all(&opts.out)?;
    let log = if PUBLIC {
        fs::File::create(opts.out.join(LOG))?
    } else {
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(opts.out.join(LOG))?
    };
    rep.steps(&STEPS.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    let game_bytes: u64 = report.found.iter().flatten().map(|f| f.size).sum();
    let save_bytes: u64 = opts.profiles.iter().map(|p| p.bytes).sum();
    let movies = opts.movies && has_ffmpeg();
    let total = if opts.game_files { game_bytes } else { 0 }
        + COOK_BYTES
        + if movies { MOVIE_BYTES } else { 0 }
        + VPK.len() as u64
        + save_bytes
        + (1 << 20);
    let mut r = Run {
        opts,
        rep,
        cancel,
        manifest: Manifest::load(&opts.out),
        log: Mutex::new(Some(log)),
        total: total.max(1),
        done_bytes: 0,
        step: 0,
        step_total: 0,
        step_done: 0,
        step_started: std::time::Instant::now(),
        written: 0,
        skipped: 0,
    };
    r.log(&format!(
        "==== {} {APP_FILE}-Setup {} (app {BUILD})",
        now_utc(),
        env!("CARGO_PKG_VERSION")
    ));
    r.log(&format!("game: {}", opts.game.display()));
    r.log(&format!("output: {}", opts.out.display()));
    r.log(&format!(
        "options: game files {}, movies {}, profiles [{}]",
        on(opts.game_files),
        if movies {
            "on"
        } else if opts.movies {
            "off (no ffmpeg in this build)"
        } else {
            "off"
        },
        opts.profiles
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    ));
    for line in report.lines() {
        r.log(&format!("check: {line}"));
    }
    let result = r.all(report, cook, movies);
    // Whatever happened, keep what was finished.
    let _ = r.manifest.save();
    let _ = fs::remove_dir_all(opts.out.join(TMP));
    match &result {
        Ok(_) => r.log("finished"),
        Err(Stop::Cancelled) => r.log("cancelled: the next run resumes from here"),
        Err(Stop::Failed(e)) => r.log(&format!("failed: {e}")),
    }
    result
}

fn on(b: bool) -> &'static str {
    if b {
        "on"
    } else {
        "off"
    }
}

impl Run<'_> {
    fn log(&self, line: &str) {
        self.rep.log(line);
        if let Some(f) = self.log.lock().unwrap().as_mut() {
            if PUBLIC {
                let home = std::env::var_os("USERPROFILE").unwrap_or_default();
                let _ = writeln!(f, "{}", hide_home(line, &home.to_string_lossy()));
            } else {
                let _ = writeln!(f, "{line}");
            }
        }
    }

    fn check_cancel(&self) -> Result<(), Stop> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(Stop::Cancelled)
        } else {
            Ok(())
        }
    }

    fn begin(&mut self, step: usize, weight: u64) {
        self.step = step;
        self.step_total = weight.max(1);
        self.step_done = 0;
        self.step_started = std::time::Instant::now();
        self.rep.step(step, StepState::Running);
        self.log(&format!("-- {}", STEPS[step]));
    }

    fn end(&mut self, state: StepState) {
        self.done_bytes += self.step_total.saturating_sub(self.step_done);
        self.step_done = self.step_total;
        let secs = self.step_started.elapsed().as_secs_f32();
        match &state {
            StepState::Done(s) => self.log(&format!("   done in {secs:.1} s: {s}")),
            StepState::Skipped(s) => self.log(&format!("   skipped: {s}")),
            StepState::Failed(s) => self.log(&format!("   failed: {s}")),
            _ => {}
        }
        self.rep.step(self.step, state);
        self.tick("");
    }

    fn advance(&mut self, bytes: u64, text: &str) {
        let bytes = bytes.min(self.step_total.saturating_sub(self.step_done));
        self.step_done += bytes;
        self.done_bytes += bytes;
        self.tick(text);
    }

    /// Sets this step's progress to `fraction`.
    fn advance_to(&mut self, fraction: f32, text: &str) {
        let target = (self.step_total as f64 * fraction.clamp(0.0, 1.0) as f64) as u64;
        if target > self.step_done {
            let d = target - self.step_done;
            self.advance(d, text);
        } else {
            self.tick(text);
        }
    }

    fn tick(&self, text: &str) {
        self.rep.progress(
            (self.done_bytes as f64 / self.total as f64).min(1.0) as f32,
            (self.step_done as f64 / self.step_total as f64).min(1.0) as f32,
            text,
        );
    }

    fn wrote_one(&mut self) {
        self.written += 1;
        if self
            .opts
            .stop_after_files
            .is_some_and(|n| self.written >= n)
        {
            self.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn all(
        &mut self,
        report: &check::Report,
        cook: &dyn Cook,
        movies: bool,
    ) -> Result<Summary, Stop> {
        let _ = fs::remove_dir_all(self.opts.out.join(TMP));
        // A cook made from other files, or into another folder, is redone.
        let source = &report.source_id;
        if self.manifest.info.get("source") != Some(source)
            || self.manifest.info.get("cook").map(String::as_str) != Some(COOK_DIR)
            || self.manifest.info.get("movies").map(String::as_str) != Some(MOVIE_DIR)
            || self.manifest.info.get("cooker").map(String::as_str) != Some(cook.name())
        {
            if !self.manifest.done.is_empty() {
                self.log("the game files, the cook or its folders differ from the last run: cooking again");
            }
            self.manifest.clear_done("cook-");
            self.manifest.clear_done("movies");
        }
        self.manifest.info.insert("build".into(), BUILD.into());
        self.manifest.info.insert("cook".into(), COOK_DIR.into());
        self.manifest.info.insert("movies".into(), MOVIE_DIR.into());
        self.manifest.info.insert("source".into(), source.clone());
        self.manifest
            .info
            .insert("cooker".into(), cook.name().into());
        self.manifest.info.insert(
            "game".into(),
            match report.version {
                check::Version::V12 => "1.2".into(),
                check::Version::Other => "not the known 1.2 (untested)".into(),
                check::Version::Missing => "unknown".into(),
            },
        );
        self.manifest
            .info
            .insert("setup".into(), env!("CARGO_PKG_VERSION").into());
        self.manifest.save()?;

        self.game_files(report, cook, movies)?;
        self.world(cook)?;
        self.movies(cook, movies)?;
        self.app()?;
        self.saves()?;
        let profiles: Vec<String> = self.opts.profiles.iter().map(|p| p.name.clone()).collect();
        let readme = self.notes(cook, movies, profiles)?;
        self.begin(6, 1);
        self.manifest.prune();
        self.manifest.save()?;
        let card = self.card_bytes();
        self.end(StepState::Done(format!(
            "{} files listed",
            self.manifest.files.len()
        )));
        let mut lines = vec![
            format!("Output: {}", self.opts.out.display()),
            format!("For the card (ux0): {}", files::gb(card)),
            format!(
                "Files written: {}, already there: {}",
                self.written, self.skipped
            ),
        ];
        if !cook.writes() {
            lines.push("This build has no world cook: nothing was cooked.".into());
        }
        if !movies {
            lines.push(
                "The movies were not re-encoded: the game plays the originals in software.".into(),
            );
        }
        for l in &lines {
            self.log(l);
        }
        Ok(Summary {
            lines,
            readme,
            card_bytes: card,
            written: self.written,
            skipped: self.skipped,
        })
    }

    fn card_bytes(&self) -> u64 {
        self.manifest
            .files
            .iter()
            .filter(|(rel, _)| rel.starts_with("ux0/"))
            .map(|(_, e)| e.size)
            .sum()
    }

    fn game_files(
        &mut self,
        report: &check::Report,
        cook: &dyn Cook,
        movies: bool,
    ) -> Result<(), Stop> {
        // The region streams when the world is cooked (their excerpts stand
        // in), the played movies when they are re-encoded; a movie whose
        // cook fails is copied after the cook.
        let left_out = |k: &crate::known_files::Known| {
            (cook.writes() && is_excerpted_stream(k.path)) || (movies && k.class == 'M')
        };
        let list: Vec<(usize, &check::Found)> = report
            .found
            .iter()
            .enumerate()
            .filter_map(|(i, f)| f.as_ref().map(|f| (i, f)))
            .collect();
        let weight: u64 = list
            .iter()
            .filter(|(i, _)| !left_out(&FILES[*i]))
            .map(|(_, f)| f.size)
            .sum();
        if !self.opts.game_files {
            self.begin(0, 0);
            self.end(StepState::Skipped("not chosen".into()));
            return Ok(());
        }
        self.begin(0, weight);
        let (mut copied, mut kept, mut left) = (0, 0, 0);
        for (i, found) in list {
            self.check_cancel()?;
            let k = &FILES[i];
            let rel = format!("{GAME_DIR}/{}", k.path);
            if left_out(k) {
                // An earlier run's copy goes, so the card is not given it.
                let _ = fs::remove_file(files::join(&self.opts.out, &rel));
                self.manifest.files.remove(&rel);
                left += 1;
                continue;
            }
            let src = files::join(&self.opts.game, k.path);
            if self.copy(&src, &rel, Some((&found.sha1, found.size)), k.path)? {
                copied += 1;
            } else {
                kept += 1;
            }
        }
        self.end(StepState::Done(format!(
            "{copied} copied, {kept} already there, {left} left out (their cooks stand in)"
        )));
        Ok(())
    }

    /// Copies `src` to `rel` unless it is already there; true when copied.
    fn copy(
        &mut self,
        src: &Path,
        rel: &str,
        expect: Option<(&str, u64)>,
        text: &str,
    ) -> Result<bool, Stop> {
        let dest = self.dest(rel)?;
        // The manifest's entry still matches the file, and the source.
        if let (Some(entry), Some((sha1, size))) = (self.manifest.matches(rel), expect) {
            if entry.sha1 == sha1 && entry.size == size {
                self.skipped += 1;
                self.advance(size, text);
                return Ok(false);
            }
        }
        // No entry (a stop before the manifest was saved): the file decides.
        if let Some((sha1, size)) = expect {
            if fs::metadata(&dest).is_ok_and(|m| m.len() == size) {
                if let Some((have, _)) = files::sha1_file(&dest, self.cancel, &mut |_| {})? {
                    if have == sha1 {
                        self.manifest.record(rel, sha1)?;
                        self.skipped += 1;
                        self.advance(size, text);
                        return Ok(false);
                    }
                }
                self.check_cancel()?;
            }
        }
        let part = part_of(&dest);
        let result = self.copy_bytes(src, &part, text);
        let sha1 = match result {
            Ok(sha1) => sha1,
            Err(e) => {
                let _ = fs::remove_file(&part);
                return Err(e);
            }
        };
        if let Some((want, _)) = expect {
            if sha1 != want {
                let _ = fs::remove_file(&part);
                return Err(Stop::Failed(format!(
                    "{} changed since the check; run the setup again",
                    src.display()
                )));
            }
        }
        fs::rename(&part, &dest)?;
        self.manifest.record(rel, &sha1)?;
        self.wrote_one();
        Ok(true)
    }

    fn copy_bytes(&mut self, src: &Path, part: &Path, text: &str) -> Result<String, Stop> {
        use sha1::{Digest, Sha1};
        let mut input = fs::File::open(src).map_err(|e| format!("{}: {e}", src.display()))?;
        let mut output = fs::File::create(part).map_err(|e| format!("{}: {e}", part.display()))?;
        let mut hasher = Sha1::new();
        let mut buf = vec![0u8; files::BUFFER];
        loop {
            self.check_cancel()?;
            let n = input
                .read(&mut buf)
                .map_err(|e| format!("{}: {e}", src.display()))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            output
                .write_all(&buf[..n])
                .map_err(|e| format!("{}: {e}", part.display()))?;
            self.advance(n as u64, text);
        }
        // No flush to the disk per file: it made the copy several times
        // slower on a hard disk. A stop (cancel, crash, kill) leaves the
        // system's cache to write it; only a power cut could lose data, and
        // the manifest is saved last.
        drop(output);
        Ok(files::hex(&hasher.finalize()))
    }

    /// Writes `bytes` to `rel` unless it already holds them; true when written.
    fn write(&mut self, rel: &str, bytes: &[u8]) -> Result<bool, Stop> {
        let sha1 = files::sha1_bytes(bytes);
        let dest = self.dest(rel)?;
        if self.manifest.matches(rel).is_some_and(|e| e.sha1 == sha1)
            || fs::read(&dest).is_ok_and(|have| have == bytes)
        {
            if self.manifest.matches(rel).is_none() {
                self.manifest.record(rel, &sha1)?;
            }
            self.skipped += 1;
            return Ok(false);
        }
        let part = part_of(&dest);
        fs::write(&part, bytes).map_err(|e| format!("{}: {e}", part.display()))?;
        fs::rename(&part, &dest)?;
        self.manifest.record(rel, &sha1)?;
        self.wrote_one();
        Ok(true)
    }

    /// The output path for `rel`, its folder made. `rel` is the setup's own
    /// name for the file, never one with `..` or a drive.
    fn dest(&self, rel: &str) -> Result<PathBuf, Stop> {
        if rel
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == "..")
            || rel.contains(':')
            || rel.contains('\\')
        {
            return Err(Stop::Failed(format!("refused to write {rel}")));
        }
        let dest = files::join(&self.opts.out, rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        Ok(dest)
    }

    /// Records every file under `dir` (relative to the output) that the
    /// manifest does not list as it is.
    fn record_tree(&mut self, dir: &str) -> Result<usize, Stop> {
        let mut n = 0;
        for (rel, _) in files::walk(&files::join(&self.opts.out, dir)) {
            if rel.ends_with(".part") || rel.ends_with(".tmp") {
                continue;
            }
            let full = format!("{dir}/{rel}");
            if self.manifest.matches(&full).is_none() {
                let path = files::join(&self.opts.out, &full);
                let Some((sha1, _)) = files::sha1_file(&path, self.cancel, &mut |_| {})? else {
                    return Err(Stop::Cancelled);
                };
                self.manifest.record(&full, &sha1)?;
                self.written += 1;
                n += 1;
            }
        }
        Ok(n)
    }

    fn world(&mut self, cook: &dyn Cook) -> Result<(), Stop> {
        let regions = cook.regions();
        self.begin(1, COOK_BYTES);
        self.log(&format!("   cook: {}", cook.name()));
        // A region is done as `cook-L4RA:<fingerprint>`; its files are the
        // ones named by that fingerprint (`rec-NNN-<fingerprint>.vrec`). One
        // of them changed or gone, and the region is cooked again.
        for marker in self.manifest.done.clone() {
            let Some(rest) = marker.strip_prefix("cook-") else {
                continue;
            };
            let intact = rest.split_once(':').is_some_and(|(region, fp)| {
                let tag = format!("-{fp}.");
                let excerpt = format!("{COOK_DIR}/STREAM{region}.vsx");
                self.manifest.matches(&excerpt).is_some()
                    && self
                        .manifest
                        .files
                        .keys()
                        .filter(|rel| {
                            rel.starts_with(&format!("{COOK_DIR}/")) && rel.contains(&tag)
                        })
                        .all(|rel| self.manifest.matches(rel).is_some())
            });
            if !intact {
                self.log(&format!(
                    "   {}: its cooked files changed or are missing: cooking it again",
                    rest.split(':').next().unwrap_or(rest)
                ));
                self.manifest.done.retain(|d| *d != marker);
            }
        }
        let cook_dir = files::join(&self.opts.out, COOK_DIR);
        fs::create_dir_all(&cook_dir)?;
        let share = 1.0 / regions.len().max(1) as f32;
        let (mut cooked, mut failed) = (0, 0);
        for (n, (region, label)) in regions.iter().enumerate() {
            self.check_cancel()?;
            let key = format!("cook-{region}:");
            let base = n as f32 * share;
            if self.manifest.done.iter().any(|d| d.starts_with(&key)) {
                self.log(&format!("   {region} ({label}): already cooked"));
                self.advance_to(base + share, label);
                continue;
            }
            let text = format!("{region}, {label}");
            let last = Mutex::new((0.0f32, String::new()));
            let progress = |f: f32, what: &str| {
                *last.lock().unwrap() = (f, what.to_string());
            };
            // The cook reports through `last`; this thread relays it.
            let result = std::thread::scope(|s| {
                let handle = s.spawn(|| {
                    cook.cook_region(&self.opts.game, region, &cook_dir, &progress, self.cancel)
                });
                while !handle.is_finished() {
                    let (f, what) = last.lock().unwrap().clone();
                    let shown = if what.is_empty() {
                        text.clone()
                    } else {
                        format!("{text}: {what}")
                    };
                    self.advance_to(base + share * f, &shown);
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                handle
                    .join()
                    .unwrap_or_else(|_| Err("the cook stopped unexpectedly".into()))
            });
            match result {
                Ok(done) => {
                    let files = if cook.writes() {
                        self.record_tree(COOK_DIR)?
                    } else {
                        0
                    };
                    self.log(&format!(
                        "   {region} ({label}): {}; {files} new files",
                        done.note
                    ));
                    for f in &done.failures {
                        self.log(&format!("   {region}: record not cooked: {f}"));
                    }
                    // Records the Vita must cook itself need the stream.
                    if cook.writes() && !done.failures.is_empty() {
                        let path = format!("TRACKS/STREAM{region}.BUN");
                        let src = files::join(&self.opts.game, &path);
                        self.copy(&src, &format!("{GAME_DIR}/{path}"), None, &path)?;
                        self.log(&format!("   {region}: its stream copied for them"));
                    }
                    // A stub's pass is not a cook, and a region with records
                    // missing is tried again by the next run.
                    if let (true, true, Some(fp)) =
                        (cook.writes(), done.failures.is_empty(), done.fingerprint)
                    {
                        self.manifest.set_done(&format!("{key}{fp:016X}"))?;
                    }
                    failed += done.failures.len();
                    cooked += 1;
                }
                Err(_) if self.cancel.load(Ordering::Relaxed) => return Err(Stop::Cancelled),
                Err(e) => {
                    self.end(StepState::Failed(format!("{region}: {e}")));
                    return Err(Stop::Failed(format!(
                        "the world cook, {region} ({label}): {e}"
                    )));
                }
            }
        }
        let note = if cook.writes() {
            let mut n = format!(
                "{cooked} regions cooked, {} already there",
                regions.len() - cooked
            );
            if failed > 0 {
                n.push_str(&format!(
                    "; {failed} records did not cook (the Vita cooks them itself from the stream, slowly; see the log)"
                ));
            }
            n
        } else {
            "no cook in this build: nothing written".to_string()
        };
        self.end(StepState::Done(note));
        Ok(())
    }

    fn movies(&mut self, cook: &dyn Cook, movies: bool) -> Result<(), Stop> {
        if !self.opts.movies {
            self.begin(2, 0);
            self.end(StepState::Skipped(
                "not chosen: the game plays the original movies".into(),
            ));
            return Ok(());
        }
        if !movies {
            self.begin(2, 0);
            self.end(StepState::Skipped(
                "no ffmpeg in this setup build: the game plays the original movies".into(),
            ));
            return Ok(());
        }
        self.begin(2, MOVIE_BYTES);
        let lost = self
            .manifest
            .files
            .keys()
            .filter(|rel| rel.starts_with(&format!("{MOVIE_DIR}/")))
            .any(|rel| self.manifest.matches(rel).is_none());
        if lost {
            self.manifest.clear_done("movies");
        }
        if self.manifest.is_done("movies") {
            self.end(StepState::Done("already there".into()));
            return Ok(());
        }
        self.advance_to(0.0, "unpacking ffmpeg");
        let tmp = self.dest(&format!("{TMP}/ffmpeg.exe"))?;
        {
            let file = fs::File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
            zstd::stream::copy_decode(FFMPEG_ZST, file)
                .map_err(|e| format!("unpacking ffmpeg: {e}"))?;
        }
        let movie_dir = files::join(&self.opts.out, MOVIE_DIR);
        fs::create_dir_all(&movie_dir)?;
        let last = Mutex::new((0.0f32, String::new()));
        let progress = |f: f32, what: &str| {
            *last.lock().unwrap() = (f, what.to_string());
        };
        let result = std::thread::scope(|s| {
            let handle = s.spawn(|| {
                cook.cook_movies(&self.opts.game, &tmp, &movie_dir, &progress, self.cancel)
            });
            while !handle.is_finished() {
                let (f, what) = last.lock().unwrap().clone();
                self.advance_to(f, &format!("movies: {what}"));
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            handle
                .join()
                .unwrap_or_else(|_| Err("the movie cook stopped unexpectedly".into()))
        });
        let _ = fs::remove_file(&tmp);
        let _ = fs::remove_dir(self.opts.out.join(TMP));
        match result {
            Ok(done) => {
                let n = if cook.writes() {
                    self.record_tree(MOVIE_DIR)?
                } else {
                    0
                };
                for f in &done.failures {
                    self.log(&format!(
                        "   movie not cooked (the Vita plays its VP6): {f}"
                    ));
                }
                // A played movie with no cook: its original, which the
                // game-files step left out.
                if cook.writes() && self.opts.game_files {
                    let movie_dir = files::join(&self.opts.out, MOVIE_DIR);
                    let cooked: Vec<String> = fs::read_dir(&movie_dir)
                        .map(|entries| {
                            entries
                                .flatten()
                                .map(|e| e.file_name().to_string_lossy().to_ascii_lowercase())
                                .collect()
                        })
                        .unwrap_or_default();
                    for k in FILES.iter().filter(|k| k.class == 'M') {
                        let src = files::join(&self.opts.game, k.path);
                        let stem = Path::new(k.path)
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_ascii_lowercase())
                            .unwrap_or_default();
                        if src.is_file() && !cooked.contains(&format!("{stem}.mvh")) {
                            self.copy(&src, &format!("{GAME_DIR}/{}", k.path), None, k.path)?;
                            self.log(&format!("   {}: its original copied", k.path));
                        }
                    }
                }
                if cook.writes() && done.failures.is_empty() {
                    self.manifest.set_done("movies")?;
                }
                self.end(StepState::Done(format!("{}; {n} new files", done.note)));
                Ok(())
            }
            Err(_) if self.cancel.load(Ordering::Relaxed) => Err(Stop::Cancelled),
            Err(e) => {
                self.end(StepState::Failed(e.clone()));
                Err(Stop::Failed(format!("the movie cook: {e}")))
            }
        }
    }

    fn app(&mut self) -> Result<(), Stop> {
        self.begin(3, VPK.len() as u64);
        if VPK.is_empty() {
            self.end(StepState::Failed("this setup build carries no app".into()));
            return Err(Stop::Failed("this setup build carries no app".into()));
        }
        let wrote = self.write(VPK_NAME, VPK)?;
        self.end(StepState::Done(if wrote {
            format!("{VPK_NAME} written ({BUILD})")
        } else {
            format!("{VPK_NAME} already there ({BUILD})")
        }));
        Ok(())
    }

    fn saves(&mut self) -> Result<(), Stop> {
        let bytes: u64 = self.opts.profiles.iter().map(|p| p.bytes).sum();
        let (Some(dir), false) = (self.opts.saves_dir.clone(), self.opts.profiles.is_empty())
        else {
            self.begin(4, 0);
            self.end(StepState::Skipped("no PC profiles chosen".into()));
            return Ok(());
        };
        self.begin(4, bytes);
        let (mut copied, mut kept) = (0, 0);
        for profile in self.opts.profiles.clone() {
            for (src, rel) in saves::files(&dir, &profile) {
                self.check_cancel()?;
                // The PC file is opened for reading only; its hash first, to
                // compare with what is there.
                let Some((sha1, size)) = files::sha1_file(&src, self.cancel, &mut |_| {})? else {
                    return Err(Stop::Cancelled);
                };
                let rel = format!("{SAVE_DIR}/{rel}");
                if self.copy(&src, &rel, Some((&sha1, size)), &profile.name)? {
                    copied += 1;
                } else {
                    kept += 1;
                }
            }
            self.log(&format!(
                "   {}: the profile and {} cover(s)",
                profile.name,
                profile.covers()
            ));
        }
        self.end(StepState::Done(format!(
            "{copied} files copied, {kept} already there"
        )));
        Ok(())
    }

    fn notes(
        &mut self,
        cook: &dyn Cook,
        movies: bool,
        profiles: Vec<String>,
    ) -> Result<String, Stop> {
        self.begin(5, 1 << 20);
        self.write(
            &format!("{SAVE_DIR}/{}", crate::save_manual::FILE),
            crate::save_manual::TEXT.as_bytes(),
        )?;
        self.write(
            &format!("{IMAGE_DIR}/README.txt"),
            notes::image_readme().as_bytes(),
        )?;
        let ffmpeg = has_ffmpeg().then_some((FFMPEG_LICENSE, FFMPEG_SOURCE));
        for (name, text) in notes::licenses(PORT_LICENSE, VPK_NOTICES, ffmpeg) {
            self.write(&format!("licenses/{name}"), text.as_bytes())?;
        }
        let movies_there = movies
            || self
                .manifest
                .files
                .keys()
                .any(|rel| rel.starts_with(&format!("{MOVIE_DIR}/")));
        let readme = notes::readme(&notes::ReadmeInfo {
            build: BUILD.into(),
            cook_dir: COOK_DIR.into(),
            movie_dir: MOVIE_DIR.into(),
            game_files: self.opts.game_files
                || self
                    .manifest
                    .files
                    .keys()
                    .any(|rel| rel.starts_with(GAME_DIR)),
            movies: movies_there,
            world_cooked: cook.writes(),
            profiles,
            card_bytes: self.card_bytes(),
        });
        self.write("README.txt", readme.as_bytes())?;
        self.end(StepState::Done(
            "README.txt, SAVE_MANUAL.txt, image/README.txt, licenses/".into(),
        ));
        Ok(readme)
    }
}

fn part_of(dest: &Path) -> PathBuf {
    let mut name = dest.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    dest.with_file_name(name)
}

/// `line` with the user's own folder `home` (any case, either slash) as
/// `%USERPROFILE%`, so a log shared in a bug report carries no account name.
pub fn hide_home(line: &str, home: &str) -> String {
    let home = home.trim_end_matches(['\\', '/']);
    if home.len() < 3 {
        return line.to_string();
    }
    let norm = |s: &str| s.to_ascii_lowercase().replace('/', "\\");
    let (key, hay) = (norm(home), norm(line));
    let mut out = String::new();
    let mut at = 0;
    while let Some(i) = hay[at..].find(&key) {
        let start = at + i;
        let end = start + key.len();
        // Only the whole folder: `D:\Home\Al` is not in `D:\Home\Alex`.
        let whole = hay[end..]
            .chars()
            .next()
            .is_none_or(|c| matches!(c, '\\' | '"' | '\'' | ' ' | ')' | ',' | ';' | ':'));
        if whole && line.is_char_boundary(start) && line.is_char_boundary(end) {
            out.push_str(&line[at..start]);
            out.push_str("%USERPROFILE%");
            at = end;
        } else {
            let step = hay[start..].chars().next().map_or(1, char::len_utf8);
            out.push_str(&line[at..start + step]);
            at = start + step;
        }
    }
    out.push_str(&line[at..]);
    out
}

/// `YYYY-MM-DD hh:mm:ss UTC`.
pub fn now_utc() -> String {
    utc(std::time::SystemTime::now())
}

/// `t` as `YYYY-MM-DD hh:mm:ss UTC`.
pub fn utc(t: std::time::SystemTime) -> String {
    let secs = t
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Days to a civil date (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// The regions' labels, for the pages.
pub fn region_list() -> String {
    cook::REGIONS
        .iter()
        .map(|(n, l)| format!("{} ({l})", &n[3..]))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::hide_home;

    #[test]
    fn the_users_folder_is_hidden() {
        let home = r"D:\Home\Player";
        assert_eq!(
            hide_home(r"game: d:\home\player\Games\NFSU2", home),
            r"game: %USERPROFILE%\Games\NFSU2"
        );
        assert_eq!(
            hide_home("output: D:/Home/Player/Desktop/out", home),
            "output: %USERPROFILE%/Desktop/out"
        );
        assert_eq!(hide_home(r"D:\Home\Player", home), "%USERPROFILE%");
        assert_eq!(
            hide_home(r"D:\Home\PlayerTwo\x", home),
            r"D:\Home\PlayerTwo\x"
        );
        assert_eq!(hide_home(r"D:\Games\NFSU2", ""), r"D:\Games\NFSU2");
    }

    #[test]
    fn the_folders_follow_the_flavour() {
        let name = if super::PUBLIC {
            "NFSU2PORT"
        } else {
            "NFSU2VITA"
        };
        assert_eq!(super::DATA_DIR, format!("ux0/data/{name}"));
        assert_eq!(super::SAVE_DIR, format!("ux0/data/{name}/save"));
        assert!(super::COOK_DIR.starts_with(&format!("ux0/data/{name}/cooked/")));
        assert!(super::MOVIE_DIR.starts_with(&format!("ux0/data/{name}/movies/")));
        assert_eq!(
            crate::user_art::IMAGE_DIR.replacen(':', "/", 1),
            super::IMAGE_DIR
        );
    }
}
