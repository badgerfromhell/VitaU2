//! Sleep and wake on the Vita (ours, 2026-12-09: the original is a PC game,
//! and the Author asked that a sleep anywhere be survived).
//!
//! What a sleep breaks, and where each is answered:
//!
//! - **The card's file handles.** A homebrew's handles on the memory card
//!   do not live through a suspend (the reason for the FdFix plugin, a
//!   kernel patch a player may not have). Every handle the C library opens
//!   is noted here ([`Table`], through the linker's wraps of `sceIoOpen`
//!   and of the calls on a handle in `main.rs`) with its path, its flags
//!   and its position; a call that fails on a handle opened before the last
//!   wake reopens the file where it was and is made again, once ([`call`]).
//!   Saves, loads, the record stream, the movies, the music and the run log
//!   all go through it, with no change of their own. A handle that worked
//!   all along is never touched.
//! - **The clocks**: the system's put back on a wake; `main.rs` sets the
//!   Clock speed's again from the power callback and from the frame.
//! - **Time**: the frame's time is clamped already (0.05 s); a movie's
//!   clock is moved over the sleep ([`resumes`]).
//! - **The screen**: kept from dimming and the Vita from sleeping on its
//!   own while the game plays ([`mark_playing`], [`keep_awake_due`]).
//!
//! The Vita tells a game only that it woke: ScePower's mask for a user's
//! callback, `0x00361180`, holds the resume bits and none of the suspend
//! ones. So the sleep's own run-log line is written at the wake, dated by
//! the power thread's last heartbeat ([`sleep_lines`]).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

/// The handles noted at once: the C library's own limit is about this.
pub const SLOTS: usize = 128;
/// A path longer than this is not noted, and its handle not reopened.
pub const PATH_BYTES: usize = 255;
/// `SceIoMode` bits a reopen leaves out: it must not make, empty or refuse
/// the file it opened before.
pub const O_CREAT: i32 = 0x0200;
pub const O_TRUNC: i32 = 0x0400;
pub const O_EXCL: i32 = 0x0800;

/// ScePower's callback bits a user's callback can get
/// (`SCE_POWER_CB_VALID_MASK_NON_SYSTEM`, `0x00361180`) that mean a wake:
/// after the system's resume (`0x80`), resuming (`0x20000`), resumed
/// (`0x40000`), the unnamed `0x100000` and the application's resume
/// (`0x200000`).
pub const RESUME_BITS: u32 = 0x0000_0080 | 0x0002_0000 | 0x0004_0000 | 0x0010_0000 | 0x0020_0000;

#[derive(Clone, Copy)]
struct Slot {
    /// The handle the C library holds; 0 a free slot.
    uid: i32,
    /// The handle its calls go to now: `uid`, or a reopen's.
    now: i32,
    flags: i32,
    mode: i32,
    /// Where the next read or write lands, as the calls moved it.
    pos: i64,
    /// Whether any byte of it was read or written.
    used: bool,
    /// [`Table::epoch`] when the handle was opened or last reopened.
    epoch: u32,
    len: u16,
    path: [u8; PATH_BYTES],
}

const FREE: Slot = Slot {
    uid: 0,
    now: 0,
    flags: 0,
    mode: 0,
    pos: 0,
    used: false,
    epoch: 0,
    len: 0,
    path: [0; PATH_BYTES],
};

/// The card's open handles, for reopening after a wake.
pub struct Table {
    slots: [Slot; SLOTS],
    /// The wakes so far.
    epoch: u32,
    /// Handles reopened after a wake, and reopens refused.
    pub reopened: u32,
    pub refused: u32,
    /// Opens not noted: the table full or the path too long.
    pub untracked: u32,
    /// Wakes a failed call found before the power callback told them.
    pub found: u32,
}

impl Default for Table {
    fn default() -> Self {
        Self::new()
    }
}

impl Table {
    pub const fn new() -> Self {
        Self {
            slots: [FREE; SLOTS],
            epoch: 0,
            reopened: 0,
            refused: 0,
            untracked: 0,
            found: 0,
        }
    }

    fn find(&self, uid: i32) -> Option<usize> {
        if uid <= 0 {
            return None;
        }
        self.slots.iter().position(|slot| slot.uid == uid)
    }

