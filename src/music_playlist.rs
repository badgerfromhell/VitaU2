//! The soundtrack's playlist (item 170, research note N63b:
//! `n63_playlist_handover_spec.json` and its parts): the EA Trax options
//! (`0x515B46`, `0x479220`, `0x53DEB0`, `0x5432A0`, `0x5316B0`), the
//! selector that picks the next song (`0x46B6F0`), the original's random
//! rank (`0x43C1C0`), the music delegate's state machine (`0x47AC50`), a
//! song's natural completion (`0x47B080`) and the EA Trax audition
//! (`0x47AF90`). Each kernel is replayed against the research's Derived vectors
//! in the tests.
//!
//! **The options** (`0x515B46`): 27 rows, one a song, in the order the EA
//! Trax screen shows them (`0x83ACB8`, eight bytes a row); each row the
//! song's index and a flag, 0 Off, 1 Menu, 2 Racing, 3 All, by the
//! compiled tag at first (`FE` 1, `IG` 2), and one shared setting,
//! Sequential or Random (`0x83AA58`; Random by default, `0x51174C`).
//! Binding (`0x479220`) turns the rows into two masks of song bits, the
//! front end's (flags 1 and 3) and the game's (2 and 3), with their
//! counts, and hands them to the delegate as both its enabled and its
//! remaining bags, the previous rows reset.
//!
//! **The selector** (`0x46B6F0`): the front end's bag when the manager's
//! mode is 1 or the game mode 8, else the game's; the front end's bag
//! also needs the delegate active (`+0xA5`) unless the game mode is 8. An
//! empty enabled mask answers -1 at once. A bag with nothing remaining is
//! refilled from its enabled mask and its previous row forgotten.
//! Sequential: the first row after the previous one whose song is still
//! remaining, consumed, the row remembered; none, -1 with no refill.
//! Random: a rank among the remaining bits from the random helper, the
//! song found by an ascending scan, consumed; the previous row kept.
//!
//! **The delegate** (`0x47AC50`): a state asked for by the game, the same
//! state a no-op; 1 the front end's music, 2 a reset at a race's entry, 3
//! playing, 5 paused, 6 resumed, 7 the game's music, 10 stopped, 11
//! stopped by a movie; 4, 8 and 9 stored only. Its commands go to the
//! streams: stop all, pause or unpause, the stream's virtual flag, a
//! gain. Each state's effects are in [`Delegate::request`].

use crate::music_map::{Tag, SONGS, SONG_TABLE};

/// The compiled song table's address, which the now-playing text is
/// addressed by (`0x7ECD80`, 16 bytes a row).
pub const METADATA_TABLE: u32 = 0x7E_CD80;
/// The mask the delegate's stream commands carry (`0x100`).
pub const STREAM_MASK: u32 = 0x100;
/// The audition's hold: a previewed song holds the front end's own
/// selection for this long (`0x78BB94`), strictly more clears it.
pub const PREVIEW_HOLD_SECONDS: f32 = 750.0;
/// The game gate's constant (`0x789CF4`).
pub const GAME_GATE: f32 = 32_767.0;
/// The random helper's compiled seed (`0x7EA624`); the original reseeds
/// it at startup (`0x43E6B0`).
pub const RNG_SEED: u32 = 0x1234_5678;

// ---------------------------------------------------------------- random

/// `0x43C1C0`: the shared random helper. A call answers the old state
/// modulo the bound and steps the state by a xorshift.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rng(pub u32);

impl Default for Rng {
    fn default() -> Self {
        Rng(RNG_SEED)
    }
}

impl Rng {
    /// A rank in `0..bound` (0 for a bound of 0).
    pub fn rank(&mut self, bound: u32) -> u32 {
        let old = self.0;
        let x = old ^ 0x1D87_2B41;
        let y = x ^ (x >> 5);
        self.0 = (y << 27) ^ y ^ x;
        if bound == 0 {
            0
        } else {
            old % bound
        }
    }
}

// ---------------------------------------------------------------- options

/// A song's flag on the EA Trax screen.
pub const FLAG_OFF: u8 = 0;
pub const FLAG_MENU: u8 = 1;
pub const FLAG_RACING: u8 = 2;
pub const FLAG_ALL: u8 = 3;
/// The flags' labels (`0x53E09C`), and the order setting's.
pub const FLAG_LABELS: [&str; 4] = ["Off", "Menu", "Racing", "All"];
pub const ORDER_LABELS: [&str; 2] = ["Sequential", "Random"];

/// One row of the EA Trax list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub song: u8,
    pub flag: u8,
}

