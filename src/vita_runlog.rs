//! Low-overhead, bounded diagnostic logging for real Vita playtests.
//!
//! **A development build** writes `logs/runlog-NNNN.csv`, a new file every
//! start, and a crash's last row again in `<kind>.txt` beside them.
//!
//! **A public build** (`--features public`, the one released to players)
//! writes one file, [`LOG_PATH`]'s `log.csv` in its data folder, in the same
//! rows and columns: players attach it to a bug report and contributors read
//! it, so a row means the same in either build.
//! - Written over when the game is started from the home screen; added to
//!   when the runtime starts itself again (`main`'s `relaunch`: Career,
//!   Quick Race, a Test Run and Quit to Main Menu each start it afresh), so
//!   a bug seen before a Quit to Main Menu is still in the file. Its rows'
//!   seconds count from each start, which its `boot` row marks.
//! - Capped at [`PUBLIC_CAP`]: the rows that fit, then one `log_full` row,
//!   then nothing until the next start from the home screen. A crash's own
//!   row (`last_resort`) is still added past the cap.
//! - Nothing personal in it: the player's profile names, the PC profiles'
//!   too, are written as [`PROFILE_WORD`] wherever a row's message holds
//!   them ([`hide_profile_name`], told by the modules that read a name), and
//!   what the player types is logged by its length alone ([`typed`]). The
//!   Vita's own user name, account, console and network identifiers are
//!   read nowhere in the runtime, so no row can carry them.

use std::borrow::Cow;
use std::fmt::Write as FmtWrite;
use std::fs::{self, File};
use std::io::Write as IoWrite;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

/// A public build (`--features public`): one log at [`LOG_PATH`], capped at
/// [`PUBLIC_CAP`], the player's names kept out of it.
const PUBLIC: bool = cfg!(feature = "public");

/// A development build's logs, a numbered file each start.
#[cfg(not(feature = "public"))]
const LOG_DIRECTORY: &str = concat!(env!("NFSU2_DATA_ROOT"), "/logs");

/// A public build's one log, in the data folder beside `save/`.
#[cfg(feature = "public")]
const LOG_PATH: &str = concat!(env!("NFSU2_DATA_ROOT"), "/log.csv");

/// A public build's log stops at 20 MiB. The heaviest sessions the device
/// has logged wrote about 10.6 MB an hour (run 0324: 3.06 MB in 17 minutes)
/// and 6 MB an hour (run 0381: 3.43 MB in 34 minutes), with the Developer
/// pages' rows a public build does not have, so the cap holds two to three
/// and a half hours of play from the start; and it stays under the 25 MB an
/// issue on GitHub takes as an attachment, so the whole file attaches as it
/// is. A crash ends the run, so its row is the last whatever the size.
#[cfg_attr(not(feature = "public"), allow(dead_code))]
pub const PUBLIC_CAP: usize = 20 * 1024 * 1024;

/// Kept free under the cap for the `log_full` row, which is about 300 bytes.
const CLOSING_ROOM: usize = 1024;

const MAX_BUFFER: usize = 16 * 1024;

/// The word a profile's name is written as in a public build's log: `user`,
/// a PC profile's key `user (PC)`, its folder `save/user/user`. The port's
/// saves are named by their profile, so it stands for those too.
pub const PROFILE_WORD: &str = "user";

/// A name shorter than this is hidden only as written, case and all: a
/// profile called `A` would otherwise take every article `a` in the log.
/// From three letters on, any case, as the card's names are found
/// (`profiles::Store::find`).
const CASE_BLIND_FROM: usize = 3;

/// The names a public build keeps out of its log ([`hide_profile_name`]).
static HIDDEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// `name`, a profile's, kept out of a public build's log from now on: every
/// row's message written after this has it as [`PROFILE_WORD`]. Called
/// where a name enters the runtime (the name box's filter, a save's `name=`
/// line, the profiles found on the card, a PC profile's file), so it is
/// known before any row can carry it. A development build logs names as
/// they are, and this does nothing.
pub fn hide_profile_name(name: &str) {
    if PUBLIC {
        hide_in(
            &mut HIDDEN.lock().unwrap_or_else(|held| held.into_inner()),
            name,
        );
    }
}

/// Whether a row's message would have `name` hidden, for the modules'
/// tests of where names are told.
#[cfg(test)]
pub fn is_hidden(name: &str) -> bool {
    let hidden = HIDDEN.lock().unwrap_or_else(|held| held.into_inner());
    without_names(name, &hidden) == PROFILE_WORD
}

/// `name`'s words added to `hidden`. A profile's name is letters and digits
/// (`profile_name::entry_char`), one word; anything else is split where the
/// matcher splits a row, so each part is found.
fn hide_in(hidden: &mut Vec<String>, name: &str) {
    for word in words(name) {
        if !hidden.iter().any(|held| same_word(held, word)) {
            hidden.push(word.to_string());
        }
    }
}

/// The runs of ASCII letters and digits in `text`: the words a name can be.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
}

/// Whether the row's `word` is the hidden `name` ([`CASE_BLIND_FROM`]).
fn same_word(name: &str, word: &str) -> bool {
    if name.len() < CASE_BLIND_FROM {
        word == name
    } else {
        word.eq_ignore_ascii_case(name)
    }
}

/// `message` with every word that is one of `names` written as
/// [`PROFILE_WORD`]. A word is a whole run of ASCII letters and digits, so a
/// name is found in a path (`profiles/Name/career.txt`), a PC key
/// (`Name (PC)`), a file (`Name-pc-career-1.txt`, `Name DVD 1`) or quoted,
/// and never inside a longer word. ASCII bytes never fall inside a UTF-8
/// character, so the cuts are always on a character's edge.
fn without_names<'a>(message: &'a str, names: &[String]) -> Cow<'a, str> {
    if names.is_empty() {
        return Cow::Borrowed(message);
    }
    let bytes = message.as_bytes();
    let mut out: Option<String> = None;
    let (mut copied, mut at) = (0, 0);
    while at < bytes.len() {
        if !bytes[at].is_ascii_alphanumeric() {
            at += 1;
            continue;
        }
        let start = at;
        while at < bytes.len() && bytes[at].is_ascii_alphanumeric() {
            at += 1;
        }
        let word = &message[start..at];
        if names.iter().any(|name| same_word(name, word)) {
            let out = out.get_or_insert_with(|| String::with_capacity(message.len()));
            out.push_str(&message[copied..start]);
            out.push_str(PROFILE_WORD);
            copied = at;
        }
    }
    match out {
        None => Cow::Borrowed(message),
        Some(mut out) => {
            out.push_str(&message[copied..]);
            Cow::Owned(out)
        }
    }
}

