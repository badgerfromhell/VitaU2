//! The rain's sound (N7 of `tools/research-next/NEXT.md`, W6 of
//! `tools/research-open/OPEN.md`): the `FX_Weather` event of
//! `SOUND/IG_GLOBAL/FX_Rain_MB.abk`, started and stopped by the weather's
//! controller (`weather::Lifecycle`) and given its channel's gain by the mix
//! map's master 12.
//!
//! **The event** (`0x461750`, `0x4618C0`, `0x461840`, `0x474720`): created
//! with six zero fields when the intensity first passes 0.001; each 20 ms
//! tick its fields are `[channel, 0, gain, 7000, 0, stop word]` (`IN0` the
//! channel, `IN2` its gain, `IN5` the stop word, `weather::fields`); the
//! deferred stop sets the stop word to 1, and 10 s later the event is
//! released. The channel is 1 on the bumper and hood views (2 and 4) and 0
//! on the others. The bank's module runs as any other bank's does
//! (`sound_bank`): four voices over two patches, the loop's graph reading
//! `IN5` to wind itself down. Rain is not positioned, and the intensity
//! picks the trigger, not the gain.
//!
//! **The gain** (`0x477AA0`, `0x467460`, `0x477B60`, `0x477BD0`,
//! `0x468D40`): master 12 of the player's family in `MAPOUTPUT.mxb` (k 1,800;
//! the drag and Underground League maps' 2,100) holds `-k` plus the sum of
//! seven inputs, to `[-k - 10,000, k]`: sub 4 (the pause and the speech's
//! fades with the master volume's output 3, shape 8, config -10,000), local
//! external 12 and 17 and 18 (fades of the tunnel's outputs 2, 1 and 0 to
//! -10,000, -1,500 and -10,000, 29, 29 and 17 ticks up and 29, 29 and 20
//! down), the global external 3 (the NIS stream's output 5, -900), local
//! control 3 (the wheel controller's output 1, config -1,290, shape 8,
//! scaled by the shifting controller's output 4) and the global control 7
//! (the master volume's output 14, config 839, shape 9). Its two outputs
//! (slots 0 and 1, offsets -700 and -550) turn the level into the two
//! channels' gains. `tools/research-open/w6_weather_spec.json` carries 12
//! vectors for the mix and 48 for the fades.
//!
//! Ours: the map is `MAPOUTPUT.mxb`'s, for free roam; the pause and the
//! speech's fades, the wheel controller's output (a surface class, near 0)
//! and the master volumes' outputs are their defaults (0, 0, 0, 32,767 and
//! 32,767), the runtime's own volume standing for the effects volume; the
//! tunnel's outputs and the NIS stream's output are the caller's to give
//! (the fades are built and stepped; `world_sounds` gives the first two
//! outputs of the drive-bys' zones, types 5 and 6 or 7, the third, type 20's,
//! and the stream's staying 0).
//!
//! **The thunder** (`THUNDERSTRM`, `0x4852A0`, `tools/research-run95/SOUNDS.md`
//! A2) is not the bank's: it is a `SoundFX_Select` of the NIS speech set with
//! the fields `[4, variant]` (`nis_audio`), nine streams for the first
//! variant (a rain under half) and none for the second. The controller takes
//! the variants asked ([`WeatherSound::take_thunder`]) for the caller to
//! play.

use crate::car_sounds::{event, slot};
use crate::mix_map::{self, Fade};
use crate::sound_bank::{Command, Payload};
use crate::sound_mix;
use crate::weather::{self, Sound};

/// The handles this controller's events take (the car's, the world's and
/// the NIS stream's own are elsewhere).
const HANDLE_BASE: u32 = 0xFFE0_0000;
/// A started event is taken as running this long before the sound thread's
/// word on it counts (ours: the thread starts it within a tick).
const START_GRACE_S: f32 = 0.1;

