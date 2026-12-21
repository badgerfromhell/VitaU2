//! The song's chyron: the artist, title and album card the original shows
//! as a song starts (item 170's now-playing; research note N63c,
//! `n63_chyron_spec.json` and `n63_chyron_inventory_spec.json`, the
//! functions read again in the original's code).
//!
//! - **Who asks.** A song's natural start (`0x47B080`) and the EA Trax
//!   audition (`0x47AF90`) call `0x4AC9F0` with the song's row of
//!   `0x7ECD80` (title `+0`, artist `+4`, album `+8`): the delegate's
//!   `Command::NowPlaying` (`music_playlist`), which the director keeps
//!   for [`Chyron::show`] (`music_runtime::Director::take_chyron`).
//! - **The gate** (`0x7F68B4`, a compiled 1): `0x4AC9F0` does nothing
//!   while it is 0. The constructors of `UI_ShowCase_Preview.fng`
//!   (`0x4CE770`, the photo shoot's camera) and `UI_MagazineReward.fng`
//!   (`0x565750`, the cover) hide a shown chyron (`0x4AC9B0`) and write 0;
//!   their destructors (`0x499DD0`, `0x565AB0`) write 1 back
//!   ([`Chyron::set_enabled`]).
//! - **Show** (`0x4AC9F0`, `0x4AC950`, `0x4AC880`): the shown one
//!   (`0x8364E0`) cleared and its package hidden; `Chyron_FE.fng` in the
//!   front end (flow state `0x8654A4` 3), `Chyron_IG.fng` otherwise; the
//!   three strings set (`0x537B80`: title on `0xF5387816`, artist on
//!   `0x11DB9E17`, album on `0x48097852`), the phase chosen by the longest
//!   (`0x4AC7D0`, [`Phase::of`]); with the delay `0x8364DC` above 0 only
//!   the queued time is stamped (`+0x50`), else it shows at once (`+0x54`,
//!   `+0x4C` the 4,000 Hz clock, the phase's script on the `EVENT HANDLER`
//!   string `0x47FF4E7C`).
//! - **The scripts.** The handler's `SHORT`, `MID` and `LONG` send their
//!   message to the package at 0 ms, and each card object answers it with a
//!   script of its own; the `_GO` scripts close it the same way
//!   ([`responders`]). The handler's second event goes to the screen's
//!   code, which handles only the frame message.
//! - **The tick** (`0x4DB9C0`, the frame message `0xC98356BA`): past
//!   7.2 s since the show (`0x78E09C`, strict, the clock times
//!   `0x784268`) and shown, `0x4CB1D0`: its first call starts the `_GO`
//!   script and sets `+0x55`, a later one past 8.2 s (`0x78E0A0` 1.0 more)
//!   hides it. Then a queued chyron is shown (`0x4AC850`, the text already
//!   set) once the delay has passed since it was queued and nothing is
//!   shown, the delay back to 0.
//! - **The delay** (`0x4AC940`): 4 from the title screen's constructor
//!   (`0x4A90F0`), so the title's first song shows its card 4 s in.
//!
//! Ours: the `EVENT HANDLER` string, which the original draws at
//! (144, -360), off the canvas, is not drawn. A script's chain is followed
//! by its time ([`running`]), as the FEng tick runs it. The packages are
//! the original's; the port draws the card's quads over the screens, the
//! front end's centred and the game's kept to the left edge, as the HUD's
//! other top-left widgets.

use crate::feng::{self, Changes, Object, Package};
use crate::music_map::SONG_TABLE;

pub const FE_PACKAGE: &str = "Chyron_FE.fng";
pub const IG_PACKAGE: &str = "Chyron_IG.fng";

/// The three strings (`0x4AC880`) and the handler (`0x537C00`'s object).
pub const TITLE: u32 = 0xF538_7816;
pub const ARTIST: u32 = 0x11DB_9E17;
pub const ALBUM: u32 = 0x4809_7852;
pub const EVENT_HANDLER: u32 = 0x47FF_4E7C;

/// The clock's ticks a second (`0x8651AC`; `0x784268` is its inverse).
pub const TICKS_PER_SECOND: u32 = 4_000;
/// `0x784268`, `0x78E09C`, `0x78E0A0`.
const CLOCK_SCALE: f32 = 0.000_25;
const SHOWN_SECONDS: f32 = 7.2;
const CLOSING_SECONDS: f32 = 1.0;
/// `0x4AC940(4)` in the title screen's constructor (`0x4A90F0`).
pub const TITLE_DELAY: i32 = 4;

/// Which package: the front end's (flow state 3) or the game's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Context {
    FrontEnd,
    InGame,
}

