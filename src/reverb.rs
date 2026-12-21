//! The reverb's controller: which preset plays where, the fade between
//! two and the sends it gives the engine (item 38; research note N24,
//! `tools/research-next/NEXT.md` and `n24_handover_spec.json`, components
//! `n24_fade_spec.json`, `n24_send_spec.json` and `n24_source_spec.json`).
//! The programs themselves and their bus are [`crate::reverb_fx`]'s.
//!
//! **The object** (`SFXObj_Reverb`, `0x47F3B0`, `0x4762C0`): bound to the
//! Tunnel controller (`0x4763A0`, type `0x70`) and its receiver
//! (`0x4763E0`), which preloads the twelve presets (`0x7ED608`); the twelfth
//! file's callback makes it ready (`0x4632B0`). Its first update builds the
//! program owner and installs Hills in the game, a garage or the car show in
//! the front end, and asks for Hills (`0x4632C0`); later ones swap the
//! program at the fade's pulse, in the game only (`0x4633F0`).
//!
//! **Where** (`0x483250`, the Tunnel controller's update): the car's own
//! position is asked of the route file's zones of kinds 5, 6, 7 and 20, in
//! that order (`0x5D9C70`, a zone with a height only while the car is under
//! it). Entering one asks for Simple_Tunnel (kind 5), Simple_Tunnel_Sml (6,
//! 7) or Garage (20); a change of kind inside keeps the preset; leaving
//! asks for the region's again. Then the region (`0x47C6D0`): the `Reverb`
//! grid of `L4RA.BUN` at the car's x and y names a preset (field 0) and an
//! attenuation (field 2); a new region outside a zone asks for its preset,
//! the same one sets the attenuation. Then the fade.
//!
//! **The fade** (`0x45DB90`, `0x4714A0`, `0x4713F0`): a request fades the
//! sends out over the old preset's time (`0x7F3778`'s fifth word), waits one
//! update more, pulses the program's swap and fades the new preset's levels
//! in over its sixth word. Settled, each level moves at most a quarter an
//! update. The four levels are exported as integers (`0x82B078`,
//! `0x82A998`, `0x82B070`, `0x82B880`), the first and third one higher
//! every other update.
//!
//! **The sends** (`0x473E60`, `0x474030`): the engine's streams send
//! `(0x82B078 * level) >> 23`, 0 to 127, to FX bus 0 (`0x723BC1`), a wet
//! gain of that over 127 times the stream's amplitude; their dry byte is
//! `0x82A998 >> 8` (`0x723C41`). The AEMS module takes the other pair on its
//! inputs 13 and 14 (`0x474310`).
//!
//! Ours: the port is always in the game (mode 3), one listener and its
//! primary receiver; the object's files load before its first update, so
//! the Hills baseline is asked for before the first region; the zones are
//! the route file the port loads; `+0xAC`, which the constructor leaves
//! unset, starts 0.

use crate::shops::Zone;

/// The presets, in `0x7ED608`'s order, by their files' names in
/// `SOUND/FXEDIT`.
pub const NAMES: [&str; 12] = [
    "Car_Show_Sml",
    "Car_Show_Bass",
    "Car_Show_Bass2",
    "Garage",
    "Garage_Sml",
    "Simple_Tunnel",
    "Simple_Tunnel_Sml",
    "Hills_Close",
    "Hills",
    "City_Open",
    "City_Dense",
    "Alley",
];
pub const CAR_SHOW_SML: i32 = 0;
pub const GARAGE: i32 = 3;
pub const SIMPLE_TUNNEL: i32 = 5;
pub const SIMPLE_TUNNEL_SML: i32 = 6;
pub const HILLS: i32 = 8;
pub const CITY_OPEN: i32 = 9;

/// `0x7F3778`: each preset's levels in millibels (two pairs, each the send
/// then the direct) and its fade-out and fade-in times, ms.
pub const CONTROLS: [[i32; 6]; 12] = [
    [-1800, 0, -1800, 0, 140, 60],
    [-1800, 0, -1800, 0, 140, 60],
    [-1800, 0, -1800, 0, 140, 60],
    [-500, 0, -500, 0, 140, 60],
    [-500, 0, -500, 0, 140, 60],
    [0, 0, 0, 0, 140, 60],
    [-300, 0, -300, 0, 120, 60],
    [-1800, 0, -1800, 0, 140, 60],
    [-1600, 0, -1600, 0, 140, 60],
    [-1600, 0, -1600, 0, 140, 60],
    [-1200, 0, -1200, 0, 140, 120],
    [-900, 0, -900, 0, 140, 80],
];