/// `message` without the names [`hide_profile_name`] was told, for a
/// public build's rows. `wait` false for the crash path: a panic raised
/// while its own thread held the list would wait on itself, so the list is
/// tried for 50 ms and a list still busy gives no message rather than an
/// unhidden one.
fn hidden_names(message: &str, wait: bool) -> Cow<'_, str> {
    let held = if wait {
        Some(HIDDEN.lock().unwrap_or_else(|held| held.into_inner()))
    } else {
        (0..50).find_map(|_| match HIDDEN.try_lock() {
            Ok(names) => Some(names),
            Err(std::sync::TryLockError::Poisoned(held)) => Some(held.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => {
                thread::sleep(Duration::from_millis(1));
                None
            }
        })
    };
    match held {
        Some(names) => Cow::Owned(without_names(message, &names).into_owned()),
        None => Cow::Borrowed("(message not logged: the hidden names were busy)"),
    }
}

/// Text the player typed, for a row's message: as typed and quoted
/// (`{:?}`) in a development build; in a public build only how long it
/// was, since it can be anything (the name box's row is written before
/// its filter, `profile_name::from_entry`, takes the name out of it).
pub fn typed(text: &str) -> String {
    if PUBLIC {
        format!("({} characters, not logged)", text.chars().count())
    } else {
        format!("{text:?}")
    }
}

/// One row shape for every record kind, so a CSV reader can key on column
/// names. Every writer below is checked against this by the tests; an added
/// column that a writer forgets shifts every field after it, which is the
/// kind of error only a column count catches.
pub const CSV_HEADER: &str = "seconds,kind,fps,frame_ms,physics_ms,physics_steps,physics_debt_ms,physics_dropped_ms,contact_query_ms,vehicle_step_ms,chassis_query_ms,contact_tests,contact_fast_hits,contact_expanded,stream_ms,render_ms,gpu_sync_ms,world_cull_ms,world_prepare_ms,car_prepare_ms,world_submit_ms,car_submit_ms,frame_acquire_ms,present_ms,x,y,z,speed_kmh,longitudinal,lateral,vertical,heading_deg,yaw_deg_s,pitch_deg,roll_deg,slip_deg,gear,rpm,front_wheel_slip,rear_wheel_slip,saturated_wheels,wheels,chassis,draw_triangles,total_triangles,draw_runs,skipped_runs,gxm_errors,resident_sections,supplements,record,section_record,pool_peak_kib,resident_cpu_kib,resident_gpu_kib,free_user_kib,free_cdram_kib,cooked_hits,cooked_misses,pending_loads,renderer,camera,message";

/// Column index, one-based, of each field an event row fills in.
const COLUMN_X: usize = 25;
const COLUMN_SPEED: usize = 28;
const COLUMN_HEADING: usize = 32;
const COLUMN_PITCH: usize = 34;
const COLUMN_ROLL: usize = 35;
const COLUMN_RECORD: usize = 51;

fn push_blank_columns(buffer: &mut String, count: usize) {
    for _ in 0..count {
        buffer.push(',');
    }
}

/// Writes one event row, position columns filled when a pose is known.
///
/// `written` tracks the one-based column just written so each step can state
/// the column it is filling rather than a raw comma count.
fn write_event_row(buffer: &mut String, seconds: f32, kind: &str, pose: Option<EventPose>) {
    let _ = write!(buffer, "{seconds:.3},{kind}");
    let mut written = 2usize;
    if let Some(pose) = pose {
        push_blank_columns(buffer, COLUMN_X - 1 - written);
        let _ = write!(buffer, ",{:.3},{:.3},{:.3}", pose.x, pose.y, pose.z);
        written = COLUMN_X + 2;
        push_blank_columns(buffer, COLUMN_SPEED - 1 - written);
        let _ = write!(buffer, ",{:.2}", pose.speed_kmh);
        written = COLUMN_SPEED;
        push_blank_columns(buffer, COLUMN_HEADING - 1 - written);
        let _ = write!(buffer, ",{:.2}", pose.heading_deg);
        written = COLUMN_HEADING;
        push_blank_columns(buffer, COLUMN_PITCH - 1 - written);
        let _ = write!(buffer, ",{:.2},{:.2}", pose.pitch_deg, pose.roll_deg);
        written = COLUMN_ROLL;
        push_blank_columns(buffer, COLUMN_RECORD - 1 - written);
        let _ = write!(buffer, ",{}", pose.record);
        written = COLUMN_RECORD;
    }
    // Everything up to the last column before `message`.
    push_blank_columns(buffer, csv_column_count() - 1 - written);
}

fn csv_column_count() -> usize {
    CSV_HEADER.split(',').count()
}

/// The length of `chunk`'s whole rows that fit in `room` bytes: all of it,
/// or up to the last line break that fits. `\n` is ASCII, so the cut is on
/// a character's edge.
fn rows_within(chunk: &str, room: usize) -> usize {
    if chunk.len() <= room {
        return chunk.len();
    }
    chunk.as_bytes()[..room]
        .iter()
        .rposition(|&byte| byte == b'\n')
        .map_or(0, |at| at + 1)
}

/// A public build's log opened for its writer: emptied first unless
/// `again` (the runtime's own start, [`RunLogger::new`]); always appending,
/// so a crash's row that [`last_resort`] adds past the writer is never
/// written over by the writer's next chunk (the reason a development build
/// copies it to `<kind>.txt`). With its length so far, for the cap.
#[cfg_attr(not(feature = "public"), allow(dead_code))]
fn open_public(path: &str, again: bool) -> Option<(File, usize)> {
    if !again {
        File::create(path).ok()?;
    }
    let file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .ok()?;
    let length = fs::metadata(path).map_or(0, |meta| meta.len() as usize);
    Some((file, length))
}

#[cfg(not(feature = "public"))]
fn next_log_path() -> String {
    let highest = fs::read_dir(LOG_DIRECTORY)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter_map(|name| {
            name.strip_prefix("runlog-")
                .and_then(|tail| tail.strip_suffix(".csv"))
                .and_then(|digits| digits.parse::<u32>().ok())
        })
        .max()
        .unwrap_or(0);
    format!(
        "{LOG_DIRECTORY}/runlog-{:04}.csv",
        highest.saturating_add(1)
    )
}