/// A compiled tag's starting flag (`0x515B74`).
pub fn default_flag(tag: Tag) -> u8 {
    match tag {
        Tag::Fe => FLAG_MENU,
        Tag::Ig => FLAG_RACING,
    }
}

/// The two bags' masks and counts the binding hands the delegate
/// (`0x46BAA0`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Masks {
    pub fe: u32,
    pub ig: u32,
    pub fe_count: u32,
    pub ig_count: u32,
}

/// The EA Trax options: the rows in the screen's order and the order
/// setting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraxOptions {
    pub rows: Vec<Row>,
    pub random: bool,
}

impl Default for TraxOptions {
    /// The original's defaults: each song its own row, flagged by its tag
    /// (six Menu, 21 Racing), Random on.
    fn default() -> Self {
        TraxOptions {
            rows: SONG_TABLE
                .iter()
                .enumerate()
                .map(|(song, row)| Row {
                    song: song as u8,
                    flag: default_flag(row.tag),
                })
                .collect(),
            random: true,
        }
    }
}

impl TraxOptions {
    /// `0x479220`: the masks by song index, a row counted when its flag
    /// admits it; the order of the rows does not change the bits.
    pub fn masks(&self) -> Masks {
        let mut masks = Masks::default();
        for row in &self.rows {
            if usize::from(row.song) >= SONGS {
                continue;
            }
            let bit = 1u32 << row.song;
            if row.flag == FLAG_MENU || row.flag == FLAG_ALL {
                masks.fe |= bit;
                masks.fe_count += 1;
            }
            if row.flag == FLAG_RACING || row.flag == FLAG_ALL {
                masks.ig |= bit;
                masks.ig_count += 1;
            }
        }
        masks
    }

    /// `0x53DEB0`: the row's flag stepped round the four, left down and
    /// right up; the new flag.
    pub fn cycle(&mut self, row: usize, right: bool) -> Option<u8> {
        let row = self.rows.get_mut(row)?;
        row.flag = if right {
            (row.flag + 1) % 4
        } else {
            (row.flag + 3) % 4
        };
        Some(row.flag)
    }

    /// `0x5432A0`: the selected row swapped with the next (`down`) or the
    /// previous; false at the list's ends and for an empty list, where
    /// nothing moves.
    pub fn move_row(&mut self, selected: usize, down: bool) -> bool {
        if self.rows.is_empty() || selected >= self.rows.len() {
            return false;
        }
        if down {
            if selected + 1 >= self.rows.len() {
                return false;
            }
            self.rows.swap(selected, selected + 1);
        } else {
            if selected == 0 {
                return false;
            }
            self.rows.swap(selected, selected - 1);
        }
        true
    }

    /// The runtime rows' song order (`0x83ACB8`), which the sequential
    /// selector walks.
    pub fn order(&self) -> Vec<u8> {
        self.rows.iter().map(|row| row.song).collect()
    }

    /// The first row's flag, which the front end's state reads
    /// (`0x83ACBC`).
    pub fn first_flag(&self) -> u8 {
        self.rows.first().map_or(0, |row| row.flag)
    }

    /// The options as `key=value` lines for the settings file: the rows
    /// as `song:flag` pairs in order, and the order setting.
    pub fn to_line(&self) -> String {
        let rows: Vec<String> = self
            .rows
            .iter()
            .map(|row| format!("{}:{}", row.song, row.flag))
            .collect();
        rows.join(",")
    }

    /// A line back into rows: 27 `song:flag` pairs, every song once and
    /// each flag 0 to 3; anything else is refused and the defaults stand.
    pub fn from_line(line: &str) -> Option<Vec<Row>> {
        let mut rows = Vec::with_capacity(SONGS);
        let mut seen = 0u32;
        for part in line.split(',') {
            let (song, flag) = part.trim().split_once(':')?;
            let song: u8 = song.parse().ok()?;
            let flag: u8 = flag.parse().ok()?;
            if usize::from(song) >= SONGS || flag > FLAG_ALL || seen & (1 << song) != 0 {
                return None;
            }
            seen |= 1 << song;
            rows.push(Row { song, flag });
        }
        (rows.len() == SONGS).then_some(rows)
    }
}

// ---------------------------------------------------------------- the bags

/// One context's bag: the songs its options admit, those not yet played
/// this round, and the row the sequential order last played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bag {
    pub enabled: u32,
    pub remaining: u32,
    pub previous_row: i32,
}

impl Default for Bag {
    fn default() -> Self {
        Bag {
            enabled: 0,
            remaining: 0,
            previous_row: -1,
        }
    }
}

