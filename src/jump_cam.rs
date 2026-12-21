//! The Jump Camera as the runtime drives it (item 56, research note N9, the
//! handover `n9_handover_spec.json`): the option, the trigger, the camera
//! and the return joined into one controller that a frame steps.
//!
//! One frame ([`JumpCam::step`], `0x604740`'s order):
//!
//! 1. the guard (`0x5EA360`): 0.4 time for 8 seconds of unscaled time,
//!    cancelling when it runs out;
//! 2. landing, checked first in modes 6 and 7: any wheel on the ground ends
//!    it (the player's mover is not the contact-forced full-physics branch);
//! 3. every eighth frame: in mode 6 the second phase, which cancels first
//!    (restoring the chase) and then, if the predicted switch time has
//!    passed, the one-second prediction shows more than half a second of
//!    air and the late gates hold, starts the phase-16 camera; in mode 0 the
//!    ordinary start: the curves of the option, the ballistic prediction and
//!    a recorded route segment.
//! 4. the view, from the placement and the car's progress along the route.
//!
//! A hard hit's camera wrecks the player's car while it plays
//! (`0x5A0107..0x5A012D`: every damage cell full and shown), and every end
//! of a mode 6 or 7 repairs it (`0x5FFECC..0x5FFEE8`), the ordinary jump's
//! landing included: [`DamageStep`], applied by [`apply_damage`]. A drift
//! has no Jump Camera (`0x89E7D9`, `0x890104`).
//!
//! The terrain, the route elements, the obstruction ray and the route
//! progress are the world's: [`World`]. The chase camera is retained (its rig
//! is not stepped while the jump camera shows) and comes back on a cancel.

use crate::jump_camera::{
    place15, place16, view, Placement, Request15, Section, ViewInputs, FRAMING_HORIZONTAL,
};
use crate::jump_flow::{
    admission, cancel, contact_entry, guard, late_gate, restore, retain, switch_time, Admission,
    Camera, ContactEntry, Guard, LateGate, Slots, GUARD_FACTOR, GUARD_SECONDS, STRENGTH_MIN,
};
use crate::jump_trigger::{
    predict, recorded_segment, start_gate, thresholds, Geometry, StartInputs, Terrain,
    COOLDOWN_SECONDS,
};

type V3 = [f32; 3];

/// The speed, m/s, from which a refused start is told (ours).
const REFUSALS_FROM: f64 = 20.0;

/// One route element ahead of the car, as R4's collection holds it: its
/// distance along the route (`+54`), its lane-0 transverse endpoints
/// (`0x4122C0`) and the two points 2 m outside the road's edges where the
/// camera may stand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RouteElement {
    pub distance: f32,
    pub section: Section,
    pub side_a: V3,
    pub side_b: V3,
}

/// What the camera asks of the world.
pub trait World {
    fn terrain(&self) -> &dyn Terrain;
    /// The recorded route ahead of the car: the human controller's
    /// collection from its first element at or ahead of the car
    /// (`0x5F1EE0`, `0x4198C0` flag 1), as far as it reaches.
    fn route(&self, car: &CarState) -> Option<Vec<RouteElement>>;
    /// `0x5E7ED0`: something between the car and the eye.
    fn blocked(&self, from: V3, to: V3) -> bool;
    /// The car's progress along the route, 0 to 1 (`car + 8F8`; 0 off any
    /// route).
    fn progress(&self) -> f32;
}

/// The player's car as the trigger reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarState {
    pub position: V3,
    pub velocity: V3,
    pub speed: f32,
    /// `car + 424`: the wheels in contact.
    pub contacts: u32,
    /// The mean of the four wheels' lowest points (`jump_trigger`).
    pub support_origin: V3,
    pub geometry: Geometry,
}

/// What a frame gives the controller.
pub struct Frame<'a> {
    /// The race or game clock's ticks (`86518C`, 4000 a second).
    pub now: u32,
    pub frame: i32,
    /// Seconds of unscaled time since the last frame.
    pub dt: f32,
    /// The option (`jump_options`): 0 off, 127.5 on.
    pub option: f32,
    /// `890118 == 4`, and not two players.
    pub playing: bool,
    pub car: CarState,
    pub world: &'a dyn World,
    /// The frame's hardest hit between the player's car and another car
    /// that latched the car's crash state (`car_contact::Heavy::heavy`:
    /// `0x59FC71..0x59FC96`), 0 with none; it may start the camera
    /// (`0x5A0085`).
    pub contact: f32,
    /// `0x89E7D9` or `0x890104`: a drift race or the drift test run, which
    /// has no Jump Camera (`0x604BB3`, `0x6022E0`, `0x5A0085`).
    pub drift: bool,
}