/// Where the car was when an event fired.
///
/// Event rows used to carry only their message, so locating one meant
/// interpolating from the nearest `sample` row — which is up to ten seconds
/// away when the car is stationary. The v29 trainyard episode had to be
/// reconstructed that way. The logger now keeps the most recent pose and
/// writes it into every event row's own position columns, so `launch`,
/// `land`, `stuck` and the rest are locatable on their own.
#[derive(Clone, Copy, Debug, Default)]
pub struct EventPose {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub speed_kmh: f32,
    pub heading_deg: f32,
    pub pitch_deg: f32,
    pub roll_deg: f32,
    pub record: usize,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct RuntimeSample {
    pub fps: f32,
    pub frame_ms: f32,
    pub physics_ms: f32,
    pub physics_steps: usize,
    pub physics_debt_ms: f32,
    pub physics_dropped_ms: f32,
    pub contact_query_ms: f32,
    pub vehicle_step_ms: f32,
    pub chassis_query_ms: f32,
    pub contact_tests: usize,
    pub contact_fast_hits: usize,
    pub contact_expanded: usize,
    pub stream_ms: f32,
    pub render_ms: f32,
    pub gpu_wait_ms: f32,
    pub world_cull_ms: f32,
    pub world_prepare_ms: f32,
    pub car_prepare_ms: f32,
    pub world_submit_ms: f32,
    pub car_submit_ms: f32,
    pub frame_acquire_ms: f32,
    pub present_ms: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub speed_kmh: f32,
    pub longitudinal: f32,
    pub lateral: f32,
    pub vertical: f32,
    pub heading_deg: f32,
    pub yaw_deg_s: f32,
    pub pitch_deg: f32,
    pub roll_deg: f32,
    pub slip_deg: f32,
    pub gear: i32,
    pub rpm: f32,
    pub front_wheel_slip: f32,
    pub rear_wheel_slip: f32,
    pub saturated_wheels: usize,
    pub wheel_contacts: usize,
    pub chassis_contacts: usize,
    pub draw_runs: usize,
    pub skipped_runs: usize,
    pub gxm_errors: usize,
    pub resident_sections: usize,
    pub resident_supplements: usize,
    pub region_record: usize,
    pub section_record: usize,
    pub renderer_mode: &'static str,
    pub camera_mode: &'static str,
    /// Peak bytes taken from vita2d's temporary vertex pool in one frame.
    pub pool_peak_bytes: u32,
    /// CPU bytes of the resident records' physics and names.
    pub resident_cpu_bytes: usize,
    /// GPU bytes of the resident records' vertex buffers and owned textures.
    pub resident_gpu_bytes: usize,
    pub free_user_bytes: usize,
    pub free_cdram_bytes: usize,
    pub cooked_hits: usize,
    pub cooked_misses: usize,
    pub pending_loads: usize,
}

/// The memory-card write, on a thread of its own.
///
/// Run 0035 split the streaming tail four ways to find its spikes, and
/// `flush` was 70% of them: 535 frames, a median of 62 ms and a worst of
/// 1,017 ms, each one the main thread waiting on `write_all` and `flush` to
/// the card. Formatting a row stays where it was; only the write moves. A
/// flushed buffer is handed over whole and the main thread starts a new one.
struct CardWriter {
    sender: Option<mpsc::Sender<String>>,
    thread: Option<thread::JoinHandle<()>>,
    failed: Arc<AtomicBool>,
}

impl CardWriter {
    fn start(mut file: File) -> Option<Self> {
        let (sender, receiver) = mpsc::channel::<String>();
        let failed = Arc::new(AtomicBool::new(false));
        let thread_failed = Arc::clone(&failed);
        let thread = thread::Builder::new()
            .name("runlog-writer".to_string())
            .stack_size(64 * 1024)
            .spawn(move || {
                place_writer();
                for chunk in receiver {
                    if thread_failed.load(Ordering::Relaxed) {
                        continue;
                    }
                    if file.write_all(chunk.as_bytes()).is_err() || file.flush().is_err() {
                        thread_failed.store(true, Ordering::Relaxed);
                    }
                }
            })
            .ok()?;
        Some(Self {
            sender: Some(sender),
            thread: Some(thread),
            failed,
        })
    }

    fn send(&self, chunk: String) -> bool {
        self.sender
            .as_ref()
            .is_some_and(|sender| sender.send(chunk).is_ok())
    }
}

impl Drop for CardWriter {
    /// Closing the channel ends the thread once it has written everything it
    /// was given, and joining waits for that, so a clean exit loses nothing.
    fn drop(&mut self) {
        drop(self.sender.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Where each thread ended up after its placement, one line a thread,
/// until the main loop logs them as `thread` lines (REPORT-cpu 2.2).
static THREAD_NOTES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A thread's placement line for the run log; any thread may note one.
pub fn note_thread(line: String) {
    if let Ok(mut notes) = THREAD_NOTES.lock() {
        notes.push(line);
    }
}

/// Rows any thread may log ([`note_event`]), written by the main thread's
/// logger before its next row or flush: the power callback's sleep and
/// wake lines, which come on a thread of its own and may come in a load or
/// a movie, when no frame drains a queue (`sleep_wake`).
static EVENT_NOTES: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// A row of `kind` from any thread, for the logger's next row or flush.
pub fn note_event(kind: &str, message: String) {
    if let Ok(mut notes) = EVENT_NOTES.lock() {
        notes.push((kind.to_string(), message));
    }
}

/// The rows [`note_event`] took since the last call.
fn take_event_notes() -> Vec<(String, String)> {
    match EVENT_NOTES.try_lock() {
        Ok(mut notes) if !notes.is_empty() => std::mem::take(&mut *notes),
        _ => Vec::new(),
    }
}

/// The placement lines noted since the last call.
pub fn take_thread_notes() -> Vec<String> {
    THREAD_NOTES
        .lock()
        .map(|mut notes| std::mem::take(&mut *notes))
        .unwrap_or_default()
}

/// The card writer off the main thread's core, beside the record worker:
/// unplaced, it inherited the main thread's core and about its priority
/// (REPORT-cpu 2.2). The Vita's alone; the host's writer is left be.
#[cfg(target_os = "vita")]
fn place_writer() {
    extern "C" {
        fn nfsu2_place_current_thread(priority_delta: i32, cpu_mask: u32) -> i32;
        fn nfsu2_current_thread_placement(priority: *mut i32, cpu_mask: *mut i32);
    }
    // SCE_KERNEL_CPU_MASK_USER_1 | SCE_KERNEL_CPU_MASK_USER_2.
    let result = unsafe { nfsu2_place_current_thread(8, 0x0006_0000) };
    let (mut priority, mut mask) = (0i32, 0i32);
    unsafe { nfsu2_current_thread_placement(&mut priority, &mut mask) };
    note_thread(format!(
        "runlog-writer: priority {priority} cores 0x{:05X}{}",
        mask as u32,
        if result < 0 {
            format!(" (placement refused 0x{:08X})", result as u32)
        } else {
            String::new()
        }
    ));
}

#[cfg(not(target_os = "vita"))]
fn place_writer() {}

/// The run's log and its start, for the panic hook.
static PANIC_LOG: OnceLock<(String, Instant)> = OnceLock::new();

/// Writes a panic down before the process ends: the device's panics abort
/// and its log kept no line of them (runs 0135 and 0136, v70, the arcsine's
/// table read past its end). A `panic` row with the message and its place is
/// appended to the run's log, and the same goes to `panic.txt` beside it,
/// which the log's own writer cannot overwrite.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        last_resort("panic", &info.to_string());
        previous(info);
    }));
}