/// `0x7ED5D8`: a region's preset, the identity.
pub const MAPPING: [i32; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

/// The zone kinds the controller asks after, in its order (`0x483250`'s
/// flags `0x20`, `0x40`, `0x80`, `0x100000`).
pub const KINDS: [u32; 4] = [5, 6, 7, 20];

/// `0x78435C`: a millisecond, seconds.
const MILLISECOND: f64 = f32::from_bits(0x3A83_126F) as f64;
/// `0x78A6C8`: about 1/32767.
const GAIN_SCALE: f64 = f32::from_bits(0x3800_0100) as f64;
/// `0x784D28`: a settled level's most a step.
const SLEW: f64 = 0.25;
/// `0x789CF4`.
const FULL: f64 = 32_767.0;
/// The duration a nonpositive time becomes, `0x3C23D70A`.
const SHORTEST: f32 = 0.01;
/// `0x45D950`'s duration bits.
const CONSTRUCTED_DURATION: u32 = 0x3A83_126F;
/// `0x78A94C`: about 1/127, the sends' scale.
pub const SEND_SCALE: f64 = f32::from_bits(0x3C01_0204) as f64;

/// `0x467FF0` in the reverb's domain, -10,000 to 0 millibels: 0 is full,
/// else the table's step within a halving shifted by the halvings, none
/// under 50. The table is `sound_mix`'s (`0x7EE7EC` read downward).
pub fn attenuation(value: i32) -> i32 {
    if value == 0 {
        return 32_767;
    }
    if value > 0 {
        // Never asked: the levels it is handed are clamped to 0 or are 0.
        return 32_767;
    }
    let product = i64::from(0xE4C8_B7B5u32 as i32) * i64::from(value);
    let high = (product >> 32) as i32;
    let mut shift = high >> 6;
    if shift < 0 {
        shift += 1;
    }
    let remainder = value % 602;
    let word = crate::sound_mix::GAIN[(-remainder) as usize];
    let gain = word >> (shift & 31);
    if gain >= 50 {
        gain
    } else {
        0
    }
}

/// A level as the fade holds it: the gain over about 32,767.
fn normalized(millibels: i32) -> f32 {
    (f64::from(attenuation(millibels)) * GAIN_SCALE) as f32
}

/// `0x4714A0`'s targets for `preset` with `extra` millibels on the sends:
/// the sends clamped to -10,000..0, the directs as authored.
pub fn targets(preset: i32, extra: f32) -> [f32; 4] {
    let row = CONTROLS[preset.clamp(0, 11) as usize];
    let extra = extra.trunc() as i32;
    [
        normalized(row[0].wrapping_add(extra).clamp(-10_000, 0)),
        normalized(row[1]),
        normalized(row[2].wrapping_add(extra).clamp(-10_000, 0)),
        normalized(row[3]),
    ]
}

/// `0x459990`'s duration: milliseconds to seconds, stored; a nonpositive
/// one 0.01.
pub fn duration(ms: i32) -> f32 {
    let seconds = (f64::from(ms) * MILLISECOND) as f32;
    if seconds <= 0.0 {
        SHORTEST
    } else {
        seconds
    }
}

/// A region's preset (`0x7ED5D8`, 12 and over City_Open).
pub fn mapped(region: i32) -> i32 {
    usize::try_from(region)
        .ok()
        .and_then(|r| MAPPING.get(r).copied())
        .filter(|&m| (0..12).contains(&m))
        .unwrap_or(CITY_OPEN)
}

// ---------------------------------------------------------------- the fade

/// The fade's state: the Tunnel controller's `+0xAC`..`+0xD7` and the
/// globals it writes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fade {
    /// `0x82B060`, `0x82AF2C`.
    pub preset: i32,
    pub target: i32,
    /// `0x82A99C`: the attenuation, millibels, stored.
    pub extra: f32,
    /// Targets and priors, each (send A, direct A, send B, direct B).
    pub current: [f32; 4],
    pub previous: [f32; 4],
    /// `0x82B078`, `0x82A998`, `0x82B070`, `0x82B880`.
    pub exports: [i32; 4],
    /// `0x82AF28`.
    pub toggle: bool,
    /// The clock (`+0xB8`..`+0xCC`), linear.
    pub elapsed: f32,
    pub duration: f32,
    pub start: f32,
    pub end: f32,
    pub result: f32,
    /// `+0xD0`, `+0xAC` (not done at the last update's end), `+0xD4` (out
    /// phase), `+0xD5` (in phase), `+0xD6` (the swap's pulse), `+0xD7`.
    pub done: bool,
    pub ac: bool,
    pub pending: bool,
    pub entering: bool,
    pub pulse: bool,
    pub enabled: bool,
}

