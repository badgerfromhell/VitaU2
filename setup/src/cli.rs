//! The console mode: the same steps as the window, for scripts and tests.

use crate::check;
use crate::cook;
use crate::detect;
use crate::files::{self, gb};
use crate::job::{self, Options, Reporter, StepState, Stop};
use crate::manifest::Manifest;
use crate::notes;
use crate::saves;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const USAGE: &str = concat!(
    "\
",
    env!("NFSU2_APP_FILE"),
    "-Setup: prepares the PS Vita port's files from the installed PC game.

Without arguments it opens the setup window. In a console:

  ",
    env!("NFSU2_APP_FILE"),
    "-Setup.exe [--game <dir>] [--out <dir>] --yes [options]

  --game <dir>        the game folder (default: found from the registry)
  --out <dir>         the output folder (default: ",
    env!("NFSU2_APP_FILE"),
    " beside the game)
  --yes               accept the disclaimer, and a modded or untested install
  --no-game-files     do not copy the game files (the card has them already)
  --no-movies         do not re-encode the movies
  --saves all|none|<name,...>
                      PC profiles to copy (default: all)
  --saves-dir <dir>   where the PC profiles are (default: the PC game's)
  --check-only        detect and check, write nothing
  --stop-after-files <n>
                      tests: stop as a cancel would after n files written
  --help              this text

Exit codes: 0 done, 1 failed or refused, 2 usage or not accepted, 3 cancelled.
In cmd, use `start /wait` to wait for it; in PowerShell, pipe it (| Out-Host)."
);

static CANCEL: AtomicBool = AtomicBool::new(false);

struct Args {
    game: Option<PathBuf>,
    out: Option<PathBuf>,
    yes: bool,
    game_files: bool,
    movies: bool,
    saves: Option<String>,
    saves_dir: Option<PathBuf>,
    check_only: bool,
    stop_after: Option<usize>,
}

fn parse(args: &[String]) -> Result<Option<Args>, String> {
    let mut a = Args {
        game: None,
        out: None,
        yes: false,
        game_files: true,
        movies: true,
        saves: None,
        saves_dir: None,
        check_only: false,
        stop_after: None,
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match arg.as_str() {
            "--game" => a.game = Some(PathBuf::from(value("--game")?)),
            "--out" => a.out = Some(PathBuf::from(value("--out")?)),
            "--yes" | "-y" => a.yes = true,
            "--no-game-files" => a.game_files = false,
            "--no-movies" => a.movies = false,
            "--saves" => a.saves = Some(value("--saves")?),
            "--saves-dir" => a.saves_dir = Some(PathBuf::from(value("--saves-dir")?)),
            "--check-only" => a.check_only = true,
            "--stop-after-files" => {
                a.stop_after = Some(
                    value("--stop-after-files")?
                        .parse()
                        .map_err(|_| "--stop-after-files needs a number".to_string())?,
                )
            }
            "--help" | "-h" | "/?" => return Ok(None),
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(Some(a))
}

/// A window program has no console of its own: borrow the parent's, unless
/// the output already goes somewhere (a pipe or a file).
fn attach_console() {
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Console::{
        AttachConsole, GetStdHandle, SetConsoleCtrlHandler, SetStdHandle, ATTACH_PARENT_PROCESS,
        STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
    };
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    unsafe extern "system" fn on_ctrl(_kind: u32) -> i32 {
        CANCEL.store(true, Ordering::Relaxed);
        1
    }
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        if out.is_null() || out as isize == -1 {
            AttachConsole(ATTACH_PARENT_PROCESS);
            let name: Vec<u16> = "CONOUT$\0".encode_utf16().collect();
            let con = CreateFileW(
                name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            );
            if !con.is_null() && con as isize != -1 {
                SetStdHandle(STD_OUTPUT_HANDLE, con);
                SetStdHandle(STD_ERROR_HANDLE, con);
            }
            // The prompt came back when the program started; start on a
            // line of our own.
            println!();
        }
        SetConsoleCtrlHandler(Some(on_ctrl), 1);
    }
}

pub fn run(args: &[String]) -> i32 {
    attach_console();
    let code = match parse(args) {
        Ok(Some(a)) => main(a),
        Ok(None) => {
            println!("{USAGE}");
            0
        }
        Err(e) => {
            println!("{e}\n\n{USAGE}");
            2
        }
    };
    let _ = std::io::stdout().flush();
    code
}

fn main(a: Args) -> i32 {
    println!(
        "{}-Setup {} (app {})",
        job::APP_FILE,
        env!("CARGO_PKG_VERSION"),
        job::BUILD
    );
    let game = match a.game.clone() {
        Some(g) => {
            println!("Game folder: {} (given)", g.display());
            g
        }
        None => match detect::find_game() {
            Some((g, from)) => {
                println!("Game folder: {} (from the {from})", g.display());
                g
            }
            None => {
                println!("No game folder found in the registry or the usual places; give one with --game.");
                return 1;
            }
        },
    };
    if let Err(missing) = detect::validate(&game) {
        println!("Not a game folder: missing {}", missing.join(", "));
        return 1;
    }
    let saves_dir = a.saves_dir.clone().or_else(detect::saves_folder);
    let out = a
        .out
        .clone()
        .unwrap_or_else(|| detect::default_output(&game));
    println!("Output folder: {}", out.display());
    if !a.check_only {
        if let Some(problem) = detect::output_problem(&game, &out, saves_dir.as_deref()) {
            println!("{problem}");
            return 1;
        }
        if let Some(note) = detect::output_note(&out) {
            println!("Note: {note}");
        }
    }
    let movies = a.movies && job::has_ffmpeg();
    if a.movies && !job::has_ffmpeg() {
        println!("This setup build carries no ffmpeg: the movie step will be skipped.");
    }
    let (game_bytes, movie_source) = check::present_bytes(&game);
    let present = if out.is_dir() {
        Manifest::load(&out).bytes_present()
    } else {
        0
    };
    let needed = job::space_needed(game_bytes, movie_source, a.game_files, movies, present);
    let free = files::free_space(&out);
    println!(
        "Space: {} needed, {} free on the output drive",
        gb(needed),
        free.map_or("unknown".into(), gb)
    );
    if !a.check_only && !a.yes {
        println!(
            "\n{}\n\nRun again with --yes to accept this and continue.",
            notes::DISCLAIMER
        );
        return 2;
    }

    println!("Checking the game files...");
    let mut last = Instant::now();
    let report = match check::run(&game, &CANCEL, &mut |f, name| {
        if last.elapsed() >= Duration::from_secs(2) {
            println!("  {:3.0}% {name}", f * 100.0);
            last = Instant::now();
        }
    }) {
        Ok(Some(r)) => r,
        Ok(None) => {
            println!("Cancelled.");
            return 3;
        }
        Err(e) => {
            println!("The check failed: {e}");
            return 1;
        }
    };
    for line in report.lines() {
        println!("{line}");
    }
    if !report.usable() {
        println!("The port cannot run from this folder.");
        return 1;
    }
    if !report.clean() {
        println!(
            "WARNING: this install is modded or not the known 1.2; it is untested and may not work.{}",
            if a.check_only { "" } else { " Continuing (--yes)." }
        );
    }

    let found = saves_dir.as_deref().map(saves::find);
    match (&saves_dir, &found) {
        (Some(dir), Some((profiles, skipped))) => {
            println!(
                "PC saves: {} ({} profile(s))",
                dir.display(),
                profiles.len()
            );
            for p in profiles {
                println!("  {}: {} cover(s), {} bytes", p.name, p.covers(), p.bytes);
            }
            for s in skipped {
                println!("  {s}: a name the port does not read (letters and digits, up to 15)");
            }
        }
        _ => println!("PC saves: none found"),
    }
    if a.check_only {
        return 0;
    }
    if free.is_some_and(|f| f < needed) {
        println!("Not enough free space on the output drive.");
        return 1;
    }
    let all = found.map(|(p, _)| p).unwrap_or_default();
    let chosen = match a.saves.as_deref().unwrap_or("all") {
        "all" => all,
        "none" => Vec::new(),
        list => {
            let names: Vec<&str> = list
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            for n in &names {
                if !all.iter().any(|p| p.name.eq_ignore_ascii_case(n)) {
                    println!("No PC profile named {n}.");
                    return 1;
                }
            }
            all.into_iter()
                .filter(|p| names.iter().any(|n| p.name.eq_ignore_ascii_case(n)))
                .collect()
        }
    };

    let opts = Options {
        game,
        out,
        game_files: a.game_files,
        movies: a.movies,
        saves_dir,
        profiles: chosen,
        stop_after_files: a.stop_after,
    };
    let rep = Console::default();
    let driver = cook::driver();
    match job::run(&opts, &report, driver.as_ref(), &rep, &CANCEL) {
        Ok(summary) => {
            println!(
                "Done: {} files written, {} already there; {} for the card. Read README.txt in {}.",
                summary.written,
                summary.skipped,
                gb(summary.card_bytes),
                opts.out.display()
            );
            0
        }
        Err(Stop::Cancelled) => {
            println!("Cancelled. Run the setup again to resume.");
            3
        }
        Err(Stop::Failed(e)) => {
            println!("Failed: {e}");
            1
        }
    }
}

#[derive(Default)]
struct Console {
    last: Mutex<Option<Instant>>,
}

impl Reporter for Console {
    fn steps(&self, _titles: &[String]) {}

    fn step(&self, _index: usize, _state: StepState) {}

    fn progress(&self, overall: f32, step: f32, text: &str) {
        let mut last = self.last.lock().unwrap();
        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) || text.is_empty() {
            return;
        }
        *last = Some(Instant::now());
        println!("  [{:3.0}%] {:3.0}% {text}", overall * 100.0, step * 100.0);
    }

    fn log(&self, line: &str) {
        println!("{line}");
    }
}