/// A row of `kind` appended to the run's log straight to the card, past the
/// logger's buffer, and in a development build the same in `<kind>.txt`
/// beside it: for a panic, and for the runtime's `fatal`, which stops the
/// game where its screen cannot show (runs 0241 and 0242: a new career's
/// spawn found no ground, the loading screen stayed and the log ended at
/// the boot's last flush). A public build keeps the one file, its writer
/// appending too (`open_public`), and writes the row past the cap: it is
/// the run's last, and the one a crash report needs.
pub fn last_resort(kind: &str, message: &str) {
    let Some((path, started)) = PANIC_LOG.get() else {
        return;
    };
    let seconds = started.elapsed().as_secs_f32();
    let message = if PUBLIC {
        hidden_names(message, false)
    } else {
        Cow::Borrowed(message)
    };
    let message = append_last_row(path, seconds, kind, &message);
    #[cfg(not(feature = "public"))]
    let _ = fs::write(
        format!("{LOG_DIRECTORY}/{kind}.txt"),
        format!("{path} at {seconds:.3} s: {message}\n"),
    );
    #[cfg(feature = "public")]
    let _ = message;
}

/// [`last_resort`]'s row appended to `path` and synced; the message as the
/// row has it.
fn append_last_row(path: &str, seconds: f32, kind: &str, message: &str) -> String {
    let message = message.replace([',', '\n', '\r'], " ");
    let mut row = String::new();
    write_event_row(&mut row, seconds, kind, None);
    let _ = writeln!(row, ",{message}");
    if let Ok(mut file) = fs::OpenOptions::new().append(true).open(path) {
        let _ = file.write_all(row.as_bytes());
        let _ = file.sync_all();
    }
    message
}

pub struct RunLogger {
    writer: Option<CardWriter>,
    buffer: String,
    started: Instant,
    last_sample: Instant,
    last_flush: Instant,
    dropped_writes: usize,
    pose: Option<EventPose>,
    /// Until the first sample, the boot: its events go to the card at once,
    /// so a boot that hangs still says where (v72's dyno, run 0172's mark).
    booting: bool,
    /// A public build's cap ([`PUBLIC_CAP`]); none in a development build.
    cap: Option<usize>,
    /// Bytes in the file and handed to the writer: what a public build's
    /// run before a relaunch wrote, then this start's chunks.
    sent: usize,
    /// The cap met and its `log_full` row written: nothing more this start.
    full: bool,
    /// A public build's: the player's names out of every row's message.
    private: bool,
}

impl RunLogger {
    pub fn new() -> Self {
        let now = Instant::now();
        #[cfg(not(feature = "public"))]
        let logger = {
            let _ = fs::create_dir_all(LOG_DIRECTORY);
            let log_path = next_log_path();
            let file = File::create(&log_path).ok();
            let _ = PANIC_LOG.set((log_path.clone(), now));
            Self::begin(&log_path, file, 0, None, false, now)
        };
        // The runtime's own start (`main`'s `relaunch`) leaves its request
        // on the card until the start reads it, after this.
        #[cfg(feature = "public")]
        let logger = {
            let _ = fs::create_dir_all(env!("NFSU2_DATA_ROOT"));
            let again = std::path::Path::new(crate::boot_request::PATH).exists();
            let _ = PANIC_LOG.set((LOG_PATH.to_string(), now));
            Self::public_at(LOG_PATH, again, PUBLIC_CAP, now)
        };
        logger
    }

    /// A public build's logger on `path`: emptied unless `again`, capped at
    /// `cap` with what the file holds already counted.
    #[cfg_attr(not(feature = "public"), allow(dead_code))]
    fn public_at(path: &str, again: bool, cap: usize, now: Instant) -> Self {
        let (file, length) =
            open_public(path, again).map_or((None, 0), |(file, length)| (Some(file), length));
        Self::begin(path, file, length, Some(cap), true, now)
    }

    /// The logger on `file`, which holds `length` bytes already: the header
    /// when it is empty, then the `boot` row.
    fn begin(
        path: &str,
        file: Option<File>,
        length: usize,
        cap: Option<usize>,
        private: bool,
        now: Instant,
    ) -> Self {
        let mut logger = Self {
            writer: file.and_then(CardWriter::start),
            buffer: String::with_capacity(MAX_BUFFER),
            started: now,
            last_sample: now.checked_sub(Duration::from_secs(10)).unwrap_or(now),
            last_flush: now,
            dropped_writes: 0,
            pose: None,
            booting: true,
            cap,
            sent: length,
            // A file the run before filled ends with its `log_full` row.
            full: cap.is_some_and(|cap| length + CLOSING_ROOM > cap),
            private,
        };
        if logger.full {
            return logger;
        }
        if length == 0 {
            logger.buffer.push_str(CSV_HEADER);
            logger.buffer.push('\n');
        }
        let again = if length > 0 {
            " again by itself (added to the run's log; seconds count from here)"
        } else {
            ""
        };
        logger.event(
            "boot",
            &format!("native Vita runtime started{again} log={path}"),
        );
        logger.flush();
        logger
    }