    /// The handle `uid` from an open of `path` (its bytes, no NUL).
    pub fn opened(&mut self, uid: i32, path: &[u8], flags: i32, mode: i32) {
        if uid <= 0 {
            return;
        }
        // A handle number the system gave again replaces its old note.
        let index = self
            .find(uid)
            .or_else(|| self.slots.iter().position(|slot| slot.uid == 0));
        let (Some(index), true) = (index, path.len() <= PATH_BYTES) else {
            self.untracked = self.untracked.saturating_add(1);
            return;
        };
        let mut slot = FREE;
        slot.uid = uid;
        slot.now = uid;
        slot.flags = flags;
        slot.mode = mode;
        slot.epoch = self.epoch;
        slot.len = path.len() as u16;
        slot.path[..path.len()].copy_from_slice(path);
        self.slots[index] = slot;
    }

    /// `uid` closed: its note gone; the handle to close, a reopen's when
    /// there was one.
    pub fn closed(&mut self, uid: i32) -> i32 {
        match self.find(uid) {
            Some(index) => {
                let now = self.slots[index].now;
                self.slots[index] = FREE;
                now
            }
            None => uid,
        }
    }

    /// The handle `uid`'s calls go to.
    pub fn handle(&self, uid: i32) -> i32 {
        self.find(uid).map_or(uid, |index| self.slots[index].now)
    }

    /// `uid` read or written `bytes` on.
    pub fn moved(&mut self, uid: i32, bytes: i64) {
        if let Some(index) = self.find(uid) {
            self.slots[index].pos = self.slots[index].pos.saturating_add(bytes);
            self.slots[index].used = true;
        }
    }

    /// `uid` read or written at a place of the call's own, which moves
    /// nothing.
    pub fn touched(&mut self, uid: i32) {
        if let Some(index) = self.find(uid) {
            self.slots[index].used = true;
        }
    }

    /// `uid` sought to `at`.
    pub fn placed(&mut self, uid: i32, at: i64) {
        if let Some(index) = self.find(uid) {
            self.slots[index].pos = at;
        }
    }

    /// The path of a handle opened to read with nothing read of it, which
    /// closed now was opened for nothing (`file_census::Unread`).
    pub fn unread(&self, uid: i32) -> Option<&[u8]> {
        /// `SCE_O_WRONLY`, which `SCE_O_RDWR` holds too.
        const WRITES: i32 = 2;
        let slot = &self.slots[self.find(uid)?];
        (!slot.used && slot.flags & WRITES == 0)
            .then(|| &slot.path[..usize::from(slot.len).min(PATH_BYTES)])
    }

    /// A wake: every handle opened before it may be gone.
    pub fn resumed(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
    }

    /// Handles noted now.
    pub fn open(&self) -> usize {
        self.slots.iter().filter(|slot| slot.uid != 0).count()
    }

    /// The run log's figures: open, reopened, refused, untracked.
    pub fn line(&self) -> String {
        format!(
            "{} card handles open, {} reopened after a wake, {} reopens refused, {} not noted, {} wakes found before their callback",
            self.open(),
            self.reopened,
            self.refused,
            self.untracked,
            self.found
        )
    }
}

/// The card's calls a reopen makes: the real ones on the Vita, a stand-in
/// in the tests.
pub trait Card {
    /// `path` NUL-terminated.
    fn open(&self, path: &[u8], flags: i32, mode: i32) -> i32;
    /// From the file's start; the new position, or a negative error.
    fn seek(&self, handle: i32, to: i64) -> i64;
    fn close(&self, handle: i32) -> i32;
    /// Whether the Vita has slept since the power thread last ran
    /// ([`beat_stale`]): a wake its callback has not told yet.
    fn slept(&self) -> bool {
        false
    }
    /// Waits a little for the power thread to run its callback.
    fn await_beat(&self) {}
}

fn lock(table: &Mutex<Table>) -> MutexGuard<'_, Table> {
    table.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// The handle `uid`'s calls go to.
pub fn handle(table: &Mutex<Table>, uid: i32) -> i32 {
    lock(table).handle(uid)
}