impl Context {
    pub fn package(self) -> &'static str {
        match self {
            Context::FrontEnd => FE_PACKAGE,
            Context::InGame => IG_PACKAGE,
        }
    }

    /// Its place in a pair: the front end's first.
    pub fn index(self) -> usize {
        match self {
            Context::FrontEnd => 0,
            Context::InGame => 1,
        }
    }
}

/// The card's width by its longest string (`0x4AC7D0`, the strings at
/// `0x790B48..0x790B70`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Short,
    Mid,
    Long,
}

impl Phase {
    /// The longest of the three raw strings, in bytes as `0x43DBB0`
    /// counts them: under 18 `SHORT`, under 36 `MID`, else `LONG`.
    pub fn of(texts: [&str; 3]) -> Phase {
        let longest = texts.iter().map(|text| text.len()).max().unwrap_or(0);
        if longest < 18 {
            Phase::Short
        } else if longest < 36 {
            Phase::Mid
        } else {
            Phase::Long
        }
    }

    /// The handler's script that opens the card (`+0x58`).
    pub fn show(self) -> &'static str {
        match self {
            Phase::Short => "SHORT",
            Phase::Mid => "MID",
            Phase::Long => "LONG",
        }
    }

    /// The one that closes it (`+0x5C`).
    pub fn close(self) -> &'static str {
        match self {
            Phase::Short => "SHORT_GO",
            Phase::Mid => "MID_GO",
            Phase::Long => "LONG_GO",
        }
    }
}

/// One chyron screen's state (`0x4AC730`'s object).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    /// `+0x54`, `+0x55`.
    pub visible: bool,
    pub closing: bool,
    /// `+0x4C`, `+0x50`: the clock at the show and at the queueing.
    pub shown_at: u32,
    pub queued_at: u32,
    pub phase: Phase,
    /// The song it shows; ours, for the text.
    pub song: Option<usize>,
    /// When its `_GO` script started (ours: the tick's call).
    pub close_at: u32,
}

impl Default for Screen {
    fn default() -> Self {
        Screen {
            visible: false,
            closing: false,
            shown_at: 0,
            queued_at: 0,
            phase: Phase::Short,
            song: None,
            close_at: 0,
        }
    }
}

/// What a frame's tick did, for the log and the tests: the `_GO` script
/// started, the package hidden, a queued card shown (`0x4AC850`); a hide
/// and a queued show can fall in one tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tick {
    pub closing: bool,
    pub hidden: bool,
    pub shown: bool,
}

/// Seconds the clock ran from `from` to `now`, as the original computes
/// them: the signed difference times `0x784268`, in the x87's precision.
fn seconds(now: u32, from: u32) -> f64 {
    f64::from(now.wrapping_sub(from) as i32) * f64::from(CLOCK_SCALE)
}

/// Both chyron screens and the globals they share.
#[derive(Clone, Debug)]
pub struct Chyron {
    screens: [Screen; 2],
    /// `0x8364E0`: the screen shown.
    active: Option<Context>,
    /// `0x7F68B4`.
    enabled: bool,
    /// `0x8364DC`.
    delay: i32,
    /// The flow state's choice (`0x8654A4`).
    context: Context,
    drawn: Option<Drawn>,
}

impl Default for Chyron {
    fn default() -> Self {
        Chyron {
            screens: [Screen::default(); 2],
            active: None,
            enabled: true,
            delay: 0,
            context: Context::InGame,
            drawn: None,
        }
    }
}

impl Chyron {
    pub fn new(context: Context) -> Chyron {
        Chyron {
            context,
            ..Chyron::default()
        }
    }

    pub fn screen(&self, context: Context) -> &Screen {
        &self.screens[context.index()]
    }

    pub fn context(&self) -> Context {
        self.context
    }

    /// The flow moved between the front end and the game: the other
    /// context's package goes with its screens (the original's front end
    /// is unloaded on the way into the world and back), so a card shown
    /// there is cleared.
    pub fn set_context(&mut self, context: Context) {
        if context == self.context {
            return;
        }
        self.context = context;
        let other = match context {
            Context::FrontEnd => Context::InGame,
            Context::InGame => Context::FrontEnd,
        };
        let screen = &mut self.screens[other.index()];
        screen.visible = false;
        screen.closing = false;
        if self.active == Some(other) {
            self.active = None;
        }
    }

    /// `0x4AC940`.
    pub fn set_delay(&mut self, seconds: i32) {
        self.delay = seconds;
    }