impl Bag {
    pub fn bound(mask: u32) -> Bag {
        Bag {
            enabled: mask,
            remaining: mask,
            previous_row: -1,
        }
    }
}

/// `0x46B6F0`'s choice of bag: the front end's when the manager's mode is
/// 1 or the game mode 8, the race kind `0x89E7B0` (`0x46B719`), the dyno's
/// (`nis_ending::DYNO`, `0x4FF1A3`).
pub fn front_end_context(manager_mode: u32, game_mode: u32) -> bool {
    manager_mode == 1 || game_mode == 8
}

/// `0x46B6F0`: the next song of `bag`, or -1. `random` is the shared
/// order setting; `order` the rows' songs; `rank` the random helper, told
/// the count of remaining songs. The front end's bag answers -1 before
/// any refill unless the delegate is active (`active`, `+0xA5 == 1`) or
/// the game mode is 8.
pub fn select(
    front_end: bool,
    active: bool,
    game_mode: u32,
    bag: &mut Bag,
    random: bool,
    order: &[u8],
    rank: &mut impl FnMut(u32) -> u32,
) -> i32 {
    if front_end && !active && game_mode != 8 {
        return -1;
    }
    if bag.enabled == 0 {
        return -1;
    }
    if bag.remaining == 0 {
        bag.remaining = bag.enabled;
        bag.previous_row = -1;
    }
    if random {
        let count = bag.remaining.count_ones();
        let wanted = rank(count);
        let mut seen = 0;
        for song in 0..32u32 {
            if bag.remaining & (1 << song) == 0 {
                continue;
            }
            if seen == wanted {
                bag.remaining &= !(1 << song);
                return song as i32;
            }
            seen += 1;
        }
        -1
    } else {
        let from = usize::try_from(bag.previous_row + 1).unwrap_or(0);
        for (row, &song) in order.iter().enumerate().skip(from) {
            let bit = 1u32 << song;
            if usize::from(song) < 32 && bag.remaining & bit != 0 {
                bag.remaining &= !bit;
                bag.previous_row = row as i32;
                return i32::from(song);
            }
        }
        -1
    }
}

// ---------------------------------------------------------------- the delegate

/// What the delegate asks of the streams and the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// `0x739320`: every stream of the mask stopped.
    StopAll(u32),
    /// `0x739030`: the mask paused (1) or let go (0).
    Pause(u32, u8),
    /// The stream's virtual flag (`+0x10`).
    StreamVirtual(u32),
    /// `0x46C800`: the stream's gain byte (and its second argument).
    StreamControl(i32, i32),
    /// `0x4580E0`: the map's play event of song `.1` queued under the mask.
    Event(u32, i32),
    /// `0x4AC9F0`: the now-playing text for the song's compiled row.
    NowPlaying(u32),
    /// `0x47AC50` asked for a state with a parameter (the preview's
    /// return from pause).
    State(u32, i32),
    /// The selector run (the completion's record of it).
    Select,
}

/// The states (`0x47AF0C`'s table).
pub const STATE_FRONT_END: u32 = 1;
pub const STATE_RESET: u32 = 2;
pub const STATE_PLAYING: u32 = 3;
pub const STATE_PAUSE: u32 = 5;
pub const STATE_RESUME: u32 = 6;
pub const STATE_GAME: u32 = 7;
pub const STATE_STOP: u32 = 10;
pub const STATE_MOVIE_STOP: u32 = 11;

/// What the delegate reads of the game at a request.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Env {
    /// The music object exists (`0x82B974`).
    pub music: bool,
    /// The active stream handle (`0x82AFB0`), -1 for none.
    pub active_handle: i32,
    /// The first EA Trax row's flag (`0x83ACBC`).
    pub first_flag: u8,
    /// The Master and Game Music volumes, 0 to 1.
    pub master: f32,
    pub game_music: f32,
    /// A movie is up (`0x4FE4A0`).
    pub movie: bool,
}

