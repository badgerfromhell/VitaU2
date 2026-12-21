//! Traffic's horn (research note N80, `tools/research-next/n80_horn_spec.json`):
//! when a traffic car sounds it, read from its sound object's update
//! (`CARSFX_TrafficHorn`, `0x47E6E0`) and its test of the player
//! (`0x475B30`).
//!
//! **The original's**:
//! - The object is made enabled (`0x475820`: `+0xC6`, the shared stamp
//!   `0x82BC50` cleared) and runs while its receiver is active (`R+0x3C`,
//!   a traffic sound voice bound to the car).
//! - With no horn sounding, a car (`+0x550`) 3 s past its last horn's end
//!   (`+0xC0`) and its last refused roll (`+0xC8`), the first human over
//!   15 m/s (`0x475690`) and that human's test passed ([`spatial`]) rolls:
//!   under 0.3, or 5 s past the last horn of any car (`0x82BC50`), it plays
//!   variant `5 + rand(3)` of `AUD::Traffic_Horn` for 1.2 to 4 s
//!   (`0x4759C0`, an `ENV_STATIC` event); otherwise the refusal is stamped.
//! - [`spatial`]: the nearest human within 20 m in three dimensions, ahead
//!   of the car's way within the sine of 2.2689 (`0x43C350`, a sine through
//!   the angle word), and not driving the car's way, the human's forward
//!   axis (`+0x90`) along it under the sine of 1.91986; under the flags
//!   `0x89E7D8` or `0x890108` the first within the sine of 3.5779 alone.
//! - A horn ends at its length (unless held, `+0xC4`) with a 0.15 s fade
//!   (`0x462480`); its envelope finished, it is released (`0x4624E0`) and
//!   the end stamped.
//! - A hit asks for no horn.
//!
//! **Ours**: the envelope (`0x46B100`, settled N1 and a service in the
//! packet) stepped as a linear fade of its length; `+0x550` taken as set on
//! every traffic car; the flags `0x89E7D8` and `0x890108` as clear (free
//! roam's); the draws through the original's generator (`native_math`) on
//! a state of the traffic's own. The horn sounds on its car's traffic voice
//! (`world_sounds`, research note N82: `0x462550`'s gain, pitch and pan), its
//! event held on the traffic receiver's horn lane (`mix_wiring`).

/// `0x78886C`: the human's reach, metres.
pub const REACH: f32 = 20.0;
/// `0x788870`: the first human's least speed, m/s.
pub const FAST: f32 = 15.0;
/// `0x788878`: any car's last horn this long ago lets a car sound.
pub const SHARED_WAIT: f32 = 5.0;
/// `0x78887C`, `0x788880`: a horn's longest and shortest, seconds.
pub const LONGEST: f32 = 4.0;
pub const SHORTEST: f32 = f32::from_bits(0x3F99_999A);
/// `0x788884`: the chance of a horn.
pub const CHANCE: f32 = f32::from_bits(0x3E99_999A);
/// `0x787ADC`: a car's wait after its last horn and its last refusal.
pub const COOLDOWN: f32 = 3.0;
/// `0x462480`'s fade and `0x4759C0`'s attack, seconds.
pub const FADE: f32 = f32::from_bits(0x3E19_999A);
const ATTACK: f32 = f32::from_bits(0x3A83_126F);
/// `0x47E7C6`: the variants, `5 + rand(3)`.
const FIRST_VARIANT: u32 = 5;
const VARIANTS: u32 = 3;
/// `0x4759C0`: the variant's clamp.
const LAST_VARIANT: u32 = 50;
/// `0x475B30`'s angles, radians, through `0x43C350`.
const AHEAD: f32 = f32::from_bits(0x4011_361E);
const AHEAD_SPECIAL: f32 = f32::from_bits(0x4064_FCB9);
const ALONG: f32 = f32::from_bits(0x3FF5_BE0B);

/// The horn's envelope (`+0xD0` to `+0xE8`, `0x46B100`): from `from` to
/// `to` over `length` seconds; finished at its end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Envelope {
    pub elapsed: f32,
    pub length: f32,
    pub from: f32,
    pub to: f32,
    pub finished: bool,
}

impl Envelope {
    fn start(length: f32, from: f32, to: f32) -> Self {
        Self {
            elapsed: 0.0,
            length,
            from,
            to,
            finished: false,
        }
    }

    /// One step (ours: linear, finished at its length).
    pub fn step(&mut self, dt: f32) {
        self.elapsed += dt;
        if self.elapsed >= self.length {
            self.finished = true;
        }
    }

    /// Its level now.
    pub fn level(&self) -> f32 {
        let t = if self.length > 0.0 {
            (self.elapsed / self.length).clamp(0.0, 1.0)
        } else {
            1.0
        };
        self.from + (self.to - self.from) * t
    }
}