impl Fade {
    /// `0x45D950`'s ending state, `0x45DAF0`'s enable for the primary
    /// receiver.
    pub fn constructed(enabled: bool) -> Fade {
        Fade {
            preset: 5,
            target: 5,
            extra: 0.0,
            current: [0.0, 1.0, 0.0, 1.0],
            previous: [0.0, 1.0, 0.0, 1.0],
            exports: [0, 127, 0, 0],
            toggle: false,
            elapsed: 0.0,
            duration: f32::from_bits(CONSTRUCTED_DURATION),
            start: 0.0,
            end: 0.0,
            result: 0.0,
            done: false,
            ac: false,
            pending: false,
            entering: false,
            pulse: false,
            enabled,
        }
    }

    /// The research's settled state at `preset` (`n24_fade.py`'s
    /// `RefFade`): its levels reached, the clock done.
    pub fn settled(preset: i32) -> Fade {
        let levels = targets(preset, 0.0);
        Fade {
            preset,
            target: preset,
            extra: 0.0,
            current: levels,
            previous: levels,
            exports: [0; 4],
            toggle: false,
            elapsed: 0.0,
            duration: 0.1,
            start: 0.0,
            end: 1.0,
            result: 1.0,
            done: true,
            ac: false,
            pending: false,
            entering: false,
            pulse: false,
            enabled: true,
        }
    }

    /// `0x459990`'s linear clock restarted over `ms`.
    fn restart(&mut self, ms: i32) {
        self.elapsed = 0.0;
        self.duration = duration(ms);
        self.start = 0.0;
        self.end = 1.0;
        self.result = 0.0;
        self.done = false;
    }

    /// `0x45DB90`: a request for `target` with `extra` millibels; nothing
    /// while disabled. The levels fade out from where they are.
    pub fn request(&mut self, target: i32, extra: i32) {
        let out = CONTROLS[self.preset.clamp(0, 11) as usize][4];
        self.request_over(target, extra, out);
    }

    fn request_over(&mut self, target: i32, extra: i32, out_ms: i32) {
        if !self.enabled {
            return;
        }
        self.target = target;
        self.extra = extra as f32;
        self.pending = true;
        self.restart(out_ms);
        self.current = [0.0, 1.0, 0.0, 1.0];
    }

    /// `0x4713F0`: the region's attenuation onto the sends, only while no
    /// request runs.
    pub fn set_extra(&mut self, extra: i32) {
        if self.pending || self.entering {
            return;
        }
        self.extra = extra as f32;
        let levels = targets(self.preset, extra as f32);
        self.current[0] = levels[0];
        self.current[2] = levels[2];
    }

