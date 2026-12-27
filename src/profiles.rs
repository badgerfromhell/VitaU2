//! The profiles: the PC's are a folder and a file named after each profile
//! (`%s%s%s`, `0x6FD2F6`; `tools/research-push/NAME.md` 1.1), its covers
//! beside them as `<name> DVD n`. The Profile Manager's rows (`front_end`'s
//! `PROFILE_ROWS`) run the memory card's flows: Create `0x861`, Load
//! `0xC11`, Save `0x4A51`, Delete `0x831` (`0x4A3100`). At boot one profile
//! loads at once, none asks for one, two or more open the list to choose
//! from (`0x4F33A0` case `0x20`).
//!
//! Ours on the card, under the save folder: `profiles/<name>/` holds the
//! profile's `career.txt`, `quickrace.txt` and `records.txt` (the race
//! records, `race_records`), and `profile.txt` names the
//! active one. With none active the career is the unnamed one at the save
//! folder's own `career.txt`, as before profiles. The settings file stays
//! the card's, one for every profile (ours: it holds the controls and the
//! Developer pages). A delete moves the folder to `deleted/`, which nothing
//! reads, so a profile deleted by mistake can be put back by hand.
//!
//! **The PC's profiles** (a request of 2026-11-14): a PC profile's
//! folder copied into the save folder as the PC keeps it (`<name>/<name>`,
//! beside its `<name> DVD n` covers) is listed too, as `<name> (PC)`
//! ([`PC_MARK`]), so the port's own `<name>` and the PC's are both had and
//! either is chosen. Its career goes on in the port's save beside the PC
//! file (`<name>/career.txt`), read from it the first time it loads
//! (`pc_profile`) and again whenever the PC file is replaced, by its
//! payload's checksum kept in [`PC_SOURCE`], and when the reader has changed
//! ([`PC_READER`]); the career it replaces goes to `deleted/`. The PC file
//! itself is never written.
//!
//! **A public build's log** writes no profile's name: every name the store
//! lists, makes or makes active is told to `vita_runlog::hide_profile_name`
//! first, so a row's path or key carries `user` instead.
//!
//! **Career's new career kept unsaved** (its save's question answered No,
//! `career_carry::Carry::new`): the original resets the career alone
//! (`0x532830(1)` at `0x4F38F1`, which with 1 clears only the career's
//! garage, `0x516480`), so the profile's My Cars (the 20 `TUNED_CAR`
//! slots), its race records and its Quick Race choices (the options block
//! `0x83A9E0`) go on in memory with the new career under its name, and its
//! first save writes them all under that name (`0x52A280`). Ours: while no
//! profile holds it they are the files under [`NEW_CAREER`], copied there
//! from the profile it was started from ([`Store::keep_for_new_career`]),
//! moved into the profile's folder at its first save ([`Store::
//! create_new_career`]) and dropped with the carry. Nothing is written into
//! another profile's files or the unnamed career's for it ([`Store::held`]).
//! Create's new profile resets the whole profile (`0x5346F0`: the options
//! `0x515AA0`, My Cars `0x52A8A0`) and keeps none of them.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The profiles' folder under the save folder.
pub const DIR: &str = "profiles";
/// The active profile's name, `active=<name>`.
pub const ACTIVE_FILE: &str = "profile.txt";
/// A profile's career and its Quick Race choices (the PC's profile holds
/// both).
pub const CAREER: &str = "career.txt";
pub const QUICK_RACE: &str = "quickrace.txt";
/// Where a deleted profile goes.
pub const DELETED: &str = "deleted";
/// The unnamed career as it stood when it was first made a profile, kept
/// and never read (ours: the move into the profile's folder is the one
/// step that could lose a career).
pub const BEFORE_PROFILES: &str = "career-before-profiles.txt";
/// A PC profile's mark in the list (ours): `Player (PC)`.
pub const PC_MARK: &str = " (PC)";
/// Beside a PC profile's file: the checksum of the payload its career was
/// read from, `checksum=XXXXXXXX`, and the reader's version, `reader=N`.
pub const PC_SOURCE: &str = "imported.txt";
/// The PC reader's version (ours): a career an older one read is read
/// again. 2: the magazines' meetings done (run 0268's mark: their stars
/// stayed on the map).
pub const PC_READER: u32 = 2;
/// The unsaved new career's files (ours): its Quick Race choices, race
/// records and My Cars until its first save makes it a profile. Not a
/// profile's name (a profile's are letters and digits), so never listed.
pub const NEW_CAREER: &str = "new-career";
/// A profile's files besides its career, which go on with Career's new
/// career ([`Store::keep_for_new_career`]).
pub const KEPT: [&str; 3] = [QUICK_RACE, crate::race_records::FILE, crate::my_cars::FILE];

/// Whose files the run reads and writes ([`Store::holder`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Holder {
    /// The active profile.
    Profile(String),
    /// Career's new career, carried unsaved with no profile active
    /// (`career_carry::Carry::new` at the unnamed career's path).
    NewCareer,
    /// The unnamed career, as before profiles.
    Unnamed,
}

/// The PC profile's name a list key names: `Some("Player")` for `Player (PC)`.
pub fn pc_name(key: &str) -> Option<&str> {
    key.strip_suffix(PC_MARK)
}

/// The payload checksum a PC profile file carries (`+0x14`), which any
/// change to it changes.
fn pc_checksum(file: &Path) -> Option<u32> {
    use std::io::Read;
    let mut head = [0u8; 0x18];
    fs::File::open(file).ok()?.read_exact(&mut head).ok()?;
    Some(u32::from_le_bytes([
        head[0x14], head[0x15], head[0x16], head[0x17],
    ]))
}

/// The profiles under a save folder.
#[derive(Clone, Debug)]
pub struct Store {
    root: PathBuf,
}

/// What the boot found (`0x4F33A0` case `0x20`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Boot {
    /// The profile the run starts with: the active one, or the only one.
    pub active: Option<String>,
    /// Profiles on the card: two or more, and the list opens to choose.
    pub count: usize,
    /// The unnamed career made a profile at this boot, by the name it held.
    pub migrated: Option<String>,
}

impl Store {
    pub fn new(root: impl Into<PathBuf>) -> Store {
        Store { root: root.into() }
    }

    /// A profile's folder: the port's under `profiles/`, a PC one's in the
    /// save folder itself, as the PC keeps it.
    fn folder(&self, key: &str) -> PathBuf {
        match pc_name(key) {
            Some(name) => self.root.join(name),
            None => self.root.join(DIR).join(key),
        }
    }

    /// A profile's career, or the unnamed career's with `None`.
    pub fn career(&self, name: Option<&str>) -> PathBuf {
        match name {
            Some(name) => self.folder(name).join(CAREER),
            None => self.root.join(CAREER),
        }
    }