/// What the camera does to the player's damage (`car_damage`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageStep {
    /// `0x5FFECC..0x5FFEE8`: a mode 6 or 7 ended, its car's damage repaired
    /// (`0x637D70`) and hidden (`0x63A4B0(0)`).
    Repair,
    /// `0x5A0107..0x5A012D`: the hard-hit start admitted, every cell full
    /// (`0x637D30`) and shown (`0x63A4B0(1)`).
    Fill,
}

/// The steps applied in order: a repair, or a fill and then shown. The
/// bursts they show.
pub fn apply_damage(
    steps: &[DamageStep],
    damage: &mut crate::car_damage::Damage,
    enabled: bool,
) -> Vec<crate::car_damage::Burst> {
    let mut bursts = Vec::new();
    for step in steps {
        match step {
            DamageStep::Repair => damage.repair(enabled),
            DamageStep::Fill => {
                bursts.extend(damage.fill(enabled));
                bursts.extend(damage.activate(true, enabled));
            }
        }
    }
    bursts
}

/// The camera the frame asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub eye: V3,
    pub look: V3,
    /// The stored angle in degrees (the word over 182.0444).
    pub fov_degrees: f32,
}

/// A frame's result.
#[derive(Clone, Debug, PartialEq)]
pub struct Out {
    /// The game's time scale for the next frame (1 normally, 0.4 in a jump).
    pub time_scale: f32,
    /// The jump camera's shot, when it is the one showing.
    pub shot: Option<Shot>,
    pub events: Vec<String>,
    /// `0x5A010D`: this frame's hard hit admitted its camera, which asks
    /// for the streamed crash (`0x486130`).
    pub crash: bool,
    /// The player's damage, in the frame's order of events.
    pub damage: Vec<DamageStep>,
}

/// The controller.
#[derive(Clone, Debug, PartialEq)]
pub struct JumpCam {
    /// 0 none, 6 the first camera, 7 the second.
    pub mode: u8,
    /// The last ordinary start's stamp (`player + 80`) and the second
    /// phase's (`+84`).
    pub start_stamp: u32,
    pub phase_stamp: u32,
    /// `car + 544`: when the first phase may give way to the second.
    pub switch_time: f32,
    /// `player + 298`: the greatest height reached while falling.
    pub stored_z: f32,
    pub guard: Option<Guard>,
    pub slots: Slots,
    placement: Option<Placement>,
    /// The recorded elements the first camera was placed from.
    elements: Vec<RouteElement>,
    /// A refused start told once an airborne stretch (ours, for the run
    /// log: runs 0165's three jumps with no camera said nothing why).
    told: bool,
    /// Started by a hit (`0x5A0085`): the car is the contact-forced
    /// full-physics branch, which lands only with four wheels down and the
    /// stamp older than half a second (`jump_flow::update`).
    forced: bool,
    /// A hard hit admitted its camera this frame: the crash asked.
    crash: bool,
    /// The damage steps not yet reported.
    damage: Vec<DamageStep>,
}

impl Default for JumpCam {
    fn default() -> Self {
        Self {
            mode: 0,
            start_stamp: 0,
            phase_stamp: 0,
            switch_time: 99.0,
            stored_z: 0.0,
            guard: None,
            slots: Slots {
                current: Some(Camera::Chase1),
                retained: None,
                older: None,
            },
            placement: None,
            elements: Vec::new(),
            told: false,
            forced: false,
            crash: false,
            damage: Vec::new(),
        }
    }
}

impl JumpCam {
    pub fn active(&self) -> bool {
        self.mode == 6 || self.mode == 7
    }

    /// Ends everything without the cancel's events: a shop, a cutscene, the
    /// intro or a queued placement took the camera. Whether it ended a mode
    /// 6 or 7, which the caller repairs as `0x5FFE70` would (ours: the port
    /// ends the camera there).
    pub fn reset(&mut self) -> bool {
        let ended = self.active();
        *self = Self {
            start_stamp: self.start_stamp,
            phase_stamp: self.phase_stamp,
            ..Self::default()
        };
        ended
    }

    /// `0x5FFE70`, called by the reset (`car_reset`) and by the race's
    /// close (`0x60AAA0`, `0x60AB40..0x60AB56`): a mode 6 or 7 ended and the
    /// chase restored; nothing in mode 0. The events, for the log, and the
    /// repair.
    pub fn cancel(&mut self, why: &'static str) -> (Vec<String>, Vec<DamageStep>) {
        let mut events = Vec::new();
        if self.active() {
            self.end(&mut events, why);
        }
        (events, std::mem::take(&mut self.damage))
    }