/// The music delegate (`0x459B80`'s object): its fields as the original
/// keeps them.
#[derive(Clone, Debug, PartialEq)]
pub struct Delegate {
    /// `+0xC0`, `+0xC4`.
    pub state: u32,
    pub previous_state: u32,
    /// `+0xA5`: the front end's selection is live.
    pub fe_enabled: bool,
    /// `+0xA6`: the pause flag, a byte the states compare with 1.
    pub paused: u8,
    /// `+0xA4`, `+0xA0`: an audition's hold and when it began, seconds.
    pub hold: bool,
    pub hold_since: f32,
    /// `+0x14`, `+0x18`: the song playing (27 and up an ambience row) and
    /// the one before.
    pub current: i32,
    pub previous: i32,
    /// `+0x1C`: what a reset sets the current song to; 0 from the
    /// constructor.
    pub reset_song: i32,
    /// `+0x84`..`+0xA8`, `+0x8C`..`+0xAC`: the two bags.
    pub fe: Bag,
    pub ig: Bag,
    /// `+0x9C`: Random on (the shared order setting, nonzero).
    pub random: u32,
    /// `0x82B9CC`: the front end asked for.
    pub fe_request: bool,
}

impl Default for Delegate {
    /// `0x459B80`: every song in both bags, counts 27, Random off,
    /// previous rows -1, the rest 0.
    fn default() -> Self {
        Delegate {
            state: 0,
            previous_state: 0,
            fe_enabled: false,
            paused: 0,
            hold: false,
            hold_since: 0.0,
            current: 0,
            previous: 0,
            reset_song: 0,
            fe: Bag::bound(0x7FF_FFFF),
            ig: Bag::bound(0x7FF_FFFF),
            random: 0,
            fe_request: false,
        }
    }
}

impl Delegate {
    /// `0x46BAA0`: the options bound; both bags refilled, previous rows
    /// reset.
    pub fn bind(&mut self, masks: Masks, random: bool) {
        self.fe = Bag::bound(masks.fe);
        self.ig = Bag::bound(masks.ig);
        self.random = u32::from(random);
    }

    /// `0x47AC50`: the state `target` asked for with `parameter`; the
    /// commands it sends. The same state again does nothing.
    pub fn request(&mut self, target: u32, parameter: i32, env: &Env, out: &mut Vec<Command>) {
        if target == self.state {
            return;
        }
        self.previous_state = self.state;
        self.state = target;
        match target {
            STATE_FRONT_END => {
                if env.music {
                    self.unpause_if_paused(out);
                    out.push(Command::StopAll(STREAM_MASK));
                    self.fe_enabled = true;
                    self.fe_request = true;
                }
                // The title's request: the first row's song (which is song 0
                // only unreordered) forced next by a bag of one bit.
                if parameter == -2 && env.first_flag & 1 != 0 {
                    self.fe.remaining = 1;
                }
            }
            STATE_RESET => {
                if env.music {
                    if self.paused == 1 {
                        out.push(Command::Pause(STREAM_MASK, 0));
                        self.paused = 0;
                        self.fe_enabled = false;
                        self.current = self.reset_song;
                        out.push(Command::StopAll(STREAM_MASK));
                    }
                    self.current = self.reset_song;
                    out.push(Command::StreamVirtual(0));
                    self.fe_enabled = false;
                }
                self.state = STATE_PLAYING;
            }
            STATE_PAUSE => {
                if env.music && env.active_handle >= 0 {
                    out.push(Command::Pause(STREAM_MASK, 1));
                    self.paused = 1;
                }
            }
            STATE_RESUME => {
                if !env.movie && env.music && self.paused != 0 {
                    out.push(Command::StreamControl(0, 0));
                    out.push(Command::Pause(STREAM_MASK, 0));
                    self.paused = 0;
                }
            }
            STATE_GAME => {
                if env.music {
                    self.fe_enabled = false;
                    self.unpause_if_paused(out);
                    // The gate multiplies Master twice (`0x47AD69`).
                    let gate = (env.game_music * env.master * GAME_GATE * env.master).trunc();
                    if gate == 0.0 {
                        out.push(Command::StopAll(STREAM_MASK));
                    } else {
                        if self.current >= SONGS as i32 {
                            out.push(Command::StopAll(STREAM_MASK));
                        }
                        self.current = self.reset_song;
                    }
                    out.push(Command::StreamVirtual(0));
                }
                self.state = STATE_PLAYING;
            }
            STATE_STOP => {
                if env.music {
                    self.unpause_if_paused(out);
                    out.push(Command::StopAll(STREAM_MASK));
                }
            }
            STATE_MOVIE_STOP => {
                if env.music {
                    self.fe_enabled = false;
                    out.push(Command::StopAll(STREAM_MASK));
                }
            }
            _ => {}
        }
    }

    fn unpause_if_paused(&mut self, out: &mut Vec<Command>) {
        if self.paused == 1 {
            out.push(Command::Pause(STREAM_MASK, 0));
            self.paused = 0;
        }
    }