/// A traffic car's horn (`CARSFX_TrafficHorn`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Horn {
    /// `+0xB4`: the sounding event's variant.
    pub event: Option<u32>,
    /// `+0xB8`, `+0xBC`: its length and start, seconds.
    pub duration: f32,
    pub started: f32,
    /// `+0xC0`: the last horn's end.
    pub last_stop: f32,
    /// `+0xC4`: held by hand.
    pub manual: bool,
    /// `+0xC5`: timed by its length.
    pub requested: bool,
    /// `+0xC6`: enabled.
    pub enabled: bool,
    /// `+0xC8`: the last refused roll.
    pub last_fail: f32,
    /// `+0xEC`: fading.
    pub fading: bool,
    pub envelope: Envelope,
}

impl Default for Horn {
    /// `0x475820`.
    fn default() -> Self {
        Self {
            event: None,
            duration: 0.0,
            started: 0.0,
            last_stop: 0.0,
            manual: false,
            requested: false,
            enabled: true,
            last_fail: 0.0,
            fading: false,
            envelope: Envelope::start(ATTACK, 1.0, 1.0),
        }
    }
}

/// What the horn's update asked or did, in its order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HornCall {
    /// `0x46B100`: the envelope stepped.
    Envelope(f32),
    /// `0x475690(15)`.
    FirstHumanFast(bool),
    /// `0x475B30`.
    Spatial(bool),
    /// `0x43C1F0(range)`: a uniform draw.
    Unit { range: f32, value: f64 },
    /// `0x4759C0`: the horn started.
    Start(u32),
    /// `0x462480`: its fade begun.
    Fade,
    /// `0x4624E0`: released.
    Release,
}

/// What the update asks of the world.
pub trait Senses {
    /// `0x475690(15)`: the first eligible human's forward speed past 15.
    fn first_human_fast(&mut self) -> bool;
    /// `0x475B30` ([`spatial`]).
    fn spatial(&mut self) -> bool;
    /// `0x43C1F0(range)`.
    fn unit(&mut self, range: f32) -> f64;
    /// `0x43C1C0(n)`.
    fn draw(&mut self, n: u32) -> u32;
    /// `0x46B100` on the horn's envelope.
    fn envelope(&mut self, envelope: &mut Envelope, dt: f32);
}

fn wide(x: f32) -> f64 {
    f64::from(x)
}

/// `0x47E6E0`, one frame of a car's horn at the source's clock `now`
/// (`R+0x34`). `active` is its receiver's (`R+0x3C`), `car` the car's
/// `+0x550`; `shared` is `0x82BC50`, the last horn of any car.
#[allow(clippy::too_many_arguments)]
pub fn update(
    horn: &mut Horn,
    shared: &mut f32,
    active: bool,
    car: bool,
    now: f32,
    dt: f32,
    senses: &mut dyn Senses,
    calls: &mut dyn FnMut(HornCall),
) {
    if !active {
        return;
    }
    calls(HornCall::Envelope(dt));
    senses.envelope(&mut horn.envelope, dt);
    if horn.event.is_none() {
        let due = car
            && wide(horn.last_stop) + wide(COOLDOWN) < wide(now)
            && wide(horn.last_fail) + wide(COOLDOWN) < wide(now)
            && horn.enabled;
        if !due {
            return;
        }
        let fast = senses.first_human_fast();
        calls(HornCall::FirstHumanFast(fast));
        if !fast {
            return;
        }
        let near = senses.spatial();
        calls(HornCall::Spatial(near));
        if !near {
            return;
        }
        let roll = senses.unit(1.0);
        calls(HornCall::Unit {
            range: 1.0,
            value: roll,
        });
        if roll < wide(CHANCE) || wide(SHARED_WAIT) + wide(*shared) < wide(now) {
            let variant = senses.draw(VARIANTS);
            let range = (wide(LONGEST) - wide(SHORTEST)) as f32;
            horn.requested = true;
            let length = senses.unit(range);
            calls(HornCall::Unit {
                range,
                value: length,
            });
            horn.duration = (length + wide(SHORTEST)) as f32;
            // `0x4759C0`.
            let variant = (variant + FIRST_VARIANT).min(LAST_VARIANT);
            calls(HornCall::Start(variant));
            horn.event = Some(variant);
            *shared = now;
            horn.started = now;
            horn.envelope = Envelope::start(ATTACK, 1.0, 1.0);
            horn.fading = false;
        } else {
            horn.last_fail = now;
        }
        return;
    }
    let over = wide(horn.started) + wide(horn.duration) <= wide(now) || !horn.requested;
    if over && !horn.manual && !horn.fading {
        // `0x462480`: the envelope's finish cleared with it.
        calls(HornCall::Fade);
        horn.fading = true;
        horn.envelope = Envelope::start(FADE, 1.0, 0.0);
        return;
    }
    if horn.fading && horn.envelope.finished {
        // `0x4624E0`.
        calls(HornCall::Release);
        horn.event = None;
        horn.manual = false;
        horn.requested = false;
        horn.last_stop = now;
        horn.fading = false;
    }
}