    /// A reset's `0x5FFE70(1)` (N38, `car_reset`), before the car is
    /// placed.
    pub fn cancel_for_reset(&mut self) -> (Vec<String>, Vec<DamageStep>) {
        self.cancel("reset")
    }

    /// The game's time scale: the guard's factor while it runs.
    pub fn time_scale(&self) -> f32 {
        self.guard.as_ref().map_or(1.0, |g| g.factor)
    }

    /// `0x5FFE70`: ends the mode, restores the chase and repairs the
    /// player's damage (`0x5FFECC..0x5FFEE8`).
    fn end(&mut self, events: &mut Vec<String>, why: &str) {
        let c = cancel(self.mode, 4, 0, 0);
        events.push(format!("cancel {why}"));
        events.extend(c.events.iter().map(|e| e.to_string()));
        let (slots, restored) = restore(self.slots, false, 3, 0);
        self.slots = slots;
        events.extend(restored);
        self.mode = 0;
        self.guard = None;
        self.placement = None;
        self.damage.push(DamageStep::Repair);
    }

    fn install_guard(&mut self) {
        self.guard = Some(Guard {
            remaining: GUARD_SECONDS,
            factor: GUARD_FACTOR,
            expired: false,
            events: Vec::new(),
            scaled_dt_wide: 0.0,
            scaled_dt_argument: 0.0,
        });
    }

    /// Steps one frame.
    pub fn step(&mut self, f: &Frame) -> Out {
        let mut events = Vec::new();
        // 1. The unscaled guard.
        if let Some(g) = self.guard.as_ref() {
            let next = guard(g.remaining, f.dt, g.factor, true);
            let expired = next.expired;
            self.guard = (!expired).then_some(next);
            if expired && self.active() {
                self.end(&mut events, "guard");
            }
        }
        // 2. Landing.
        let landed = if self.forced {
            f.car.contacts >= 4
                && crate::jump_flow::age(f.now, self.start_stamp) > crate::jump_flow::LANDING_AGE
        } else {
            f.car.contacts > 0
        };
        if self.active() && landed {
            self.end(&mut events, "landing");
        }
        if f.car.contacts > 0 {
            self.told = false;
        }
        // A hard hit between two cars (`0x5A0085`, the contact's own
        // callback, not the sampled frames): the same first camera.
        if self.mode == 0 && f64::from(f.contact) >= STRENGTH_MIN {
            self.contact_start(f, &mut events);
        }
        // 3. The sampled frames.
        let sampled = f.frame.wrapping_add(3) % 8 == 0;
        if sampled {
            if self.mode == 6 {
                self.second_phase(f, &mut events);
            } else if self.mode == 0 && f.car.contacts == 0 {
                self.ordinary_start(f, &mut events);
            }
        }
        // 4. The view.
        let shot = self.shot(f);
        Out {
            time_scale: self.time_scale(),
            shot,
            events,
            crash: std::mem::take(&mut self.crash),
            damage: std::mem::take(&mut self.damage),
        }
    }

    fn late(&self, f: &Frame, stamp: u32) -> LateGate {
        LateGate {
            option: f.option,
            stamp,
            state: if f.playing { 4 } else { 0 },
            count: 1,
            drift: f.drift,
            other_busy: false,
        }
    }

    fn second_phase(&mut self, f: &Frame, events: &mut Vec<String>) {
        if f.car.velocity[2] < 0.0 && f.car.position[2] > self.stored_z {
            self.stored_z = f.car.position[2];
        }
        let seconds = f64::from(f.now as i32) * f64::from(crate::jump_trigger::STAMP_SCALE);
        // The contact-forced full-physics car switches once the stamp is
        // three seconds old; any other at the predicted switch time.
        let due = if self.forced {
            crate::jump_flow::age(f.now, self.start_stamp) > crate::jump_flow::PHASE_AGE
        } else {
            seconds > f64::from(self.switch_time)
        };
        if !due {
            return;
        }
        events.push("phase boundary:5FFE70(0) before later tests".to_string());
        // The first camera's far point and framing, which the second takes.
        let (far, horizontal) = self
            .placement
            .as_ref()
            .map_or((f.car.position, -FRAMING_HORIZONTAL), |p| {
                (p.far, p.horizontal)
            });
        self.end(events, "phase");
        // The one-second prediction from the car as it is now; a count under
        // one leaves the option's factor as the air time.
        let factor = thresholds(f.option).factor;
        let prediction = predict(
            f.car.speed,
            1.0,
            f.car.support_origin,
            f.car.velocity,
            f.car.geometry,
            f.world.terrain(),
            true,
            (0.0, f32::from(factor)),
        );
        if f64::from(prediction.airtime) <= 0.5
            || !late_gate(f.now, &self.late(f, self.phase_stamp))
        {
            return;
        }
        self.phase_stamp = f.now;
        self.install_guard();
        let (slots, retained) = retain(self.slots, false, true, 16);
        self.slots = slots;
        events.extend(retained.iter().map(|e| e.to_string()));
        let ground = ground_at(f.world, far);
        let eye_probe = [far[0], far[1], far[2].max(self.stored_z)];
        let blocked = f.world.blocked(f.car.position, eye_probe);
        let placement = place16(far, self.stored_z, ground, horizontal, blocked);
        self.placement = Some(placement);
        self.mode = 7;
        events.push("phase16: stamp84=now, 5EA280(.4,8), 5F1FD0(16,retain), 58=7".to_string());
    }