    /// A profile's Quick Race choices, or the unnamed career's.
    pub fn quick_race(&self, name: Option<&str>) -> PathBuf {
        match name {
            Some(name) => self.folder(name).join(QUICK_RACE),
            None => self.root.join(QUICK_RACE),
        }
    }

    /// A profile's race records (`race_records`), or the unnamed career's.
    pub fn records(&self, name: Option<&str>) -> PathBuf {
        match name {
            Some(name) => self.folder(name).join(crate::race_records::FILE),
            None => self.root.join(crate::race_records::FILE),
        }
    }

    /// A profile's race records: its `records.txt`, or with none a PC
    /// profile's own file's (`pc_profile`, the options block's `+0x30E`,
    /// which a PC profile read in before the records were kept has); none
    /// read, empty.
    pub fn read_records(&self, name: Option<&str>) -> crate::race_records::Records {
        if let Ok(text) = fs::read_to_string(self.records(name)) {
            return crate::race_records::Records::parse(&text).0;
        }
        name.and_then(|key| self.pc_file(key))
            .and_then(|file| fs::read(file).ok())
            .and_then(|bytes| crate::pc_profile::Profile::read(&bytes).ok())
            .map(|profile| profile.race_records)
            .unwrap_or_default()
    }

    /// A PC profile's race records read from its file (`race_records::
    /// Records::from_pc`) written beside its career, a file there before
    /// moved to `deleted/` first, as its career is.
    pub fn pc_records_imported(&self, key: &str, records: &str) -> Result<(), String> {
        let name = pc_name(key).ok_or("not a PC profile")?;
        let path = self.records(Some(key));
        if path.is_file() {
            let bin = self.root.join(DELETED);
            fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
            let to = (1..)
                .map(|n| bin.join(format!("{name}-pc-records-{n}.txt")))
                .find(|path| !path.exists())
                .expect("a free name");
            move_file(&path, &to)?;
        }
        crate::save_file::write(&path, records).map_err(|e| e.to_string())
    }

    /// A profile's My Cars (`my_cars`), or the unnamed career's.
    pub fn my_cars(&self, name: Option<&str>) -> PathBuf {
        match name {
            Some(name) => self.folder(name).join(crate::my_cars::FILE),
            None => self.root.join(crate::my_cars::FILE),
        }
    }

    /// Whose files the run holds: the active profile's; with none, Career's
    /// new career while it is carried unsaved (`career_carry::Carry::new`
    /// at the unnamed career's path); else the unnamed career's.
    pub fn holder(&self) -> Holder {
        match self.active() {
            Some(name) => Holder::Profile(name),
            None => self
                .unnamed_holder(fs::read_to_string(self.root.join(crate::career_carry::FILE)).ok()),
        }
    }

    /// The holder with no profile active, by the career's `carry`.
    fn unnamed_holder(&self, carry: Option<String>) -> Holder {
        let new_carried = carry
            .and_then(|text| crate::career_carry::Carry::parse(&text))
            .is_some_and(|carry| carry.new_at(&self.career(None).to_string_lossy()));
        if new_carried {
            Holder::NewCareer
        } else {
            Holder::Unnamed
        }
    }

    /// [`holder`](Self::holder) for a writer that reads, changes and writes
    /// back: an error when what says whose the files are is there and does
    /// not read, which there gives another career's files.
    fn holder_for_change(&self) -> Result<Holder, String> {
        let active = crate::save_file::read_for_change(&self.root.join(ACTIVE_FILE))?
            .and_then(|text| self.active_in(&text));
        Ok(match active {
            Some(name) => Holder::Profile(name),
            // The carry let go leaves its backup behind: missing, it is none.
            None => self.unnamed_holder(crate::save_file::read_if_there(
                &self.root.join(crate::career_carry::FILE),
            )?),
        })
    }

    /// The run's `file` beside its career ([`KEPT`]: `QUICK_RACE`,
    /// `race_records::FILE`, `my_cars::FILE`): the [`holder`](Self::holder)'s.
    pub fn held(&self, file: &str) -> PathBuf {
        self.held_by(&self.holder(), file)
    }

    fn held_by(&self, holder: &Holder, file: &str) -> PathBuf {
        match holder {
            Holder::Profile(name) => self.folder(name).join(file),
            Holder::NewCareer => self.root.join(NEW_CAREER).join(file),
            Holder::Unnamed => self.root.join(file),
        }
    }

    /// The run's race records (`read_records` of the [`holder`](Self::
    /// holder)).
    pub fn read_held_records(&self) -> crate::race_records::Records {
        match self.holder() {
            Holder::Profile(name) => self.read_records(Some(&name)),
            Holder::NewCareer => fs::read_to_string(self.held(crate::race_records::FILE))
                .map(|text| crate::race_records::Records::parse(&text).0)
                .unwrap_or_default(),
            Holder::Unnamed => self.read_records(None),
        }
    }

    /// `run` registered into the run's race records (`0x551430`) and the
    /// file written when it changed them, each entry's comment `describe`'s;
    /// the run log's line. Records that are there and do not read are left
    /// as they are, and their backup, not written over with this run alone.
    pub fn record(
        &self,
        run: &crate::race_records::Run,
        describe: &dyn Fn(&crate::race_records::Entry) -> Option<String>,
    ) -> String {
        let (path, mut records) = match self.records_for_change() {
            Ok(read) => read,
            Err(error) => return format!("{}: nothing written, {error}", run.describe()),
        };
        if !records.register(run) {
            return format!("{}: not a record", run.describe());
        }
        let written = match crate::save_file::write(&path, records.format(describe)) {
            Ok(()) => format!("{} entries to {}", records.entries().len(), path.display()),
            Err(error) => format!("not written: {error}"),
        };
        format!("{}: a record, {written}", run.describe())
    }

    /// The run's race records and their file, read to be changed
    /// ([`read_records`](Self::read_records), an error where that takes
    /// what does not read as none).
    fn records_for_change(&self) -> Result<(PathBuf, crate::race_records::Records), String> {
        let holder = self.holder_for_change()?;
        let path = self.held_by(&holder, crate::race_records::FILE);
        if let Some(text) = crate::save_file::read_for_change(&path)? {
            return Ok((path, crate::race_records::Records::parse(&text).0));
        }
        let pc = match &holder {
            Holder::Profile(name) => self.pc_file(name),
            _ => None,
        };
        let records = match pc {
            Some(file) => {
                fs::read(&file)
                    .map_err(|error| error.to_string())
                    .and_then(|bytes| crate::pc_profile::Profile::read(&bytes))
                    .map_err(|error| format!("{} does not read ({error})", file.display()))?
                    .race_records
            }
            None => Default::default(),
        };
        Ok((path, records))
    }