/// `0x475B30`: the human at `human` (`+0x60`), its forward axis (`+0x90`),
/// against the car at `car` moving at `velocity`. `special` is `0x89E7D8 ||
/// 0x890108`.
pub fn spatial(
    car: [f32; 3],
    velocity: [f32; 3],
    human: [f32; 3],
    forward: [f32; 3],
    special: bool,
) -> bool {
    use crate::native_math::normalize;
    let d: [f32; 3] = std::array::from_fn(|h| human[h] - car[h]);
    let distance =
        (wide(d[2]) * wide(d[2]) + wide(d[0]) * wide(d[0]) + wide(d[1]) * wide(d[1])).sqrt();
    if wide(REACH) < distance {
        return false;
    }
    let way = normalize([wide(d[0]), wide(d[1]), 0.0]);
    let moving = normalize([wide(velocity[0]), wide(velocity[1]), 0.0]);
    let ahead = (moving[2] * way[2] + moving[0] * way[0] + moving[1] * way[1]) as f32;
    let angle = if special { AHEAD_SPECIAL } else { AHEAD };
    if wide(ahead) < crate::ai_driver::sine_radians(wide(angle)) {
        return false;
    }
    let axis = normalize(forward.map(wide));
    let y = (axis[1] * moving[1]) as f32;
    let x = (axis[0] * moving[0]) as f32;
    let z = (axis[2] * moving[2]) as f32;
    let along = wide(z) + wide(x) + wide(y);
    if !special && crate::ai_driver::sine_radians(wide(ALONG)) < along {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec_json::Json;

    /// The packet's world: its supplied answers and draws, and an envelope
    /// left as the vector gives it.
    struct Given<'a> {
        input: &'a Json,
        rolls: std::vec::IntoIter<f64>,
    }

    impl Senses for Given<'_> {
        fn first_human_fast(&mut self) -> bool {
            self.input.at("first_human_fast").bool()
        }
        fn spatial(&mut self) -> bool {
            self.input.at("spatial").bool()
        }
        fn unit(&mut self, range: f32) -> f64 {
            let value = self.rolls.next().expect("a roll");
            assert!(value >= 0.0 && value <= f64::from(range));
            value
        }
        fn draw(&mut self, n: u32) -> u32 {
            let variant = self.input.at("variant").f64() as u32;
            assert!(variant < n);
            variant
        }
        fn envelope(&mut self, _: &mut Envelope, _: f32) {}
    }

    /// A horn's whole life on the runtime's envelope: started, faded at its
    /// length, released 0.15 s on with its end stamped, and quiet for 3 s.
    #[test]
    fn a_horn_fades_and_rests() {
        struct Always(u32);
        impl Senses for Always {
            fn first_human_fast(&mut self) -> bool {
                true
            }
            fn spatial(&mut self) -> bool {
                true
            }
            fn unit(&mut self, range: f32) -> f64 {
                let (seed, value) = crate::native_math::scaled(self.0, f64::from(range));
                self.0 = seed;
                value
            }
            fn draw(&mut self, n: u32) -> u32 {
                let (seed, value) = crate::native_math::bounded(self.0, n);
                self.0 = seed;
                value
            }
            fn envelope(&mut self, envelope: &mut Envelope, dt: f32) {
                envelope.step(dt);
            }
        }
        let mut horn = Horn::default();
        let mut shared = 0.0;
        let mut senses = Always(12_345);
        let dt = 1.0 / 60.0;
        let mut now = 3.5;
        let mut started = None;
        let mut released = None;
        for _ in 0..600 {
            now += dt;
            update(
                &mut horn,
                &mut shared,
                true,
                true,
                now,
                dt,
                &mut senses,
                &mut |call| match call {
                    HornCall::Start(variant) => {
                        assert!((5..8).contains(&variant));
                        started.get_or_insert(now);
                    }
                    HornCall::Release => {
                        released.get_or_insert(now);
                    }
                    _ => {}
                },
            );
            if released.is_some() {
                break;
            }
        }
        let (started, released) = (started.unwrap(), released.unwrap());
        let held = released - started;
        assert!(
            held >= horn.duration + FADE - 2.0 * dt && held <= horn.duration + FADE + 2.0 * dt,
            "{held} against {}",
            horn.duration
        );
        assert!((SHORTEST..=LONGEST).contains(&horn.duration));
        assert_eq!(horn.last_stop, released);
        // Within its 3 s it does not sound again.
        for _ in 0..170 {
            now += dt;
            update(
                &mut horn,
                &mut shared,
                true,
                true,
                now,
                dt,
                &mut senses,
                &mut |call| assert!(!matches!(call, HornCall::Start(_))),
            );
        }
    }
}