    /// `0x4714A0`: one update of `dt` seconds.
    pub fn tick(&mut self, dt: f32) {
        self.pulse = false;
        if !self.done {
            self.elapsed = (f64::from(self.elapsed) + f64::from(dt)) as f32;
            // `0x46B100`: done only strictly past the duration.
            if self.elapsed > self.duration {
                self.result = self.end;
                self.done = true;
            } else {
                let (start, end) = (f64::from(self.start), f64::from(self.end));
                self.result = ((end - start) * (f64::from(self.elapsed) / f64::from(self.duration))
                    + start) as f32;
            }
        }
        if self.pending {
            // The swap waits one update past the fade-out (`+0xAC`).
            if self.done && !self.ac {
                self.pulse = true;
                self.entering = true;
                self.pending = false;
                self.preset = self.target;
                self.restart(CONTROLS[self.target.clamp(0, 11) as usize][5]);
                self.previous = self.current;
                self.current = targets(self.target, self.extra);
            }
        } else if self.entering && self.done {
            self.entering = false;
            self.previous = self.current;
        }
        let mut wide = [0.0f64; 4];
        if !self.pending && !self.entering {
            for (i, x) in wide.iter_mut().enumerate() {
                let old = f64::from(self.previous[i]);
                let new = f64::from(self.current[i]);
                *x = (old + SLEW).min((old - SLEW).max(new));
                self.previous[i] = *x as f32;
            }
        } else {
            let t = f64::from(self.result);
            for (i, x) in wide.iter_mut().enumerate() {
                let old = f64::from(self.previous[i]);
                *x = (f64::from(self.current[i]) - old) * t + old;
            }
        }
        for (export, x) in self.exports.iter_mut().zip(wide) {
            *export = (x * FULL) as i32;
        }
        if self.toggle {
            for i in [0, 2] {
                self.exports[i] = self.exports[i].wrapping_add(1).clamp(0, 32_767);
            }
            self.toggle = false;
        } else {
            self.toggle = true;
        }
        self.ac = !self.done;
    }
}

// ---------------------------------------------------------------- the sends

/// `0x473E60`, `0x474030`: a stream's integer volume, FX send and dry byte
/// from the channel's `level`, the controller's `base` volume and the
/// first export pair.
pub fn event_sends(level: i32, base: i32, exports: [i32; 4]) -> (i32, i32, i32) {
    let volume = ((base.wrapping_mul(level) >> 15) >> 8).clamp(0, 127);
    let wet = (exports[0].wrapping_mul(level) >> 23).clamp(0, 127);
    let dry = (exports[1] >> 8).clamp(0, 127);
    (volume, wet, dry)
}

/// `0x474310`: the AEMS module's inputs 4 and 5 (the volume), 13 (the
/// direct) and 14 (the send) from the second export pair.
pub fn module_inputs(level: i32, base: i32, exports: [i32; 4]) -> [i32; 4] {
    let volume = ((base.wrapping_mul(level) >> 15) - 32_767).clamp(-32_767, 0);
    [
        volume,
        volume,
        exports[3].wrapping_sub(32_767).clamp(-32_767, 0),
        (exports[2].wrapping_mul(level) >> 15).clamp(0, 32_767),
    ]
}

/// `0x723BC1` into `0x729E24`: a voice's wet gain on a bus from the
/// integer send and its root's amplitude.
pub fn wet_gain(send: i32, amplitude: f32) -> f32 {
    let scaled = (f64::from(send) * SEND_SCALE) as f32;
    (f64::from(scaled) * f64::from(amplitude)) as f32
}

/// `0x723C41` into `0x724F5D`: a child's direct gain on each channel from
/// its signed byte, its amplitude and the channels' weights.
pub fn dry_gains(byte: i32, amplitude: f32, weights: &[f32]) -> Vec<f32> {
    let signed = i32::from(byte as u8 as i8);
    let gain = ((f64::from(signed) * f64::from(amplitude)) * SEND_SCALE) as f32;
    weights
        .iter()
        .map(|w| (f64::from(gain) * f64::from(*w)) as f32)
        .collect()
}

// ---------------------------------------------------------------- where

/// `0x5D9C70` asked in [`KINDS`]' order at the car: the zone it is in and
/// its kind, or none and 20 (`0x4833F5`). A zone with a height counts only
/// while the car is at or under it.
pub fn query(zones: &[Zone], at: [f32; 3]) -> (Option<usize>, u32) {
    for kind in KINDS {
        for (index, zone) in zones.iter().enumerate() {
            if zone.kind != kind || !zone.contains([at[0], at[1]]) {
                continue;
            }
            if zone.height != 0.0 && zone.height < at[2] {
                continue;
            }
            return (Some(index), kind);
        }
    }
    (None, 20)
}