    pub fn enabled(&self) -> bool {
        !self.full
            && self
                .writer
                .as_ref()
                .is_some_and(|writer| !writer.failed.load(Ordering::Relaxed))
    }

    /// Records where the car is, for every event row written from now on.
    ///
    /// Called once per frame. Events raised before the vehicle exists (boot,
    /// pack loading) simply leave the position columns empty.
    pub fn set_pose(&mut self, pose: EventPose) {
        self.pose = Some(pose);
    }

    pub fn event(&mut self, kind: &str, message: &str) {
        self.write_noted();
        if self.full {
            return;
        }
        self.write_row(kind, message);
        if self.buffer.len() >= MAX_BUFFER
            || self.booting && self.last_flush.elapsed() >= Duration::from_millis(500)
        {
            self.flush();
        }
    }

    /// Samples once per second during costly/unstable frames, every two
    /// seconds while moving, and every ten seconds while sitting normally.
    /// `triangles`: the row's drawn and resident triangles, asked for only
    /// when a row is written, at most once a second: the first reads every
    /// batch in view.
    pub fn sample(&mut self, sample: RuntimeSample, triangles: impl FnOnce() -> (usize, usize)) {
        let now = Instant::now();
        self.booting = false;
        if self.full {
            return;
        }
        let abnormal = sample.fps > 0.0 && sample.fps < 20.0
            || sample.gxm_errors > 0
            || sample.wheel_contacts < 2
            || sample.stream_ms > 10.0
            || sample.physics_dropped_ms > 0.0;
        let interval = if abnormal {
            Duration::from_secs(1)
        } else if sample.speed_kmh > 2.0 {
            Duration::from_secs(2)
        } else {
            Duration::from_secs(10)
        };
        if now.duration_since(self.last_sample) < interval {
            self.flush_if_due(now);
            return;
        }
        self.last_sample = now;
        let seconds = self.started.elapsed().as_secs_f32();
        let _ = write!(self.buffer, "{seconds:.3},sample");
        macro_rules! csv_field {
            ($value:expr) => {
                let _ = write!(self.buffer, ",{}", $value);
            };
        }
        csv_field!(format_args!("{:.2}", sample.fps));
        csv_field!(format_args!("{:.2}", sample.frame_ms));
        csv_field!(format_args!("{:.2}", sample.physics_ms));
        csv_field!(sample.physics_steps);
        csv_field!(format_args!("{:.2}", sample.physics_debt_ms));
        csv_field!(format_args!("{:.2}", sample.physics_dropped_ms));
        csv_field!(format_args!("{:.2}", sample.contact_query_ms));
        csv_field!(format_args!("{:.2}", sample.vehicle_step_ms));
        csv_field!(format_args!("{:.2}", sample.chassis_query_ms));
        csv_field!(sample.contact_tests);
        csv_field!(sample.contact_fast_hits);
        csv_field!(sample.contact_expanded);
        csv_field!(format_args!("{:.2}", sample.stream_ms));
        csv_field!(format_args!("{:.2}", sample.render_ms));
        csv_field!(format_args!("{:.2}", sample.gpu_wait_ms));
        csv_field!(format_args!("{:.3}", sample.world_cull_ms));
        csv_field!(format_args!("{:.3}", sample.world_prepare_ms));
        csv_field!(format_args!("{:.3}", sample.car_prepare_ms));
        csv_field!(format_args!("{:.3}", sample.world_submit_ms));
        csv_field!(format_args!("{:.3}", sample.car_submit_ms));
        csv_field!(format_args!("{:.3}", sample.frame_acquire_ms));
        csv_field!(format_args!("{:.3}", sample.present_ms));
        csv_field!(format_args!("{:.3}", sample.x));
        csv_field!(format_args!("{:.3}", sample.y));
        csv_field!(format_args!("{:.3}", sample.z));
        csv_field!(format_args!("{:.2}", sample.speed_kmh));
        csv_field!(format_args!("{:.3}", sample.longitudinal));
        csv_field!(format_args!("{:.3}", sample.lateral));
        csv_field!(format_args!("{:.3}", sample.vertical));
        csv_field!(format_args!("{:.2}", sample.heading_deg));
        csv_field!(format_args!("{:.2}", sample.yaw_deg_s));
        csv_field!(format_args!("{:.2}", sample.pitch_deg));
        csv_field!(format_args!("{:.2}", sample.roll_deg));
        csv_field!(format_args!("{:.2}", sample.slip_deg));
        csv_field!(sample.gear);
        csv_field!(format_args!("{:.0}", sample.rpm));
        csv_field!(format_args!("{:.3}", sample.front_wheel_slip));
        csv_field!(format_args!("{:.3}", sample.rear_wheel_slip));
        csv_field!(sample.saturated_wheels);
        csv_field!(sample.wheel_contacts);
        csv_field!(sample.chassis_contacts);
        let (drawn, resident) = triangles();
        csv_field!(drawn);
        csv_field!(resident);
        csv_field!(sample.draw_runs);
        csv_field!(sample.skipped_runs);
        csv_field!(sample.gxm_errors);
        csv_field!(sample.resident_sections);
        csv_field!(sample.resident_supplements);
        csv_field!(sample.region_record);
        csv_field!(sample.section_record);
        csv_field!(sample.pool_peak_bytes / 1024);
        csv_field!(sample.resident_cpu_bytes / 1024);
        csv_field!(sample.resident_gpu_bytes / 1024);
        csv_field!(sample.free_user_bytes / 1024);
        csv_field!(sample.free_cdram_bytes / 1024);
        csv_field!(sample.cooked_hits);
        csv_field!(sample.cooked_misses);
        csv_field!(sample.pending_loads);
        csv_field!(sample.renderer_mode);
        csv_field!(sample.camera_mode);
        self.buffer.push_str(",\n");
        self.flush_if_due(now);
    }

    fn flush_if_due(&mut self, now: Instant) {
        if self.buffer.len() >= MAX_BUFFER
            || now.duration_since(self.last_flush) >= Duration::from_secs(10)
        {
            self.flush();
        }
    }