    fn ordinary_start(&mut self, f: &Frame, events: &mut Vec<String>) {
        let t = thresholds(f.option);
        // The curves' horizon, a count of samples, and the early gates; the
        // route is asked only when the car could start.
        let prediction = predict(
            f.car.speed,
            t.horizon as f32,
            f.car.support_origin,
            f.car.velocity,
            f.car.geometry,
            f.world.terrain(),
            true,
            (0.0, f32::from(t.factor)),
        );
        let mut inputs = StartInputs {
            option: f.option,
            speed: f.car.speed,
            height: prediction.maximum,
            time: prediction.airtime,
            frame: f.frame,
            mode: self.mode,
            contacts: f.car.contacts,
            route: false,
            main_state: if f.playing { 4 } else { 0 },
            player_count: 1,
            stamp: self.start_stamp,
            now: f.now,
            drift: f.drift,
            ..StartInputs::default()
        };
        // The early gates first (they do not look at the route); then the
        // recorded route, which the start needs.
        let early = start_gate(&StartInputs {
            route: true,
            ..inputs
        });
        // A refusal at speed is told once an airborne stretch.
        let note = format!(
            "speed {:.1} of {:.1}, clearance {:.2} of {:.2}, air {:.2} of {:.2}",
            f.car.speed, t.speed, prediction.maximum, t.clearance, prediction.airtime, t.airtime
        );
        let mut refused = |why: String| {
            if !self.told && f64::from(f.car.speed) >= REFUSALS_FROM {
                self.told = true;
                events.push(format!("refused: {why} ({note})"));
            }
        };
        if !early.candidate {
            refused("the curves".to_string());
            return;
        }
        let Some(elements) = f.world.route(&f.car) else {
            refused("no recorded route".to_string());
            return;
        };
        let distances: Vec<f32> = elements.iter().map(|e| e.distance).collect();
        let segment = recorded_segment(&distances, 0, false);
        inputs.route = segment.ok;
        let start = start_gate(&inputs);
        if !start.start {
            refused(format!(
                "the route's segment {} ({} elements, {:.0} m) or the late gates",
                if segment.ok { "held" } else { "short" },
                elements.len(),
                distances.last().copied().unwrap_or(0.0)
                    - distances.first().copied().unwrap_or(0.0)
            ));
            return;
        }
        let Some(admitted) = self.admit(f, 6) else {
            if !self.told && f64::from(f.car.speed) >= REFUSALS_FROM {
                self.told = true;
                events.push(format!("refused: the admission ({note})"));
            }
            return;
        };
        events.extend(admitted);
        events.push(format!(
            "start: speed {:.1} clearance {:.2} air {:.2}",
            f.car.speed, prediction.maximum, prediction.airtime
        ));
        self.begin(f, elements, segment, prediction.airtime, events);
    }

