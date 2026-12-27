//! The soundtrack at run time (item 170, research note N63; `REPORT-music.md`
//! 2 and 5): a music thread decodes the stream ahead into a ring, the
//! sound-fx mixer pulls the ring at its 48 kHz tick, and a director on
//! the game's thread drives the playlist's delegate (`music_playlist`)
//! from what the game is doing, the mix maps' Music channel giving the
//! level.
//!
//! - `music_tap::Tap` is what the two threads share: the decoded samples
//!   at 32 kHz, stereo, a gain, a hold flag (the pause: nothing pulled,
//!   the position kept), the stream's end mark and the counters the run
//!   log reads; its `Resampler` is the mixer's end.
//! - [`Director`] is the game's end: the original's music delegate asked
//!   for its states as the port's phases change (the front end's scenes,
//!   the world, the pause menu, a movie, a loading screen, a race's
//!   entry), its admission (`0x482180`: songs when the context's music
//!   volume and mask allow, the ambience bed otherwise) and a finished
//!   song's completion, as actions on the stream.
//!
//! - **The game's bed** ([`Director::ambience_exports`], `0x47B260`): a
//!   new regional row sets the Ambience object's export 2, which every
//!   map's global external 1 watches to take the bed's channel to silence
//!   (about six ticks); the old bed plays on until the channel's gain is
//!   0, then the new one starts and export 2 clears, the channel coming
//!   back. The front end's bed changes at once (its branch), as does the
//!   game's with the maps off (ours: no channel to wait on). A bed's
//!   level is its channel's: `0x482180` writes the channel's gain to the
//!   stream again after `0x47B260` (`0x482325`..`0x48233A`), over the
//!   Volumes scalar and the 300 ms fader `0x47B260` wrote (`0x459990`,
//!   `0x46B100`), so neither is heard and neither is built.
//! - **The pause modes** ([`Overlay`]): the engage dialogs and the SMS
//!   play on, the pause menu, the World Map and the status screen hold the
//!   music (`0x4810F0`, `0x48239F`).
//! - **A race's start** ([`Carry`]): the runtime starts itself again for a
//!   race and back, which ends the song as the original's load does
//!   (`0x481440`'s state 2 after the loading screen's pause); the next
//!   start takes the playlist on, so its song comes from the round in hand.
//!
//! Researched, nothing to build: the original queues its stops and starts
//! through its map's event queue, a non-forced action waiting while the
//! owner's deadline (`+0x4C`) is set (`n63_deferred_spec.json`). That
//! deadline is written at one place only, `0x73CD3C`, to the engine's
//! clock when the owner's node has no sample left, and cleared at the
//! owner's next tick (`0x73B834`..`0x73B862`); a play waits at most that
//! tick, and the port, starting at once within its frame, is the same at a
//! frame's grain.

use crate::music_map::{self, FeShop, SONGS};
use crate::music_playlist::{
    self, front_end_context, Command, CompletionGates, Delegate, Env, Rng, TraxOptions,
    STATE_FRONT_END, STATE_GAME, STATE_MOVIE_STOP, STATE_PAUSE, STATE_RESET, STATE_RESUME,
    STATE_STOP,
};

// ---------------------------------------------------------------- the director

/// A front end scene, for the ambience's row (`music_map::fe_ambience`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeScene {
    CarLot,
    Crib,
    PaintShop,
    PartsShop,
    PerformanceShop,
    AudioShop,
    /// A front end screen with no scene behind it.
    None,
}

impl FeScene {
    fn file(self) -> Option<&'static str> {
        Some(match self {
            FeScene::CarLot => "carlot01.bin",
            FeScene::Crib => "crib01.bin",
            FeScene::PaintShop => "paintshop01.bin",
            FeScene::PartsShop => "partsshop01.bin",
            FeScene::PerformanceShop => "perfshop01.bin",
            FeScene::AudioShop => "audioshop01.bin",
            FeScene::None => return None,
        })
    }

    /// The scene of a shop record's file (`+0x40`, `0x46B330`).
    pub fn of_file(name: &str) -> Self {
        [
            FeScene::CarLot,
            FeScene::Crib,
            FeScene::PaintShop,
            FeScene::PartsShop,
            FeScene::PerformanceShop,
            FeScene::AudioShop,
        ]
        .into_iter()
        .find(|scene| {
            scene
                .file()
                .is_some_and(|file| file.eq_ignore_ascii_case(name))
        })
        .unwrap_or(FeScene::None)
    }
}