    /// The run's My Cars read to be changed and carried or written: the
    /// ones carried unsaved (`my_cars::Carry`), else the holder's; none on
    /// the card, all empty. An error when they are there and do not read:
    /// taken as empty, one car's change would write over all twenty.
    pub fn cars_for_change(&self) -> Result<crate::my_cars::MyCars, String> {
        use crate::my_cars::{Carry, MyCars, CARRY_FILE, FILE, SLOTS};
        let holder = self.holder_for_change()?;
        let active = match &holder {
            Holder::Profile(name) => Some(name.as_str()),
            _ => None,
        };
        // The carry let go leaves its backup behind, as the career's does.
        let carried = crate::save_file::read_if_there(&self.root.join(CARRY_FILE))?
            .map(|text| Carry::parse(&text, SLOTS))
            .filter(|carry| carry.of(active));
        if let Some(carry) = carried {
            return Ok(carry.cars);
        }
        let saved = crate::save_file::read_for_change(&self.held_by(&holder, FILE))?;
        Ok(saved.map_or_else(|| MyCars::empty(SLOTS), |text| MyCars::parse(&text, SLOTS)))
    }

    /// Career's new career started (state 1's Yes, `0x532830(1)`): the
    /// files it keeps of the profile it was started from ([`KEPT`]) copied
    /// under [`NEW_CAREER`], that profile's own left as they are; a PC
    /// profile's race records read from its file when it has none written.
    /// Already the new career's, they stay.
    pub fn keep_for_new_career(&self) -> Result<(), String> {
        let from = self.holder();
        if from == Holder::NewCareer {
            return Ok(());
        }
        let waiting = self.root.join(NEW_CAREER);
        if waiting.exists() {
            fs::remove_dir_all(&waiting).map_err(|e| e.to_string())?;
        }
        fs::create_dir_all(&waiting).map_err(|e| e.to_string())?;
        for file in KEPT {
            let source = self.held(file);
            if source.is_file() {
                fs::copy(&source, waiting.join(file)).map_err(|e| e.to_string())?;
            }
        }
        let records = waiting.join(crate::race_records::FILE);
        if !records.is_file() {
            let read = self.read_held_records();
            if !read.entries().is_empty() {
                crate::save_file::write(&records, read.format(&|_| None))
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    /// The unsaved new career made the profile `name` with `career` (its
    /// first save, `0x4D9AB0`), made active: the files under [`NEW_CAREER`]
    /// and their backups moved into its folder. Refused when the profile is
    /// there already.
    pub fn create_new_career(&self, name: &str, career: &str) -> Result<(), String> {
        let folder = self.new_folder(name)?;
        let waiting = self.root.join(NEW_CAREER);
        for file in KEPT {
            for suffix in ["", crate::save_file::BACKUP, crate::save_file::TEMPORARY] {
                let (from, to) = if suffix.is_empty() {
                    (waiting.join(file), folder.join(file))
                } else {
                    (
                        crate::save_file::beside(&waiting.join(file), suffix),
                        crate::save_file::beside(&folder.join(file), suffix),
                    )
                };
                if from.is_file() {
                    move_file(&from, &to)?;
                }
            }
        }
        self.drop_new_career();
        crate::save_file::write(folder.join(CAREER), career).map_err(|e| e.to_string())?;
        self.set_active(Some(name)).map_err(|e| e.to_string())
    }

    /// The unsaved new career's files let go (its carry dropped, a profile
    /// loaded, the game quit before its save). Whether there were any.
    pub fn drop_new_career(&self) -> bool {
        let waiting = self.root.join(NEW_CAREER);
        waiting.exists() && fs::remove_dir_all(&waiting).is_ok()
    }

    /// A PC profile's own file, `<name>/<name>`.
    pub fn pc_file(&self, key: &str) -> Option<PathBuf> {
        pc_name(key).map(|name| self.root.join(name).join(name))
    }

    /// The PC profiles in the save folder, as list keys: each folder named
    /// as a profile holding a file of its own name that is a PC profile's
    /// by its size and magic.
    fn pc_keys(&self) -> Vec<String> {
        use std::io::Read;
        fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                if crate::profile_name::from_file(&name).as_deref() != Some(&name) {
                    return None;
                }
                let file = entry.path().join(&name);
                let len = fs::metadata(&file).ok()?.len();
                let mut head = [0u8; 4];
                fs::File::open(&file).ok()?.read_exact(&mut head).ok()?;
                crate::pc_profile::looks_like(&head, len).then(|| {
                    crate::vita_runlog::hide_profile_name(&name);
                    format!("{name}{PC_MARK}")
                })
            })
            .collect()
    }

    /// Whether a PC profile's career is to be read from its file: it has
    /// none, the file is not the one it was read from, or an older reader
    /// read it ([`PC_READER`]).
    pub fn pc_needs_import(&self, key: &str) -> bool {
        let Some(file) = self.pc_file(key) else {
            return false;
        };
        let stamp = fs::read_to_string(self.folder(key).join(PC_SOURCE)).unwrap_or_default();
        let read_from = stamp
            .lines()
            .find_map(|line| line.strip_prefix("checksum="))
            .and_then(|hex| u32::from_str_radix(hex.trim(), 16).ok());
        // A stamp without a `reader=` line is the first reader's.
        let reader = stamp
            .lines()
            .find_map(|line| line.strip_prefix("reader="))
            .map_or(Some(1), |n| n.trim().parse::<u32>().ok());
        !self.career(Some(key)).is_file()
            || read_from.is_none()
            || read_from != pc_checksum(&file)
            || reader.map_or(true, |n| n < PC_READER)
    }

    /// A PC profile's career read from its file: `career` written beside
    /// it with the payload's `checksum`, a career there before moved to
    /// `deleted/` first.
    pub fn pc_imported(&self, key: &str, career: &str, checksum: u32) -> Result<(), String> {
        let name = pc_name(key).ok_or("not a PC profile")?;
        let path = self.career(Some(key));
        if path.is_file() {
            let bin = self.root.join(DELETED);
            fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
            let to = (1..)
                .map(|n| bin.join(format!("{name}-pc-career-{n}.txt")))
                .find(|path| !path.exists())
                .expect("a free name");
            move_file(&path, &to)?;
        }
        crate::save_file::write(&path, career).map_err(|e| e.to_string())?;
        crate::save_file::write(
            self.folder(key).join(PC_SOURCE),
            format!("checksum={checksum:08X}\nreader={PC_READER}\n"),
        )
        .map_err(|e| e.to_string())
    }

    /// The career of the profile `name` put back from its copies when it is
    /// missing with one there (`save_file::recover`: the card's rename
    /// takes the old file away first, so a write that dies there leaves
    /// none); the run log's line. A PC profile's too, which was read from
    /// its PC file again otherwise, over what was raced since.
    pub fn recover_career(&self, name: &str) -> Option<String> {
        let career = self.career(Some(name));
        if career.is_file() {
            return None;
        }
        crate::save_file::recover(&career, &crate::save_file::any)
    }

    /// [`recover_career`](Self::recover_career) for every profile, at the
    /// start and before the active one is asked for.
    pub fn recover_careers(&self) -> Vec<String> {
        self.list()
            .iter()
            .filter_map(|name| self.recover_career(name))
            .collect()
    }

    /// The port's own profiles, by name: one whose career is missing with a
    /// copy of it there is still one, or the run took the unnamed career
    /// for it and Create could take its folder.
    fn own_list(&self) -> Vec<String> {
        fs::read_dir(self.root.join(DIR))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let valid = crate::profile_name::from_file(&name).as_deref() == Some(&name);
                let career = entry.path().join(CAREER);
                (valid && crate::save_file::is_there(&career)).then(|| {
                    crate::vita_runlog::hide_profile_name(&name);
                    name
                })
            })
            .collect()
    }

    /// The profiles, in the order the list shows them (ours: alphabetical,
    /// case aside): every folder under `profiles/` whose name is a
    /// profile's and which holds a career, and every PC profile, its key
    /// marked ([`PC_MARK`]).
    pub fn list(&self) -> Vec<String> {
        let mut names = self.own_list();
        names.extend(self.pc_keys());
        names.sort_by_key(|name| name.to_ascii_lowercase());
        names
    }

    /// The listed profile `name` is, case aside (the card's names are).
    pub fn find(&self, name: &str) -> Option<String> {
        self.list()
            .into_iter()
            .find(|each| each.eq_ignore_ascii_case(name))
    }

    /// The active profile, when `profile.txt` names one that is listed.
    pub fn active(&self) -> Option<String> {
        self.active_in(&fs::read_to_string(self.root.join(ACTIVE_FILE)).ok()?)
    }

    fn active_in(&self, text: &str) -> Option<String> {
        let name = text
            .lines()
            .find_map(|line| line.strip_prefix("active="))?
            .trim();
        self.find(name)
    }

    /// `name` the active profile, or none.
    pub fn set_active(&self, name: Option<&str>) -> io::Result<()> {
        if let Some(name) = name {
            crate::vita_runlog::hide_profile_name(pc_name(name).unwrap_or(name));
        }
        fs::create_dir_all(&self.root)?;
        crate::save_file::write(
            self.root.join(ACTIVE_FILE),
            format!("active={}\n", name.unwrap_or("")),
        )
    }

    /// The boot: an unnamed career holding a name and no profile yet is
    /// made that name's profile (the card before profiles); then the active
    /// profile, or with exactly one profile that one, made active. With
    /// `new_carried`, a new career carried unsaved at the unnamed career's
    /// path (`career_carry::Carry::new`, Career's new career kept unsaved
    /// through the runtime's own starts): no profile, and the unnamed
    /// career's save left as it is, until a save makes the career one.
    pub fn boot(&self, new_carried: bool) -> Boot {
        if new_carried {
            return Boot {
                active: None,
                count: self.list().len(),
                migrated: None,
            };
        }
        let mut migrated = None;
        if self.own_list().is_empty() {
            let name = fs::read(self.career(None))
                .ok()
                .and_then(|bytes| crate::savegame::read_name(&String::from_utf8_lossy(&bytes)).0);
            if let Some(name) = name {
                if self.adopt(&name).is_ok() {
                    migrated = Some(name);
                }
            }
        }
        let names = self.list();
        let active = self
            .active()
            .or_else(|| (names.len() == 1).then(|| names[0].clone()));
        if active.is_some() && self.active() != active {
            let _ = self.set_active(active.as_deref());
        }
        Boot {
            active,
            count: names.len(),
            migrated,
        }
    }

    /// The unnamed career made the profile `name` and the active one:
    /// everything the save folder holds of it goes with it. Its career and
    /// the files beside it ([`KEPT`]) are moved into the profile's folder, a
    /// copy of the career kept in the save folder first; its photographs,
    /// named by the profile (`cover_photo::path`), get the name; its career
    /// and My Cars carried unsaved stand for the profile's. Refused when
    /// the profile is there already.
    pub fn adopt(&self, name: &str) -> Result<(), String> {
        let folder = self.new_folder(name)?;
        let career = self.career(None);
        // The copy is of the career from before any profile: a later
        // adoption (every profile deleted, then a name given) keeps it.
        let before = self.root.join(BEFORE_PROFILES);
        if career.is_file() {
            if !before.exists() {
                fs::copy(&career, &before).map_err(|e| e.to_string())?;
            }
        }
        // Their backups (`save_file`) go with them: one left behind would
        // be restored as the unnamed career once no profile is active, and
        // the boot would adopt it again. The career last: until it moves,
        // the folder is no profile and the unnamed career is whole.
        for file in KEPT.into_iter().chain([CAREER]) {
            for source in crate::save_file::Source::ALL {
                let from = source.path(&self.root.join(file));
                if from.is_file() {
                    move_file(&from, &source.path(&folder.join(file)))?;
                }
            }
        }
        self.set_active(Some(name)).map_err(|e| e.to_string())?;
        self.rename_photographs(name);
        self.carries_to(name);
        Ok(())
    }

    /// The unnamed career's photographs named after the profile `name`: each
    /// ` <description>/ <description>` (`cover_photo::path` with no name).
    /// One the profile's name already has is left where it is.
    fn rename_photographs(&self, name: &str) {
        for entry in fs::read_dir(&self.root).into_iter().flatten().flatten() {
            let old = entry.file_name().to_string_lossy().into_owned();
            let to = self.root.join(format!("{name}{old}"));
            let photograph = entry.path().join(&old);
            if old.starts_with(' ') && photograph.is_file() && !to.exists() {
                let _ = move_file(&photograph, &entry.path().join(format!("{name}{old}")));
                let _ = fs::rename(entry.path(), &to);
            }
        }
    }

    /// The unnamed career's carries (`career_carry`, `my_cars::Carry`), if
    /// the run holds any, made the profile `name`'s.
    fn carries_to(&self, name: &str) {
        let read = |file: &str| {
            let path = self.root.join(file);
            let text = fs::read_to_string(&path).ok()?;
            Some((path, text))
        };
        if let Some((path, text)) = read(crate::career_carry::FILE) {
            let unnamed = self.career(None).to_string_lossy().into_owned();
            if let Some(mut carry) =
                crate::career_carry::Carry::parse(&text).filter(|carry| carry.of(&unnamed))
            {
                carry.path = self.career(Some(name)).to_string_lossy().into_owned();
                let _ = crate::save_file::write(path, carry.format());
            }
        }
        if let Some((path, text)) = read(crate::my_cars::CARRY_FILE) {
            let mut carry = crate::my_cars::Carry::parse(&text, crate::my_cars::SLOTS);
            if carry.of(None) {
                carry.profile = Some(name.to_string());
                let _ = crate::save_file::write(path, carry.format());
            }
        }
    }

    /// A new profile `name` with `career` as its career (a new career's, at
    /// D-Day), made active. Refused when the profile is there already.
    pub fn create(&self, name: &str, career: &str) -> Result<(), String> {
        let folder = self.new_folder(name)?;
        crate::save_file::write(folder.join(CAREER), career).map_err(|e| e.to_string())?;
        self.set_active(Some(name)).map_err(|e| e.to_string())
    }

    /// The profile `name` deleted: its folder moved under `deleted/`, and
    /// no profile active if it was.
    pub fn delete(&self, name: &str) -> Result<(), String> {
        let name = self.find(name).ok_or("no such profile")?;
        let bin = self.root.join(DELETED);
        fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
        let base = pc_name(&name).map_or(name.clone(), |pc| format!("{pc}-pc"));
        let to = (0..)
            .map(|n| {
                bin.join(if n == 0 {
                    base.clone()
                } else {
                    format!("{base}-{n}")
                })
            })
            .find(|path| !path.exists())
            .expect("a free name");
        let was_active = self.active().as_deref() == Some(&name);
        fs::rename(self.folder(&name), to).map_err(|e| e.to_string())?;
        if was_active {
            self.set_active(None).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// A new profile's empty folder.
    fn new_folder(&self, name: &str) -> Result<PathBuf, String> {
        if crate::profile_name::from_file(name).as_deref() != Some(name) {
            return Err(format!("{name:?} is not a profile's name"));
        }
        crate::vita_runlog::hide_profile_name(name);
        if self.find(name).is_some() {
            return Err(format!("a profile named {name} exists"));
        }
        let folder = self.folder(name);
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        Ok(folder)
    }
}

/// A file moved: renamed, or copied and removed where a rename refuses.
fn move_file(from: &Path, to: &Path) -> Result<(), String> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to).map_err(|e| e.to_string())?;
    fs::remove_file(from).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(tag: &str) -> Store {
        let root = std::env::temp_dir().join(format!("profiles-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Store::new(root)
    }

    /// The race records beside the career: read from `records.txt`, a PC
    /// profile's read in over the old one (kept under `deleted/`), the
    /// unnamed career's moved with it when it is made a profile.
    #[test]
    fn the_records_live_beside_the_career() {
        let store = store("records");
        assert_eq!(store.read_records(None), Default::default());
        let text = "version=1
record=4001,forward,3,312280
";
        crate::save_file::write(store.records(None), text).unwrap();
        assert_eq!(store.read_records(None).entries().len(), 1);
        store.adopt("Player").unwrap();
        assert!(!store.records(None).exists());
        assert_eq!(
            store.read_records(Some("Player")).entries()[0].value,
            312_280
        );
        // A PC profile: its file unreadable, no records; read in, its own.
        let folder = store.root.join("Kestrel");
        fs::create_dir_all(&folder).unwrap();
        let mut file = vec![0u8; crate::pc_profile::FILE_BYTES];
        file[..4].copy_from_slice(b"20CM");
        fs::write(folder.join("Kestrel"), &file).unwrap();
        let key = "Kestrel (PC)";
        assert_eq!(
            store.records(Some(key)),
            folder.join(crate::race_records::FILE)
        );
        assert!(store.read_records(Some(key)).entries().is_empty());
        store.pc_records_imported(key, text).unwrap();
        assert_eq!(store.read_records(Some(key)).entries().len(), 1);
        store
            .pc_records_imported(
                key,
                "version=1
record=4002,backward,1,5
",
            )
            .unwrap();
        assert_eq!(store.read_records(Some(key)).entries()[0].track, 4002);
        let kept = store.root.join(DELETED).join("Kestrel-pc-records-1.txt");
        assert!(fs::read_to_string(kept).unwrap().contains("record=4001"));
        assert!(store.pc_records_imported("Player", text).is_err());
        let _ = fs::remove_dir_all(&store.root);
    }

    /// A run registered: into an empty table with none on the card, and
    /// into nothing at all while the records, or what says whose they are,
    /// are there and do not read: the file and its backup stay as they were.
    #[test]
    fn records_that_do_not_read_are_not_written_over() {
        use crate::save_file::{beside, BACKUP};
        let store = store("records-unread");
        let run = |track: i16, ticks: i32| crate::race_records::Run {
            track,
            ..crate::race_records::Run::outrun(None, ticks)
        };
        let count = |store: &Store| store.read_held_records().entries().len();
        let line = store.record(&run(4001, 400_000), &|_| None);
        assert!(line.contains("a record, 1 entries"), "{line}");
        store.record(&run(4002, 500_000), &|_| Some("a comment".to_string()));
        assert_eq!(count(&store), 2);
        let line = store.record(&run(4002, 600_000), &|_| None);
        assert!(line.ends_with("not a record"), "{line}");

        let path = store.records(None);
        let kept = fs::read(&path).unwrap();
        let broken = [&kept[..], b"\xFF"].concat();
        fs::write(&path, &broken).unwrap();
        let line = store.record(&run(4003, 1), &|_| None);
        assert!(line.contains("nothing written"), "{line}");
        assert_eq!(fs::read(&path).unwrap(), broken);
        assert_eq!(fs::read(beside(&path, BACKUP)).unwrap(), kept);
        // Gone with its backup there: a write that died between its steps.
        fs::remove_file(&path).unwrap();
        let line = store.record(&run(4003, 1), &|_| None);
        assert!(line.contains("nothing written"), "{line}");
        assert!(!path.exists());
        assert!(crate::save_file::recover(&path, &crate::save_file::text).is_some());
        store.record(&run(4003, 1), &|_| None);
        assert_eq!(count(&store), 3);

        // The active profile not read: not into the unnamed career's.
        store.create("Ace", "version=2\n").unwrap();
        store.record(&run(4001, 1), &|_| None);
        assert_eq!(store.read_records(Some("Ace")).entries().len(), 1);
        let before = fs::read(&path).unwrap();
        fs::write(store.root.join(ACTIVE_FILE), b"active=Ace\xFF\n").unwrap();
        let line = store.record(&run(4004, 1), &|_| None);
        assert!(line.contains("nothing written"), "{line}");
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(store.read_records(Some("Ace")).entries().len(), 1);
        let _ = fs::remove_dir_all(&store.root);
    }

    /// My Cars read to be changed: the carried ones, else the saved ones,
    /// all empty only with none on the card.
    #[test]
    fn my_cars_that_do_not_read_are_not_taken_as_none() {
        use crate::my_cars::{Carry, MyCars, CARRY_FILE, FILE, SLOTS};
        let store = store("cars-unread");
        let cars = |models: &[&str]| {
            let mut cars = MyCars::empty(SLOTS);
            for (slot, model) in models.iter().enumerate() {
                cars.keep(slot, crate::savegame::CarSave::stock(model));
            }
            cars
        };
        let held = |store: &Store| store.cars_for_change().map(|cars| cars.cars().count());
        assert_eq!(held(&store), Ok(0));
        let saved = store.held(FILE);
        crate::save_file::write(&saved, cars(&["RX8", "240SX"]).format()).unwrap();
        assert_eq!(held(&store), Ok(2));
        let carry = |profile: Option<&str>| {
            Carry {
                profile: profile.map(str::to_string),
                pending: true,
                cars: cars(&["RX8", "240SX", "SUPRA"]),
            }
            .format()
        };
        let carried = store.root.join(CARRY_FILE);
        crate::save_file::write(&carried, carry(None)).unwrap();
        assert_eq!(held(&store), Ok(3));
        crate::save_file::write(&carried, carry(Some("Ace"))).unwrap();
        assert_eq!(held(&store), Ok(2), "another profile's");
        fs::write(&carried, b"\xFF").unwrap();
        assert!(held(&store).is_err());
        // Let go, its backup stays: the saved ones again.
        fs::remove_file(&carried).unwrap();
        assert_eq!(held(&store), Ok(2));
        fs::write(&saved, b"\xFF").unwrap();
        assert!(held(&store).is_err());
        let _ = fs::remove_dir_all(&store.root);
    }

    /// Every name the card holds is out of a public build's log once the
    /// store has seen it: the port's profiles listed, a PC profile's, one
    /// made, one made active, a career's `name=` line. A development build
    /// logs them.
    #[test]
    fn the_card_s_names_are_hidden_in_a_public_build() {
        let store = store("hidden");
        let own = store.root.join(DIR).join("Qwhlst");
        fs::create_dir_all(&own).unwrap();
        fs::write(own.join(CAREER), "version=2\n").unwrap();
        let pc = store.root.join("Qwhlpc");
        fs::create_dir_all(&pc).unwrap();
        let mut file = vec![0u8; crate::pc_profile::FILE_BYTES];
        file[..4].copy_from_slice(b"20CM");
        fs::write(pc.join("Qwhlpc"), &file).unwrap();
        assert_eq!(store.list(), ["Qwhlpc (PC)", "Qwhlst"]);
        store.create("Qwhlmk", "version=2\n").unwrap();
        store.set_active(Some("Qwhlac")).unwrap();
        crate::savegame::read_name("version=2\nname=Qwhlnm\n");
        let _ = fs::remove_dir_all(&store.root);
        for name in ["Qwhlst", "Qwhlpc", "Qwhlmk", "Qwhlac", "Qwhlnm"] {
            assert_eq!(
                crate::vita_runlog::is_hidden(name),
                cfg!(feature = "public"),
                "{name}"
            );
        }
    }

    /// A card before profiles: its named career is made that profile at
    /// boot, a copy kept, and it loads at once as the only one; an unnamed
    /// career stays where it is, with no profile.
    #[test]
    fn the_named_career_becomes_its_profile() {
        let store = store("migrate");
        fs::write(store.career(None), "version=1\nname=RYU\nbank=500\n").unwrap();
        fs::write(store.quick_race(None), "main=2\n").unwrap();
        let boot = store.boot(false);
        assert_eq!(
            boot,
            Boot {
                active: Some("RYU".into()),
                count: 1,
                migrated: Some("RYU".into()),
            }
        );
        let career = fs::read_to_string(store.career(Some("RYU"))).unwrap();
        assert!(career.contains("bank=500"));
        assert!(store.quick_race(Some("RYU")).is_file());
        assert!(!store.career(None).exists(), "moved");
        assert!(store.root.join(BEFORE_PROFILES).is_file(), "kept");
        // Booting again changes nothing.
        assert_eq!(store.boot(false).migrated, None);
        assert_eq!(store.active().as_deref(), Some("RYU"));

        let unnamed = super::tests::store("unnamed");
        fs::write(unnamed.career(None), "version=1\nbank=5\n").unwrap();
        assert_eq!(unnamed.boot(false), Boot::default());
        assert!(unnamed.career(None).is_file());
    }

    /// The career's backup (`save_file`) moves into the profile with it, so
    /// none is left to be restored as the unnamed career; the profile's
    /// own writes keep a backup beside them.
    #[test]
    fn an_adopted_career_takes_its_backup() {
        use crate::save_file::{beside, BACKUP};
        let store = store("adopt-backup");
        crate::save_file::write(store.career(None), "version=1\nname=RYU\nbank=500\n").unwrap();
        assert!(beside(&store.career(None), BACKUP).is_file());
        assert_eq!(store.boot(false).migrated.as_deref(), Some("RYU"));
        assert!(!beside(&store.career(None), BACKUP).exists(), "moved");
        let backup = fs::read_to_string(beside(&store.career(Some("RYU")), BACKUP)).unwrap();
        assert!(backup.contains("bank=500"));
        assert_eq!(
            crate::save_file::recover(store.career(None), &crate::save_file::any),
            None,
            "nothing to restore"
        );
        assert!(beside(&store.root.join(ACTIVE_FILE), BACKUP).is_file());
    }

    /// Every file the unnamed career has in the save folder is the
    /// profile's once it is named, and none is left to be read as an
    /// unnamed career's again.
    #[test]
    fn an_adopted_career_takes_everything_it_has() {
        use crate::career_carry;
        use crate::my_cars::{Carry, MyCars, CARRY_FILE, SLOTS};
        use crate::save_file::{beside, BACKUP};
        let store = store("adopt-all");
        let root = store.root.to_string_lossy().into_owned();
        let unnamed = store.career(None);
        for file in KEPT.into_iter().chain([CAREER]) {
            crate::save_file::write(store.root.join(file), format!("# {file}\n")).unwrap();
        }
        let photograph = |profile: &str, what: &str| {
            let (folder, file) = crate::cover_photo::path(&root, profile, what);
            fs::create_dir_all(folder).unwrap();
            fs::write(&file, what).unwrap();
            file
        };
        let left = [photograph("", "Magazine 1"), photograph("", "DVD 2")];
        let others = photograph("Bo", "DVD 2");
        let carry = career_carry::Carry {
            path: unnamed.to_string_lossy().into_owned(),
            save: "version=2\nbank=8\n".to_string(),
            kept: None,
            new: false,
        };
        crate::save_file::write(store.root.join(career_carry::FILE), carry.format()).unwrap();
        let mut cars = MyCars::empty(SLOTS);
        cars.keep(3, crate::savegame::CarSave::stock("RX8"));
        let cars = Carry {
            profile: None,
            pending: true,
            cars,
        };
        crate::save_file::write(store.root.join(CARRY_FILE), cars.format()).unwrap();

        store.adopt("Ace").unwrap();
        for file in KEPT.into_iter().chain([CAREER]) {
            let (old, new) = (store.root.join(file), store.folder("Ace").join(file));
            assert!(!crate::save_file::is_there(&old), "{file} left");
            for path in [new.clone(), beside(&new, BACKUP)] {
                let text = fs::read_to_string(&path).unwrap();
                assert!(text.starts_with(&format!("# {file}")), "{}", path.display());
            }
        }
        for (what, left) in ["Magazine 1", "DVD 2"].into_iter().zip(&left) {
            let (_, file) = crate::cover_photo::path(&root, "Ace", what);
            assert_eq!(fs::read_to_string(file).unwrap(), what);
            assert!(!Path::new(left).exists());
        }
        assert!(Path::new(&others).is_file(), "another profile's");
        let read = fs::read_to_string(store.root.join(career_carry::FILE)).unwrap();
        let read = career_carry::Carry::parse(&read).unwrap();
        assert!(read.of(&store.career(Some("Ace")).to_string_lossy()));
        assert!(read.save.contains("bank=8"));
        let read = store.cars_for_change().unwrap();
        assert_eq!(read.get(3).map(|car| car.model.as_str()), Some("RX8"));
        // What is left in the save folder: the career's copy, and what is
        // not the career's.
        let mut names: Vec<String> = fs::read_dir(&store.root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| !name.ends_with(BACKUP))
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "Ace DVD 2",
                "Ace Magazine 1",
                "Bo DVD 2",
                BEFORE_PROFILES,
                career_carry::FILE,
                CARRY_FILE,
                ACTIVE_FILE,
                DIR,
            ]
        );
        let _ = fs::remove_dir_all(&store.root);
    }

    /// A write that died with `career.txt` taken away and its copies alone:
    /// the profile is still listed, active and refused to Create; the
    /// start puts the newest whole copy back; a PC profile's is not read
    /// from its PC file again.
    #[test]
    fn a_profile_without_its_career_file_is_found_and_recovered() {
        use crate::save_file::{beside, sealed, BACKUP, TEMPORARY};
        let store = store("career-missing");
        store.create("Ace", "version=2\nbank=1\n").unwrap();
        store.create("Bo", "version=2\nbank=2\n").unwrap();
        let career = store.career(Some("Bo"));
        fs::rename(&career, beside(&career, TEMPORARY)).unwrap();
        fs::write(beside(&career, TEMPORARY), sealed(b"version=2\nbank=3\n")).unwrap();
        assert_eq!(store.list(), ["Ace", "Bo"]);
        assert_eq!(store.active().as_deref(), Some("Bo"));
        assert_eq!(store.holder(), Holder::Profile("Bo".to_string()));
        assert!(store.create("Bo", "version=2\n").is_err(), "not over it");
        let lines = store.recover_careers();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(fs::read_to_string(&career).unwrap().contains("bank=3"));
        assert!(store.recover_careers().is_empty());
        // Only its backup.
        fs::remove_file(&career).unwrap();
        assert_eq!(store.boot(false).active.as_deref(), Some("Bo"));
        assert!(store.recover_career("Bo").is_some());
        assert!(fs::read_to_string(&career).unwrap().contains("bank=2"));
        // No copy: a folder that holds no career is no profile.
        fs::remove_file(&career).unwrap();
        fs::remove_file(beside(&career, BACKUP)).unwrap();
        assert_eq!(store.list(), ["Ace"]);
        assert!(store.recover_career("Bo").is_none());

        let folder = store.root.join("Kestrel");
        fs::create_dir_all(&folder).unwrap();
        let mut file = vec![0u8; crate::pc_profile::FILE_BYTES];
        file[..4].copy_from_slice(b"20CM");
        file[0x14..0x18].copy_from_slice(&7u32.to_le_bytes());
        fs::write(folder.join("Kestrel"), &file).unwrap();
        let key = "Kestrel (PC)";
        store.pc_imported(key, "version=2\nbank=9\n", 7).unwrap();
        assert!(!store.pc_needs_import(key));
        fs::remove_file(store.career(Some(key))).unwrap();
        assert!(store.pc_needs_import(key));
        assert_eq!(store.recover_careers().len(), 1);
        assert!(!store.pc_needs_import(key));
        let _ = fs::remove_dir_all(&store.root);
    }

    /// Create, the list, Load and Delete: a second profile is created
    /// active, both listed alphabetically; a name taken in another case is
    /// refused; the active one deleted leaves none active and the other
    /// still listed; two profiles and none active at boot choose from the
    /// list.
    #[test]
    fn profiles_are_created_listed_and_deleted() {
        let store = store("manage");
        store.create("Zed", "version=1\nname=Zed\n").unwrap();
        store.create("amy", "version=1\nname=amy\n").unwrap();
        assert_eq!(store.list(), ["amy", "Zed"]);
        assert_eq!(store.active().as_deref(), Some("amy"));
        assert!(store.create("ZED", "x").is_err());
        assert!(store.create("no way", "x").is_err(), "not a name");
        store.set_active(Some("zed")).unwrap();
        assert_eq!(store.active().as_deref(), Some("Zed"), "case aside");
        store.delete("Zed").unwrap();
        assert_eq!(store.list(), ["amy"]);
        assert_eq!(store.active(), None);
        assert!(store.root.join(DELETED).join("Zed").join(CAREER).is_file());
        store.create("Zed", "version=1\n").unwrap();
        store.delete("Zed").unwrap();
        assert!(store.root.join(DELETED).join("Zed-1").is_dir());
        store.create("Bo", "version=1\n").unwrap();
        store.set_active(None).unwrap();
        let boot = store.boot(false);
        assert_eq!((boot.active, boot.count), (None, 2));
    }

    /// A new career carried unsaved with no profile (Career's new career,
    /// its save's question answered No): the boot of a runtime's own start
    /// keeps none active though one profile is the only one, and leaves the
    /// unnamed career's save, named or not, where it is; the save then
    /// makes the new career a profile beside it, the unnamed one untouched.
    #[test]
    fn a_new_career_carried_keeps_no_profile() {
        let store = store("new-carried");
        store.create("Old", "version=1\nname=Old\n").unwrap();
        fs::write(store.career(None), "version=1\nbank=7\n").unwrap();
        store.set_active(None).unwrap();
        assert_eq!(
            store.boot(true),
            Boot {
                active: None,
                count: 1,
                migrated: None,
            }
        );
        assert_eq!(store.active(), None);
        store.create("Ace", "version=2\nname=Ace\n").unwrap();
        assert_eq!(store.active().as_deref(), Some("Ace"));
        assert_eq!(store.list(), ["Ace", "Old"]);
        assert_eq!(
            fs::read_to_string(store.career(None)).unwrap(),
            "version=1\nbank=7\n",
            "the unnamed career untouched"
        );
        // Without the carry the only profile is made active again.
        let alone = super::tests::store("new-carried-alone");
        alone.create("Old", "version=1\nname=Old\n").unwrap();
        alone.set_active(None).unwrap();
        assert_eq!(alone.boot(true).active, None);
        assert_eq!(alone.boot(false).active.as_deref(), Some("Old"));
        // An unnamed career holding a name is not adopted while carried.
        let named = super::tests::store("new-carried-named");
        fs::write(named.career(None), "version=1\nname=RYU\n").unwrap();
        assert_eq!(named.boot(true).migrated, None);
        assert!(named.career(None).is_file());
        let _ = fs::remove_dir_all(&store.root);
        let _ = fs::remove_dir_all(&alone.root);
        let _ = fs::remove_dir_all(&named.root);
    }

    /// Career's new career holds its own files: copied from the profile it
    /// was started from, read and written under `new-career/` while it is
    /// carried with no profile, the unnamed career's and the old profile's
    /// never touched; moved into its profile at its first save; dropped
    /// with nothing else; a folder left without the carry never read.
    #[test]
    fn a_new_career_holds_its_own_files() {
        let store = store("new-files");
        store.create("Old", "version=1\nname=Old\n").unwrap();
        for file in KEPT {
            fs::write(store.folder("Old").join(file), format!("old {file}")).unwrap();
            fs::write(store.root.join(file), format!("unnamed {file}")).unwrap();
        }
        assert_eq!(store.holder(), Holder::Profile("Old".into()));
        assert_eq!(store.held(QUICK_RACE), store.quick_race(Some("Old")));
        // Career's No: the files kept, the profile let go, the carry new.
        store.keep_for_new_career().unwrap();
        store.set_active(None).unwrap();
        assert_eq!(store.holder(), Holder::Unnamed, "no carry yet");
        let carry = crate::career_carry::Carry::new_career(
            store.career(None).to_string_lossy().into_owned(),
            "version=1\nname=Ace\n".into(),
        );
        let carry_file = store.root.join(crate::career_carry::FILE);
        fs::write(&carry_file, carry.format()).unwrap();
        assert_eq!(store.holder(), Holder::NewCareer);
        assert_eq!(store.list(), ["Old"], "not a profile");
        for file in KEPT {
            assert_eq!(store.held(file), store.root.join(NEW_CAREER).join(file));
            assert_eq!(
                fs::read_to_string(store.held(file)).unwrap(),
                format!("old {file}")
            );
        }
        crate::save_file::write(store.held(crate::my_cars::FILE), "new cars").unwrap();
        // Started again while held: its own files stay.
        store.keep_for_new_career().unwrap();
        let held_cars = store.held(crate::my_cars::FILE);
        assert!(fs::read_to_string(&held_cars)
            .unwrap()
            .starts_with("new cars"));
        // Its first save: the profile with its files, the folder gone.
        store
            .create_new_career("Ace", "version=1\nname=Ace\n")
            .unwrap();
        fs::remove_file(&carry_file).unwrap();
        assert_eq!(store.holder(), Holder::Profile("Ace".into()));
        assert!(!store.root.join(NEW_CAREER).exists());
        assert!(fs::read_to_string(store.my_cars(Some("Ace")))
            .unwrap()
            .starts_with("new cars"));
        assert!(
            crate::save_file::beside(&store.my_cars(Some("Ace")), crate::save_file::BACKUP)
                .is_file()
        );
        assert_eq!(
            fs::read_to_string(store.quick_race(Some("Ace"))).unwrap(),
            format!("old {QUICK_RACE}")
        );
        for file in KEPT {
            assert_eq!(
                fs::read_to_string(store.folder("Old").join(file)).unwrap(),
                format!("old {file}"),
                "the old profile's own"
            );
            assert_eq!(
                fs::read_to_string(store.root.join(file)).unwrap(),
                format!("unnamed {file}"),
                "the unnamed career's"
            );
        }
        // Dropped: the folder gone; a folder left without the carry is
        // not the run's.
        store.keep_for_new_career().unwrap();
        assert!(store.drop_new_career());
        assert!(!store.drop_new_career());
        store.keep_for_new_career().unwrap();
        store.set_active(None).unwrap();
        assert_eq!(store.holder(), Holder::Unnamed);
        assert_eq!(store.held(QUICK_RACE), store.quick_race(None));
        let _ = fs::remove_dir_all(&store.root);
    }

    /// A PC profile's folder copied in: listed marked beside the port's
    /// profile of its name, its covers' folders not; its career read once,
    /// and again when the file is replaced, the old career kept in
    /// `deleted/`; loaded and deleted as a folder.
    #[test]
    fn a_pc_profile_is_listed_beside_the_ports() {
        let store = store("pc");
        store.create("Player", "version=1\nname=Player\n").unwrap();
        let folder = store.root.join("Player");
        fs::create_dir_all(&folder).unwrap();
        let mut file = vec![0u8; crate::pc_profile::FILE_BYTES];
        file[..4].copy_from_slice(b"20CM");
        file[0x14] = 7;
        fs::write(folder.join("Player"), &file).unwrap();
        let cover = store.root.join("Player DVD 1");
        fs::create_dir_all(&cover).unwrap();
        fs::write(cover.join("Player DVD 1"), b"20CM").unwrap();
        fs::create_dir_all(store.root.join("Short")).unwrap();
        fs::write(store.root.join("Short").join("Short"), b"20CM").unwrap();
        let key = "Player (PC)";
        assert_eq!(store.list(), ["Player", key]);
        assert_eq!(store.career(Some(key)), folder.join(CAREER));
        assert_eq!(
            store.career(Some("Player")),
            store.root.join(DIR).join("Player").join(CAREER)
        );
        assert!(store.pc_needs_import(key));
        store.pc_imported(key, "version=2\nbank=1\n", 7).unwrap();
        assert!(!store.pc_needs_import(key));
        file[0x14] = 8;
        fs::write(folder.join("Player"), &file).unwrap();
        assert!(store.pc_needs_import(key), "the file replaced");
        // A career an older reader read is read again.
        let stamp = folder.join(PC_SOURCE);
        fs::write(&stamp, "checksum=00000008\n").unwrap();
        assert!(store.pc_needs_import(key), "no reader line: the first");
        fs::write(&stamp, format!("checksum=00000008\nreader={PC_READER}\n")).unwrap();
        assert!(!store.pc_needs_import(key), "this reader's");
        store.pc_imported(key, "version=2\nbank=2\n", 8).unwrap();
        assert!(store
            .root
            .join(DELETED)
            .join("Player-pc-career-1.txt")
            .is_file());
        assert!(fs::read_to_string(store.career(Some(key)))
            .unwrap()
            .contains("bank=2"));
        store.set_active(Some("player (pc)")).unwrap();
        assert_eq!(store.active().as_deref(), Some(key), "case aside");
        store.delete(key).unwrap();
        assert_eq!(store.list(), ["Player"]);
        assert!(store
            .root
            .join(DELETED)
            .join("Player-pc")
            .join("Player")
            .is_file());
        assert_eq!(store.active(), None);
    }
}