/// `op` on `uid`'s handle; when it fails (negative) on a handle opened
/// before the last wake, the file reopened where it was and `op` made once
/// more on the new handle.
pub fn call(table: &Mutex<Table>, card: &impl Card, uid: i32, op: impl Fn(i32) -> i64) -> i64 {
    let result = op(handle(table, uid));
    if result >= 0 {
        return result;
    }
    if let Some(handle) = reopen(table, card, uid) {
        return op(handle);
    }
    // A wake not told yet: the card's calls run on core 0 and the power
    // thread on cores 1 and 2, so a handle can fail before the callback
    // has run. A heartbeat stale on the wall clock says the Vita slept; the
    // callback is waited for a little, and, told or not, the handles
    // opened before are taken as the sleep's.
    if card.slept() {
        card.await_beat();
        {
            let mut held = lock(table);
            if let Some(index) = held.find(uid) {
                if held.slots[index].epoch == held.epoch {
                    held.resumed();
                    held.found = held.found.saturating_add(1);
                }
            }
        }
        if let Some(handle) = reopen(table, card, uid) {
            return op(handle);
        }
    }
    result
}

/// `uid`'s file opened again at its position, when it was opened before
/// the last wake; the new handle. The old one is not closed: across a
/// sleep its number may have been given to another file.
pub fn reopen(table: &Mutex<Table>, card: &impl Card, uid: i32) -> Option<i32> {
    let (path, flags, mode, pos, old) = {
        let held = lock(table);
        let slot = &held.slots[held.find(uid)?];
        if slot.epoch == held.epoch {
            return None;
        }
        let mut path = [0u8; PATH_BYTES + 1];
        path[..usize::from(slot.len)].copy_from_slice(&slot.path[..usize::from(slot.len)]);
        (
            path,
            slot.flags & !(O_CREAT | O_TRUNC | O_EXCL),
            slot.mode,
            slot.pos,
            slot.now,
        )
    };
    let refuse = |table: &Mutex<Table>| {
        let mut held = lock(table);
        held.refused = held.refused.saturating_add(1);
        None
    };
    let new = card.open(&path, flags, mode);
    if new <= 0 {
        return refuse(table);
    }
    if pos != 0 && card.seek(new, pos) != pos {
        card.close(new);
        return refuse(table);
    }
    let mut held = lock(table);
    let epoch = held.epoch;
    let Some(index) = held.find(uid) else {
        drop(held);
        card.close(new);
        return None;
    };
    if held.slots[index].now != old {
        // Another thread reopened it meanwhile: theirs stands.
        let theirs = held.slots[index].now;
        drop(held);
        card.close(new);
        return Some(theirs);
    }
    held.slots[index].now = new;
    held.slots[index].epoch = epoch;
    held.reopened = held.reopened.saturating_add(1);
    Some(new)
}

/// The run's table.
pub static TABLE: Mutex<Table> = Mutex::new(Table::new());

/// [`Table::opened`] on the run's table.
pub fn noted(uid: i32, path: &[u8], flags: i32, mode: i32) {
    lock(&TABLE).opened(uid, path, flags, mode);
}

/// Hands `note` [`Table::unread`]'s path on the run's table, if any.
pub fn if_unread(uid: i32, note: impl FnOnce(&[u8])) {
    if let Some(path) = lock(&TABLE).unread(uid) {
        note(path);
    }
}

/// [`Table::closed`] on the run's table.
pub fn forget(uid: i32) -> i32 {
    lock(&TABLE).closed(uid)
}

/// [`Table::moved`] on the run's table.
pub fn moved(uid: i32, bytes: i64) {
    lock(&TABLE).moved(uid, bytes);
}

/// [`Table::touched`] on the run's table.
pub fn touched(uid: i32) {
    lock(&TABLE).touched(uid);
}

/// [`Table::placed`] on the run's table.
pub fn placed(uid: i32, at: i64) {
    lock(&TABLE).placed(uid, at);
}

/// [`Table::line`] of the run's table.
pub fn table_line() -> String {
    lock(&TABLE).line()
}

/// The wakes so far: a movie moves its clock over one, the frame sets the
/// clocks again after one.
static RESUMES: AtomicU32 = AtomicU32::new(0);

/// A wake: the count moved on and the card's handles marked for reopening.
pub fn resumed() -> u32 {
    lock(&TABLE).resumed();
    RESUMES.fetch_add(1, Ordering::AcqRel).wrapping_add(1)
}

/// The wakes so far.
pub fn resumes() -> u32 {
    RESUMES.load(Ordering::Acquire)
}