/// Master 12's bound in `MAPOUTPUT.mxb` and `MAPOUTPUTDFT.mxb`; the drag and
/// Underground League maps' is [`K_RACE`].
pub const K_OUTPUT: i32 = 1_800;
pub const K_RACE: i32 = 2_100;
/// Master 12's two output words (`mixfile + 3236`): slot, spatial index and
/// offset; slots 0 and 1, offsets -700 and -550.
pub const OUTPUTS: [u32; 2] = [0xE000_FD44, 0xE101_FDDA];

/// The sources' defaults the mix reads when the game gives none (ours).
const SHIFTING_FULL: i32 = 32_767;
const VOLUME_FULL: i32 = 32_767;

/// The mix map's four externals the rain's master reads, in its input
/// order (local 12, global 3, local 17, local 18): `[mode and shape word,
/// target, scale source, watched source, rise, hold, fall]`. The four maps
/// carry the same.
pub const FADE_RECORDS: [[u32; 7]; 4] = [
    [0xA201_3000, 0xD8F0, 0, 0x6001_0072, 0x801D, 0, 0x801D],
    [
        0xA200_3000,
        0xFC7C,
        0x6000_000B,
        0x4000_0055,
        0x8001,
        0,
        0x801D,
    ],
    [0xA201_3000, 0xFA24, 0, 0x6001_0071, 0x801D, 0, 0x801D],
    [0xA201_3000, 0xD8F0, 0, 0x6001_0070, 0x8011, 0, 0x8014],
];
/// The fades' scale where the game gives none: `MasterVol11` at full.
const FADE_SCALE: i32 = 32_767;

/// A control's level and the numbers it passes through
/// (`0x477B60`, `0x477BD0`; `w1_spec.py`'s `dynamic_control`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Control {
    pub private_amplitude: i32,
    pub outer_amplitude: i32,
    pub level: i32,
    pub base: i32,
    pub difference: i32,
}

/// A source through a private shape, the config's share and the scale.
pub fn dynamic_control(source: i32, config: i32, scale: i32, curve: u8) -> Control {
    let private = sound_mix::shape(curve, source.clamp(0, 32_767));
    let base = if config < 0 { 0 } else { config & 0x7FFF };
    let difference = 32_767 - sound_mix::gain_from_level(if config < 0 { config } else { -base });
    let outer = 32_767 - ((i64::from(32_767 - private) * i64::from(difference)) >> 15) as i32;
    let level = ((i64::from(sound_mix::log_level(outer) + base) * i64::from(scale)) >> 15) as i32;
    Control {
        private_amplitude: private,
        outer_amplitude: outer,
        level,
        base,
        difference,
    }
}

/// A master: its bound and its output words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Master {
    pub k: i32,
    pub outputs: [u32; 2],
}

/// Master 12 of `MAPOUTPUT.mxb`.
pub const MASTER: Master = Master {
    k: K_OUTPUT,
    outputs: OUTPUTS,
};

/// One output of the master (`0x477AA0`): its slot, its level, the pan a
/// nonspatial output reads (`0x82BC7C`, zero-filled), its gain and the
/// packed word (`gain | pan << 16`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channel {
    pub slot: usize,
    pub level: i32,
    pub pan: u16,
    pub gain: i32,
    pub packed: u32,
}

/// What the mix reads (the packet's `weather_mix` arguments).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MixInput {
    /// The wheel controller's output 1 (`Wheel1`).
    pub wheel1: i32,
    /// The shifting controller's output 4, the wheel control's scale.
    pub shifting4: i32,
    /// The master volume's outputs 3 and 14.
    pub master_vol3: i32,
    pub master_vol14: i32,
    /// The global pause and speech fades' outputs.
    pub pause: i32,
    pub speech: i32,
    /// The master's externals' outputs: local 12, global 3, local 17,
    /// local 18.
    pub externals: [i32; 4],
    pub muted: bool,
}

impl Default for MixInput {
    fn default() -> Self {
        MixInput {
            wheel1: 0,
            shifting4: SHIFTING_FULL,
            master_vol3: 0,
            master_vol14: VOLUME_FULL,
            pause: 0,
            speech: 0,
            externals: [0; 4],
            muted: false,
        }
    }
}

