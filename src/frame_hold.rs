//! Holding the frame rate (ours; run 0077, mark 3): when the
//! frames sag, what costs the most and is missed the least goes first, the
//! smoke, then the car's cube, then the reflections, then the car's shadow,
//! and each comes back
//! in the reverse order once the frames have recovered. The smoke thins in
//! steps before it goes, each particle kept for less of its life (after
//! the first build: off and on at once would trade itself back and
//! forth).
//!
//! **Only what pays is kept** (after runs 0079 to 0085: there
//! the frame was the GPU's, Over Bright's, and the hold shed everything
//! within twenty seconds and kept it all run long for nothing). Each thing
//! shed is a trial: [`TRIAL_S`] later the frame must be shorter by
//! [`GAIN_MIN_MS`] or [`GAIN_SHARE`] of what it was, or the thing comes back
//! and is not tried again for [`FUTILE_S`]; a smoke step that did not pay
//! takes the rest of the smoke's steps with it.
//!
//! **A thing's own cost, where it is timed** ([`FrameHold::set_own_cost`],
//! ours, after runs 0220 and 0226): the frame moves with the drive, and a
//! trial's before-and-after read gains from -6 to +34 ms for the same
//! reflections, so they were kept off on chance. A thing whose own work is
//! timed (the reflections' cube) is weighed by that time instead: shed and
//! kept at once when it pays, left alone without a trial when it does not.
//! A thing not timed is tried as before.
//!
//! **The order** (2026-12-03: the car's reflection cube in the frame hold,
//! with a priority list of what goes when):
//! the race intros' crowd; the smoke's three steps; the car's cube
//! ([`Thing::CarCube`], timed: the car falls back to its reflection per
//! vertex, still shining); the reflections (the road's and a shop's floor,
//! and the car's per vertex with them); the car's shadow. What costs the most
//! and is missed the least first; back in the reverse order. The Horizon Fog
//! (item 215, [`Thing::HorizonFog`]) goes between the reflections and the
//! shadow: one blended draw over the sky, cheaper than they are and in view
//! wherever the sky is. The Light Trails (item 215, [`Thing::LightTrails`])
//! go right after the smoke: the coronas are then drawn on the frame
//! itself, as with the row off. Both are offered only while they are drawn
//! ([`FrameHold::offer`]) and weighed by a trial, their cost the GPU's.
//!
//! **The race intros' crowd first** ([`Thing::Crowd`], a design ruling
//! of 2026-11-09, fluid frames over the scene: run 0244's two actors cost
//! 15 ms a frame): while an intro draws actors their pass's own time is set,
//! and they go before the smoke when it pays, their shadows with them; with
//! no intro, or none drawn, it is not offered, and the intro's end gives it
//! back at once.
//!
//! The frame time is smoothed over half a second; under [`DROP_FPS`] for
//! [`DROP_AFTER_S`] the next thing goes, over [`RESTORE_FPS`] for the restore
//! delay the last one kept comes back. A thing that sags the frames again
//! soon after it came back doubles the delay, so a scene that can only just
//! carry it does not trade it back and forth.
//!
//! **Back at 30, shed under 25** (after run 0131, mark 6: it should
//! reappear at 30 and disappear below 25): until
//! then a thing went under 30 and came back over 40, which Bayview's frames
//! (a median of 30, 40 in 7 of run 0131's 1,342 samples) never held for the
//! delay, so the smoke and the shops' holograms went in the first three
//! minutes and never came back.
//!
//! **The racers' detail** ([`RacerDetail`], asked for with the
//! racers' B, C and D, item 160: half under 25 fps, the least (or off)
//! under 23) is held on the same frame rate but apart from the chain: a
//! level coarser after [`DROP_AFTER_S`] under [`DROP_FPS`], straight to D
//! after as long under [`RACER_LEAST_FPS`], a level back after the restore
//! delay over [`RESTORE_FPS`]. The two take turns, so a trial weighs only
//! its own thing: the racers do not move while a thing is on trial, and no
//! thing goes for [`TRIAL_S`] after they move ([`FrameHold::frame_moved`]).

/// Under this, held, the next thing goes.
pub const DROP_FPS: f32 = 25.0;
/// Over this, held, the last thing kept comes back.
pub const RESTORE_FPS: f32 = 30.0;
/// Seconds under [`DROP_FPS`] before a thing goes: a hitch is not a sag.
pub const DROP_AFTER_S: f32 = 1.5;
/// The restore delay's first and longest values, seconds.
pub const RESTORE_AFTER_S: f32 = 5.0;
pub const RESTORE_AFTER_MAX_S: f32 = 60.0;
/// A drop this soon after a restore doubles the delay.
const RELAPSE_S: f32 = 10.0;
/// The smoothing's time constant, seconds.
const SMOOTHING_S: f32 = 0.5;
/// How long a thing shed is on trial before its gain is weighed, seconds:
/// the smoothing's settled by then.
pub const TRIAL_S: f32 = 2.5;
/// The least a thing shed must take off the frame to stay shed: this many
/// milliseconds, or this share of the frame, whichever is more.
pub const GAIN_MIN_MS: f32 = 0.4;
pub const GAIN_SHARE: f32 = 0.015;
/// How long a thing that did not pay is left alone, seconds.
pub const FUTILE_S: f32 = 60.0;

/// The smoke's steps: kept for two thirds of its life, a third, none.
pub const SMOKE_STEPS: u8 = 3;

/// Under this, held [`DROP_AFTER_S`], the racers go straight to D ("the
/// least under 23").
pub const RACER_LEAST_FPS: f32 = 23.0;
/// The racers' most bias: D from A (`car_lod::D`).
pub const RACER_BIAS_MOST: i32 = 3;

/// The frame time smoothed over [`SMOOTHING_S`]: `was` moved toward
/// `frame_ms` over `dt` seconds, or `frame_ms` itself where there was none.
fn smoothed(was: f32, frame_ms: f32, dt: f32) -> f32 {
    if was > 0.0 {
        was + (frame_ms - was) * (1.0 - (-dt / SMOOTHING_S).exp())
    } else {
        frame_ms
    }
}