/// What the game is doing, as the director reads it each frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// A front end scene: a shop, the car lot, the crib.
    FrontEnd(FeScene, FeShop),
    /// Driving.
    World,
    /// The pause menu up over the world (the original's UI_Pause).
    Paused,
    /// A movie playing.
    Movie,
    /// A loading screen.
    Loading,
}

/// A screen the original opens over the world through its flow's pause
/// (`0x60B3A0`'s cases 7, 0xD, 0x11 to 0x13 -> `0x4810F0(mode)`; the
/// screens by `0x5F7xxx`'s switch: 0xD `0x4976B0` the SMS, 0x11
/// `0x498D00` the shop, race and event engage dialogs, 0x12
/// `UI_InGame_WorldMap`, 0x13 `UI_Status_Master`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlay {
    /// `UI_Pause` and anything else (mode 7).
    PauseMenu,
    Engage,
    Sms,
    WorldMap,
    Status,
}

impl Overlay {
    /// Whether the music holds under it: `0x4810F0` pauses at once for any
    /// mode but 0xD and 0x11 to 0x13, and the frame (`0x482350`, its test
    /// at `0x48239F`..`0x4823D9`) pauses it while the manager is paused in
    /// any mode but 0x11 and 0xD; so the World Map and the status screen
    /// hold it a frame later and only the engage dialogs and the SMS play
    /// on.
    pub fn holds_music(self) -> bool {
        !matches!(self, Overlay::Engage | Overlay::Sms)
    }

    /// Whether the career's speech holds under it: `0x4810F0` pauses its
    /// stream (`0x46C8D0`) for the pause menu's mode and skips it for 0xD
    /// and 0x11 to 0x13 (`0x48111E`..`0x481128`), so a line plays on over
    /// the engage dialogs, the SMS, the World Map and the status screen. A
    /// shop, the car lot and the crib are no overlay: nothing pauses it
    /// there, and their screens' own lines are asked in them (`0x5243D0`).
    pub fn holds_speech(self) -> bool {
        matches!(self, Overlay::PauseMenu)
    }
}

/// What the director reads besides the phase.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inputs {
    pub phase: Phase,
    /// A race entered this frame (`0x481440`): the reset state.
    pub race_entry: bool,
    /// The options' volumes, 0 to 1.
    pub master: f32,
    pub menu_music: f32,
    pub game_music: f32,
    /// The regional `Ambience` row under the car and the `Volumes` value
    /// there, in the world.
    pub ambience_row: Option<usize>,
    pub ambience_level: i32,
    /// The mix maps' Music object channels 0 and 1 and the Ambience
    /// object's, as gains of 32,767; `None` with the maps off.
    pub music_channels: Option<[i32; 2]>,
    pub ambience_channels: Option<[i32; 2]>,
    /// Seconds since the start.
    pub now: f32,
    /// The stream the director last started has played out.
    pub stream_drained: bool,
    /// The race kind (`0x89E7B0`) the selector reads (`0x46B719`): the
    /// dyno's 8 takes the front end's bag, its delegate active or not; 0
    /// anywhere else the port feeds (only 8 is read there).
    pub race_kind: u32,
}

/// What the director asks of the music thread.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Stream `stream` of the map started; a song's index, or none for an
    /// ambience bed.
    Start {
        stream: usize,
        song: Option<usize>,
    },
    Stop,
    Hold(bool),
    Gain(f32),
}

/// What is playing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Playing {
    stream: usize,
    song: Option<usize>,
}

/// The playlist's run state (ours: the runtime starts itself again for a
/// race and back, `boot_request`, where the original's delegate lives the
/// whole run): the two bags' remaining songs and previous rows (`+0x84`..
/// `+0xAC`) and the random helper (`0x43C1C0`'s state), so a race's start
/// picks its song from the round in hand as the original's load does
/// (`0x60A680` -> `0x481440`: state 2 stops the song paused by the loading
/// screen, `0x48238x`, and the completion picks the next).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Carry {
    pub fe: (u32, i32),
    pub ig: (u32, i32),
    pub rng: u32,
}

impl Carry {
    pub fn words(self) -> [u32; 5] {
        [
            self.fe.0,
            self.fe.1 as u32,
            self.ig.0,
            self.ig.1 as u32,
            self.rng,
        ]
    }