/// The mix of master 12 and the numbers on its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mix {
    pub sub0: i32,
    pub global_control3: Control,
    pub sub4: i32,
    pub local_control3: Control,
    pub global_control7: Control,
    /// `[sub4, local 12, global 3, local control 3, local 17, local 18,
    /// global control 7]`.
    pub master_inputs: [i32; 7],
    pub fixed_level: i32,
    pub channels: [Channel; 2],
}

/// The packet's `weather_mix`: sub 0 of the pause and the speech, the
/// global control 3 and sub 4 over them, the local control 3 and the global
/// control 7, then the master's level and its two outputs.
pub fn mix(master: &Master, input: &MixInput) -> Mix {
    let sub0 = sound_mix::master_level(0, input.pause.wrapping_add(input.speech), input.muted);
    let global_control3 = dynamic_control(input.master_vol3, -10_000, 32_767, 8);
    let sub4 = sound_mix::master_level(0, sub0.wrapping_add(global_control3.level), input.muted);
    let local_control3 = dynamic_control(input.wheel1, -1_290, input.shifting4, 8);
    let global_control7 = dynamic_control(input.master_vol14, 839, 32_767, 9);
    let [local12, global3, local17, local18] = input.externals;
    let master_inputs = [
        sub4,
        local12,
        global3,
        local_control3.level,
        local17,
        local18,
        global_control7.level,
    ];
    let sum = master_inputs
        .iter()
        .fold(0i32, |acc, &value| acc.wrapping_add(value));
    let fixed_level = sound_mix::master_level(master.k, sum, input.muted);
    let channels = master.outputs.map(|word| {
        let offset = i32::from(word as u16 as i16);
        let level = fixed_level.wrapping_add(offset);
        let gain = sound_mix::output_gain(fixed_level, offset, 0);
        let pan = 0u16;
        Channel {
            slot: ((word >> 24) & 15) as usize,
            level,
            pan,
            gain,
            packed: (gain as u32) | (u32::from(pan) << 16),
        }
    });
    Mix {
        sub0,
        global_control3,
        sub4,
        local_control3,
        global_control7,
        master_inputs,
        fixed_level,
        channels,
    }
}

/// What the mix's fades watch: the tunnel controller's outputs 0 to 2 and
/// the NIS stream's output 5 (0 or 1 each).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Watched {
    pub tunnel: [i32; 3],
    pub nis_stream: i32,
}

impl Watched {
    /// In the master's order: local 12 (tunnel 2), global 3 (the stream),
    /// local 17 (tunnel 1), local 18 (tunnel 0).
    fn in_order(self) -> [i32; 4] {
        [
            self.tunnel[2],
            self.nis_stream,
            self.tunnel[1],
            self.tunnel[0],
        ]
    }
}

/// What the controller reads of a frame.
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    /// What the weather's controller asked since the last frame, in order.
    pub asked: &'a [Sound],
    /// The event is meant to exist (`weather::Lifecycle::event`).
    pub event: bool,
    /// The stop word (`Lifecycle::fields[5]`): 1 once a stop is deferred.
    pub stop_word: i64,
    /// The camera's view (`0x502500`): 0 far, 1 close, 2 bumper, 4 hood, 5
    /// super far.
    pub view: i32,
    pub watched: Watched,
    pub dt: f32,
}

/// An event held: its handle and the seconds since it started.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    handle: u32,
    age: f32,
}

impl Held {
    fn running(&self, alive: &dyn Fn(u32) -> bool) -> bool {
        self.age < START_GRACE_S || alive(self.handle)
    }
}