/// One thing the hold sheds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    /// One more of the smoke's steps.
    Smoke,
    Reflections,
    Shadow,
    /// The race intros' actors and their shadows.
    Crowd,
    /// The car's live cube (`car_envmap`): the car reflects per vertex.
    CarCube,
    /// The city's glow in the sky (`horizon_fog`).
    HorizonFog,
    /// The coronas' trails (`light_trails`): drawn on the frame instead.
    LightTrails,
}

/// The things, by [`Thing::index`].
const THINGS: usize = 7;

impl Thing {
    fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Thing::Smoke => "smoke",
            Thing::Reflections => "reflections",
            Thing::Shadow => "shadow",
            Thing::Crowd => "crowd",
            Thing::CarCube => "car cube",
            Thing::HorizonFog => "horizon fog",
            Thing::LightTrails => "light trails",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Trial {
    thing: Thing,
    before_ms: f32,
    elapsed: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FrameHold {
    smoke: u8,
    reflections_shed: bool,
    shadow_shed: bool,
    crowd_shed: bool,
    cube_shed: bool,
    fog_shed: bool,
    trails_shed: bool,
    /// Which of the things drawn only in places are wanted now
    /// ([`FrameHold::offer`]).
    offered: [bool; THINGS],
    /// What was shed and kept, in order, for the restores' reverse.
    kept: Vec<Thing>,
    trial: Option<Trial>,
    /// Seconds each thing is still left alone for.
    futile: [f32; THINGS],
    frame_ms: f32,
    low: f32,
    high: f32,
    restore_after: f32,
    since_restore: f32,
    /// Seconds before a thing may go: the racers' detail moved the frame
    /// ([`FrameHold::frame_moved`]).
    settling: f32,
    /// Each thing's own milliseconds a frame, where timed.
    own: [Option<f32>; THINGS],
    note: String,
    /// A note not yet taken for the run log.
    fresh: bool,
}

impl Default for FrameHold {
    fn default() -> Self {
        Self {
            smoke: 0,
            reflections_shed: false,
            shadow_shed: false,
            crowd_shed: false,
            cube_shed: false,
            fog_shed: false,
            trails_shed: false,
            offered: [false; THINGS],
            kept: Vec::new(),
            trial: None,
            futile: [0.0; THINGS],
            frame_ms: 0.0,
            low: 0.0,
            high: 0.0,
            restore_after: RESTORE_AFTER_S,
            since_restore: f32::INFINITY,
            settling: 0.0,
            own: [None; THINGS],
            note: String::new(),
            fresh: false,
        }
    }
}

impl FrameHold {
    /// How many things are shed, the smoke's steps each one.
    pub fn level(&self) -> u8 {
        self.smoke
            + u8::from(self.reflections_shed)
            + u8::from(self.shadow_shed)
            + u8::from(self.crowd_shed)
            + u8::from(self.cube_shed)
            + u8::from(self.fog_shed)
            + u8::from(self.trails_shed)
    }

    /// What the last change was.
    pub fn note(&self) -> &str {
        &self.note
    }

    /// The last change's note, once, for the run log: a thing shed, kept,
    /// given back or restored.
    pub fn take_note(&mut self) -> Option<String> {
        std::mem::take(&mut self.fresh).then(|| self.note.clone())
    }

    fn say(&mut self, note: String) {
        self.note = note;
        self.fresh = true;
    }

    /// The smoothed frame rate.
    pub fn fps(&self) -> f32 {
        if self.frame_ms > 0.0 {
            1000.0 / self.frame_ms
        } else {
            0.0
        }
    }

    /// Whether the smoke is drawn.
    pub fn smoke(&self) -> bool {
        self.smoke < SMOKE_STEPS
    }

    /// The share of its life a particle of smoke is kept for.
    pub fn smoke_share(&self) -> f32 {
        f32::from(SMOKE_STEPS - self.smoke) / f32::from(SMOKE_STEPS)
    }

    /// Whether the car's and the road's reflections are.
    pub fn reflections(&self) -> bool {
        !self.reflections_shed
    }

    /// Whether the car's live cube is (else the car reflects per vertex).
    pub fn car_cube(&self) -> bool {
        !self.cube_shed && !self.reflections_shed
    }

    /// Whether the car's shadow is.
    pub fn shadow(&self) -> bool {
        !self.shadow_shed
    }

    /// Whether the race intro's actors and their shadows are.
    pub fn crowd(&self) -> bool {
        !self.crowd_shed
    }

    /// Whether the city's glow in the sky is.
    pub fn horizon_fog(&self) -> bool {
        !self.fog_shed
    }

    /// Whether the coronas leave trails.
    pub fn light_trails(&self) -> bool {
        !self.trails_shed
    }

    /// Whether a thing drawn only in places would be drawn now if nothing
    /// were shed: with it not, shedding it saves nothing, so it is not
    /// offered, and if it was shed it is given back at once.
    pub fn offer(&mut self, thing: Thing, wanted: bool) {
        self.offered[thing.index()] = wanted;
        let shed = match thing {
            Thing::HorizonFog => self.fog_shed,
            Thing::LightTrails => self.trails_shed,
            _ => false,
        };
        if wanted || !shed {
            return;
        }
        self.set(thing, false);
        self.kept.retain(|&kept| kept != thing);
        if self.trial.is_some_and(|trial| trial.thing == thing) {
            self.trial = None;
            self.low = 0.0;
            self.high = 0.0;
        }
        self.say(format!("{} back: not drawn here", thing.name()));
    }

    /// A thing's own milliseconds a frame while it is drawn, smoothed by the
    /// caller; `None` where it is not timed, and its trial weighs it.
    pub fn set_own_cost(&mut self, thing: Thing, ms: Option<f32>) {
        self.own[thing.index()] = ms.filter(|ms| ms.is_finite() && *ms >= 0.0);
        // The crowd is the intro's: with none drawing it is given back at
        // once and taken out of the restores' order.
        if thing == Thing::Crowd && self.own[thing.index()].is_none() && self.crowd_shed {
            self.crowd_shed = false;
            self.kept.retain(|&kept| kept != Thing::Crowd);
            self.say("crowd back: the intro is over".to_string());
        }
    }

    /// Whether a thing shed is on trial, its gain not yet weighed.
    pub fn on_trial(&self) -> bool {
        self.trial.is_some()
    }

    /// Something outside the chain moved the frame (the racers' detail,
    /// [`RacerDetail`]): no thing goes for [`TRIAL_S`], so the frame a
    /// trial weighs from has settled and its gain is its own thing's; and a
    /// trial running, which can no longer tell its gain, is called off, its
    /// thing back untried and free to go again (ours).
    pub fn frame_moved(&mut self) {
        self.settling = TRIAL_S;
        if let Some(trial) = self.trial.take() {
            self.set(trial.thing, false);
            self.low = 0.0;
            self.high = 0.0;
            self.say(format!(
                "{} back untried: the racers' detail moved",
                trial.thing.name()
            ));
        }
    }

    /// The next thing to shed: an intro's crowd while it draws, the smoke's
    /// steps, the coronas' trails, then the reflections, the sky's glow and
    /// the shadow, each unless shed already or left alone.
    fn next(&self) -> Option<Thing> {
        [
            Thing::Crowd,
            Thing::Smoke,
            Thing::LightTrails,
            Thing::CarCube,
            Thing::Reflections,
            Thing::HorizonFog,
            Thing::Shadow,
        ]
        .into_iter()
        .filter(|thing| self.futile[thing.index()] <= 0.0)
        .find(|thing| match thing {
            Thing::Crowd => !self.crowd_shed && self.own[Thing::Crowd.index()].is_some(),
            Thing::Smoke => self.smoke < SMOKE_STEPS,
            Thing::CarCube => !self.cube_shed && self.own[Thing::CarCube.index()].is_some(),
            Thing::Reflections => !self.reflections_shed,
            Thing::HorizonFog => !self.fog_shed && self.offered[Thing::HorizonFog.index()],
            Thing::LightTrails => !self.trails_shed && self.offered[Thing::LightTrails.index()],
            Thing::Shadow => !self.shadow_shed,
        })
    }

    fn set(&mut self, thing: Thing, shed: bool) {
        match (thing, shed) {
            (Thing::Smoke, true) => self.smoke = (self.smoke + 1).min(SMOKE_STEPS),
            (Thing::Smoke, false) => self.smoke = self.smoke.saturating_sub(1),
            (Thing::Reflections, shed) => self.reflections_shed = shed,
            (Thing::Shadow, shed) => self.shadow_shed = shed,
            (Thing::CarCube, shed) => self.cube_shed = shed,
            (Thing::Crowd, shed) => self.crowd_shed = shed,
            (Thing::HorizonFog, shed) => self.fog_shed = shed,
            (Thing::LightTrails, shed) => self.trails_shed = shed,
        }
    }

    /// One frame of `frame_ms` over `dt` seconds, the frame's own time, with
    /// the hold `on`; the new level when anything changed. A pause's frames
    /// count as the drive's (the Author, run 0355): the world is drawn under
    /// every frozen page, and a pause over an intro's start held 17 fps for
    /// 108 s while the hold, then stepped by game time (0 while frozen),
    /// stood still with the crowd costing 25 ms of each 61 ms frame.
    pub fn step(&mut self, frame_ms: f32, dt: f32, on: bool) -> Option<u8> {
        if !on {
            let was = self.level();
            *self = Self::default();
            if was != 0 {
                self.say("off: everything back".to_string());
                return Some(0);
            }
            return None;
        }
        if dt <= 0.0 || !frame_ms.is_finite() || frame_ms <= 0.0 {
            return None;
        }
        self.frame_ms = smoothed(self.frame_ms, frame_ms, dt);
        self.since_restore += dt;
        self.settling = (self.settling - dt).max(0.0);
        for futile in self.futile.iter_mut() {
            *futile = (*futile - dt).max(0.0);
        }
        // A trial runs out before anything else moves.
        if let Some(trial) = self.trial.as_mut() {
            trial.elapsed += dt;
            if trial.elapsed < TRIAL_S {
                return None;
            }
            let trial = *trial;
            self.trial = None;
            self.low = 0.0;
            self.high = 0.0;
            let gain = trial.before_ms - self.frame_ms;
            if gain >= GAIN_MIN_MS.max(GAIN_SHARE * trial.before_ms) {
                self.kept.push(trial.thing);
                self.say(format!("{} kept: {gain:.1} ms", trial.thing.name()));
                return None;
            }
            self.set(trial.thing, false);
            self.futile[trial.thing.index()] = FUTILE_S;
            self.say(format!(
                "{} back, it saved {gain:.1} ms; left alone {FUTILE_S:.0} s",
                trial.thing.name()
            ));
            return Some(self.level());
        }
        let fps = self.fps();
        if fps < DROP_FPS {
            self.low += dt;
            self.high = 0.0;
        } else if fps > RESTORE_FPS {
            self.high += dt;
            self.low = 0.0;
        } else {
            self.low = 0.0;
            self.high = 0.0;
        }
        if self.since_restore > RELAPSE_S * 3.0 {
            self.restore_after = RESTORE_AFTER_S;
        }
        // A sag still held once the racers' last move has settled sheds at
        // once.
        if self.low >= DROP_AFTER_S && self.settling <= 0.0 {
            if let Some(thing) = self.next() {
                if self.since_restore < RELAPSE_S {
                    self.restore_after = (self.restore_after * 2.0).min(RESTORE_AFTER_MAX_S);
                }
                // Timed: weighed by its own cost, no trial.
                if let Some(own) = self.own[thing.index()] {
                    self.low = 0.0;
                    self.high = 0.0;
                    if own >= GAIN_MIN_MS.max(GAIN_SHARE * self.frame_ms) {
                        self.set(thing, true);
                        self.kept.push(thing);
                        self.say(format!(
                            "{} shed and kept: its own {own:.1} ms",
                            thing.name()
                        ));
                        return Some(self.level());
                    }
                    self.futile[thing.index()] = FUTILE_S;
                    self.say(format!(
                        "{} kept on: its own {own:.1} ms; left alone {FUTILE_S:.0} s",
                        thing.name()
                    ));
                    return None;
                }
                self.set(thing, true);
                self.trial = Some(Trial {
                    thing,
                    before_ms: self.frame_ms,
                    elapsed: 0.0,
                });
                self.low = 0.0;
                self.high = 0.0;
                self.say(format!("{} shed, on trial", thing.name()));
                return Some(self.level());
            }
        }
        if self.high >= self.restore_after {
            if let Some(thing) = self.kept.pop() {
                self.set(thing, false);
                self.high = 0.0;
                self.since_restore = 0.0;
                self.say(format!("{} back", thing.name()));
                return Some(self.level());
            }
        }
        None
    }
}

/// The racers' detail by the frame rate (ours): a bias of
/// levels on R6's choice (`racer_look::LodInput::bias`), one coarser after
/// [`DROP_AFTER_S`] under [`DROP_FPS`] ("half"), straight to
/// D after as long under [`RACER_LEAST_FPS`] ("the least"), one finer after
/// the restore delay over [`RESTORE_FPS`], the delay doubled by a relapse as
/// the hold's own is. It never takes a racer away: canon draws every racer
/// its size draws, and D costs about 5% of A's vertices (N41). Apart from
/// [`FrameHold`]'s chain, with no trial (what it saves is the racers in
/// view's, so it cannot be weighed as a thing shed is) and its own switch:
/// the hold off leaves it running, and it off leaves the hold. The two take
/// turns on the one frame (ours), or a trial would weigh the racers' step
/// as its thing's gain and keep a thing shed that saves nothing: it does
/// not move while the hold has a thing on trial, its sag still timed, so
/// it moves on the frame the trial is weighed if the sag holds; and each
/// move tells the hold ([`FrameHold::frame_moved`]), which sheds nothing
/// until the move has settled.
#[derive(Clone, Debug, PartialEq)]
pub struct RacerDetail {
    bias: i32,
    frame_ms: f32,
    /// Seconds held under [`DROP_FPS`], under [`RACER_LEAST_FPS`] and over
    /// [`RESTORE_FPS`].
    low: f32,
    least: f32,
    high: f32,
    restore_after: f32,
    since_restore: f32,
    note: String,
    /// A note not yet taken for the run log.
    fresh: bool,
}

impl Default for RacerDetail {
    fn default() -> Self {
        Self {
            bias: 0,
            frame_ms: 0.0,
            low: 0.0,
            least: 0.0,
            high: 0.0,
            restore_after: RESTORE_AFTER_S,
            since_restore: f32::INFINITY,
            note: String::new(),
            fresh: false,
        }
    }
}

impl RacerDetail {
    /// The levels the racers are drawn coarser than R6's, 0 to
    /// [`RACER_BIAS_MOST`].
    pub fn bias(&self) -> i32 {
        self.bias
    }

    /// The smoothed frame rate.
    pub fn fps(&self) -> f32 {
        if self.frame_ms > 0.0 {
            1000.0 / self.frame_ms
        } else {
            0.0
        }
    }

    /// The last change's note, once, for the run log's `frame_hold` line.
    pub fn take_note(&mut self) -> Option<String> {
        std::mem::take(&mut self.fresh).then(|| self.note.clone())
    }

    fn say(&mut self, note: String) {
        self.note = note;
        self.fresh = true;
    }

    /// One frame of `frame_ms` over `dt` seconds, the frame's own time as
    /// [`FrameHold::step`]'s (a pause's frames too), the racers' detail by
    /// the frame rate `on` (On in the runtime), after the frame's `hold`
    /// stepped (its turn); the new bias when it changed, the hold told.
    pub fn step(&mut self, frame_ms: f32, dt: f32, on: bool, hold: &mut FrameHold) -> Option<i32> {
        if !on {
            let was = self.bias;
            *self = Self::default();
            if was != 0 {
                self.say("racers +0, off: R6's levels".to_string());
                hold.frame_moved();
                return Some(0);
            }
            return None;
        }
        if dt <= 0.0 || !frame_ms.is_finite() || frame_ms <= 0.0 {
            return None;
        }
        self.frame_ms = smoothed(self.frame_ms, frame_ms, dt);
        self.since_restore += dt;
        let fps = self.fps();
        // Under 23 is timed on its own, through a step under 25: 1.5 s
        // there is D whatever the steps took.
        self.least = if fps < RACER_LEAST_FPS {
            self.least + dt
        } else {
            0.0
        };
        if fps < DROP_FPS {
            self.low += dt;
            self.high = 0.0;
        } else if fps > RESTORE_FPS {
            self.high += dt;
            self.low = 0.0;
        } else {
            self.low = 0.0;
            self.high = 0.0;
        }
        if self.since_restore > RELAPSE_S * 3.0 {
            self.restore_after = RESTORE_AFTER_S;
        }
        // The hold's turn while it weighs a thing: either way a move would
        // be counted in the thing's gain.
        if hold.on_trial() {
            return None;
        }
        let least = self.least >= DROP_AFTER_S;
        if self.bias < RACER_BIAS_MOST && (least || self.low >= DROP_AFTER_S) {
            if self.since_restore < RELAPSE_S {
                self.restore_after = (self.restore_after * 2.0).min(RESTORE_AFTER_MAX_S);
            }
            self.bias = if least {
                RACER_BIAS_MOST
            } else {
                self.bias + 1
            };
            self.low = 0.0;
            if least {
                self.least = 0.0;
            }
            let under = if least { RACER_LEAST_FPS } else { DROP_FPS };
            self.say(format!("racers +{}, under {under:.0} fps", self.bias));
            hold.frame_moved();
            return Some(self.bias);
        }
        if self.bias > 0 && self.high >= self.restore_after {
            self.bias -= 1;
            self.high = 0.0;
            self.since_restore = 0.0;
            self.say(format!(
                "racers +{}, over {RESTORE_FPS:.0} fps for {:.0} s",
                self.bias, self.restore_after
            ));
            hold.frame_moved();
            return Some(self.bias);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The order (2026-12-03): the smoke's steps, then the car's
    /// cube when it is timed, then the reflections, then the shadow.
    #[test]
    fn the_car_cube_goes_after_the_smoke_and_before_the_reflections() {
        let mut hold = FrameHold::default();
        hold.set_own_cost(Thing::CarCube, Some(1.5));
        let mut order = Vec::new();
        while let Some(thing) = hold.next() {
            order.push(thing);
            hold.set(thing, true);
        }
        assert_eq!(
            order,
            [
                Thing::Smoke,
                Thing::Smoke,
                Thing::Smoke,
                Thing::CarCube,
                Thing::Reflections,
                Thing::Shadow
            ]
        );
        assert!(!hold.car_cube() && !hold.reflections() && !hold.shadow());
        // Untimed (no cube drawn), it is not offered.
        let mut hold = FrameHold::default();
        hold.smoke = SMOKE_STEPS;
        assert_eq!(hold.next(), Some(Thing::Reflections));
    }

    /// The sky's glow goes after the reflections and before the shadow, only
    /// where it is drawn, and comes back at once where it is not, on trial
    /// or kept.
    #[test]
    fn the_skys_glow_goes_only_where_it_is_drawn() {
        let mut hold = FrameHold::default();
        hold.smoke = SMOKE_STEPS;
        hold.set(Thing::Reflections, true);
        assert_eq!(hold.next(), Some(Thing::Shadow));
        hold.offer(Thing::HorizonFog, true);
        assert_eq!(hold.next(), Some(Thing::HorizonFog));
        for _ in 0..90 {
            hold.step(50.0, 0.02, true);
        }
        assert!(!hold.horizon_fog() && hold.on_trial(), "{}", hold.note());
        assert_eq!(hold.level(), SMOKE_STEPS + 2);
        hold.offer(Thing::HorizonFog, false);
        assert!(hold.horizon_fog() && !hold.on_trial());
        assert_eq!(hold.next(), Some(Thing::Shadow));
        // Kept, and given back out of the restores' order.
        hold.offer(Thing::HorizonFog, true);
        hold.set(Thing::HorizonFog, true);
        hold.kept = vec![Thing::Reflections, Thing::HorizonFog];
        hold.offer(Thing::HorizonFog, true);
        assert!(!hold.horizon_fog());
        hold.offer(Thing::HorizonFog, false);
        assert!(hold.horizon_fog());
        assert_eq!(hold.kept, [Thing::Reflections]);
        // The coronas' trails: right after the smoke, while they are drawn.
        let mut hold = FrameHold::default();
        hold.set_own_cost(Thing::CarCube, Some(1.5));
        hold.offer(Thing::LightTrails, true);
        assert_eq!(hold.next(), Some(Thing::Smoke));
        hold.smoke = SMOKE_STEPS;
        assert_eq!(hold.next(), Some(Thing::LightTrails));
        hold.set(Thing::LightTrails, true);
        assert!(!hold.light_trails() && hold.next() == Some(Thing::CarCube));
        assert_eq!(hold.level(), SMOKE_STEPS + 1);
        hold.offer(Thing::LightTrails, false);
        assert!(hold.light_trails());
    }

    /// An intro's crowd goes first while it draws and pays, comes back the
    /// moment the intro ends, and is never offered without one.
    #[test]
    fn the_intros_crowd_goes_first_and_comes_back_with_its_end() {
        let mut hold = FrameHold::default();
        let sag = |hold: &mut FrameHold| {
            for _ in 0..60 {
                hold.step(50.0, 1.0 / 20.0, true);
            }
        };
        hold.set_own_cost(Thing::Crowd, Some(15.0));
        sag(&mut hold);
        assert!(!hold.crowd(), "{}", hold.note());
        assert!(hold.smoke(), "the crowd first");
        hold.set_own_cost(Thing::Crowd, None);
        assert!(hold.crowd(), "back with the intro's end");
        assert!(!hold.kept.contains(&Thing::Crowd));
        // No intro: the smoke is the first again.
        let mut hold = FrameHold::default();
        sag(&mut hold);
        assert!(hold.crowd());
        assert!(!hold.smoke() || hold.smoke_share() < 1.0, "{}", hold.note());
    }

    /// Run 0355: paused in a race's countdown after its intro was skipped,
    /// the crowd still drawn at 25 ms of a 61 ms frame and the racers just
    /// moved to D. Stepped by game time (0 while frozen) the hold never
    /// moved in 108 s; stepped by the frames' own time it waits out the
    /// racers' move and the sag, then sheds the crowd, and a pause that runs
    /// light again gives it back as the drive would.
    #[test]
    fn a_pause_over_a_heavy_scene_sheds_the_crowd() {
        let frame_s = 0.061;
        let mut hold = FrameHold::default();
        let mut racers = RacerDetail::default();
        hold.set_own_cost(Thing::Crowd, Some(25.1));
        racers.bias = RACER_BIAS_MOST;
        hold.frame_moved();
        // The old clock: a frozen frame's game time is 0.
        for _ in 0..1800 {
            hold.step(61.0, 0.0, true);
            racers.step(61.0, 0.0, true, &mut hold);
        }
        assert!(hold.crowd() && hold.level() == 0);
        // The frame's own time.
        let mut shed_after = None;
        for frame in 1..=200 {
            hold.step(61.0, frame_s, true);
            racers.step(61.0, frame_s, true, &mut hold);
            if !hold.crowd() {
                shed_after = Some(frame as f32 * frame_s);
                break;
            }
        }
        let shed_after = shed_after.expect("the crowd shed under the pause");
        // The racers' move settled (2.5 s), then the sag held (1.5 s).
        assert!(shed_after <= TRIAL_S + DROP_AFTER_S + 0.5, "{shed_after}");
        assert!(
            hold.note().contains("crowd shed and kept"),
            "{}",
            hold.note()
        );
        assert!(hold.smoke(), "the crowd first, nothing else");
        // The pause at 28 fps: nothing more goes, nothing comes back.
        for _ in 0..600 {
            hold.step(36.0, 0.036, true);
        }
        assert!(!hold.crowd() && hold.level() == 1, "{}", hold.note());
        // Light again (a page over less of the world): back after the delay.
        for _ in 0..400 {
            hold.step(25.0, 0.025, true);
        }
        assert!(hold.crowd(), "{}", hold.note());
    }

    /// A timed thing is weighed by its own cost, with no trial: the cube's
    /// 3.7 ms pays and is shed and kept at once; at 0.2 ms it stays on and
    /// the next thing, the shadow, goes on trial instead.
    #[test]
    fn a_timed_thing_is_weighed_by_its_own_cost() {
        let sag = |hold: &mut FrameHold| {
            let mut changed = Vec::new();
            for _ in 0..200 {
                changed.extend(hold.step(50.0, 0.02, true));
                if !changed.is_empty() {
                    break;
                }
            }
            changed
        };
        let mut hold = FrameHold::default();
        hold.smoke = SMOKE_STEPS;
        hold.set_own_cost(Thing::Reflections, Some(3.7));
        assert_eq!(sag(&mut hold), vec![SMOKE_STEPS + 1]);
        assert!(!hold.reflections() && !hold.on_trial());
        assert_eq!(hold.kept, vec![Thing::Reflections]);

        let mut hold = FrameHold::default();
        hold.smoke = SMOKE_STEPS;
        hold.set_own_cost(Thing::Reflections, Some(0.2));
        assert!(sag(&mut hold).iter().all(|&level| level == SMOKE_STEPS + 1));
        assert!(hold.reflections(), "kept on");
        assert!(!hold.shadow() && hold.on_trial(), "the shadow tried");
    }

    /// A scene whose frame costs `base` and each thing what it adds.
    #[derive(Clone, Copy)]
    struct Scene {
        base: f32,
        smoke: f32,
        reflections: f32,
        shadow: f32,
    }

    impl Scene {
        fn frame_ms(&self, hold: &FrameHold) -> f32 {
            self.base
                + self.smoke * hold.smoke_share()
                + if hold.reflections() {
                    self.reflections
                } else {
                    0.0
                }
                + if hold.shadow() { self.shadow } else { 0.0 }
        }
    }

    /// Runs `seconds` of `scene` at its own frame rate; the levels it moved
    /// to.
    fn run(hold: &mut FrameHold, scene: Scene, seconds: f32) -> Vec<u8> {
        let mut changes = Vec::new();
        let mut t = 0.0;
        while t < seconds {
            let frame_ms = scene.frame_ms(hold);
            let dt = frame_ms / 1000.0;
            if let Some(level) = hold.step(frame_ms, dt, true) {
                changes.push(level);
            }
            t += dt;
        }
        changes
    }

    /// The CPU's frame, each thing a real cost: shed in order and kept;
    /// back in the reverse order once the frames recover; a hitch takes
    /// nothing.
    #[test]
    fn what_pays_is_shed_in_order_and_restored_in_reverse() {
        let heavy = Scene {
            base: 42.0,
            smoke: 6.0,
            reflections: 4.0,
            shadow: 2.0,
        };
        let mut hold = FrameHold::default();
        let light = Scene {
            base: 20.0,
            smoke: 0.0,
            reflections: 0.0,
            shadow: 0.0,
        };
        assert!(run(&mut hold, light, 3.0).is_empty());
        assert_eq!(hold.step(200.0, 0.2, true), None);
        assert!(run(&mut hold, light, 3.0).is_empty());
        assert_eq!(hold.level(), 0);
        // 54 ms: everything goes, a trial apart, and stays.
        assert_eq!(run(&mut hold, heavy, 25.0), vec![1, 2, 3, 4, 5]);
        assert!(!hold.smoke() && !hold.reflections() && !hold.shadow());
        assert!(hold.note().starts_with("shadow kept"), "{}", hold.note());
        // Plenty to spare: back in the reverse order.
        assert_eq!(run(&mut hold, light, 30.0), vec![4, 3, 2, 1, 0]);
        assert!(hold.smoke() && hold.reflections() && hold.shadow());
        // Off: everything back at once.
        assert_eq!(run(&mut hold, heavy, 2.3), vec![1]);
        assert_eq!(hold.step(45.0, 0.02, false), Some(0));
    }

    /// The GPU's frame (runs 0079 to 0085): nothing shed takes anything
    /// off it, so each thing is tried, given back and left alone, and the
    /// frame keeps everything it has.
    #[test]
    fn what_does_not_pay_comes_back_and_is_left_alone() {
        let gpu = Scene {
            base: 44.0,
            smoke: 0.0,
            reflections: 0.0,
            shadow: 0.0,
        };
        let mut hold = FrameHold::default();
        let changes = run(&mut hold, gpu, 30.0);
        assert_eq!(changes, vec![1, 0, 1, 0, 1, 0]);
        assert_eq!(hold.level(), 0);
        assert!(hold.smoke() && hold.reflections() && hold.shadow());
        // Left alone: nothing more is tried for a minute.
        assert!(run(&mut hold, gpu, 20.0).is_empty());
    }

    /// Only the reflections cost: the smoke is tried and given back, the
    /// reflections shed and kept.
    #[test]
    fn only_the_thing_that_pays_stays_shed() {
        let reflective = Scene {
            base: 38.0,
            smoke: 0.0,
            reflections: 6.0,
            shadow: 0.0,
        };
        let mut hold = FrameHold::default();
        assert_eq!(run(&mut hold, reflective, 12.0), vec![1, 0, 1]);
        assert!(hold.smoke() && !hold.reflections() && hold.shadow());
        assert!(run(&mut hold, reflective, 10.0).is_empty());
    }

    /// A thing that sags the frames again right after it came back waits
    /// twice as long the next time.
    #[test]
    fn a_relapse_doubles_the_wait() {
        let heavy = Scene {
            base: 38.0,
            smoke: 6.0,
            reflections: 0.0,
            shadow: 0.0,
        };
        let light = Scene {
            base: 20.0,
            smoke: 0.0,
            reflections: 0.0,
            shadow: 0.0,
        };
        let mut hold = FrameHold::default();
        assert_eq!(run(&mut hold, heavy, 4.5), vec![1]);
        assert_eq!(run(&mut hold, light, 6.0), vec![0]);
        assert_eq!(run(&mut hold, heavy, 4.5), vec![1]);
        // Five seconds of good frames no longer restore it; ten do.
        assert!(run(&mut hold, light, 6.0).is_empty());
        assert_eq!(run(&mut hold, light, 5.0), vec![0]);
    }

    /// Runs `seconds` of frames at `fps` through the racers' detail, the
    /// hold never shedding; the biases it moved to.
    fn trace(detail: &mut RacerDetail, fps: f32, seconds: f32) -> Vec<i32> {
        let frame_ms = 1000.0 / fps;
        let dt = frame_ms / 1000.0;
        let mut hold = FrameHold::default();
        let mut changes = Vec::new();
        let mut t = 0.0;
        while t < seconds {
            if let Some(bias) = detail.step(frame_ms, dt, true, &mut hold) {
                changes.push(bias);
            }
            t += dt;
        }
        changes
    }

    /// Under 25 a level each 1.5 s to D; over 30 a level back each 5 s.
    #[test]
    fn the_racers_coarsen_a_level_under_25_and_come_back_over_30() {
        let mut detail = RacerDetail::default();
        assert!(trace(&mut detail, 24.0, 1.45).is_empty());
        assert_eq!(trace(&mut detail, 24.0, 0.1), vec![1]);
        assert_eq!(
            detail.take_note().as_deref(),
            Some("racers +1, under 25 fps")
        );
        assert_eq!(detail.take_note(), None);
        assert_eq!(trace(&mut detail, 24.0, 1.5), vec![2]);
        assert_eq!(trace(&mut detail, 24.0, 1.5), vec![3]);
        // D is the least: the racers are never taken away.
        assert!(trace(&mut detail, 24.0, 10.0).is_empty());
        assert_eq!(detail.bias(), RACER_BIAS_MOST);
        // Over 30: the smoothing crosses 30 within half a second, then 5 s
        // a level.
        assert!(trace(&mut detail, 40.0, 5.0).is_empty());
        assert_eq!(trace(&mut detail, 40.0, 1.0), vec![2]);
        assert!(detail
            .take_note()
            .is_some_and(|note| note == "racers +2, over 30 fps for 5 s"));
        assert_eq!(trace(&mut detail, 40.0, 5.1), vec![1]);
        assert_eq!(trace(&mut detail, 40.0, 5.1), vec![0]);
        assert!(trace(&mut detail, 40.0, 30.0).is_empty());
        assert_eq!(detail.bias(), 0);
    }

    /// Under 23 for 1.5 s: straight to D; and timed on its own, through a
    /// step under 25.
    #[test]
    fn the_racers_go_straight_to_d_under_23() {
        let mut detail = RacerDetail::default();
        assert!(trace(&mut detail, 20.0, 1.42).is_empty());
        assert_eq!(trace(&mut detail, 20.0, 0.1), vec![3]);
        assert_eq!(
            detail.take_note().as_deref(),
            Some("racers +3, under 23 fps")
        );
        assert_eq!(trace(&mut detail, 40.0, 6.0), vec![2]);
        // A sag from 25 to 20 fps: a level at 1.5 s under 25, then D at
        // 1.5 s under 23 rather than the next level 1.5 s on.
        let mut detail = RacerDetail::default();
        assert!(trace(&mut detail, 24.0, 1.0).is_empty());
        assert_eq!(trace(&mut detail, 20.0, 2.0), vec![1, 3]);
    }

    /// Between 25 and 30 nothing moves either way; a hitch is not a sag.
    #[test]
    fn the_racers_hold_between_25_and_30_and_through_a_hitch() {
        let mut detail = RacerDetail::default();
        assert!(trace(&mut detail, 27.0, 30.0).is_empty());
        // The smoothing takes half a second under 25 from 27.
        assert_eq!(trace(&mut detail, 24.0, 2.5), vec![1]);
        assert!(trace(&mut detail, 27.0, 30.0).is_empty());
        assert_eq!(detail.bias(), 1);
        let mut detail = RacerDetail::default();
        assert!(trace(&mut detail, 40.0, 3.0).is_empty());
        assert_eq!(
            detail.step(200.0, 0.2, true, &mut FrameHold::default()),
            None
        );
        assert!(trace(&mut detail, 40.0, 3.0).is_empty());
        assert_eq!(detail.bias(), 0);
    }

    /// A sag soon after a level came back doubles the wait for the next,
    /// as the hold's restores; half a minute without one, 5 s again.
    #[test]
    fn a_racers_relapse_doubles_the_wait() {
        let mut detail = RacerDetail::default();
        assert_eq!(trace(&mut detail, 24.0, 1.6), vec![1]);
        assert_eq!(trace(&mut detail, 40.0, 6.0), vec![0]);
        assert_eq!(trace(&mut detail, 24.0, 3.0), vec![1]);
        assert!(trace(&mut detail, 40.0, 6.0).is_empty());
        assert_eq!(trace(&mut detail, 40.0, 5.0), vec![0]);
        assert!(trace(&mut detail, 40.0, 31.0).is_empty());
        assert_eq!(trace(&mut detail, 24.0, 3.0), vec![1]);
        assert_eq!(trace(&mut detail, 40.0, 6.0), vec![0]);
    }

    /// Off: R6's levels at once, with a note; a menu's frames (no game
    /// time) move nothing; the hold's own switch is not this one's.
    #[test]
    fn the_racers_switch_and_the_menus() {
        let mut detail = RacerDetail::default();
        assert_eq!(trace(&mut detail, 20.0, 1.6), vec![3]);
        let mut hold = FrameHold::default();
        assert_eq!(detail.step(50.0, 0.0, true, &mut hold), None);
        for _ in 0..200 {
            assert_eq!(detail.step(20.0, 0.0, true, &mut hold), None);
        }
        assert_eq!(detail.bias(), 3);
        assert_eq!(detail.step(50.0, 0.02, false, &mut hold), Some(0));
        assert_eq!(detail.bias(), 0);
        assert!(detail.take_note().is_some_and(|note| note.contains("off")));
        assert_eq!(detail.step(50.0, 0.02, false, &mut hold), None);
        assert!(detail.take_note().is_none());
        // The hold off leaves the racers' detail running.
        let mut hold = FrameHold::default();
        let mut detail = RacerDetail::default();
        let mut moved = Vec::new();
        for _ in 0..40 {
            hold.step(50.0, 0.05, false);
            moved.extend(detail.step(50.0, 0.05, true, &mut hold));
        }
        assert_eq!(moved, vec![3]);
        assert_eq!(hold.level(), 0);
    }

    /// Runs `seconds` of `scene` with the racers' detail beside the hold,
    /// stepped as `main.rs` steps them, each level of bias taking `racer`
    /// milliseconds off the frame; each note with its time. The turns are
    /// checked on the way: the racers never move while a thing is on
    /// trial, and no thing goes within [`TRIAL_S`] of their move.
    fn run_both(
        hold: &mut FrameHold,
        detail: &mut RacerDetail,
        scene: Scene,
        racer: f32,
        seconds: f32,
    ) -> Vec<(f32, String)> {
        let mut notes = Vec::new();
        let mut moved_at = f32::NEG_INFINITY;
        let mut t = 0.0;
        while t < seconds {
            let frame_ms = scene.frame_ms(hold) - racer * detail.bias() as f32;
            let dt = frame_ms / 1000.0;
            let was_on_trial = hold.on_trial();
            hold.step(frame_ms, dt, true);
            if !was_on_trial && hold.on_trial() {
                assert!(
                    t - moved_at >= TRIAL_S - 1e-3,
                    "a thing shed {:.2} s after the racers moved",
                    t - moved_at
                );
            }
            let on_trial = hold.on_trial();
            if detail.step(frame_ms, dt, true, hold).is_some() {
                assert!(!on_trial, "the racers moved during a trial at {t:.2} s");
                moved_at = t;
            }
            notes.extend(hold.take_note().map(|note| (t, note)));
            notes.extend(detail.take_note().map(|note| (t, note)));
            t += dt;
        }
        notes
    }

    /// The GPU's frame, which the smoke does not touch, and 3 ms off it a
    /// racers' level: the racers wait out the smoke's trial, so the trial
    /// weighs its own nothing and gives the smoke back, and the racers'
    /// level is theirs, taken on the frame the trial is weighed.
    #[test]
    fn a_trial_weighs_only_its_own_thing() {
        let gpu = Scene {
            base: 42.0,
            smoke: 0.0,
            reflections: 0.0,
            shadow: 0.0,
        };
        let mut hold = FrameHold::default();
        let mut detail = RacerDetail::default();
        let notes = run_both(&mut hold, &mut detail, gpu, 3.0, 20.0);
        let said: Vec<&str> = notes.iter().map(|(_, note)| note.as_str()).collect();
        assert_eq!(
            said,
            vec![
                "smoke shed, on trial",
                "smoke back, it saved 0.0 ms; left alone 60 s",
                "racers +1, under 25 fps",
            ]
        );
        assert_eq!(notes[1].0, notes[2].0);
        assert_eq!(hold.level(), 0);
        assert!(hold.smoke());
        assert_eq!(detail.bias(), 1);
    }

    /// Both pay, the smoke 2 ms a step and the racers 2 ms a level, under
    /// 23 fps: every trial is credited its own 2 ms, never the racers' 6.
    #[test]
    fn the_racers_and_the_hold_take_turns() {
        let heavy = Scene {
            base: 45.0,
            smoke: 6.0,
            reflections: 0.0,
            shadow: 0.0,
        };
        let mut hold = FrameHold::default();
        let mut detail = RacerDetail::default();
        let notes = run_both(&mut hold, &mut detail, heavy, 2.0, 30.0);
        let said: Vec<&str> = notes.iter().map(|(_, note)| note.as_str()).collect();
        assert_eq!(
            said,
            vec![
                "smoke shed, on trial",
                "smoke kept: 2.0 ms",
                "racers +3, under 23 fps",
                "smoke shed, on trial",
                "smoke kept: 2.0 ms",
                "smoke shed, on trial",
                "smoke kept: 2.0 ms",
            ]
        );
        assert!(!hold.smoke());
        assert_eq!(detail.bias(), RACER_BIAS_MOST);
    }

    /// The racers' switch off while a thing is on trial: the trial, which
    /// could no longer tell its gain, is called off, its thing back
    /// untried and not left alone; the sag sheds it again once the frame
    /// has settled.
    #[test]
    fn the_racers_off_calls_a_trial_off() {
        let heavy = Scene {
            base: 45.0,
            smoke: 6.0,
            reflections: 0.0,
            shadow: 0.0,
        };
        let mut hold = FrameHold::default();
        let mut detail = RacerDetail::default();
        let mut frames = 0;
        while !(hold.on_trial() && detail.bias() > 0) {
            let frame_ms = heavy.frame_ms(&hold) - 2.0 * detail.bias() as f32;
            let dt = frame_ms / 1000.0;
            hold.step(frame_ms, dt, true);
            detail.step(frame_ms, dt, true, &mut hold);
            frames += 1;
            assert!(frames < 10_000);
        }
        assert_eq!(hold.level(), 2);
        hold.take_note();
        // In the pause menu: no game time.
        assert_eq!(detail.step(41.0, 0.0, false, &mut hold), Some(0));
        assert!(!hold.on_trial());
        assert_eq!(hold.level(), 1);
        assert_eq!(
            hold.take_note().as_deref(),
            Some("smoke back untried: the racers' detail moved")
        );
        assert!(run(&mut hold, heavy, 2.4).is_empty());
        assert_eq!(run(&mut hold, heavy, 3.6), vec![2]);
    }
}