    pub fn from_words(words: [u32; 5]) -> Carry {
        Carry {
            fe: (words[0], words[1] as i32),
            ig: (words[2], words[3] as i32),
            rng: words[4],
        }
    }
}

/// The game's end of the soundtrack.
pub struct Director {
    pub delegate: Delegate,
    pub options: TraxOptions,
    pub rng: Rng,
    playing: Option<Playing>,
    phase: Option<Phase>,
    gain: f32,
    held: bool,
    /// The song the now-playing text shows, set at each start.
    pub now_playing: Option<usize>,
    /// The next front end entry is the title's (N66: the boot's main menu,
    /// `-2`, the first row's song forced first).
    pub title: bool,
    /// The song whose card the delegate asked for (`Command::NowPlaying`,
    /// `0x4AC9F0`'s row of `0x7ECD80`), until `chyron` takes it.
    chyron: Option<usize>,
    /// The game's bed: its row (`+0xB0`), the crossfade under way
    /// (`+0xC8`) and the Ambience object's exports 2 and 3, zero from the
    /// reset (`0x47AF40`).
    bed_row: Option<usize>,
    crossfade: bool,
    exports: [i32; 2],
    /// Lines for the run log.
    log: Vec<String>,
}

impl Director {
    pub fn new(options: TraxOptions, seed: u32) -> Director {
        let mut delegate = Delegate::default();
        delegate.bind(options.masks(), options.random);
        Director {
            delegate,
            options,
            rng: Rng(seed),
            playing: None,
            phase: None,
            gain: -1.0,
            held: false,
            now_playing: None,
            title: false,
            chyron: None,
            bed_row: None,
            crossfade: false,
            exports: [0; 2],
            log: Vec::new(),
        }
    }

    /// The options changed (the EA Trax screen, the order setting):
    /// rebound (`0x479220`).
    pub fn rebind(&mut self, options: TraxOptions) {
        self.options = options;
        self.delegate
            .bind(self.options.masks(), self.options.random);
    }

    /// The EA Trax screen's audition (`0x480C10`, the delegate's
    /// `0x47AF90`): the song started at once, the front end's own choice
    /// held while it plays. `now` is [`Inputs::now`]'s clock.
    pub fn preview(&mut self, song: usize, now: f32) -> Vec<Action> {
        let mut commands = Vec::new();
        self.delegate
            .preview(i32::try_from(song).unwrap_or(-1), now, &mut commands);
        let mut actions = Vec::new();
        self.apply(commands, &mut actions);
        actions
    }

    /// The playlist's run state, for the next start of the runtime.
    pub fn carry(&self) -> Carry {
        Carry {
            fe: (self.delegate.fe.remaining, self.delegate.fe.previous_row),
            ig: (self.delegate.ig.remaining, self.delegate.ig.previous_row),
            rng: self.rng.0,
        }
    }

    /// A carried playlist taken on: each bag's remaining songs within what
    /// the options enable now (an emptied bag refills at its next pick,
    /// `0x46B6F0`), its previous row, the helper's state.
    pub fn restore(&mut self, carry: Carry) {
        let fe = &mut self.delegate.fe;
        fe.remaining = carry.fe.0 & fe.enabled;
        fe.previous_row = carry.fe.1;
        let ig = &mut self.delegate.ig;
        ig.remaining = carry.ig.0 & ig.enabled;
        ig.previous_row = carry.ig.1;
        self.rng.0 = carry.rng;
    }

    /// The Ambience object's exports 2 and 3 (`0x47B260`'s `+0xD0`
    /// `+0xC` and `+0x10`) for the mix maps: lane 2 is what every map's
    /// global external 1 watches to fade the Ambience channel to silence
    /// and back; lane 3 no map reads.
    pub fn ambience_exports(&self) -> [i32; 2] {
        self.exports
    }

    /// A bed started: the row's stream, the delegate's current at the
    /// row's event (27 and up).
    fn start_bed(&mut self, row: usize, actions: &mut Vec<Action>) {
        let Some(stream) = music_map::ambience_stream(row) else {
            return;
        };
        self.playing = Some(Playing { stream, song: None });
        self.delegate.current = SONGS as i32 + row as i32;
        self.bed_row = Some(row);
        self.log
            .push(format!("ambience row {row} (stream {stream})"));
        actions.push(Action::Start { stream, song: None });
    }