    /// `0x47B080`: a song's natural end. `front_end` is the selector's
    /// context; `selection` runs the selector when the gates pass. In the
    /// front end the gates are the live selection, no audition hold, no
    /// active handle and the stream idle; in the game no active handle,
    /// the main flow present, the stream idle and no loading screen. An
    /// audition's hold (`+0xA4`) is cleared once strictly more than
    /// [`PREVIEW_HOLD_SECONDS`] have passed. True when a song was started.
    pub fn complete(
        &mut self,
        front_end: bool,
        gates: &CompletionGates,
        now: f32,
        selection: &mut impl FnMut() -> i32,
        out: &mut Vec<Command>,
    ) -> Option<i32> {
        if !self.completion_admits(front_end, gates, now) {
            return None;
        }
        let song = selection();
        self.complete_with(song, out)
    }

    /// The completion's gates alone: whether a selection runs now (and
    /// an audition's hold cleared once its time is up).
    pub fn completion_admits(
        &mut self,
        front_end: bool,
        gates: &CompletionGates,
        now: f32,
    ) -> bool {
        if front_end {
            if !self.fe_enabled || self.hold {
                if self.hold && now - self.hold_since > PREVIEW_HOLD_SECONDS {
                    self.hold = false;
                }
                return false;
            }
            gates.active_handle == -1 && !gates.stream_busy
        } else {
            gates.active_handle == -1 && gates.main_present && !gates.stream_busy && !gates.loading
        }
    }

    /// The completion past its gates with the selector's answer `song`:
    /// the previous song noted, the song started; `None` for -1.
    pub fn complete_with(&mut self, song: i32, out: &mut Vec<Command>) -> Option<i32> {
        self.previous = self.current;
        out.push(Command::Select);
        if song < 0 {
            return None;
        }
        self.current = song;
        out.push(Command::Event(STREAM_MASK, song));
        out.push(Command::StreamVirtual(1));
        out.push(Command::NowPlaying(METADATA_TABLE + 16 * song as u32));
        Some(song)
    }

    /// `0x47AF90`: a song auditioned on the EA Trax screen: everything
    /// stopped, the song's event queued, the now-playing shown, the
    /// front end's own selection held; paused (1), let go first; in the
    /// pause state, the front end state asked back.
    pub fn preview(&mut self, song: i32, now: f32, out: &mut Vec<Command>) {
        if song < 0 || song >= SONGS as i32 {
            return;
        }
        if self.paused == 1 {
            out.push(Command::Pause(STREAM_MASK, 0));
            self.paused = 0;
        }
        out.push(Command::StopAll(STREAM_MASK));
        out.push(Command::Event(STREAM_MASK, song));
        out.push(Command::NowPlaying(METADATA_TABLE + 16 * song as u32));
        self.fe_enabled = true;
        self.hold = true;
        self.hold_since = now;
        if self.state == STATE_PAUSE {
            out.push(Command::State(STATE_FRONT_END, 0));
        }
    }
}

/// What the completion reads of the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompletionGates {
    pub active_handle: i32,
    pub stream_busy: bool,
    pub main_present: bool,
    pub loading: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The selector's game mode as the executable holds it: the race kind
    /// (`mov ecx, [0x89E7B0]` at `0x46B704`), the dyno's 8 taking the front
    /// end's bag (`cmp ecx, 8; je` at `0x46B719`), beside the manager's
    /// mode 1 (`0x46B70D`).
    #[test]
    fn the_dyno_takes_the_front_ends_bag() {
        assert!(front_end_context(0, crate::nis_ending::DYNO as u32));
        assert!(!front_end_context(0, crate::nis_ending::RACE as u32));
    }

    #[test]
    fn the_bags_play_every_song_once_a_round() {
        let options = TraxOptions::default();
        let mut delegate = Delegate::default();
        delegate.bind(options.masks(), false);
        let order = options.order();
        let mut played = Vec::new();
        for _ in 0..21 {
            let song = select(false, false, 0, &mut delegate.ig, false, &order, &mut |_| 0);
            played.push(song);
        }
        assert_eq!(played, (6..27).collect::<Vec<i32>>());
        // Then -1 until the next call refills.
        assert_eq!(
            select(false, false, 0, &mut delegate.ig, false, &order, &mut |_| 0),
            6
        );
        // Random: every song once with a stepping helper, from a fresh bag.
        delegate.bind(options.masks(), true);
        let mut rng = Rng::default();
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..21 {
            let song = select(false, false, 0, &mut delegate.ig, true, &order, &mut |n| {
                rng.rank(n)
            });
            assert!(seen.insert(song), "song {song} twice in a round");
        }
        assert_eq!(seen.len(), 21);
    }
}