/// The preset a zone of `kind` asks for on entering (`0x483250`).
pub fn zone_preset(kind: u32) -> i32 {
    match kind {
        5 => SIMPLE_TUNNEL,
        6 | 7 => SIMPLE_TUNNEL_SML,
        _ => GARAGE,
    }
}

/// `0x4832A5`, two listeners only: a receiver keeps the reverb while its
/// camera's priority byte is at or under the other's.
pub fn listener_enabled(own: i8, other: i8) -> bool {
    own <= other
}

/// A call the controller made, as the research records it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Call {
    /// `0x45DB90`, with the enable it saw.
    Request {
        preset: i32,
        extra: i32,
        enabled: bool,
    },
    /// `0x4713F0`.
    Extra(i32),
    /// `0x4714A0`.
    FadeTick,
}

/// The Tunnel controller's reverb state.
#[derive(Clone, Debug, PartialEq)]
pub struct Tunnel {
    /// `+0xB0`, `+0xB4`: the region before and now.
    pub previous_region: i32,
    pub region: i32,
    /// `+0x70`, `+0x71`, `+0x78`.
    pub inside: bool,
    pub previous_inside: bool,
    pub kind: u32,
    /// The zone it is in (the port's, for the log).
    pub zone: Option<usize>,
    pub fade: Fade,
    /// The calls of the last update.
    pub calls: Vec<Call>,
}

impl Tunnel {
    /// `0x45D950` and `0x45DAF0`.
    pub fn constructed(primary: bool) -> Tunnel {
        Tunnel {
            previous_region: 0,
            region: -1,
            inside: false,
            previous_inside: false,
            kind: 20,
            zone: None,
            fade: Fade::constructed(primary),
            calls: Vec::new(),
        }
    }

    /// `0x45DB90`.
    pub fn request(&mut self, preset: i32, extra: i32) {
        self.calls.push(Call::Request {
            preset,
            extra,
            enabled: self.fade.enabled,
        });
        self.fade.request(preset, extra);
    }

    fn set_extra(&mut self, extra: i32) {
        self.calls.push(Call::Extra(extra));
        self.fade.set_extra(extra);
    }

    /// `0x47C6D0`: the region at the car, `fields` the `Reverb` grid's row
    /// there (none without the resource or the car).
    pub fn region_update(&mut self, fields: Option<[i32; 3]>, mode: i32) {
        self.previous_region = self.region;
        if !self.fade.enabled {
            return;
        }
        let mut extra = 0;
        if let Some(fields) = fields {
            self.region = fields[0];
            extra = fields[2];
        }
        if !(0..12).contains(&self.region) {
            self.region = if mode == 1 { CAR_SHOW_SML } else { CITY_OPEN };
        }
        let preset = mapped(self.region);
        if self.region != self.previous_region && !self.inside {
            self.request(preset, extra);
        } else {
            self.set_extra(extra);
        }
    }

    /// `0x483250` after the drive-bys: the zones at the car, the region,
    /// then the fade.
    pub fn update(
        &mut self,
        zones: &[Zone],
        at: [f32; 3],
        fields: Option<[i32; 3]>,
        mode: i32,
        dt: f32,
    ) {
        self.calls.clear();
        let (zone, kind) = query(zones, at);
        self.kind = kind;
        self.zone = zone;
        if zone.is_some() {
            if !self.inside {
                self.inside = true;
                self.request(zone_preset(kind), 0);
            }
        } else if self.inside {
            self.inside = false;
            if self.fade.enabled {
                self.request(mapped(self.region), 0);
            }
        }
        self.region_update(fields, mode);
        self.calls.push(Call::FadeTick);
        self.fade.tick(dt);
        self.previous_inside = self.inside;
    }
}

// ---------------------------------------------------------------- the object

/// What the object asks of the program owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// `0x721A63`: the old owner released.
    ReleaseObject,
    /// `0x721990(0, 0)`: an owner on FX bus 0.
    CreateObject,
    /// `0x721A3C`: a preset's program installed.
    Install(i32),
    /// `0x45DB90` on the Tunnel controller.
    Request(i32, i32),
    /// The object's virtual `+0x1C`: the baseline.
    BaselineVirtual,
    /// `0x721515`: the registered callbacks pumped.
    Flush,
    /// `0x7219EC`: the old program removed.
    Remove,
}