/// Options > Display > Keep Screen Awake (ours), as the settings hold it.
static KEEP_AWAKE: AtomicBool = AtomicBool::new(true);
/// The milliseconds of [`clock_ms`] the game last played at.
static PLAYED_AT: AtomicU64 = AtomicU64::new(0);
/// How long after the last [`mark_playing`] the screen is still kept awake:
/// a menu left alone falls back to the system's own timers.
pub const PLAYING_GRACE_MS: u64 = 3_000;
/// How often the power thread asks the system to keep the screen on.
pub const TICK_MS: u64 = 1_000;

/// A clock in milliseconds from the first call.
pub fn clock_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis()
        .min(u128::from(u64::MAX)) as u64
}

/// The setting, as changed.
pub fn set_keep_awake(on: bool) {
    KEEP_AWAKE.store(on, Ordering::Relaxed);
}

/// The game is playing this frame: the world unpaused, a race, a movie, a
/// load.
pub fn mark_playing() {
    PLAYED_AT.store(clock_ms().max(1), Ordering::Relaxed);
}

/// Whether the power thread keeps the screen awake at `now` (ms): the
/// setting on and the game played within [`PLAYING_GRACE_MS`].
pub fn keep_awake_due(setting: bool, played_at: u64, now: u64) -> bool {
    setting && played_at != 0 && now.saturating_sub(played_at) <= PLAYING_GRACE_MS
}

/// [`keep_awake_due`] now.
pub fn keep_awake_now() -> bool {
    keep_awake_due(
        KEEP_AWAKE.load(Ordering::Relaxed),
        PLAYED_AT.load(Ordering::Relaxed),
        clock_ms(),
    )
}

/// The ScePower callback's bits by name, for the run log.
pub fn bit_names(bits: u32) -> String {
    const NAMES: [(u32, &str); 8] = [
        (0x0000_0080, "after-system-resume"),
        (0x0000_0100, "battery-online"),
        (0x0000_1000, "power-online"),
        (0x0002_0000, "system-resuming"),
        (0x0004_0000, "system-resume"),
        (0x0010_0000, "0x100000"),
        (0x0020_0000, "app-resume"),
        (0x0040_0000, "app-suspend"),
    ];
    let named: Vec<&str> = NAMES
        .iter()
        .filter(|(bit, _)| bits & bit != 0)
        .map(|(_, name)| *name)
        .collect();
    let rest = bits & !NAMES.iter().fold(0, |all, (bit, _)| all | bit);
    let mut text = format!("0x{bits:08X}");
    if !named.is_empty() {
        text.push_str(&format!(" ({})", named.join(" ")));
    }
    if rest != 0 {
        text.push_str(&format!(" and 0x{rest:08X}"));
    }
    text
}

/// A wall clock's seconds since 1970 as `HH:MM:SS` of its day (UTC: the
/// Vita's own zone is not read).
pub fn time_of_day(seconds: u64) -> String {
    let day = seconds % 86_400;
    format!(
        "{:02}:{:02}:{:02} UTC",
        day / 3600,
        day % 3600 / 60,
        day % 60
    )
}

/// The heartbeat's gap past which a callback is taken for the first after
/// a sleep: the power thread beats every [`TICK_MS`].
pub const SLEPT_GAP_SECONDS: u64 = 3;

/// The power thread's last heartbeat: the wall clock's seconds and
/// [`clock_ms`].
static BEAT_WALL: AtomicU64 = AtomicU64::new(0);
static BEAT_MS: AtomicU64 = AtomicU64::new(0);

/// The power thread's heartbeat, at `wall` seconds; also at the end of its
/// callback.
pub fn beat(wall: u64) {
    BEAT_WALL.store(wall, Ordering::Release);
    BEAT_MS.store(clock_ms(), Ordering::Release);
}

/// The last heartbeat: the wall clock's seconds and [`clock_ms`].
pub fn last_beat() -> (u64, u64) {
    (
        BEAT_WALL.load(Ordering::Acquire),
        BEAT_MS.load(Ordering::Acquire),
    )
}

/// Whether the heartbeat at `last_beat_wall` is too old at `now_wall` for
/// the power thread to have run since: the Vita slept in between.
pub fn beat_stale(last_beat_wall: u64, now_wall: u64) -> bool {
    last_beat_wall != 0 && now_wall.saturating_sub(last_beat_wall) >= SLEPT_GAP_SECONDS
}