    /// The gate (`0x7F68B4`): off as the photo shoot's camera or the cover
    /// opens, which hides the card first (`0x4AC9B0`); on as it closes.
    pub fn set_enabled(&mut self, on: bool) {
        if on == self.enabled {
            return;
        }
        if !on {
            self.hide();
        }
        self.enabled = on;
    }

    /// `0x4AC9B0`: the current context's screen cleared and hidden.
    pub fn hide(&mut self) {
        let screen = &mut self.screens[self.context.index()];
        screen.visible = false;
        screen.closing = false;
        self.active = None;
    }

    /// `0x4AC9F0`: a song's card. Nothing while the gate is shut or for a
    /// song the table does not hold; the queued time alone with a delay.
    pub fn show(&mut self, song: usize, now: u32) -> bool {
        if !self.enabled {
            return false;
        }
        let Some(row) = SONG_TABLE.get(song) else {
            return false;
        };
        if let Some(active) = self.active.take() {
            let screen = &mut self.screens[active.index()];
            screen.visible = false;
            screen.closing = false;
        }
        let context = self.context;
        let delay = self.delay;
        let screen = &mut self.screens[context.index()];
        screen.song = Some(song);
        screen.phase = Phase::of([row.title, row.artist, row.album]);
        if delay > 0 {
            screen.queued_at = now;
            return false;
        }
        screen.visible = true;
        screen.closing = false;
        screen.shown_at = now;
        self.active = Some(context);
        true
    }

    /// `0x4DB9C0` on the current context's screen, once a frame.
    pub fn tick(&mut self, now: u32) -> Tick {
        let context = self.context;
        let mut out = Tick::default();
        {
            let screen = &mut self.screens[context.index()];
            let elapsed = seconds(now, screen.shown_at);
            if elapsed > f64::from(SHOWN_SECONDS) && screen.visible {
                // `0x4CB1D0`.
                if !screen.closing {
                    screen.closing = true;
                    screen.close_at = now;
                    out.closing = true;
                } else if elapsed > f64::from(CLOSING_SECONDS) + f64::from(SHOWN_SECONDS) {
                    screen.visible = false;
                    screen.closing = false;
                    self.active = None;
                    out.hidden = true;
                }
            }
        }
        if self.delay > 0 {
            let screen = &mut self.screens[context.index()];
            if seconds(now, screen.queued_at) > f64::from(self.delay) && !screen.visible {
                // `0x4AC850`.
                screen.visible = true;
                screen.shown_at = now;
                self.active = Some(context);
                self.delay = 0;
                out.shown = true;
            }
        }
        out
    }

    /// What to draw of `package` (the current context's) at `now`, or
    /// nothing while its card is not up. The changes are made once a card
    /// and their scripts' times moved each frame in place.
    pub fn changes(&mut self, package: &Package, now: u32) -> Option<&Changes> {
        let context = self.context;
        let screen = self.screens[context.index()];
        if !screen.visible {
            return None;
        }
        let song = screen.song?;
        let key = (context, song, screen.phase);
        if self.drawn.as_ref().map(|drawn| drawn.key) != Some(key) {
            self.drawn = Some(Drawn::new(package, key));
        }
        let drawn = self.drawn.as_mut()?;
        let since = |from: u32| now.wrapping_sub(from) as i32 as f32 * 1_000.0 / 4_000.0;
        let shown_ms = since(screen.shown_at);
        let closed_ms = screen.closing.then(|| since(screen.close_at));
        for run in drawn.show.iter().chain(&drawn.close) {
            let ms = match (run.closing, closed_ms) {
                (false, _) => shown_ms - run.at,
                (true, Some(ms)) => ms - run.at,
                (true, None) => continue,
            };
            let Some(object) = package.objects.get(run.object) else {
                continue;
            };
            let (script, t) = running(object, run.script, ms.max(0.0));
            if let Some(change) = drawn.changes.by_hash.get_mut(&object.hash) {
                change.script = Some((script, t));
            }
        }
        Some(&drawn.changes)
    }
}

/// One object's answer to a phase's message.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Run {
    object: usize,
    script: u32,
    /// The message's time in the handler's script, ms.
    at: f32,
    closing: bool,
}

/// A card's changes: its text and its objects' scripts.
#[derive(Clone, Debug)]
struct Drawn {
    key: (Context, usize, Phase),
    changes: Changes,
    show: Vec<Run>,
    close: Vec<Run>,
}