    /// `0x5A0085` through `0x5A012D`: a hit of strength 30 or more between
    /// two dynamic cars, not in a drift, with a recorded route, admitted as
    /// a start (`0x6022E0(6, 0, 1, 1)`) and placed as the ordinary one is;
    /// once admitted it asks for the streamed crash (`0x5A0107..0x5A010D`,
    /// `0x486130`) and fills the player's damage, shown (`0x637D30`,
    /// `0x63A4B0(1)`).
    fn contact_start(&mut self, f: &Frame, events: &mut Vec<String>) {
        let elements = f.world.route(&f.car);
        let distances: Vec<f32> = elements.iter().flatten().map(|e| e.distance).collect();
        let segment = recorded_segment(&distances, 0, false);
        let entry = contact_entry(&ContactEntry {
            impulse: f.contact,
            dynamic_pair: true,
            kind: 1,
            flag900: false,
            mode: self.mode,
            route: elements.is_some() && segment.ok,
            drift: f.drift,
            admission: Admission {
                request: 6,
                arg2: 0,
                arg4: 1,
                stamp: self.start_stamp,
                now: f.now,
                option: f.option,
                state: if f.playing { 4 } else { 0 },
                count: 1,
                ..Admission::default()
            },
        });
        let Some(elements) = elements.filter(|_| entry.ok) else {
            return;
        };
        self.crash = true;
        // `0x5A0112..0x5A012D`: the ray-hit case, which keeps the chase
        // showing, still fills.
        self.damage.push(DamageStep::Fill);
        self.install_guard();
        events.extend(entry.events);
        let t = thresholds(f.option);
        let prediction = predict(
            f.car.speed,
            t.horizon as f32,
            f.car.support_origin,
            f.car.velocity,
            f.car.geometry,
            f.world.terrain(),
            true,
            (0.0, f32::from(t.factor)),
        );
        events.push(format!(
            "start: a hit of {:.1} at speed {:.1}, air {:.2}",
            f.contact, f.car.speed, prediction.airtime
        ));
        self.begin(f, elements, segment, prediction.airtime, events);
        self.forced = true;
    }

    /// The first camera placed beside the recorded route ahead, mode 6.
    fn begin(
        &mut self,
        f: &Frame,
        elements: Vec<RouteElement>,
        segment: crate::jump_trigger::Recorded,
        airtime: f32,
        events: &mut Vec<String>,
    ) {
        self.start_stamp = f.now;
        self.forced = false;
        self.switch_time = switch_time(f.now, airtime);
        self.stored_z = f.car.position[2];
        self.elements = elements;
        let end = segment.end;
        let first = segment.start;
        let near_index = if end - first > 4 { end - 2 } else { end } as usize;
        let far_index = (first + 2) as usize;
        let near = self.elements[near_index.min(self.elements.len() - 1)];
        let far = self.elements[far_index.min(self.elements.len() - 1)];
        let sections: Vec<Section> = self.elements.iter().map(|e| e.section).collect();
        let eye_guess = near.side_a;
        let ground = ground_at(f.world, eye_guess);
        let blocked = f.world.blocked(f.car.position, eye_guess);
        let placement = place15(&Request15 {
            car: f.car.position,
            velocity: f.car.velocity,
            near_a: near.side_a,
            near_b: near.side_b,
            far_a: far.side_a,
            far_b: far.side_b,
            sections: &sections,
            start: first,
            end,
            ground,
            ray_hit: blocked,
        });
        let (slots, retained) = retain(self.slots, false, true, 15);
        self.slots = slots;
        events.extend(retained.iter().map(|e| e.to_string()));
        if placement.actual_kind == 1 {
            // The ray hit: the factory builds the ordinary chase instead; the
            // mode and the slow time still begin.
            self.slots.current = Some(Camera::Chase1);
        }
        self.placement = Some(placement);
        self.mode = 6;
    }

    /// `0x6022E0`: the admission gates of a start (the same stamps).
    fn admit(&mut self, f: &Frame, request: u32) -> Option<Vec<String>> {
        let a = Admission {
            request,
            stamp: self.start_stamp,
            now: f.now,
            option: f.option,
            state: if f.playing { 4 } else { 0 },
            count: 1,
            drift: f.drift,
            ..Admission::default()
        };
        let out = admission(&a);
        out.ok.then(|| {
            self.install_guard();
            out.events
        })
    }

    fn shot(&self, f: &Frame) -> Option<Shot> {
        if !self.active() {
            return None;
        }
        let placement = self.placement.as_ref()?;
        if placement.actual_kind != 7 {
            return None;
        }
        let points = [placement.eye, placement.eye];
        let mut inputs = ViewInputs::new(
            &points,
            &placement.fov_points,
            f.world.progress(),
            f.car.position,
            placement.horizontal,
        );
        inputs.vertical = placement.vertical;
        let v = view(&inputs);
        Some(Shot {
            eye: v.eye,
            look: v.target,
            fov_degrees: f32::from(v.fov_word) / crate::jump_camera::FOV_WORD_SCALE,
        })
    }
}

/// The ground under a point as the placement reads it (`0x5E7E70`).
fn ground_at(world: &dyn World, p: V3) -> f32 {
    world.terrain().at(p).0 as f32
}