/// The run log's lines for a power callback with `bits`: the wall clock at
/// the power thread's last heartbeat and now, and the game's own clock
/// (`std::time::Instant`) over the same span. A wake after a gap writes the
/// sleep's line first, dated by the heartbeat; a callback straight after
/// another writes only its own.
pub fn sleep_lines(
    bits: u32,
    last_beat_wall: u64,
    now_wall: u64,
    game_gap_ms: u64,
    resume: u32,
) -> Vec<(&'static str, String)> {
    let mut lines = Vec::new();
    let wall_gap = now_wall.saturating_sub(last_beat_wall);
    let woke = bits & RESUME_BITS != 0;
    if woke && beat_stale(last_beat_wall, now_wall) {
        lines.push((
            "power_suspend",
            format!(
                "asleep from about {} (the power thread's last heartbeat; the Vita tells a game only of its wake)",
                time_of_day(last_beat_wall)
            ),
        ));
    }
    lines.push((
        if woke { "power_resume" } else { "power" },
        format!(
            "bits {}{}; {} s on the wall clock since the last heartbeat, {:.1} s on the game's",
            bit_names(bits),
            if woke {
                format!(", wake {resume}")
            } else {
                String::new()
            },
            wall_gap,
            game_gap_ms as f64 / 1000.0,
        ),
    ));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// A card whose handles a sleep takes away, as the Vita's do.
    #[derive(Default)]
    struct FakeCard {
        files: RefCell<HashMap<Vec<u8>, Vec<u8>>>,
        /// Open handles: path, position.
        handles: RefCell<HashMap<i32, (Vec<u8>, i64)>>,
        next: RefCell<i32>,
        opens: RefCell<u32>,
        /// The heartbeat stale: a sleep the callback has not told.
        slept: RefCell<bool>,
    }

    impl FakeCard {
        fn with(path: &str, bytes: &[u8]) -> Self {
            let card = FakeCard::default();
            card.files
                .borrow_mut()
                .insert(path.as_bytes().to_vec(), bytes.to_vec());
            *card.next.borrow_mut() = 0x4001_0000;
            card
        }

        /// The C library's open, through the table.
        fn open_noted(&self, table: &Mutex<Table>, path: &str, flags: i32) -> i32 {
            let mut z = path.as_bytes().to_vec();
            z.push(0);
            let uid = self.open(&z, flags, 0o666);
            lock(table).opened(uid, path.as_bytes(), flags, 0o666);
            uid
        }

        /// A sleep: every handle gone.
        fn sleep(&self) {
            self.handles.borrow_mut().clear();
        }

        /// The C library's read of `n` bytes, through the table.
        fn read(&self, table: &Mutex<Table>, uid: i32, n: usize) -> Result<Vec<u8>, i64> {
            let out = RefCell::new(Vec::new());
            let result = call(table, self, uid, |handle| {
                let mut handles = self.handles.borrow_mut();
                let Some((path, pos)) = handles.get_mut(&handle) else {
                    return -0x7FFE_FFF7; // EBADF
                };
                let files = self.files.borrow();
                let file = &files[path.as_slice()];
                let start = (*pos as usize).min(file.len());
                let end = (start + n).min(file.len());
                *out.borrow_mut() = file[start..end].to_vec();
                *pos = end as i64;
                (end - start) as i64
            });
            if result < 0 {
                return Err(result);
            }
            lock(table).moved(uid, result);
            Ok(out.into_inner())
        }
    }

    impl Card for FakeCard {
        fn open(&self, path: &[u8], flags: i32, _mode: i32) -> i32 {
            *self.opens.borrow_mut() += 1;
            let path = path.split(|&b| b == 0).next().unwrap_or_default().to_vec();
            if flags & O_TRUNC != 0 {
                self.files.borrow_mut().insert(path.clone(), Vec::new());
            }
            if !self.files.borrow().contains_key(&path) {
                return -0x7FFE_FFFE; // ENOENT
            }
            let mut next = self.next.borrow_mut();
            *next += 1;
            self.handles.borrow_mut().insert(*next, (path, 0));
            *next
        }

        fn seek(&self, handle: i32, to: i64) -> i64 {
            match self.handles.borrow_mut().get_mut(&handle) {
                Some((_, pos)) => {
                    *pos = to;
                    to
                }
                None => -1,
            }
        }

        fn close(&self, handle: i32) -> i32 {
            if self.handles.borrow_mut().remove(&handle).is_some() {
                0
            } else {
                -1
            }
        }

        fn slept(&self) -> bool {
            *self.slept.borrow()
        }
    }

    const PATH: &str = "ux0:data/nfsu2/TRACKS/STREAML4RA.BUN";

    #[test]
    fn a_read_across_a_sleep_reopens_where_it_was() {
        let table = Mutex::new(Table::new());
        let card = FakeCard::with(PATH, b"0123456789abcdef");
        let uid = card.open_noted(&table, PATH, 1);
        assert_eq!(card.read(&table, uid, 4).unwrap(), b"0123");
        card.sleep();
        lock(&table).resumed();
        assert_eq!(card.read(&table, uid, 4).unwrap(), b"4567", "at its place");
        assert_eq!(
            card.read(&table, uid, 4).unwrap(),
            b"89ab",
            "on the new handle"
        );
        let held = lock(&table);
        assert_eq!((held.reopened, held.refused), (1, 0));
        assert_ne!(held.handle(uid), uid);
    }

    #[test]
    fn a_wake_not_yet_told_is_found_by_the_heartbeat() {
        let table = Mutex::new(Table::new());
        let card = FakeCard::with(PATH, b"0123456789");
        let uid = card.open_noted(&table, PATH, 1);
        assert_eq!(card.read(&table, uid, 2).unwrap(), b"01");
        card.sleep();
        *card.slept.borrow_mut() = true;
        assert_eq!(card.read(&table, uid, 2).unwrap(), b"23");
        let held = lock(&table);
        assert_eq!((held.found, held.reopened), (1, 1));
        drop(held);
        // The callback's own wake after it: the handle already the new one.
        lock(&table).resumed();
        assert_eq!(card.read(&table, uid, 2).unwrap(), b"45");
        assert_eq!(lock(&table).reopened, 1);
        assert!(beat_stale(100, 103) && !beat_stale(100, 102) && !beat_stale(0, 500));
    }

    #[test]
    fn a_handle_that_lived_through_is_left_alone() {
        let table = Mutex::new(Table::new());
        let card = FakeCard::with(PATH, b"0123456789");
        let uid = card.open_noted(&table, PATH, 1);
        lock(&table).resumed();
        assert_eq!(card.read(&table, uid, 3).unwrap(), b"012");
        assert_eq!(*card.opens.borrow(), 1, "no reopen");
        assert_eq!(lock(&table).handle(uid), uid);
    }

    #[test]
    fn a_failure_without_a_wake_is_not_retried() {
        let table = Mutex::new(Table::new());
        let card = FakeCard::with(PATH, b"0123456789");
        let uid = card.open_noted(&table, PATH, 1);
        card.sleep();
        assert!(card.read(&table, uid, 3).is_err());
        assert_eq!(*card.opens.borrow(), 1, "no reopen");
    }

    #[test]
    fn a_write_reopened_neither_empties_nor_makes_the_file() {
        let table = Mutex::new(Table::new());
        let card = FakeCard::with("ux0:log.csv", b"");
        // Opened as `File::create` opens: write, create, truncate.
        let uid = card.open_noted(&table, "ux0:log.csv", 2 | O_CREAT | O_TRUNC);
        card.files
            .borrow_mut()
            .insert(b"ux0:log.csv".to_vec(), b"row 1\n".to_vec());
        lock(&table).moved(uid, 6);
        card.sleep();
        lock(&table).resumed();
        let reopened = reopen(&table, &card, uid).unwrap();
        assert_eq!(
            card.files.borrow()[b"ux0:log.csv".as_slice()],
            b"row 1\n",
            "not emptied"
        );
        assert_eq!(card.handles.borrow()[&reopened].1, 6, "after the row");
        // Once a wake: a second failure does not reopen again.
        card.sleep();
        assert_eq!(reopen(&table, &card, uid), None);
    }

    #[test]
    fn a_file_gone_in_the_sleep_is_refused_and_closed_as_it_was() {
        let table = Mutex::new(Table::new());
        let card = FakeCard::with(PATH, b"0123");
        let uid = card.open_noted(&table, PATH, 1);
        card.sleep();
        card.files.borrow_mut().clear();
        lock(&table).resumed();
        assert!(card.read(&table, uid, 2).is_err());
        assert_eq!(lock(&table).refused, 1);
        assert_eq!(lock(&table).closed(uid), uid);
        assert_eq!(lock(&table).open(), 0);
    }

    #[test]
    fn a_seek_keeps_the_place_a_reopen_returns_to() {
        let table = Mutex::new(Table::new());
        let card = FakeCard::with(PATH, b"0123456789");
        let uid = card.open_noted(&table, PATH, 1);
        let at = call(&table, &card, uid, |handle| card.seek(handle, 7));
        lock(&table).placed(uid, at);
        card.sleep();
        lock(&table).resumed();
        assert_eq!(card.read(&table, uid, 3).unwrap(), b"789");
    }

    /// A handle opened to read and never read is told from one read, by its
    /// position or at a place of the call's own, and from one to write.
    #[test]
    fn a_handle_never_read_is_told() {
        let mut table = Table::new();
        table.opened(1, b"ux0:a", 1, 0);
        assert_eq!(table.unread(1), Some(&b"ux0:a"[..]));
        // Its length asked and its place sought, as a whole read starts.
        table.placed(1, 0);
        assert_eq!(table.unread(1), Some(&b"ux0:a"[..]));
        table.moved(1, 16);
        table.placed(1, 0);
        assert_eq!(table.unread(1), None);
        table.opened(2, b"ux0:b", 1, 0);
        table.touched(2);
        assert_eq!(table.unread(2), None);
        table.opened(3, b"ux0:c", 2, 0);
        assert_eq!((table.unread(3), table.unread(4)), (None, None));
    }

    #[test]
    fn the_table_notes_closes_and_overflows() {
        let mut table = Table::new();
        for uid in 1..=SLOTS as i32 {
            table.opened(uid, b"ux0:a", 1, 0);
        }
        table.opened(9999, b"ux0:b", 1, 0);
        assert_eq!((table.open(), table.untracked), (SLOTS, 1));
        assert_eq!(table.handle(9999), 9999, "untracked: as it is");
        assert_eq!(table.closed(5), 5);
        table.opened(9999, &[b'x'; PATH_BYTES + 1], 1, 0);
        assert_eq!(table.untracked, 2, "too long");
        table.opened(9999, b"ux0:b", 1, 0);
        assert_eq!(table.open(), SLOTS);
        assert!(table.line().starts_with("128 card handles open"));
    }

    #[test]
    fn the_screen_is_kept_awake_only_while_playing() {
        assert!(keep_awake_due(true, 10_000, 10_500));
        assert!(keep_awake_due(true, 10_000, 10_000 + PLAYING_GRACE_MS));
        assert!(!keep_awake_due(true, 10_000, 10_001 + PLAYING_GRACE_MS));
        assert!(!keep_awake_due(false, 10_000, 10_500), "the setting off");
        assert!(!keep_awake_due(true, 0, 500), "never played");
    }

    #[test]
    fn a_wake_after_a_gap_writes_the_sleeps_line_first() {
        let lines = sleep_lines(0x0024_0000, 3_600 * 13 + 61, 3_600 * 13 + 361, 1_200, 1);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].0, "power_suspend");
        assert!(lines[0].1.contains("13:01:01 UTC"), "{}", lines[0].1);
        assert_eq!(lines[1].0, "power_resume");
        assert!(
            lines[1].1.contains("system-resume app-resume"),
            "{}",
            lines[1].1
        );
        assert!(
            lines[1].1.contains("300 s on the wall clock"),
            "{}",
            lines[1].1
        );
        assert!(lines[1].1.contains("1.2 s on the game's"), "{}", lines[1].1);
        // The next callback of the same wake: its line alone.
        assert_eq!(sleep_lines(0x80, 100, 101, 5, 1).len(), 1);
        // The charger: no wake.
        let charger = sleep_lines(0x1000, 100, 500, 5, 1);
        assert_eq!(charger.len(), 1);
        assert_eq!(charger[0].0, "power");
        assert_eq!(
            bit_names(0x0800_1000),
            "0x08001000 (power-online) and 0x08000000"
        );
    }
}