    /// A durable write, but at most once per `min_gap`. The streaming path
    /// wants its breadcrumbs on the card in case of a fault, and it also
    /// runs every frame: run 0029 spent 70 to 125 ms a frame on the two
    /// card flushes the vertex upload made, so the breadcrumbs stay in the
    /// buffer and only their durability is rate-limited.
    pub fn flush_throttled(&mut self, min_gap: Duration) {
        if Instant::now().duration_since(self.last_flush) >= min_gap {
            self.flush();
        }
    }

    /// Flushes and waits for everything to be on the card. For the exit path,
    /// which ends the process straight after and would otherwise take the
    /// last chunk with it.
    pub fn close(&mut self) {
        self.flush();
        drop(self.writer.take());
    }

    fn write_row(&mut self, kind: &str, message: &str) {
        let seconds = self.started.elapsed().as_secs_f32();
        let message = if self.private {
            hidden_names(message, true)
        } else {
            Cow::Borrowed(message)
        };
        let clean = message.replace([',', '\n', '\r'], " ");
        write_event_row(&mut self.buffer, seconds, kind, self.pose);
        let _ = writeln!(self.buffer, ",{clean}");
    }

    /// The rows other threads noted ([`note_event`]), at this moment; let
    /// go unwritten once the log is full, so the queue does not grow.
    fn write_noted(&mut self) {
        for (kind, message) in take_event_notes() {
            if !self.full {
                self.write_row(&kind, &message);
            }
        }
    }

    /// The `log_full` row, where the car was, onto `chunk`.
    fn write_full_row(&self, chunk: &mut String, cap: usize) {
        let seconds = self.started.elapsed().as_secs_f32();
        write_event_row(chunk, seconds, "log_full", self.pose);
        let _ = writeln!(
            chunk,
            ",the log reached its cap of {} MiB; nothing more is written until the game \
             is started again from the home screen (a crash's row still is)",
            cap / (1024 * 1024)
        );
    }

    /// Hands the buffer to the card writer. This no longer waits for the
    /// card, which is the point; the write lands a moment later. Under a
    /// cap, the whole rows that fit go and then the `log_full` row, which
    /// [`CLOSING_ROOM`] keeps room for, so the file never passes the cap.
    pub fn flush(&mut self) {
        self.write_noted();
        if self.buffer.is_empty() {
            return;
        }
        let mut chunk = std::mem::replace(&mut self.buffer, String::with_capacity(MAX_BUFFER));
        if let Some(cap) = self.cap {
            let room = cap.saturating_sub(CLOSING_ROOM).saturating_sub(self.sent);
            if chunk.len() > room {
                chunk.truncate(rows_within(&chunk, room));
                self.write_full_row(&mut chunk, cap);
                self.full = true;
            }
            self.sent += chunk.len();
        }
        if let Some(writer) = &self.writer {
            if !writer.send(chunk) {
                self.dropped_writes = self.dropped_writes.saturating_add(1);
            }
        }
        self.last_flush = Instant::now();
    }
}

impl Drop for RunLogger {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns(row: &str) -> usize {
        row.trim_end_matches('\n').split(',').count()
    }

    fn pose() -> EventPose {
        EventPose {
            x: -1022.24,
            y: -1777.23,
            z: 15.66,
            speed_kmh: 0.0,
            heading_deg: 91.5,
            pitch_deg: 0.02,
            roll_deg: 22.9,
            record: 145,
        }
    }

    /// Every row kind must have exactly as many fields as the header, or a
    /// reader keying on column names silently reads the wrong field.
    #[test]
    fn an_event_row_without_a_pose_matches_the_header_width() {
        let mut buffer = String::new();
        write_event_row(&mut buffer, 12.5, "launch", None);
        buffer.push_str(",vz -1.20 speed 54.2");
        assert_eq!(columns(&buffer), csv_column_count());
    }

    #[test]
    fn an_event_row_with_a_pose_matches_the_header_width() {
        let mut buffer = String::new();
        write_event_row(&mut buffer, 12.5, "launch", Some(pose()));
        buffer.push_str(",vz -1.20 speed 54.2");
        assert_eq!(columns(&buffer), csv_column_count());
    }

    /// And the pose has to land under the header names it claims, which a
    /// width check alone does not prove.
    #[test]
    fn a_pose_lands_in_the_columns_the_header_names() {
        let mut buffer = String::new();
        write_event_row(&mut buffer, 12.5, "stuck", Some(pose()));
        buffer.push_str(",wedged");
        let names: Vec<&str> = CSV_HEADER.split(',').collect();
        let fields: Vec<&str> = buffer.split(',').collect();
        let at = |name: &str| fields[names.iter().position(|n| *n == name).unwrap()];
        assert_eq!(at("kind"), "stuck");
        assert_eq!(at("x"), "-1022.240");
        assert_eq!(at("y"), "-1777.230");
        assert_eq!(at("z"), "15.660");
        assert_eq!(at("speed_kmh"), "0.00");
        assert_eq!(at("heading_deg"), "91.50");
        assert_eq!(at("pitch_deg"), "0.02");
        assert_eq!(at("roll_deg"), "22.90");
        assert_eq!(at("record"), "145");
        assert_eq!(at("message"), "wedged");
        // Columns the event has no opinion about stay empty rather than zero,
        // so a reader can tell "not measured" from "measured as nothing".
        assert_eq!(at("fps"), "");
        assert_eq!(at("wheels"), "");
    }

    /// The writer thread keeps order, and dropping it waits until everything
    /// sent is on disk - the property the exit path's `close` relies on.
    #[test]
    fn the_card_writer_keeps_order_and_finishes_before_drop_returns() {
        let path = std::env::temp_dir().join(format!("nfsu2-runlog-{}.csv", std::process::id()));
        let file = File::create(&path).expect("temp file");
        let writer = CardWriter::start(file).expect("writer thread");
        for chunk in ["seconds,kind\n", "0.1,boot\n", "0.2,shutdown\n"] {
            assert!(writer.send(chunk.to_string()));
        }
        drop(writer);
        let written = fs::read_to_string(&path).expect("read back");
        let _ = fs::remove_file(&path);
        assert_eq!(written, "seconds,kind\n0.1,boot\n0.2,shutdown\n");
    }

    fn names(list: &[&str]) -> Vec<String> {
        let mut hidden = Vec::new();
        for name in list {
            hide_in(&mut hidden, name);
        }
        hidden
    }

    /// The loggers' tests one at a time: every logger takes the rows any
    /// thread noted ([`note_event`]), so two at once could take each
    /// other's.
    static LOGGERS: Mutex<()> = Mutex::new(());