impl Drawn {
    fn new(package: &Package, key: (Context, usize, Phase)) -> Drawn {
        let (_, song, phase) = key;
        let mut changes = Changes::default();
        if let Some(row) = SONG_TABLE.get(song) {
            for (hash, text) in [(TITLE, row.title), (ARTIST, row.artist), (ALBUM, row.album)] {
                let object = package.objects.iter().find(|object| object.hash == hash);
                changes.by_hash.entry(hash).or_default().text = Some(feng::printed(object, text));
            }
        }
        changes.by_hash.entry(EVENT_HANDLER).or_default().hidden = Some(true);
        let runs = |name: &str, closing: bool| -> Vec<Run> {
            handler_messages(package, name)
                .into_iter()
                .flat_map(|(message, at)| {
                    responders(package, message)
                        .into_iter()
                        .map(move |(object, script)| Run {
                            object,
                            script,
                            at,
                            closing,
                        })
                })
                .collect()
        };
        let show = runs(phase.show(), false);
        let close = runs(phase.close(), true);
        for run in show.iter().chain(&close) {
            if let Some(object) = package.objects.get(run.object) {
                changes.by_hash.entry(object.hash).or_default();
            }
        }
        Drawn {
            key,
            changes,
            show,
            close,
        }
    }
}

/// The messages the handler's script `name` sends to its own package or
/// to all, with their times in it (`0x534C70`; those to the screen's code
/// are its own).
pub fn handler_messages(package: &Package, name: &str) -> Vec<(u32, f32)> {
    let id = feng::feng_hash(name);
    package
        .objects
        .iter()
        .filter(|object| object.hash == EVENT_HANDLER)
        .filter_map(|object| object.script(id))
        .flat_map(|script| {
            script
                .events
                .iter()
                .filter(|event| {
                    (event.target == feng::TARGET_PACKAGE || event.target == feng::TARGET_ALL)
                        && event.time <= script.length
                })
                .map(|event| (event.message, event.time as f32))
        })
        .collect()
}

/// The objects `message` reaches (`Targ`) and the script each response
/// makes current (its last set, as `feng::deliver_at` reads it).
pub fn responders(package: &Package, message: u32) -> Vec<(usize, u32)> {
    let Some(guids) = package.targets.get(&message) else {
        return Vec::new();
    };
    guids
        .iter()
        .filter_map(|guid| {
            let index = package.objects.iter().position(|o| o.guid == *guid)?;
            let object = &package.objects[index];
            let script = object
                .responses
                .iter()
                .find(|response| response.message == message)?
                .commands
                .iter()
                .rev()
                .find(|command| command.id == feng::COMMAND_SET_SCRIPT)?
                .param;
            object.script(script)?;
            Some((index, script))
        })
        .collect()
}

/// Script `id` made current at 0 and run for `t` ms (`0x54CE60`): past
/// its end its chain takes over, and a looping or ping-pong script with
/// no chain runs round; a stop holds its end. The script current at `t`
/// and the time into it.
pub fn running(object: &Object, id: u32, t: f32) -> (u32, f32) {
    let Some(mut script) = object.script(id) else {
        return (id, t);
    };
    let mut t = t;
    for _ in 0..16 {
        let length = script.length as f32;
        if t <= length {
            return (script.id, t);
        }
        match script.chain.and_then(|next| object.script(next)) {
            Some(next) => {
                t -= length;
                script = next;
            }
            None => break,
        }
    }
    let length = script.length as f32;
    if length <= 0.0 {
        return (script.id, t);
    }
    match script.flags & 3 {
        1 => (script.id, t % length),
        2 => {
            let at = t % (2.0 * length);
            (script.id, if at > length { 2.0 * length - at } else { at })
        }
        _ => (script.id, t),
    }
}