/// The rain's sound controller between frames.
#[derive(Clone, Debug, Default)]
pub struct WeatherSound {
    held: Option<Held>,
    next: u32,
    fades: [Fade; 4],
    sent: Option<[i32; 6]>,
    /// Thunders asked for, and the variants not yet taken.
    pub thunder: u32,
    thunder_asked: Vec<u8>,
    /// The two channels' gains of the last frame.
    pub gains: [i32; 2],
    /// With the mix maps wired (`mix_wiring`, research note N1), the rain
    /// object's channels 0 and 1 this frame: the whole master 12, every
    /// input the map gives it, where [`mix`] keeps only the four fades.
    pub mix: Option<[i32; 2]>,
}

impl WeatherSound {
    fn handle(&mut self) -> u32 {
        self.next = self.next.wrapping_add(1) & 0x0000_FFFF;
        HANDLE_BASE | self.next
    }

    /// The event the controller holds, for the run log.
    pub fn held(&self) -> Option<u32> {
        self.held.map(|held| held.handle)
    }

    /// The thunders asked since the last call, by variant (1 or 2).
    pub fn take_thunder(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.thunder_asked)
    }

    /// The sound thread has gone (or is going): nothing is held.
    pub fn forget(&mut self) {
        self.held = None;
        self.sent = None;
    }

    fn release(&mut self, out: &mut Vec<Command>) {
        if let Some(old) = self.held.take() {
            out.push(Command::Kill { handle: old.handle });
        }
        self.sent = None;
    }

    fn start(&mut self, out: &mut Vec<Command>) {
        let handle = self.handle();
        // `0x461750`: the event is made with its six fields zero; the
        // tick's push follows.
        out.push(Command::Start {
            handle,
            slot: slot::WEATHER,
            event: event::WEATHER,
            payload: Payload::new(&[0; 6]),
        });
        self.held = Some(Held { handle, age: 0.0 });
        self.sent = None;
    }

    /// One frame: the weather controller's requests in order, the mix's fades
    /// a step on, and the event's fields pushed when they changed. `alive`
    /// says whether an event's instance still runs.
    pub fn update(&mut self, frame: &Frame, alive: &dyn Fn(u32) -> bool, out: &mut Vec<Command>) {
        for sound in frame.asked {
            match sound {
                Sound::CreateWeather => {
                    // An existing event is let go first (`0x461750`).
                    self.release(out);
                    self.start(out);
                }
                // The stop flows through the stop word of the fields.
                Sound::PushStop => {}
                Sound::Thunder(variant) => {
                    self.thunder += 1;
                    self.thunder_asked.push(*variant);
                }
                Sound::Release => self.release(out),
            }
        }
        for ((fade, record), watched) in self
            .fades
            .iter_mut()
            .zip(&FADE_RECORDS)
            .zip(frame.watched.in_order())
        {
            mix_map::fade_step(fade, record, watched, FADE_SCALE, frame.dt);
        }
        if !frame.event {
            return;
        }
        if let Some(held) = self.held.as_mut() {
            held.age += frame.dt;
        }
        // An event meant to exist, not stopping, with no instance running
        // (the sound thread was restarted): made again.
        if frame.stop_word == 0 && !self.held.is_some_and(|held| held.running(alive)) {
            self.release(out);
            self.start(out);
        }
        if self.held.is_none() {
            return;
        }
        self.gains = match self.mix {
            Some(gains) => gains,
            None => mix(
                &MASTER,
                &MixInput {
                    externals: self.fades.map(|fade| fade.output),
                    ..MixInput::default()
                },
            )
            .channels
            .map(|channel| channel.gain),
        };
        // `0x4618C0`: the channel, the gain, the pitch and the stop word.
        let Some(fields) = weather::fields(true, frame.view, self.gains, frame.stop_word, true)
        else {
            return;
        };
        let payload = fields.map(|word| word as i32);
        if self.sent != Some(payload) {
            if let Some(held) = self.held {
                out.push(Command::Update {
                    handle: held.handle,
                    payload: Payload::new(&payload),
                });
                self.sent = Some(payload);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mix_map::MixMap;
    use crate::sound_bank::{Bank, Mixer, TICK_FRAMES};
    use crate::weather::{Context, Lifecycle};

    const SOUND: &str = "../nfsu2/SOUND";

    fn map(name: &str) -> Option<MixMap> {
        let bytes = std::fs::read(format!("{SOUND}/MIXMAPS/{name}")).ok()?;
        Some(MixMap::parse(&bytes).expect(name))
    }

    /// The mix's records are the files': master 12's bound and outputs, its
    /// seven inputs by their words, the controls' codes and configs, the
    /// four fades; the drag and Underground League maps differ in `k` only.
    #[test]
    fn the_masters_records_are_the_maps() {
        let Some(output) = map("MAPOUTPUT.mxb") else {
            return;
        };
        let player = &output.families[1];
        let master = &player.masters[12];
        assert_eq!(master.k, K_OUTPUT);
        assert_eq!(master.mappings, OUTPUTS.to_vec());
        assert_eq!(
            master.inputs,
            vec![
                0x3001_0004,
                0xB201_300C,
                0xB200_3003,
                0x0801_6003,
                0xB201_3011,
                0xB201_3012,
                0x0900_6007
            ]
        );
        // Local control 3: Wheel1, config -1,290, shape 8, scaled by
        // Shifting4; global 3: MasterVol3, -10,000, shape 8; global 7:
        // MasterVol14, +839, shape 9.
        assert_eq!(player.controls[3], [0x6801_0001, 0xFAF6, 0x6001_0034]);
        assert_eq!(output.families[0].controls[3], [0x6800_0003, 0xD8F0, 0]);
        assert_eq!(output.families[0].controls[7], [0x6900_000E, 0x0347, 0]);
        // Sub 4 sums the local sub 0 and the global control 3; sub 0 the
        // global pause and speech fades (kind, family and record of each
        // connection word).
        let decode = |word: u32| (word >> 28, (word >> 16) & 15, word & 0xFFF);
        assert_eq!(player.subs[4].k, 0);
        assert_eq!(
            player.subs[4]
                .inputs
                .iter()
                .map(|&w| decode(w))
                .collect::<Vec<_>>(),
            vec![(3, 1, 0), (0, 0, 3)]
        );
        assert_eq!(player.subs[0].k, 0);
        assert_eq!(
            player.subs[0]
                .inputs
                .iter()
                .map(|&w| decode(w))
                .collect::<Vec<_>>(),
            vec![(0xB, 0, 0), (0xB, 0, 2)]
        );
        assert_eq!(player.externals[12], FADE_RECORDS[0]);
        assert_eq!(output.families[0].externals[3], FADE_RECORDS[1]);
        assert_eq!(player.externals[17], FADE_RECORDS[2]);
        assert_eq!(player.externals[18], FADE_RECORDS[3]);
        for (name, k) in [
            ("MAPOUTPUTDFT.mxb", K_OUTPUT),
            ("MAPOUTPUTDRG.mxb", K_RACE),
            ("MAPOUTPUTURL.mxb", K_RACE),
        ] {
            let Some(other) = map(name) else { continue };
            let master = &other.families[1].masters[12];
            assert_eq!(master.k, k, "{name}");
            assert_eq!(master.mappings, OUTPUTS.to_vec(), "{name}");
            assert_eq!(other.families[1].externals[12], FADE_RECORDS[0], "{name}");
            assert_eq!(other.families[0].externals[3], FADE_RECORDS[1], "{name}");
        }
    }

    /// The defaults: both channels at the packet's gains, the bumper and the
    /// hood on the second.
    #[test]
    fn the_defaults_give_the_packets_gains() {
        let mixed = mix(&MASTER, &MixInput::default());
        assert_eq!(mixed.fixed_level, -965);
        assert_eq!(
            [mixed.channels[0].gain, mixed.channels[1].gain],
            [4_812, 5_719]
        );
        // The drag and Underground League maps are 300 millibels down.
        let race = mix(
            &Master {
                k: K_RACE,
                ..MASTER
            },
            &MixInput::default(),
        );
        assert_eq!(
            [race.channels[0].gain, race.channels[1].gain],
            [3_406, 4_049]
        );
        // The tunnel's fades, held, take the level down: all three at their
        // targets leave nothing.
        let held = mix(
            &MASTER,
            &MixInput {
                externals: [-10_000, -900, -1_500, -10_000],
                ..MixInput::default()
            },
        );
        assert_eq!(held.channels[0].gain, 0);
    }

    fn bank() -> Option<Bank> {
        let bytes = std::fs::read(format!("{SOUND}/IG_GLOBAL/FX_Rain_MB.abk")).ok()?;
        Some(Bank::parse("FX_Rain_MB.abk", bytes).expect("FX_Rain_MB.abk"))
    }

    /// The bank's `FX_Weather` is event 0x3543, six fields, four voices.
    #[test]
    fn the_bank_exports_the_event() {
        let Some(bank) = bank() else { return };
        let entry = bank.entry(event::WEATHER).expect("0x3543");
        assert_eq!(bank.entry_named("FX_Weather"), Some(entry));
        assert_eq!(bank.entries[entry].inputs, 6);
        assert_eq!(bank.entries[entry].voices, 4);
        assert!(bank.skipped.is_empty(), "{:?}", bank.skipped);
    }

    fn render(mixer: &mut Mixer, ticks: usize) -> (u32, bool) {
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        let mut peak = 0u32;
        for _ in 0..ticks {
            mixer.render(&mut out, 1.0);
            peak = peak.max(
                out.iter()
                    .map(|sample| u32::from(sample.unsigned_abs()))
                    .max()
                    .unwrap_or(0),
            );
        }
        (peak, mixer.alive(HANDLE_BASE | 1))
    }

    /// A mixer with the rain's bank, the event started on `gain`'s channel
    /// and its fields pushed.
    fn started(gain: i32, stop_word: i32) -> Option<(Mixer, u32)> {
        let mut mixer = Mixer::default();
        mixer.apply(Command::Bank {
            slot: slot::WEATHER,
            bank: Some(std::sync::Arc::new(bank()?)),
        });
        let handle = HANDLE_BASE | 1;
        mixer.apply(Command::Start {
            handle,
            slot: slot::WEATHER,
            event: event::WEATHER,
            payload: Payload::new(&[0; 6]),
        });
        mixer.apply(Command::Update {
            handle,
            payload: Payload::new(&[1, 0, gain, 7_000, 0, stop_word]),
        });
        Some((mixer, handle))
    }

    /// The event through its bank with the packet's fields: four voices
    /// that rise over some seconds to a steady loop, which runs on; the stop
    /// word winds it down and the module ends within the controller's ten
    /// seconds; the gain field scales it.
    #[test]
    fn the_loop_sounds_and_the_stop_word_ends_it() {
        let Some((mut mixer, handle)) = started(5_719, 0) else {
            return;
        };
        // The module's own rise: quiet in the first second, loud by 12 s.
        let (first, alive) = render(&mut mixer, 50);
        assert!(alive && mixer.voices() == 4);
        let (steady, _) = render(&mut mixer, 550);
        assert!(first < 1_000 && steady > 3_000, "{first} then {steady}");
        // A minute on, still running.
        let (peak, alive) = render(&mut mixer, 2_750);
        assert!(alive && peak > 3_000, "a minute on: {peak}");
        // The stop word: the tail falls, and the instance ends by itself
        // inside 10 s.
        mixer.apply(Command::Update {
            handle,
            payload: Payload::new(&[1, 0, 5_719, 7_000, 0, 1]),
        });
        let (before, _) = render(&mut mixer, 50);
        let (after, _) = render(&mut mixer, 300);
        assert!(after < before, "{before} then {after}");
        let (_, alive) = render(&mut mixer, 150);
        assert!(!alive, "the module ends inside the countdown");
        assert_eq!(mixer.voices(), 0);
    }

    /// The gain field is the loop's level: the second channel's is louder
    /// than the first's and a muted master is silent.
    #[test]
    fn the_gain_scales_the_loop() {
        let mut peaks = Vec::new();
        for gain in [0, 414, 4_812, 5_719] {
            let Some((mut mixer, _)) = started(gain, 0) else {
                return;
            };
            peaks.push(render(&mut mixer, 400).0);
        }
        assert_eq!(peaks[0], 0);
        assert!(
            peaks[1] > 0 && peaks[1] < peaks[2] && peaks[2] < peaks[3],
            "{peaks:?}"
        );
    }

    /// The controller as the weather's lifecycle drives it, a tick at a time:
    /// the event is made and given its fields when the rain starts, the
    /// stop word set when it stops, the event cut ten seconds on.
    #[test]
    fn the_controller_follows_the_lifecycle() {
        let mut life = Lifecycle::default();
        let mut seed = 0x1234_5678;
        let mut sound = WeatherSound::default();
        let mut commands = Vec::new();
        let dry = |_: u32| true;
        let mut run = |life: &mut Lifecycle,
                       sound: &mut WeatherSound,
                       intensity: f32,
                       view: i32,
                       commands: &mut Vec<Command>| {
            let asked = life.step(intensity, 0.02, &Context::default(), &mut seed);
            sound.update(
                &Frame {
                    asked: &asked,
                    event: life.event,
                    stop_word: life.fields[5],
                    view,
                    watched: Watched::default(),
                    dt: 0.02,
                },
                &dry,
                commands,
            );
        };
        // Dry: nothing.
        run(&mut life, &mut sound, 0.0, 0, &mut commands);
        assert!(commands.is_empty());
        // The rain starts: the event with zero fields, then the fields.
        run(&mut life, &mut sound, 0.2, 0, &mut commands);
        assert_eq!(commands.len(), 2);
        let handle = match &commands[0] {
            Command::Start {
                handle,
                slot: s,
                event: e,
                payload,
            } => {
                assert_eq!((*s, *e), (slot::WEATHER, event::WEATHER));
                assert_eq!(payload.as_slice(), &[0; 6]);
                *handle
            }
            _ => panic!("a start first"),
        };
        match &commands[1] {
            Command::Update { handle: h, payload } => {
                assert_eq!(*h, handle);
                assert_eq!(payload.as_slice(), &[0, 0, 4_812, 7_000, 0, 0]);
            }
            _ => panic!("the fields next"),
        }
        assert_eq!(sound.held(), Some(handle));
        // Steady rain: no traffic.
        commands.clear();
        for _ in 0..10 {
            run(&mut life, &mut sound, 0.2, 0, &mut commands);
        }
        assert!(commands.is_empty());
        // The bumper view takes the second channel.
        run(&mut life, &mut sound, 0.2, 2, &mut commands);
        assert_eq!(commands.len(), 1);
        match &commands[0] {
            Command::Update { payload, .. } => {
                assert_eq!(payload.as_slice(), &[1, 0, 5_719, 7_000, 0, 0]);
            }
            _ => panic!("an update"),
        }
        // The rain stops: the stop word reaches the event.
        commands.clear();
        run(&mut life, &mut sound, 0.0, 2, &mut commands);
        assert_eq!(commands.len(), 1);
        match &commands[0] {
            Command::Update { payload, .. } => {
                assert_eq!(payload.as_slice(), &[1, 0, 5_719, 7_000, 0, 1]);
            }
            _ => panic!("the stop word"),
        }
        // Ten seconds on (the countdown is strict): the event is cut.
        commands.clear();
        let mut ticks = 0;
        while commands.is_empty() {
            run(&mut life, &mut sound, 0.0, 2, &mut commands);
            ticks += 1;
            assert!(ticks < 700, "no release");
        }
        assert!((497..=503).contains(&ticks), "{ticks} ticks");
        assert!(matches!(commands[0], Command::Kill { handle: h } if h == handle));
        assert_eq!(sound.held(), None);
        // Dry again: silence; the next rain makes a new event.
        commands.clear();
        run(&mut life, &mut sound, 0.0, 0, &mut commands);
        assert!(commands.is_empty());
        run(&mut life, &mut sound, 0.5, 0, &mut commands);
        assert!(matches!(commands[0], Command::Start { handle: h, .. } if h != handle));
    }

    /// Under a roof the rain goes quiet: a type 5 zone (the tunnel's output
    /// 0) takes the loop to nothing over 17 ticks and gives it back over 20,
    /// a type 6 or 7 one (output 1) takes 15 dB off over 29.
    #[test]
    fn a_roof_ducks_the_rain() {
        let mut sound = WeatherSound::default();
        let mut commands = Vec::new();
        let alive = |_: u32| true;
        let frame = |asked: &'static [Sound], tunnel: [i32; 3]| Frame {
            asked,
            event: true,
            stop_word: 0,
            view: 0,
            watched: Watched {
                tunnel,
                nis_stream: 0,
            },
            dt: 1.0 / 60.0,
        };
        sound.update(
            &frame(&[Sound::CreateWeather], [0; 3]),
            &alive,
            &mut commands,
        );
        assert_eq!(sound.gains, [4_812, 5_719]);
        // Output 0 held: the gain falls to nothing and stays.
        let mut last = sound.gains[0];
        for _ in 0..45 {
            sound.update(&frame(&[], [1, 0, 0]), &alive, &mut commands);
            assert!(sound.gains[0] <= last);
            last = sound.gains[0];
        }
        assert_eq!(sound.gains, [0, 0]);
        // Let go: it comes back to the whole gain, and the fade ends.
        for _ in 0..60 {
            sound.update(&frame(&[], [0; 3]), &alive, &mut commands);
        }
        assert_eq!(sound.gains, [4_812, 5_719]);
        // Output 1 held: lower, not silent.
        for _ in 0..90 {
            sound.update(&frame(&[], [0, 1, 0]), &alive, &mut commands);
        }
        assert!(
            sound.gains[0] > 0 && sound.gains[0] < 2_000,
            "{:?}",
            sound.gains
        );
        // The updates went to the event as the gain moved.
        assert!(commands
            .iter()
            .any(|c| matches!(c, Command::Update { payload, .. } if payload.as_slice()[2] == 0)));
    }

    /// An event the sound thread has lost is made again while the rain is
    /// on, and not while it is being stopped.
    #[test]
    fn a_lost_event_is_made_again() {
        let mut sound = WeatherSound::default();
        let mut commands = Vec::new();
        let lost = |_: u32| false;
        let frame = |asked: &'static [Sound], stop_word: i64| Frame {
            asked,
            event: true,
            stop_word,
            view: 0,
            watched: Watched::default(),
            dt: 0.02,
        };
        sound.update(&frame(&[Sound::CreateWeather], 0), &lost, &mut commands);
        assert_eq!(commands.len(), 2);
        let first = sound.held().unwrap();
        commands.clear();
        // Within its grace the instance is taken as running; past it, lost.
        let mut frames = 0;
        while commands.is_empty() {
            sound.update(&frame(&[], 0), &lost, &mut commands);
            frames += 1;
            assert!(frames < 20, "never made again");
        }
        assert!((4..=6).contains(&frames), "{frames} frames");
        assert!(matches!(commands.first(), Some(Command::Kill { handle }) if *handle == first));
        assert!(matches!(commands.get(1), Some(Command::Start { handle, .. }) if *handle != first));
        // Stopping: the event may end by itself.
        commands.clear();
        sound.update(&frame(&[], 1), &lost, &mut commands);
        assert!(commands.iter().all(|c| matches!(c, Command::Update { .. })));
        // Thunder is counted and handed over once.
        sound.update(&frame(&[Sound::Thunder(2)], 1), &lost, &mut commands);
        sound.update(&frame(&[Sound::Thunder(1)], 1), &lost, &mut commands);
        assert_eq!(sound.thunder, 2);
        assert_eq!(sound.take_thunder(), vec![2, 1]);
        assert!(sound.take_thunder().is_empty());
    }
}