    fn one_logger() -> std::sync::MutexGuard<'static, ()> {
        LOGGERS.lock().unwrap_or_else(|held| held.into_inner())
    }

    fn temp_log(test: &str) -> String {
        std::env::temp_dir()
            .join(format!("nfsu2-runlog-{}-{test}.csv", std::process::id()))
            .to_string_lossy()
            .into_owned()
    }

    /// A name wherever the rows put it: a path, a PC key, a deleted file, a
    /// cover's file, quoted, in another case; never inside a longer word.
    #[test]
    fn a_hidden_name_is_found_as_a_whole_word() {
        let hidden = names(&["Kestrel"]);
        let cases = [
            (
                "save/profiles/Kestrel/career.txt restored",
                "save/profiles/user/career.txt restored",
            ),
            (
                "Kestrel (PC): the PC file read into save/Kestrel/career.txt",
                "user (PC): the PC file read into save/user/career.txt",
            ),
            (
                "deleted/Kestrel-pc-career-2.txt",
                "deleted/user-pc-career-2.txt",
            ),
            ("Kestrel DVD 3: saved", "user DVD 3: saved"),
            ("accepted \"Kestrel\"", "accepted \"user\""),
            ("name=KESTREL held", "name=user held"),
            ("kestrel's car", "user's car"),
            (
                "Kestrels KestrelX xKestrel 1Kestrel",
                "Kestrels KestrelX xKestrel 1Kestrel",
            ),
            ("\u{E9}Kestrel\u{E9}", "\u{E9}user\u{E9}"),
        ];
        for (row, expected) in cases {
            assert_eq!(without_names(row, &hidden), expected, "{row}");
        }
    }

    /// Nothing hidden, nothing to find: the row is the row, not a copy.
    #[test]
    fn a_row_without_a_hidden_name_is_left_as_it_is() {
        let row = "record_load 145 in 12.5 ms";
        assert!(matches!(without_names(row, &[]), Cow::Borrowed(_)));
        assert!(matches!(
            without_names(row, &names(&["Kestrel"])),
            Cow::Borrowed(_)
        ));
    }

    /// A one- or two-letter name only as written: `A` takes `Region A`, not
    /// every article.
    #[test]
    fn a_short_name_is_hidden_only_as_written() {
        let hidden = names(&["A", "Jd"]);
        assert_eq!(
            without_names("a car in Region A; jd Jd JD", &hidden),
            "a car in Region user; jd user JD"
        );
    }

    /// Two names, the same one twice in another case, and a name that is
    /// not one word: each word of it hidden, the list kept short.
    #[test]
    fn the_list_holds_each_word_once() {
        let hidden = names(&["Kestrel", "kestrel", "Ace", "Two Words"]);
        assert_eq!(hidden, ["Kestrel", "Ace", "Two", "Words"]);
        assert_eq!(
            without_names("Ace beat Kestrel; Two Words", &hidden),
            "user beat user; user user"
        );
    }

    /// What the player typed: quoted in a development build, its length
    /// alone in a public one.
    #[test]
    fn typed_text_is_logged_by_the_build_s_rule() {
        if PUBLIC {
            assert_eq!(typed("Bad ger"), "(7 characters, not logged)");
        } else {
            assert_eq!(typed("Bad ger"), "\"Bad ger\"");
        }
    }

    /// A development build logs names as they are: telling it one keeps
    /// nothing. A public build keeps it.
    #[test]
    fn hide_profile_name_keeps_names_only_in_a_public_build() {
        hide_profile_name("Wvutsrq");
        let kept = HIDDEN
            .lock()
            .unwrap_or_else(|held| held.into_inner())
            .iter()
            .any(|name| name == "Wvutsrq");
        assert_eq!(kept, PUBLIC);
        if PUBLIC {
            assert_eq!(
                hidden_names("profiles/Wvutsrq/career.txt", true),
                "profiles/user/career.txt"
            );
        }
    }

    #[test]
    fn whole_rows_are_cut_at_a_line_break() {
        let chunk = "aaaa\nbbbb\ncccc\n";
        assert_eq!(rows_within(chunk, 100), chunk.len());
        assert_eq!(rows_within(chunk, chunk.len()), chunk.len());
        assert_eq!(rows_within(chunk, 12), 10);
        assert_eq!(rows_within(chunk, 10), 10);
        assert_eq!(rows_within(chunk, 9), 5);
        assert_eq!(rows_within(chunk, 4), 0);
        assert_eq!(rows_within("\u{E9}\u{E9}\n\u{E9}", 3), 0);
        assert_eq!(rows_within("\u{E9}\u{E9}\n\u{E9}", 5), 5);
    }

    /// A public build's one file: emptied at the player's start, the header
    /// and the `boot` row first; added to at the runtime's own start, no
    /// second header.
    #[test]
    fn a_public_log_is_written_over_at_a_start_and_added_to_at_a_relaunch() {
        let _one = one_logger();
        let path = temp_log("one-file");
        fs::write(&path, "an older run's rows\n").unwrap();
        let mut logger = RunLogger::public_at(&path, false, PUBLIC_CAP, Instant::now());
        logger.event("relaunch", "Career");
        logger.close();
        drop(logger);
        let first = fs::read_to_string(&path).unwrap();
        assert!(first.starts_with(&format!("{CSV_HEADER}\n")), "{first}");
        assert!(!first.contains("an older run"));
        assert!(first.contains(&format!(",boot,{}", ",".repeat(csv_column_count() - 3))));
        assert!(first.contains(&format!("native Vita runtime started log={path}")));

        let mut again = RunLogger::public_at(&path, true, PUBLIC_CAP, Instant::now());
        again.event("profile", "loaded");
        again.close();
        drop(again);
        let both = fs::read_to_string(&path).unwrap();
        let _ = fs::remove_file(&path);
        assert!(both.starts_with(&first));
        let added = &both[first.len()..];
        assert!(!added.contains(CSV_HEADER));
        assert!(added.contains("native Vita runtime started again by itself"));
        assert!(added.contains(",profile,"));
        for row in both.lines() {
            assert_eq!(columns(row), csv_column_count(), "{row}");
        }
    }

    /// The cap: whole rows, then `log_full`, then nothing; never past the
    /// cap. A relaunch onto the full file writes nothing either.
    #[test]
    fn a_public_log_stops_at_its_cap_with_one_closing_row() {
        let _one = one_logger();
        let path = temp_log("cap");
        let cap = 8 * 1024;
        let mut logger = RunLogger::public_at(&path, false, cap, Instant::now());
        logger.set_pose(pose());
        for n in 0..400 {
            logger.event("record_load", &format!("record {n} loaded in 1.25 ms"));
        }
        logger.flush();
        assert!(!logger.enabled());
        logger.event("record_load", "after the cap");
        logger.sample(RuntimeSample::default(), || {
            unreachable!("no row past the cap")
        });
        logger.close();
        drop(logger);
        let written = fs::read_to_string(&path).unwrap();
        assert!(written.len() <= cap, "{} bytes", written.len());
        assert!(written.len() > cap - CLOSING_ROOM - 200);
        let rows: Vec<&str> = written.lines().collect();
        let last = rows.last().unwrap();
        assert!(last.contains(",log_full,"), "{last}");
        assert_eq!(written.matches(",log_full,").count(), 1);
        assert!(!written.contains("after the cap"));
        for row in &rows {
            assert_eq!(columns(row), csv_column_count(), "{row}");
        }

        let mut again = RunLogger::public_at(&path, true, cap, Instant::now());
        again.event("profile", "loaded");
        again.close();
        drop(again);
        let after = fs::read_to_string(&path).unwrap();
        let _ = fs::remove_file(&path);
        assert_eq!(after, written);
    }

    /// The triangles are summed for a row written and no other frame, and
    /// stand in their two columns.
    #[test]
    fn the_triangles_are_asked_for_with_a_row() {
        let _one = one_logger();
        let path = temp_log("triangles");
        let mut logger = RunLogger::public_at(&path, false, PUBLIC_CAP, Instant::now());
        logger.last_sample = Instant::now() - Duration::from_secs(20);
        logger.sample(RuntimeSample::default(), || (1234, 56789));
        logger.sample(RuntimeSample::default(), || {
            unreachable!("no row so soon after the last")
        });
        logger.close();
        drop(logger);
        let written = fs::read_to_string(&path).unwrap();
        let _ = fs::remove_file(&path);
        let at = |name: &str| CSV_HEADER.split(',').position(|column| column == name);
        let rows: Vec<Vec<&str>> = written
            .lines()
            .filter(|row| row.contains(",sample,"))
            .map(|row| row.split(',').collect())
            .collect();
        assert_eq!(rows.len(), 1, "{written}");
        assert_eq!(rows[0][at("draw_triangles").unwrap()], "1234");
        assert_eq!(rows[0][at("total_triangles").unwrap()], "56789");
    }

    /// The `log_full` row fits the room kept for it, pose and all.
    #[test]
    fn the_closing_row_fits_its_room() {
        let _one = one_logger();
        let mut logger =
            RunLogger::begin("unused", None, 0, Some(PUBLIC_CAP), true, Instant::now());
        logger.set_pose(EventPose {
            x: -12345.678,
            y: -12345.678,
            z: -12345.678,
            speed_kmh: -1234.5,
            heading_deg: -359.99,
            pitch_deg: -180.0,
            roll_deg: -180.0,
            record: usize::MAX,
        });
        let mut row = String::new();
        logger.write_full_row(&mut row, PUBLIC_CAP);
        assert!(row.len() < CLOSING_ROOM, "{} bytes", row.len());
        assert_eq!(columns(&row), csv_column_count());
    }

    /// A private logger writes the hidden names as `user` in every row's
    /// message, the rows other threads noted included; the kind column is
    /// the code's own and stays.
    #[test]
    fn a_private_log_hides_the_names_in_every_message() {
        let _one = one_logger();
        hide_in(
            &mut HIDDEN.lock().unwrap_or_else(|held| held.into_inner()),
            "Qzxvwkj",
        );
        let path = temp_log("private");
        let mut logger = RunLogger::public_at(&path, false, PUBLIC_CAP, Instant::now());
        logger.event(
            "profile",
            "Qzxvwkj loaded from save/profiles/Qzxvwkj/career.txt",
        );
        note_event("sleep_wake", "Qzxvwkj, asleep".to_string());
        logger.close();
        drop(logger);
        let written = fs::read_to_string(&path).unwrap();
        let _ = fs::remove_file(&path);
        assert!(!written.contains("Qzxvwkj"), "{written}");
        assert!(written.contains(",profile,"));
        assert!(written.contains("user loaded from save/profiles/user/career.txt"));
        assert!(written.contains("user  asleep"));
    }

    /// The crash's row appended past the writer stays where it landed: the
    /// writer appends too, so its next chunk goes after it.
    #[test]
    fn a_crash_row_is_not_written_over_by_the_writer() {
        let path = temp_log("last-resort");
        let (file, length) = open_public(&path, false).unwrap();
        assert_eq!(length, 0);
        let writer = CardWriter::start(file).unwrap();
        assert!(writer.send("first\n".to_string()));
        // Let the writer's chunk land before the row is appended.
        let wait = Instant::now();
        while fs::metadata(&path).map_or(0, |meta| meta.len()) < 6
            && wait.elapsed() < Duration::from_secs(5)
        {
            thread::sleep(Duration::from_millis(1));
        }
        let message = append_last_row(&path, 1.5, "panic", "at src/x.rs:1, oh\nno");
        assert_eq!(message, "at src/x.rs:1  oh no");
        assert!(writer.send("after\n".to_string()));
        drop(writer);
        let written = fs::read_to_string(&path).unwrap();
        let _ = fs::remove_file(&path);
        let rows: Vec<&str> = written.lines().collect();
        assert_eq!(rows.len(), 3, "{written}");
        assert_eq!(rows[0], "first");
        assert!(rows[1].starts_with("1.500,panic,"), "{}", rows[1]);
        assert!(rows[1].ends_with(",at src/x.rs:1  oh no"));
        assert_eq!(columns(rows[1]), csv_column_count());
        assert_eq!(rows[2], "after");
    }

    #[test]
    fn a_message_containing_commas_cannot_add_columns() {
        let raw = "hash=0x1234, name=A,B";
        let clean = raw.replace([',', '\n', '\r'], " ");
        let mut buffer = String::new();
        write_event_row(&mut buffer, 1.0, "region_texture_unresolved", None);
        buffer.push(',');
        buffer.push_str(&clean);
        assert_eq!(columns(&buffer), csv_column_count());
    }
}