    /// `0x47B260`'s game branch, `row` the regional row under the car
    /// (`+0xB4`) and `gain` the Ambience channel 1's (`virtual38(1)`):
    /// - from a song (`+0x14` under 27) the row's bed starts at once,
    ///   export 2 cleared;
    /// - a bed current and the row changed: export 2 set and the
    ///   crossfade flagged (`+0xC8`), the new row kept (`+0xB0`); the old
    ///   bed plays on while the maps fade the channel out;
    /// - crossfading, once the channel's gain is 0: the old bed stopped,
    ///   the new started, export 2 cleared (the maps fade it back) and 3
    ///   set, the flag cleared;
    /// - else a bed that played out starts again once idle.
    fn game_bed(&mut self, row: usize, gain: i32, actions: &mut Vec<Action>) {
        if self.delegate.current < SONGS as i32 {
            if self.playing.take().is_some() {
                actions.push(Action::Stop);
            }
            self.exports[0] = 0;
            self.start_bed(row, actions);
        } else if self.bed_row != Some(row) {
            self.exports[0] = 1;
            self.crossfade = true;
            self.bed_row = Some(row);
            self.log
                .push(format!("ambience row {row}: crossfade, the channel fading"));
        } else if !self.crossfade {
            if self.playing.is_none() {
                self.start_bed(row, actions);
            }
        } else if gain == 0 {
            if self.playing.take().is_some() {
                actions.push(Action::Stop);
            }
            self.start_bed(row, actions);
            self.exports = [0, 1];
            self.crossfade = false;
        }
    }

    /// The song whose chyron to show (`chyron::Chyron::show`), once.
    pub fn take_chyron(&mut self) -> Option<usize> {
        self.chyron.take()
    }

    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    /// What plays: the stream and the song.
    pub fn playing(&self) -> Option<(usize, Option<usize>)> {
        self.playing.map(|p| (p.stream, p.song))
    }

    fn env(&self, inputs: &Inputs) -> Env {
        Env {
            music: true,
            active_handle: if self.playing.is_some() { 0 } else { -1 },
            first_flag: self.options.first_flag(),
            master: inputs.master,
            game_music: inputs.game_music,
            movie: inputs.phase == Phase::Movie,
        }
    }

    /// The delegate's commands as stream actions.
    fn apply(&mut self, commands: Vec<Command>, actions: &mut Vec<Action>) {
        for command in commands {
            match command {
                Command::StopAll(_) => {
                    if self.playing.take().is_some() {
                        actions.push(Action::Stop);
                    }
                }
                Command::Pause(_, on) => {
                    let held = on != 0;
                    if held != self.held {
                        self.held = held;
                        actions.push(Action::Hold(held));
                    }
                }
                Command::Event(_, song) => {
                    if let Some(row) = usize::try_from(song)
                        .ok()
                        .and_then(|song| music_map::SONG_TABLE.get(song).map(|row| (song, row)))
                    {
                        let (song, row) = row;
                        self.playing = Some(Playing {
                            stream: row.stream,
                            song: Some(song),
                        });
                        self.now_playing = Some(song);
                        self.log.push(format!(
                            "song {song} {} by {} (stream {})",
                            row.title, row.artist, row.stream
                        ));
                        actions.push(Action::Start {
                            stream: row.stream,
                            song: Some(song),
                        });
                    }
                }
                Command::State(state, parameter) => {
                    // The audition's return from the pause state.
                    let env = Env {
                        music: true,
                        active_handle: -1,
                        first_flag: self.options.first_flag(),
                        master: 1.0,
                        game_music: 1.0,
                        movie: false,
                    };
                    let mut more = Vec::new();
                    self.delegate.request(state, parameter, &env, &mut more);
                    self.apply(more, actions);
                }
                Command::NowPlaying(row) => {
                    // `0x4AC9F0(0x7ECD80 + 16 id)`.
                    let song = row.wrapping_sub(music_playlist::METADATA_TABLE) / 16;
                    if (song as usize) < SONGS {
                        self.chyron = Some(song as usize);
                    }
                }
                Command::StreamVirtual(_) | Command::StreamControl(..) | Command::Select => {}
            }
        }
    }