/// `0x4632C0`'s outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Baseline {
    pub steps: Vec<Step>,
    pub created: bool,
    pub dirty: bool,
}

/// `0x4632C0`: the first program. The primary receiver, ready, builds an
/// owner and installs Hills in the game (asking for it too), else Garage or
/// the car show's in the front end (mode 1); another receiver only asks for
/// Hills in the game.
pub fn baseline(
    receiver: i32,
    ready: bool,
    mode: i32,
    show: bool,
    shop: bool,
    owner: bool,
) -> Baseline {
    if receiver != 0 {
        return Baseline {
            steps: if mode != 1 {
                vec![Step::Request(HILLS, 0)]
            } else {
                Vec::new()
            },
            created: false,
            dirty: true,
        };
    }
    if !ready {
        return Baseline {
            steps: Vec::new(),
            created: false,
            dirty: true,
        };
    }
    let preset = if mode != 1 {
        HILLS
    } else if show || shop {
        CAR_SHOW_SML
    } else {
        GARAGE
    };
    let mut steps = Vec::new();
    if owner {
        steps.push(Step::ReleaseObject);
    }
    steps.push(Step::CreateObject);
    steps.push(Step::Install(preset));
    if mode != 1 {
        steps.push(Step::Request(HILLS, 0));
    }
    Baseline {
        steps,
        created: true,
        dirty: false,
    }
}

/// `0x4633F0`: ready first; a dirty object runs its baseline; otherwise
/// the fade's pulse swaps the program, in the game (not modes 1 or 6) with
/// an owner. The steps, and dirty after.
pub fn switch(
    ready: bool,
    dirty: bool,
    enabled: bool,
    mode: i32,
    pulse: bool,
    owner: bool,
    preset: i32,
) -> (Vec<Step>, bool) {
    if !ready {
        return (Vec::new(), dirty);
    }
    if dirty {
        return (vec![Step::BaselineVirtual], false);
    }
    if enabled && mode != 1 && mode != 6 && pulse && owner {
        (
            vec![Step::Flush, Step::Remove, Step::Install(preset)],
            false,
        )
    } else {
        (Vec::new(), false)
    }
}

/// `0x483B40`: an update is accepted past 15 ms (`mix_wiring`'s).
pub const TICK_MS: f32 = 15.0;
/// The port's mode: always the game.
pub const IN_GAME: i32 = 3;

/// The reverb as the port runs it: the controller, the object and the
/// update clock.
#[derive(Clone, Debug)]
pub struct Reverb {
    pub tunnel: Tunnel,
    /// `0x82BC54`, `0x7ED638`, `0x82B08C` not null.
    pub ready: bool,
    pub dirty: bool,
    pub owner: bool,
    pub mode: i32,
    elapsed_ms: f32,
    /// The preset installed, as the bus has it.
    pub installed: Option<i32>,
    pub ticks: u64,
}

impl Reverb {
    /// The object built and bound to the primary receiver; `ready` when
    /// the twelfth preset loaded. Its first update runs at once.
    pub fn new(ready: bool) -> (Reverb, Vec<Step>) {
        let mut reverb = Reverb {
            tunnel: Tunnel::constructed(true),
            ready,
            dirty: true,
            owner: false,
            mode: IN_GAME,
            elapsed_ms: 0.0,
            installed: None,
            ticks: 0,
        };
        let steps = reverb.update_object();
        (reverb, steps)
    }

    /// `0x4633F0`, the baseline run where it asks; the owner's steps for
    /// the bus, the requests made.
    pub fn update_object(&mut self) -> Vec<Step> {
        let (steps, dirty) = switch(
            self.ready,
            self.dirty,
            self.tunnel.fade.enabled,
            self.mode,
            self.tunnel.fade.pulse,
            self.owner,
            self.tunnel.fade.preset,
        );
        self.dirty = dirty;
        let mut done = Vec::new();
        for step in steps {
            if step == Step::BaselineVirtual {
                let base = baseline(0, self.ready, self.mode, false, false, self.owner);
                self.owner |= base.created;
                for step in base.steps {
                    self.apply(step, &mut done);
                }
            } else {
                self.apply(step, &mut done);
            }
        }
        done
    }