/// The cooldown in the stamp's seconds, for a caller that wants to show it.
pub const START_COOLDOWN: f64 = COOLDOWN_SECONDS;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jump_flow::{
        contact_entry, retain, update, ContactEntry, Slots, UpdateInputs, COOLDOWN_ORDINARY,
    };
    use crate::jump_trigger::{recorded_segment, Geometry};

    struct Flat;

    impl Terrain for Flat {
        fn at(&self, _: V3) -> (f64, V3) {
            (0.0, [0.0, 0.0, 1.0])
        }
    }

    /// A straight road along +x, 20 m between elements, 10 m each side.
    struct Road {
        blocked: bool,
        progress: f32,
    }

    impl World for Road {
        fn terrain(&self) -> &dyn Terrain {
            &Flat
        }

        fn route(&self, _: &CarState) -> Option<Vec<RouteElement>> {
            Some(
                [0.0f32, 20.0, 40.0, 60.0, 80.0]
                    .into_iter()
                    .map(|x| RouteElement {
                        distance: x,
                        section: ([x, -10.0], [x, 10.0]),
                        side_a: [x, -12.0, 0.0],
                        side_b: [x, 12.0, 0.0],
                    })
                    .collect(),
            )
        }

        fn blocked(&self, _: V3, _: V3) -> bool {
            self.blocked
        }

        fn progress(&self) -> f32 {
            self.progress
        }
    }

    const GEOM: Geometry = Geometry {
        rolling_a: 0.0,
        rolling_b: 0.0,
        mass: 1.0,
    };

    fn car(z: f32, contacts: u32) -> CarState {
        CarState {
            position: [0.0, 0.0, z],
            velocity: [40.0, 0.0, 0.0],
            speed: 40.0,
            contacts,
            support_origin: [0.0, 0.0, z],
            geometry: GEOM,
        }
    }

    fn frame<'a>(world: &'a Road, now: u32, number: i32, car: CarState) -> Frame<'a> {
        Frame {
            now,
            frame: number,
            dt: 0.016,
            option: 127.5,
            playing: true,
            car,
            world,
            contact: 0.0,
            drift: false,
        }
    }

    /// A jump from a ramp: the first camera starts on a sampled frame, slows
    /// the game, shows from beside the road; later the second takes over; a
    /// wheel on the ground ends it and the chase comes back.
    /// A hit of 30 or more between cars starts the first camera on any
    /// frame, the car on the ground (`0x5A0085`); a softer one does not.
    #[test]
    fn a_hard_hit_starts_the_first_camera() {
        let world = Road {
            blocked: false,
            progress: 0.0,
        };
        let mut jump = JumpCam::default();
        let soft = Frame {
            contact: 29.0,
            ..frame(&world, 100_000, 4, car(0.0, 4))
        };
        let out = jump.step(&soft);
        assert!(out.damage.is_empty() && !out.crash);
        assert_eq!(jump.mode, 0);
        let hard = Frame {
            contact: 35.0,
            ..frame(&world, 100_001, 4, car(0.0, 4))
        };
        let out = jump.step(&hard);
        assert_eq!(jump.mode, 6);
        assert!(out.crash);
        assert_eq!(out.damage, vec![DamageStep::Fill]);
        let mut damage = crate::car_damage::Damage::new(
            [-1.0, -1.0],
            [1.0, 1.0],
            [(crate::car_damage::PARTS[8].hash, [0.0, 0.0])],
        );
        assert_eq!(apply_damage(&out.damage, &mut damage, true).len(), 1);
        assert!(damage.active() && damage.sum() == 4096);
        assert!((out.time_scale - GUARD_FACTOR).abs() < 1e-6);
        assert!(out
            .events
            .iter()
            .any(|e| e.starts_with("start: a hit of 35.0")));
        // Four wheels down a quarter second on: still showing; past half a
        // second: landed.
        // (Off the sampled frames, where the second phase looks.)
        let out = jump.step(&frame(&world, 101_001, 6, car(0.0, 4)));
        assert!(out.damage.is_empty() && !out.crash);
        assert_eq!(jump.mode, 6);
        let out = jump.step(&frame(&world, 102_101, 7, car(0.0, 4)));
        assert_eq!(jump.mode, 0);
        assert_eq!(out.damage, vec![DamageStep::Repair]);
        apply_damage(&out.damage, &mut damage, true);
        assert!(!damage.active() && damage.sum() == 0);
    }

    /// The contact-forced camera in the air: the phase boundary three
    /// seconds after its start (the crash state's branch, `0x604D8C`)
    /// repairs.
    #[test]
    fn a_hit_in_the_air_repairs_at_the_phase_boundary() {
        let world = Road {
            blocked: false,
            progress: 0.0,
        };
        let mut jump = JumpCam::default();
        let hard = Frame {
            contact: 35.0,
            ..frame(&world, 100_000, 4, car(10.0, 0))
        };
        assert_eq!(jump.step(&hard).damage, vec![DamageStep::Fill]);
        assert_eq!(jump.mode, 6);
        let out = jump.step(&frame(&world, 113_000, 5, car(10.0, 0)));
        assert!(out.events.iter().any(|e| e.starts_with("phase boundary")));
        assert_eq!(out.damage, vec![DamageStep::Repair]);
    }

    /// A reset's cancel in mode 6 repairs; in mode 0 nothing. The shop's
    /// `reset` tells whether it ended a camera.
    #[test]
    fn a_reset_repairs_a_camera_it_ends() {
        let world = Road {
            blocked: false,
            progress: 0.0,
        };
        let mut jump = JumpCam::default();
        assert_eq!(jump.cancel_for_reset(), (Vec::new(), Vec::new()));
        assert!(!jump.reset());
        jump.step(&frame(&world, 100_000, 5, car(10.0, 0)));
        assert_eq!(jump.mode, 6);
        let (events, damage) = jump.cancel_for_reset();
        assert!(!events.is_empty());
        assert_eq!(damage, vec![DamageStep::Repair]);
        // Not reported again by the next frame.
        assert!(jump
            .step(&frame(&world, 100_001, 4, car(0.0, 4)))
            .damage
            .is_empty());
        jump.step(&frame(&world, 200_000, 5, car(10.0, 0)));
        assert_eq!(jump.mode, 6);
        assert!(jump.reset());
        assert_eq!(jump.mode, 0);
    }

    /// The race's close (`0x60AAA0`) ends a camera still showing and
    /// repairs; in mode 0 it does nothing.
    #[test]
    fn the_close_cancels_the_camera() {
        let world = Road {
            blocked: false,
            progress: 0.0,
        };
        let mut jump = JumpCam::default();
        assert_eq!(jump.cancel("close"), (Vec::new(), Vec::new()));
        jump.step(&frame(&world, 100_000, 5, car(10.0, 0)));
        assert_eq!(jump.mode, 6);
        let (events, damage) = jump.cancel("close");
        assert_eq!(events[0], "cancel close");
        assert_eq!(damage, vec![DamageStep::Repair]);
        assert_eq!(jump.mode, 0);
        assert_eq!(jump.time_scale(), 1.0);
        jump.step(&frame(&world, 200_000, 5, car(10.0, 0)));
        assert_eq!(jump.cancel_for_reset().0[0], "cancel reset");
    }

    /// A drift has no Jump Camera: neither a hard hit nor a jump starts
    /// one, and no damage comes out.
    #[test]
    fn a_drift_has_no_jump_camera() {
        let world = Road {
            blocked: false,
            progress: 0.0,
        };
        let mut jump = JumpCam::default();
        let hard = Frame {
            contact: 35.0,
            drift: true,
            ..frame(&world, 100_000, 4, car(0.0, 4))
        };
        let out = jump.step(&hard);
        assert_eq!(jump.mode, 0);
        assert!(out.damage.is_empty() && !out.crash);
        let jumped = Frame {
            drift: true,
            ..frame(&world, 100_001, 5, car(10.0, 0))
        };
        let out = jump.step(&jumped);
        assert_eq!(jump.mode, 0);
        assert!(out.damage.is_empty());
        jump.step(&frame(&world, 100_002, 5, car(10.0, 0)));
        assert_eq!(jump.mode, 6);
    }

    #[test]
    fn a_jump_runs_its_two_phases_and_lands() {
        let world = Road {
            blocked: false,
            progress: 0.0,
        };
        let mut jump = JumpCam::default();
        // An off-beat frame starts nothing; the sampled frame does.
        assert_eq!(
            jump.step(&frame(&world, 100_000, 4, car(10.0, 0))).shot,
            None
        );
        assert_eq!(jump.mode, 0);
        let out = jump.step(&frame(&world, 100_000, 5, car(10.0, 0)));
        assert_eq!(jump.mode, 6);
        assert!(!out.crash, "the crash is the hit's alone");
        assert_eq!(jump.slots.retained, Some(Camera::Chase1));
        assert_eq!(jump.slots.current, Some(Camera::Jump7));
        assert!((out.time_scale - GUARD_FACTOR).abs() < 1e-6);
        let shot = out.shot.expect("the first camera shows");
        // Beside the road, one metre up, looking at the car at 20 degrees.
        assert!(shot.eye[1].abs() > 10.0 && (shot.eye[2] - 1.0).abs() < 1e-3);
        assert!((shot.fov_degrees - 20.0).abs() < 0.1);
        assert!(jump.switch_time > 25.0);
        // In flight, before the switch time: nothing changes.
        let out = jump.step(&frame(&world, 100_100, 13, car(8.0, 0)));
        assert_eq!(jump.mode, 6);
        assert!(out.shot.is_some());
        // Past it, the second camera; the boundary's cancel repairs
        // (`0x604E83`).
        let out = jump.step(&frame(&world, 200_000, 21, car(6.0, 0)));
        assert_eq!(jump.mode, 7, "{:?}", out.events);
        assert_eq!(out.damage, vec![DamageStep::Repair]);
        assert_eq!(jump.slots.retained, Some(Camera::Chase1));
        assert!(out.shot.is_some() && out.time_scale < 1.0);
        // Landing ends it (`0x604A2B`), and repairs; the chase is the
        // current camera again.
        let out = jump.step(&frame(&world, 200_100, 22, car(0.5, 2)));
        assert_eq!(jump.mode, 0);
        assert_eq!(out.damage, vec![DamageStep::Repair]);
        assert_eq!(jump.slots.current, Some(Camera::Chase1));
        assert_eq!(out.time_scale, 1.0);
        assert!(out.shot.is_none());
    }

    #[test]
    fn the_guard_ends_the_camera_at_eight_unscaled_seconds() {
        let world = Road {
            blocked: false,
            progress: 0.0,
        };
        let mut jump = JumpCam::default();
        assert!(jump
            .step(&frame(&world, 100_000, 5, car(10.0, 0)))
            .damage
            .is_empty());
        assert_eq!(jump.mode, 6);
        let mut repaired = Vec::new();
        let mut seconds = 0.0f32;
        let mut now = 100_000u32;
        let mut number = 6;
        // Frames of a half second, never sampled to the switch, never landed.
        while jump.mode != 0 && seconds < 20.0 {
            let mut f = frame(&world, now, number, car(10.0, 0));
            f.dt = 0.5;
            // A frame that is not a sampled one.
            f.frame = 4;
            repaired = jump.step(&f).damage;
            seconds += 0.5;
            now += 1;
            number += 1;
        }
        assert_eq!(jump.mode, 0);
        assert!((seconds - 8.0).abs() <= 0.5, "{seconds}");
        assert_eq!(jump.time_scale(), 1.0);
        assert_eq!(repaired, vec![DamageStep::Repair]);
    }

    #[test]
    fn an_obstructed_eye_leaves_the_chase_but_starts_the_slow_time() {
        let world = Road {
            blocked: true,
            progress: 0.0,
        };
        let mut jump = JumpCam::default();
        let out = jump.step(&frame(&world, 100_000, 5, car(10.0, 0)));
        assert_eq!(jump.mode, 6);
        assert!(out.shot.is_none(), "the ordinary chase shows");
        assert!(out.time_scale < 1.0);
        assert_eq!(jump.slots.current, Some(Camera::Chase1));
    }

    #[test]
    fn the_option_off_or_a_short_hop_start_nothing() {
        let world = Road {
            blocked: false,
            progress: 0.0,
        };
        let mut off = JumpCam::default();
        let mut f = frame(&world, 100_000, 5, car(10.0, 0));
        f.option = 0.0;
        off.step(&f);
        assert_eq!(off.mode, 0);
        // On the ground (contacts), a slow car, a low hop.
        let mut jump = JumpCam::default();
        jump.step(&frame(&world, 100_000, 5, car(10.0, 2)));
        assert_eq!(jump.mode, 0);
        let mut slow = car(10.0, 0);
        slow.speed = 20.0;
        slow.velocity = [20.0, 0.0, 0.0];
        jump.step(&frame(&world, 100_000, 5, slow));
        assert_eq!(jump.mode, 0);
        jump.step(&frame(&world, 100_000, 5, car(0.5, 0)));
        assert_eq!(jump.mode, 0);
        // Two starts are five seconds apart.
        let mut again = JumpCam::default();
        again.step(&frame(&world, 100_000, 5, car(10.0, 0)));
        again.step(&frame(&world, 100_100, 13, car(0.5, 2)));
        assert_eq!(again.mode, 0);
        again.step(&frame(&world, 100_200, 21, car(10.0, 0)));
        assert_eq!(again.mode, 0);
        let later = 100_000 + (COOLDOWN_ORDINARY * 4000.0) as u32 + 8;
        again.step(&frame(&world, later, 29, car(10.0, 0)));
        assert_eq!(again.mode, 6);
    }
}