    fn request(&mut self, state: u32, parameter: i32, inputs: &Inputs, actions: &mut Vec<Action>) {
        let env = self.env(inputs);
        let mut commands = Vec::new();
        self.delegate.request(state, parameter, &env, &mut commands);
        self.apply(commands, actions);
    }

    /// One frame: the phase's state changes, then the admission and a
    /// finished song's completion.
    pub fn tick(&mut self, inputs: &Inputs) -> Vec<Action> {
        let mut actions = Vec::new();
        if inputs.stream_drained && self.playing.is_some() {
            self.playing = None;
        }
        let previous = self.phase.replace(inputs.phase);
        if previous != Some(inputs.phase) {
            match (previous, inputs.phase) {
                (_, Phase::FrontEnd(..)) => {
                    if !matches!(previous, Some(Phase::FrontEnd(..))) {
                        // The title's entry asks `-2` (`0x4A9050`'s), a
                        // scene's `-1`.
                        let parameter = if std::mem::take(&mut self.title) {
                            -2
                        } else {
                            -1
                        };
                        self.request(STATE_FRONT_END, parameter, inputs, &mut actions);
                    }
                }
                (Some(Phase::Paused | Phase::Loading), Phase::World) => {
                    self.request(STATE_RESUME, 0, inputs, &mut actions);
                }
                (Some(Phase::Movie), Phase::World) => {
                    self.request(STATE_RESUME, 0, inputs, &mut actions);
                }
                (Some(Phase::FrontEnd(..)), Phase::World) => {
                    // The front end torn down (`0x580F25`: state 10 stops
                    // its music), then the world's sound resources.
                    self.request(STATE_STOP, 0, inputs, &mut actions);
                    self.request(STATE_GAME, 0, inputs, &mut actions);
                }
                (_, Phase::World) => {
                    self.request(STATE_GAME, 0, inputs, &mut actions);
                }
                (_, Phase::Paused | Phase::Loading) => {
                    self.request(STATE_PAUSE, 0, inputs, &mut actions);
                }
                (Some(Phase::FrontEnd(..)), Phase::Movie) => {
                    self.request(STATE_MOVIE_STOP, 0, inputs, &mut actions);
                }
                (_, Phase::Movie) => {
                    self.request(STATE_PAUSE, 0, inputs, &mut actions);
                }
            }
        }
        if inputs.race_entry && inputs.phase == Phase::World {
            // `0x481440`: the current song reset and the state asked again.
            self.delegate.state = 0;
            self.request(STATE_RESET, 0, inputs, &mut actions);
        }
        // The admission (`0x482180`), not while paused or away.
        let front_end = matches!(inputs.phase, Phase::FrontEnd(..));
        let in_world = inputs.phase == Phase::World;
        if self.delegate.state != STATE_PAUSE && (front_end || in_world) {
            let masks = self.options.masks();
            let wants_songs = if front_end {
                inputs.menu_music != 0.0 && masks.fe != 0
            } else {
                inputs.game_music != 0.0 && inputs.master != 0.0 && masks.ig != 0
            };
            let playing_song = self.playing.is_some_and(|p| p.song.is_some());
            let playing_bed = self.playing.is_some_and(|p| p.song.is_none());
            if (wants_songs && playing_bed) || (!wants_songs && playing_song) {
                self.playing = None;
                actions.push(Action::Stop);
            }
            if wants_songs {
                let gates = CompletionGates {
                    active_handle: if self.playing.is_some() { 0 } else { -1 },
                    stream_busy: false,
                    main_present: true,
                    loading: false,
                };
                let fe_context = front_end_context(u32::from(front_end), inputs.race_kind);
                let order = self.options.order();
                let random = self.options.random;
                let mut commands = Vec::new();
                let delegate = &mut self.delegate;
                if delegate.completion_admits(fe_context, &gates, inputs.now) {
                    let fe_enabled = delegate.fe_enabled;
                    let bag = if fe_context {
                        &mut delegate.fe
                    } else {
                        &mut delegate.ig
                    };
                    let rng = &mut self.rng;
                    let song = music_playlist::select(
                        fe_context,
                        fe_enabled,
                        inputs.race_kind,
                        bag,
                        random,
                        &order,
                        &mut |count| rng.rank(count),
                    );
                    if delegate.complete_with(song, &mut commands).is_none() {
                        self.log
                            .push("no song admitted: the bag answered -1".into());
                    }
                }
                self.apply(commands, &mut actions);
            } else {
                let row = if front_end {
                    match inputs.phase {
                        Phase::FrontEnd(scene, shop) => {
                            music_map::fe_ambience(true, scene.file(), scene.file().is_some(), shop)
                        }
                        _ => 28,
                    }
                } else {
                    inputs.ambience_row.unwrap_or(0)
                };
                let wired = inputs.ambience_channels.map(|channels| channels[1]);
                match (front_end, wired) {
                    // The game's with the maps (`0x47B260`'s game branch).
                    (false, Some(gain)) => self.game_bed(row, gain, &mut actions),
                    // The front end's (its branch: a change stops the bed
                    // at once and the next starts once idle), or the maps
                    // off (ours: no channel to wait on).
                    _ => {
                        let wanted = music_map::ambience_stream(row);
                        if self.playing.map(|p| p.stream) != wanted && self.playing.is_some() {
                            self.playing = None;
                            actions.push(Action::Stop);
                        }
                        if self.playing.is_none() {
                            self.start_bed(row, &mut actions);
                        }
                    }
                }
            }
            // The level: the context's Music or Ambience channel through
            // the mix maps, Master and the music's volume inside it
            // (`0x471970`); without them the volume under Master's curve, as
            // the channel would move it (ours, `mix_sources::option_scale`).
            let channel = usize::from(!front_end);
            let unwired = crate::mix_sources::option_scale(
                inputs.master,
                if front_end {
                    inputs.menu_music
                } else {
                    inputs.game_music
                },
            );
            let gain = if self.playing.is_some_and(|p| p.song.is_some()) {
                match inputs.music_channels {
                    Some(channels) => channels[channel] as f32 / 32_767.0,
                    None => unwired,
                }
            } else if self.playing.is_some() {
                // The bed at its channel alone: `0x482180` sets the stream
                // to the channel's gain again after `0x47B260`
                // (`0x482325`..`0x48233A`), over the Volumes scalar and its
                // 300 ms fader that `0x47B260` wrote.
                match inputs.ambience_channels {
                    Some(channels) => channels[channel] as f32 / 32_767.0,
                    None => unwired,
                }
            } else {
                0.0
            };
            if (gain - self.gain).abs() > 1e-3 {
                self.gain = gain;
                actions.push(Action::Gain(gain));
            }
        }
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(phase: Phase) -> Inputs {
        Inputs {
            phase,
            race_entry: false,
            master: 1.0,
            menu_music: 0.7,
            game_music: 1.0,
            ambience_row: Some(3),
            ambience_level: 0,
            music_channels: None,
            ambience_channels: None,
            now: 0.0,
            stream_drained: false,
            race_kind: 0,
        }
    }

    fn starts(actions: &[Action]) -> Vec<(usize, Option<usize>)> {
        actions
            .iter()
            .filter_map(|action| match action {
                Action::Start { stream, song } => Some((*stream, *song)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_world_starts_a_game_song_and_the_next_when_it_ends() {
        let mut director = Director::new(TraxOptions::default(), 7);
        let actions = director.tick(&inputs(Phase::World));
        let started = starts(&actions);
        assert_eq!(started.len(), 1);
        let (stream, song) = started[0];
        let song = song.unwrap();
        assert!((6..27).contains(&song), "a racing song, not a menu one");
        assert_eq!(stream, music_map::SONG_TABLE[song].stream);
        assert!(actions
            .iter()
            .any(|a| matches!(a, Action::Gain(g) if (*g - 1.0).abs() < 1e-4)));
        // Nothing more while it plays.
        assert!(starts(&director.tick(&inputs(Phase::World))).is_empty());
        // Its end: the next song, a different one.
        let mut ended = inputs(Phase::World);
        ended.stream_drained = true;
        let next = starts(&director.tick(&ended));
        assert_eq!(next.len(), 1);
        assert_ne!(next[0].1, Some(song));
    }

    /// A song's start asks for its card once (`0x47B080`, `0x47AF90` ->
    /// `0x4AC9F0`); an ambience bed asks for none.
    #[test]
    fn a_song_asks_for_its_chyron_and_a_bed_does_not() {
        let mut director = Director::new(TraxOptions::default(), 7);
        let started = starts(&director.tick(&inputs(Phase::World)));
        assert_eq!(director.take_chyron(), started[0].1);
        assert_eq!(director.take_chyron(), None);
        director.preview(3, 0.0);
        assert_eq!(director.take_chyron(), Some(3));
        let mut quiet = inputs(Phase::World);
        quiet.game_music = 0.0;
        let mut director = Director::new(TraxOptions::default(), 7);
        assert_eq!(starts(&director.tick(&quiet))[0].1, None);
        assert_eq!(director.take_chyron(), None);
    }

    /// A start of the runtime's own (a race and back) goes on with the
    /// round in hand: none of the songs already played comes again until
    /// the bag is through, as the original's one delegate.
    #[test]
    fn a_carried_round_goes_on_across_a_start() {
        // Five songs, each started as the last one's stream drains.
        let mut director = Director::new(TraxOptions::default(), 11);
        let mut frame = inputs(Phase::World);
        let mut round = Vec::new();
        for _ in 0..5 {
            let started = starts(&director.tick(&frame));
            round.push(started[0].1.unwrap());
            frame.stream_drained = true;
        }
        let carry = Carry::from_words(director.carry().words());
        assert_eq!(carry, director.carry());
        // The next start goes on with the bag's other 16.
        let mut next = Director::new(TraxOptions::default(), 99);
        next.restore(carry);
        let mut frame = inputs(Phase::World);
        while round.len() < 21 {
            let started = starts(&next.tick(&frame));
            let song = started[0].1.unwrap();
            assert!(!round.contains(&song), "song {song} again in {round:?}");
            round.push(song);
            frame.stream_drained = true;
        }
    }

    /// The original's screens over the world through the flow's pause
    /// (`0x60B3A0`): the engage dialogs (0x11) and the SMS (0xD) play on,
    /// the pause menu, the World Map (0x12) and the status screen (0x13)
    /// hold the music (`0x48239F`).
    #[test]
    fn only_the_engage_dialogs_and_the_sms_play_on() {
        assert!(Overlay::PauseMenu.holds_music());
        assert!(Overlay::WorldMap.holds_music());
        assert!(Overlay::Status.holds_music());
        assert!(!Overlay::Engage.holds_music());
        assert!(!Overlay::Sms.holds_music());
        // The speech: the pause menu alone.
        assert!(Overlay::PauseMenu.holds_speech());
        for overlay in [
            Overlay::Engage,
            Overlay::Sms,
            Overlay::WorldMap,
            Overlay::Status,
        ] {
            assert!(!overlay.holds_speech(), "{overlay:?}");
        }
    }

    /// `0x47B260` with the maps: a new row flags the crossfade and sets
    /// export 2 while the old bed plays on; the swap waits for the
    /// Ambience channel's gain to reach 0, then export 2 clears and 3 sets.
    #[test]
    fn a_new_rows_bed_waits_for_the_channel_to_fade() {
        let mut director = Director::new(TraxOptions::default(), 3);
        let mut quiet = inputs(Phase::World);
        quiet.game_music = 0.0;
        quiet.ambience_channels = Some([32_767, 32_767]);
        let first = starts(&director.tick(&quiet));
        assert_eq!(first, vec![(music_map::ambience_stream(3).unwrap(), None)]);
        assert_eq!(director.ambience_exports(), [0, 0]);
        // Into row 4: nothing stops, export 2 set.
        quiet.ambience_row = Some(4);
        let actions = director.tick(&quiet);
        assert!(!actions.contains(&Action::Stop));
        assert!(starts(&actions).is_empty());
        assert_eq!(director.ambience_exports(), [1, 0]);
        // The channel fading: still the old bed, at the channel's level.
        quiet.ambience_channels = Some([32_767, 8_000]);
        let actions = director.tick(&quiet);
        assert!(starts(&actions).is_empty());
        assert!(actions
            .iter()
            .any(|a| matches!(a, Action::Gain(g) if (*g - 8_000.0 / 32_767.0).abs() < 1e-4)));
        // Silent: the swap.
        quiet.ambience_channels = Some([32_767, 0]);
        let actions = director.tick(&quiet);
        assert!(actions.contains(&Action::Stop));
        assert_eq!(
            starts(&actions),
            vec![(music_map::ambience_stream(4).unwrap(), None)]
        );
        assert_eq!(director.ambience_exports(), [0, 1]);
        // A bed that plays out starts again.
        quiet.ambience_channels = Some([32_767, 32_767]);
        quiet.stream_drained = true;
        let actions = director.tick(&quiet);
        assert_eq!(
            starts(&actions),
            vec![(music_map::ambience_stream(4).unwrap(), None)]
        );
    }

    /// The bed's level is its channel's, the Volumes value aside
    /// (`0x482180` writes the channel's gain over `0x47B260`'s scaled one).
    #[test]
    fn a_beds_level_is_its_channels() {
        let mut director = Director::new(TraxOptions::default(), 3);
        let mut quiet = inputs(Phase::World);
        quiet.game_music = 0.0;
        quiet.ambience_level = -12;
        quiet.ambience_channels = Some([0, 16_384]);
        let actions = director.tick(&quiet);
        assert!(actions
            .iter()
            .any(|a| matches!(a, Action::Gain(g) if (*g - 16_384.0 / 32_767.0).abs() < 1e-4)));
    }

    #[test]
    fn the_pause_menu_holds_and_lets_go() {
        let mut director = Director::new(TraxOptions::default(), 1);
        director.tick(&inputs(Phase::World));
        let paused = director.tick(&inputs(Phase::Paused));
        assert!(paused.contains(&Action::Hold(true)));
        assert!(starts(&paused).is_empty());
        let resumed = director.tick(&inputs(Phase::World));
        assert!(resumed.contains(&Action::Hold(false)));
        assert!(starts(&resumed).is_empty(), "the same song goes on");
    }

    #[test]
    fn the_title_plays_the_first_rows_song_first() {
        let options = TraxOptions::default();
        let first = options.rows.first().map(|row| row.song);
        for seed in 1..20 {
            let mut director = Director::new(options.clone(), seed);
            director.title = true;
            let actions = director.tick(&inputs(Phase::FrontEnd(FeScene::None, FeShop::Other)));
            let started = starts(&actions);
            assert_eq!(started.len(), 1);
            if options.first_flag() & 1 != 0 {
                assert_eq!(started[0].1, first.map(usize::from), "seed {seed}");
            }
            assert!(!director.title);
        }
    }

    #[test]
    fn a_shop_plays_the_menu_songs_and_the_world_the_games() {
        let mut director = Director::new(TraxOptions::default(), 3);
        let shop = Phase::FrontEnd(FeScene::PaintShop, FeShop::Other);
        let actions = director.tick(&inputs(shop));
        let started = starts(&actions);
        assert_eq!(started.len(), 1);
        assert!((0..6).contains(&started[0].1.unwrap()), "a menu song");
        // Back to the world: the front end's song stopped, a game song.
        let actions = director.tick(&inputs(Phase::World));
        assert!(actions.contains(&Action::Stop));
        let started = starts(&actions);
        assert_eq!(started.len(), 1);
        assert!((6..27).contains(&started[0].1.unwrap()));
    }

    #[test]
    fn game_music_off_plays_the_regional_ambience() {
        let mut director = Director::new(TraxOptions::default(), 3);
        let mut quiet = inputs(Phase::World);
        quiet.game_music = 0.0;
        let actions = director.tick(&quiet);
        assert_eq!(
            starts(&actions),
            vec![(music_map::ambience_stream(3).unwrap(), None)]
        );
        // The car drives into another region's row: the bed changes (the
        // maps off: at once).
        quiet.ambience_row = Some(4);
        let actions = director.tick(&quiet);
        assert!(actions.contains(&Action::Stop));
        assert_eq!(
            starts(&actions),
            vec![(music_map::ambience_stream(4).unwrap(), None)]
        );
        // Game music back on: the bed stops, a song starts.
        quiet.game_music = 1.0;
        let actions = director.tick(&quiet);
        assert!(actions.contains(&Action::Stop));
        assert!(starts(&actions)[0].1.is_some());
    }

    #[test]
    fn a_movie_in_a_shop_stops_the_music_and_the_shop_starts_it_again() {
        let mut director = Director::new(TraxOptions::default(), 5);
        let shop = Phase::FrontEnd(FeScene::CarLot, FeShop::Megalow);
        director.tick(&inputs(shop));
        let actions = director.tick(&inputs(Phase::Movie));
        assert!(actions.contains(&Action::Stop));
        let actions = director.tick(&inputs(shop));
        assert_eq!(starts(&actions).len(), 1);
    }
}