    fn apply(&mut self, step: Step, done: &mut Vec<Step>) {
        match step {
            Step::Request(preset, extra) => self.tunnel.request(preset, extra),
            Step::Install(preset) => self.installed = Some(preset),
            Step::Remove => self.installed = None,
            _ => {}
        }
        done.push(step);
    }

    /// A frame: past 15 ms since the last accepted one, the controller at
    /// the car (`at`, the `Reverb` row there as `fields`) then the object.
    /// The steps when it ran.
    pub fn frame(
        &mut self,
        wall_ms: f32,
        dt: f32,
        zones: &[Zone],
        at: [f32; 3],
        fields: Option<[i32; 3]>,
    ) -> Option<Vec<Step>> {
        self.elapsed_ms += wall_ms;
        if !(self.elapsed_ms > TICK_MS) {
            return None;
        }
        self.elapsed_ms = 0.0;
        self.ticks += 1;
        self.tunnel.update(zones, at, fields, self.mode, dt);
        Some(self.update_object())
    }

    /// The engine stream's FX send and dry byte at the channel's `level`.
    pub fn engine_sends(&self, level: i32) -> (i32, i32) {
        let (_, wet, dry) = event_sends(level, 32_767, self.tunnel.fade.exports);
        (wet, dry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overpass(kind: u32, x: f32, height: f32) -> Zone {
        Zone {
            kind,
            centre: [x, 0.0],
            direction: [1.0, 0.0],
            height,
            box_min: [x - 10.0, -10.0],
            box_max: [x + 10.0, 10.0],
            name_hash: 0,
            words: [0; 3],
            polygon: vec![
                [x - 10.0, -10.0],
                [x + 10.0, -10.0],
                [x + 10.0, 10.0],
                [x - 10.0, 10.0],
            ],
        }
    }

    /// The port's run of it: the baseline installs Hills, the first region
    /// takes over, a tunnel's zone fades the sends out, swaps in
    /// Simple_Tunnel and fades its full send in; leaving takes the region's
    /// back. A zone with a height is not entered from above it.
    #[test]
    fn a_drive_through_a_tunnel_swaps_the_programs() {
        let (mut reverb, steps) = Reverb::new(true);
        assert_eq!(
            steps,
            vec![
                Step::CreateObject,
                Step::Install(HILLS),
                Step::Request(HILLS, 0)
            ]
        );
        let zones = [overpass(5, 100.0, 8.0)];
        let city = Some([9, 0, 0]);
        let mut installs = Vec::new();
        let drive = |reverb: &mut Reverb, at: [f32; 3], frames: usize, installs: &mut Vec<i32>| {
            for _ in 0..frames {
                if let Some(steps) = reverb.frame(16.7, 0.0167, &zones, at, city) {
                    installs.extend(steps.iter().filter_map(|s| match s {
                        Step::Install(p) => Some(*p),
                        _ => None,
                    }));
                }
            }
        };
        drive(&mut reverb, [0.0, 0.0, 0.0], 60, &mut installs);
        assert_eq!(installs, vec![CITY_OPEN]);
        assert_eq!(reverb.installed, Some(CITY_OPEN));
        let (wet, dry) = reverb.engine_sends(32_767);
        assert_eq!(
            (wet, dry),
            (20, 127),
            "City_Open's -1,600 mB at a full channel"
        );
        drive(&mut reverb, [100.0, 0.0, 12.0], 30, &mut installs);
        assert!(!reverb.tunnel.inside, "over the zone's height");
        drive(&mut reverb, [100.0, 0.0, 2.0], 30, &mut installs);
        assert!(reverb.tunnel.inside);
        assert_eq!(installs, vec![CITY_OPEN, SIMPLE_TUNNEL]);
        assert_eq!(
            reverb.engine_sends(32_767),
            (127, 127),
            "a tunnel sends all"
        );
        drive(&mut reverb, [0.0, 0.0, 2.0], 30, &mut installs);
        assert_eq!(installs, vec![CITY_OPEN, SIMPLE_TUNNEL, CITY_OPEN]);
        assert_eq!(reverb.engine_sends(32_767).0, 20);
    }
}