/// The clock's ticks at `seconds` since a start, as the port keeps it.
pub fn ticks(seconds: f64) -> u32 {
    (seconds * f64::from(TICKS_PER_SECOND)) as u64 as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A card's life: shown, its `_GO` at the first tick past 7.2 s,
    /// hidden past 8.2 s; the gate shut hides it and stops the next.
    #[test]
    fn a_card_closes_and_the_gate_stops_it() {
        let mut chyron = Chyron::new(Context::InGame);
        assert!(chyron.show(7, 1_000));
        assert_eq!(chyron.tick(1_000 + 28_799), Tick::default());
        assert!(chyron.tick(1_000 + 28_800).closing);
        assert_eq!(chyron.tick(1_000 + 32_799), Tick::default());
        assert!(chyron.tick(1_000 + 32_800).hidden);
        assert!(!chyron.screen(Context::InGame).visible);
        assert!(chyron.show(8, 40_000));
        chyron.set_enabled(false);
        assert!(!chyron.screen(Context::InGame).visible);
        assert!(!chyron.show(9, 41_000));
        chyron.set_enabled(true);
        assert!(chyron.show(9, 42_000));
        // Into a shop: the game's card goes with its package.
        chyron.set_context(Context::FrontEnd);
        assert!(!chyron.screen(Context::InGame).visible);
        assert_eq!(chyron.active, None);
    }

    /// A chain followed by its time; a loop round; a stop held.
    #[test]
    fn a_running_script_follows_its_chain() {
        let Some(package) = feng::rest_check::package("FRONTEND/FrontB.lzc", FE_PACKAGE) else {
            return;
        };
        // The logo ring: `SHORT`'s 600 ms, then its 1,800 ms loop.
        let ring = package
            .objects
            .iter()
            .find(|object| object.hash == 0x0444_E6D0)
            .unwrap();
        let short = 0x23EB_FF00;
        let pulse = ring.script(short).and_then(|s| s.chain).unwrap();
        assert_eq!(running(ring, short, 300.0), (short, 300.0));
        assert_eq!(running(ring, short, 900.0), (pulse, 300.0));
        assert_eq!(
            running(ring, short, 600.0 + 1_800.0 + 100.0),
            (pulse, 100.0)
        );
        // A `_GO` holds its end.
        let go = 0xABE1_3C95;
        assert_eq!(running(ring, go, 5_000.0), (go, 5_000.0));
    }

    /// Both packages: the handler's six scripts by the names `0x4AC7D0`
    /// gives, each sending one message the card's objects answer, and the
    /// three strings with buffers the songs fit.
    #[test]
    fn the_packages_answer_every_phase() {
        let packages = [
            ("FRONTEND/FrontB.lzc", FE_PACKAGE, 8),
            ("GLOBAL/InGameCommon.bun", IG_PACKAGE, 7),
        ];
        for (bundle, name, objects) in packages {
            let Some(package) = feng::rest_check::package(bundle, name) else {
                return;
            };
            for phase in [Phase::Short, Phase::Mid, Phase::Long] {
                for script in [phase.show(), phase.close()] {
                    let messages = handler_messages(&package, script);
                    assert_eq!(messages.len(), 1, "{name} {script}");
                    let (message, at) = messages[0];
                    assert_eq!(at, 0.0);
                    assert_eq!(
                        responders(&package, message).len(),
                        objects,
                        "{name} {script}"
                    );
                }
            }
            for hash in [TITLE, ARTIST, ALBUM] {
                let object = package.objects.iter().find(|o| o.hash == hash).unwrap();
                assert_eq!(object.kind, feng::kind::STRING);
                for row in SONG_TABLE {
                    let longest = row.title.len().max(row.artist.len()).max(row.album.len());
                    assert!((longest as u32) < object.buffer, "{name}");
                }
            }
        }
    }

    /// Drawn: nothing before the show, the card's text and its objects on
    /// their show's scripts while up, the `_GO`'s once closing, nothing
    /// once hidden.
    #[test]
    fn the_card_draws_while_it_is_up() {
        let Some(package) = feng::rest_check::package("GLOBAL/InGameCommon.bun", IG_PACKAGE) else {
            return;
        };
        let mut chyron = Chyron::new(Context::InGame);
        assert!(chyron.changes(&package, 0).is_none());
        let song = 7;
        chyron.show(song, 1_000);
        let mid = Phase::of([
            SONG_TABLE[song].title,
            SONG_TABLE[song].artist,
            SONG_TABLE[song].album,
        ]);
        assert_eq!(mid, Phase::Mid);
        let answer = |name: &str| {
            let (message, _) = handler_messages(&package, name)[0];
            let artist = package.objects.iter().position(|o| o.hash == ARTIST);
            responders(&package, message)
                .into_iter()
                .find(|(object, _)| Some(*object) == artist)
                .map(|(_, script)| script)
                .unwrap()
        };
        // 800 ticks are 200 ms.
        let changes = chyron.changes(&package, 1_000 + 800).unwrap().clone();
        let artist = &changes.by_hash[&ARTIST];
        assert_eq!(artist.text.as_deref(), Some(SONG_TABLE[song].artist));
        assert_eq!(artist.script, Some((answer("MID"), 200.0)));
        assert_eq!(changes.by_hash[&EVENT_HANDLER].hidden, Some(true));
        chyron.tick(1_000 + 28_800);
        let changes = chyron.changes(&package, 1_000 + 28_800 + 400).unwrap();
        let (script, t) = changes.by_hash[&ARTIST].script.unwrap();
        assert_eq!((script, t), (answer("MID_GO"), 100.0));
        chyron.tick(1_000 + 32_800);
        assert!(chyron.changes(&package, 1_000 + 32_800).is_none());
    }
}
