//! The career's markers in free roam (item 177; research note N31,
//! `tools/research-next/NEXT.md` "N31 — Free-roam event marker",
//! `n31_handover_spec.json`, `n31_inventory_spec.json`,
//! `n31_vectors_spec.json`): over each kind of event's nearest zone within
//! 200 m of the car, the kind's icon turned to the eye and a ring rising
//! off the ground, out of the original's own emitters.
//!
//! - **The categories** (`0x605680`, the table at `0x802300`): twelve
//!   contexts, each a mode, a key type and an effect group's name. Mode 0
//!   takes the map keys' types 0 to 8 and 15 (`0x500DE0`,
//!   `career::key_type`): circuit, drag, Street X, drift, sprint, U.R.L.,
//!   a message's showcase, a special place's world challenge, SUV and DVD.
//!   Mode 1 (`XEE_GAME_TIP`) reads the career's `+0x600` list of zones and
//!   mode 2 (`XEE_BANK`) its `+0x800` list. A shop's key, types 9 to 14,
//!   has none: the shops' holograms are their own placements in the city's
//!   stream (`world_effects`).
//! - **The emitters**: `GLOBALB.BUN`'s 28 definitions (`0x35021`) whose
//!   group is a category's, and its 28 templates (`0x35020`), each
//!   category's list built by the group's hash (`0x48B8B0`): an icon
//!   (plane 0, turned to the eye; `MODE_ICON_*`, `ICON_*`), a ring (plane
//!   1, flat; `XE_RINGWAVEA`) and on four of them smoke (`SFX_SMOKE_B_CS`),
//!   the textures in `GLOBALB.BUN` and `InGameCommon.bun`.
//! - **A frame** (`0x605780`, from `0x60A211`): with the markers enabled
//!   (`0x8022F8`), in free roam (`0x89E7B0` 0, or 1 with no laps at
//!   `0x89E7BC`), a human player and a first car, every key (`0x500EE0`)
//!   goes to the first mode-0 category of its type, which keeps the zone
//!   whose centre is nearest the car in x and y, strictly within 200 m
//!   (`0x5F0C90`, `0x7A5734`; a tie keeps the earlier). Otherwise every
//!   context is cleared (`0x602220`). No map filter (`0x532C20`), won or
//!   stage gate: what the keys hold is what is marked.
//! - **A context's place** (`0x6054B0`): kept while the zone's x, y and
//!   height (`+0x14`) each stay within 0.001 of what it was made for
//!   (`0x43D190`, `0x3A83126F`); otherwise its clones are freed and made
//!   again: each template cloned (`0x48B830`), switched on (state 1), its
//!   matrix the identity at the zone's centre and height, the ground under
//!   the centre asked for when that height is 0 (`0x5E7E70`; none found,
//!   nothing made). The templates' authored places are not added.
//! - **The particles** are `world_effects`' (`0x491E50` emits within the
//!   definition's 300 m of a view, `0x492E10` moves and ages, `0x48BDF0`
//!   draws), the colour and size cubics (`0x4881D0`) read in the
//!   particle's age (`0x48C290`, [`normalized_age`]).
//! - **Hidden** (`0x501290`): a mode that hides them clears every context
//!   and disables them until it is left ([`Markers::set_hidden`]). The
//!   original's is the magazine shoot (`0x4CE9C0` in, `0x49A000` out),
//!   which this runtime does not have.
//!
//! Built at the world's start (`0x5FF604` calls `0x605680`) and dropped
//! with it (`0x605740`).

use crate::world_effects::{Definition, EffectQuad, Effects, Emitter, Placement};
use std::collections::HashMap;

/// `0x7A5734`: how near a zone's centre must be, x and y, strictly.
pub const SELECT_RADIUS: f32 = 200.0;
/// `0x6054B0`'s tolerance for a context's place (`0x3A83126F`).
pub const PLACE_TOLERANCE: f32 = f32::from_bits(0x3A83_126F);
/// The career's `+0x600` and `+0x800` lists' room (`0x605780` reads to
/// `+0x800` and `+0xC00`).
pub const TIP_SLOTS: usize = 128;
pub const BANK_SLOTS: usize = 256;
/// `0x89E7B0` in free roam.
pub const FREE_ROAM: u32 = 0;
/// What [`Markers::frame`] hands the gate for a race under way: the
/// port's races are the ordinary ones, which fail `0x605780`'s kind gate
/// (N31's contract, "hidden"); which value the original's race holds is
/// not read here.
pub const RACING: u32 = u32::MAX;

/// One row of `0x802300`: the context's mode, the key type it takes in
/// mode 0, and its effect group's name with that name's `bStringHash`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Category {
    pub mode: u32,
    pub key_type: u32,
    pub name: &'static str,
    pub group_hash: u32,
}

const fn category(mode: u32, key_type: u32, name: &'static str, group_hash: u32) -> Category {
    Category {
        mode,
        key_type,
        name,
        group_hash,
    }
}

/// `0x802300` to `0x802390`, twelve bytes a row: mode, key type, and a
/// pointer to the name (`0x7A538C` to `0x7A543C`).
pub const CATEGORIES: [Category; 12] = [
    category(0, 0, "XEE_EVENT_CIRCUIT", 0x94C8_56D4),
    category(0, 1, "XEE_EVENT_DRAG", 0xF3DC_733F),
    category(0, 2, "XEE_EVENT_STREET", 0x7FF1_2498),
    category(0, 3, "XEE_EVENT_DRIFT", 0x6F6A_FD5A),
    category(0, 4, "XEE_EVENT_SPRINT", 0x7FA8_D4C1),
    category(0, 5, "XEE_EVENT_URL", 0xF01E_3C54),
    category(0, 6, "XEE_SHOWCASE", 0xC599_CD3D),
    category(0, 15, "XEE_WORLD_CHALLENGE", 0x2018_5E8A),
    category(0, 7, "XEE_EVENT_SUV", 0xF01E_343F),
    category(0, 8, "XEE_DVD", 0x2FCC_E03E),
    category(1, 0, "XEE_GAME_TIP", 0x91CB_C946),
    category(2, 0, "XEE_BANK", 0x2967_777C),
];

/// What `0x605780` does with a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameAction {
    /// Nothing: no contexts, or no first car.
    Return,
    /// Every context cleared (`0x602220` over all twelve).
    ClearAll,
    /// The nearest zones chosen and the contexts placed.
    Select,
}

/// `0x605780`'s gate: the contexts made (`0x890130`), the markers enabled
/// (`0x8022F8`), the race's kind and laps (`0x89E7B0`, `0x89E7BC`), the
/// human players (`0x890080+0x14`) and the first car (`+0x1C`).
pub fn frame_gate(
    contexts: bool,
    enabled: bool,
    kind: u32,
    laps: u32,
    humans: i32,
    first_car: bool,
) -> FrameAction {
    if !contexts {
        return FrameAction::Return;
    }
    if !enabled || !(kind == 0 || (kind == 1 && laps == 0)) || humans < 1 {
        return FrameAction::ClearAll;
    }
    if first_car {
        FrameAction::Select
    } else {
        FrameAction::Return
    }
}

/// A zone a context can mark: its centre (`+0x04`, `+0x08`) and its height
/// (`+0x14`), the place `0x605780` hands `0x6054B0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarkerZone {
    pub centre: [f32; 2],
    pub height: f32,
}

/// A category's slot of `0x890020`: the zone chosen this frame and its
/// squared distance, stored as a float.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nearest {
    pub zone: Option<MarkerZone>,
    pub distance2: f32,
}

impl Default for Nearest {
    fn default() -> Self {
        Nearest {
            zone: None,
            distance2: 0.0,
        }
    }
}

/// The squared distance from `car` to a zone's centre in x and y, where it
/// is strictly within 200 m ([`Nearest::consider`]). A zone out of reach is
/// never marked, so what else it takes to be one need not be asked (ours,
/// item 62: until 2026-12-26 every tip zone of the city looked its message
/// up in the whole career's list, every frame).
pub fn in_reach(centre: [f32; 2], car: [f32; 2]) -> Option<f64> {
    let dx = f64::from(centre[0]) - f64::from(car[0]);
    let dy = f64::from(centre[1]) - f64::from(car[1]);
    let distance2 = dx * dx + dy * dy;
    (distance2 < f64::from(SELECT_RADIUS * SELECT_RADIUS)).then_some(distance2)
}

impl Nearest {
    /// `0x5F0C90`: takes `zone` when its centre is strictly within 200 m of
    /// `car` in x and y and the slot is empty or strictly farther. The x87
    /// keeps the sum wide against the stored float.
    pub fn consider(&mut self, zone: MarkerZone, car: [f32; 2]) -> bool {
        let Some(distance2) = in_reach(zone.centre, car) else {
            return false;
        };
        if self.zone.is_none() || distance2 < f64::from(self.distance2) {
            self.zone = Some(zone);
            self.distance2 = distance2 as f32;
            true
        } else {
            false
        }
    }
}

/// `0x43D190`: each component of `a` within `PLACE_TOLERANCE` of `b`'s.
pub fn retains(a: [f32; 3], b: [f32; 3]) -> bool {
    (0..3).all(|axis| (f64::from(a[axis]) - f64::from(b[axis])).abs() <= f64::from(PLACE_TOLERANCE))
}

/// `0x48C290`: a particle's age as a share of its life, from its time left
/// in 1024ths of a second (`+0x08`, signed 16 bits; `0x78A194` is 1024 and
/// `0x78D964` its reciprocal) and the definition's life (`+0x3C`).
pub fn normalized_age(life: f32, remaining: i16) -> f32 {
    let reciprocal = f64::from((1.0 / f64::from(life)) as f32);
    (1.0 - f64::from(remaining) * (1.0 / 1024.0) * reciprocal) as f32
}

/// Where an emitter at `at` with the identity's axes, as a clone stands,
/// gives birth with its box's random share at the middle: its offset
/// (`+0x60` to `+0x68`) added to the place (`0x491E50`'s birth,
/// `world_effects`). The icon's is 3.008 m over the ground, the ring's
/// 0.048 m.
pub fn nominal_origin(at: [f32; 3], emitter: &Emitter) -> [f32; 3] {
    std::array::from_fn(|axis| emitter.offset[axis] + at[axis])
}

/// One context (`0x30` bytes at `0x890130`).
#[derive(Clone, Debug, Default)]
struct Context {
    /// `+0x20`: the category's templates (`0x48B8B0`), each with its
    /// emitter's index.
    templates: Vec<(usize, Placement)>,
    /// `+0x00`: made.
    active: bool,
    /// `+0x10`: the place it was made for, as asked (a height of 0 kept).
    cached: [f32; 3],
    /// `+0x28`: its clones (`0x48B830`), keyed by their slot.
    clones: Vec<Placement>,
}

/// The twelve contexts and their particles.
pub struct Markers {
    contexts: Vec<Context>,
    effects: Effects,
    /// Each marker definition's name hash to its emitter's index.
    definitions: HashMap<u32, usize>,
    /// `0x8022F8`.
    enabled: bool,
}

impl Markers {
    /// The contexts from `GLOBALB.BUN`'s definitions and templates, all of
    /// them: the categories' groups pick theirs (`0x605680`).
    pub fn new(definitions: &[Definition], templates: &[Placement]) -> Self {
        let ours = definitions
            .iter()
            .filter(|definition| {
                CATEGORIES
                    .iter()
                    .any(|category| category.group_hash == definition.group_hash)
            })
            .cloned()
            .collect::<Vec<_>>();
        let mut index = HashMap::new();
        for (at, definition) in ours.iter().enumerate() {
            index.entry(definition.name_hash).or_insert(at);
        }
        let contexts = CATEGORIES
            .iter()
            .map(|category| Context {
                templates: templates
                    .iter()
                    .filter_map(|template| {
                        let &emitter = index.get(&template.definition)?;
                        (ours[emitter].group_hash == category.group_hash)
                            .then_some((emitter, *template))
                    })
                    .collect(),
                ..Context::default()
            })
            .collect();
        Markers {
            contexts,
            effects: Effects::new(&ours),
            definitions: index,
            enabled: true,
        }
    }

    pub fn definition_count(&self) -> usize {
        self.definitions.len()
    }

    pub fn template_count(&self) -> usize {
        self.contexts
            .iter()
            .map(|context| context.templates.len())
            .sum()
    }

    /// The categories with no template.
    pub fn empty_categories(&self) -> Vec<&'static str> {
        self.contexts
            .iter()
            .zip(CATEGORIES.iter())
            .filter(|(context, _)| context.templates.is_empty())
            .map(|(_, category)| category.name)
            .collect()
    }

    /// The textures the markers' emitters draw with.
    pub fn textures(&self) -> Vec<u32> {
        self.effects.textures()
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// The contexts made, each with its place.
    pub fn active(&self) -> impl Iterator<Item = (&'static str, [f32; 3])> + '_ {
        self.contexts
            .iter()
            .zip(CATEGORIES.iter())
            .filter(|(context, _)| context.active)
            .map(|(context, category)| (category.name, context.cached))
    }

    /// A context's clones, for the tests and the log.
    pub fn clones(&self, category: usize) -> &[Placement] {
        self.contexts
            .get(category)
            .map_or(&[][..], |context| &context.clones)
    }

    /// The emitter a marker definition decodes to.
    pub fn emitter(&self, definition: u32) -> Option<&Emitter> {
        self.effects.emitter(*self.definitions.get(&definition)?)
    }

    /// `0x501290`: hidden, every context cleared and the markers disabled
    /// (`0x6022A0`); shown again, enabled (`0x5F0C80`).
    pub fn set_hidden(&mut self, hidden: bool) {
        if hidden {
            for category in 0..self.contexts.len() {
                self.clear(category);
            }
            self.enabled = false;
        } else {
            self.enabled = true;
        }
    }

    /// One frame of `0x605780` for the first car at `car`: `keys` the map
    /// keys in their slots' order with each one's type (`0x500DE0`) and
    /// zone, `tips` and `banks` the career's `+0x600` and `+0x800` zones.
    /// `kind` and `laps` are the race's (`FREE_ROAM` in free roam,
    /// [`RACING`] in a race). `ground` finds the ground under a centre for
    /// a zone of height 0. Whether a context was made or cleared.
    pub fn frame(
        &mut self,
        kind: u32,
        laps: u32,
        car: [f32; 2],
        keys: &[(u8, MarkerZone)],
        tips: &[MarkerZone],
        banks: &[MarkerZone],
        ground: &mut dyn FnMut([f32; 2]) -> Option<f32>,
    ) -> bool {
        let before = self.state();
        match frame_gate(true, self.enabled, kind, laps, 1, true) {
            FrameAction::Return => {}
            FrameAction::ClearAll => {
                for category in 0..self.contexts.len() {
                    self.clear(category);
                }
            }
            FrameAction::Select => {
                let mut nearest = [Nearest::default(); CATEGORIES.len()];
                for &(key_type, zone) in keys {
                    if let Some(category) = CATEGORIES.iter().position(|category| {
                        category.mode == 0 && category.key_type == u32::from(key_type)
                    }) {
                        nearest[category].consider(zone, car);
                    }
                }
                for (category, row) in CATEGORIES.iter().enumerate() {
                    let list = match row.mode {
                        1 => &tips[..tips.len().min(TIP_SLOTS)],
                        2 => &banks[..banks.len().min(BANK_SLOTS)],
                        _ => continue,
                    };
                    for &zone in list {
                        nearest[category].consider(zone, car);
                    }
                }
                for (category, slot) in nearest.iter().enumerate() {
                    let placed = slot.zone.is_some_and(|zone| {
                        self.place(
                            category,
                            [zone.centre[0], zone.centre[1], zone.height],
                            ground,
                        )
                    });
                    if !placed {
                        self.clear(category);
                    }
                }
            }
        }
        self.state() != before
    }

    /// Each context's made flag and place.
    fn state(&self) -> [(bool, [u32; 3]); CATEGORIES.len()] {
        std::array::from_fn(|category| {
            self.contexts
                .get(category)
                .map_or((false, [0; 3]), |context| {
                    (context.active, context.cached.map(f32::to_bits))
                })
        })
    }

    /// `0x6054B0`: the context made at `at`, or kept there. False when the
    /// ground under a zone of height 0 is not found.
    fn place(
        &mut self,
        category: usize,
        at: [f32; 3],
        ground: &mut dyn FnMut([f32; 2]) -> Option<f32>,
    ) -> bool {
        if self.contexts[category].active {
            if retains(self.contexts[category].cached, at) {
                return true;
            }
            self.clear(category);
        }
        let context = &mut self.contexts[category];
        if !context.templates.is_empty() {
            let mut height = at[2];
            if height == 0.0 {
                match ground([at[0], at[1]]) {
                    Some(found) => height = found,
                    None => return false,
                }
            }
            let mut matrix = [[0.0f32; 4]; 4];
            for (axis, row) in matrix.iter_mut().enumerate() {
                row[axis] = 1.0;
            }
            matrix[3] = [at[0], at[1], height, 1.0];
            context.clones = context
                .templates
                .iter()
                .map(|&(_, template)| Placement {
                    state: 1,
                    matrix,
                    ..template
                })
                .collect();
        }
        context.cached = at;
        context.active = true;
        true
    }

    /// `0x602220`: a context's clones freed, their particles with them.
    fn clear(&mut self, category: usize) {
        let context = &mut self.contexts[category];
        if !context.active {
            return;
        }
        for slot in 0..context.clones.len() {
            self.effects.release((category, slot));
        }
        context.clones.clear();
        context.cached = [0.0; 3];
        context.active = false;
    }

    /// The clones' particles stepped `dt` seconds with the eye at `eye`.
    pub fn step(&mut self, dt: f32, eye: [f32; 3]) {
        let Markers {
            contexts,
            effects,
            definitions,
            ..
        } = self;
        effects.step(
            dt,
            eye,
            contexts
                .iter()
                .enumerate()
                .filter(|(_, context)| context.active)
                .flat_map(|(category, context)| {
                    context
                        .clones
                        .iter()
                        .enumerate()
                        .map(move |(slot, clone)| ((category, slot), clone))
                }),
            definitions,
        );
    }

    pub fn particle_count(&self) -> usize {
        self.effects.particle_count()
    }

    /// Display > Particle System (`world_effects::Effects::
    /// set_particle_system`): the icons and rings are born either way
    /// (`+0x21` 1), the smoke only with it on.
    pub fn set_particle_system(&mut self, on: bool) {
        self.effects.set_particle_system(on);
    }

    /// The share of the markers kept (ours). The main loop holds it at 1:
    /// the frame hold shed them with its smoke from 2026-11-09 until a
    /// ruling of 2026-11-11 (run 0251: neither the cash icons nor the race
    /// holograms are to be culled).
    pub fn set_retention(&mut self, share: f32) {
        self.effects.set_retention(share);
    }

    /// The particles as quads (`world_effects::Effects::quads`).
    pub fn quads(
        &self,
        eye: [f32; 3],
        right: [f32; 3],
        up: [f32; 3],
        forward: [f32; 3],
        pixel_scale: f32,
    ) -> Vec<EffectQuad> {
        self.effects.quads(eye, right, up, forward, pixel_scale)
    }

    /// The log's line: each context made, by its group's name, and where.
    pub fn describe(&self) -> String {
        let shown = self
            .active()
            .map(|(name, at)| {
                format!(
                    "{} ({:.0}, {:.0}, {:.1})",
                    name.trim_start_matches("XEE_"),
                    at[0],
                    at[1],
                    at[2]
                )
            })
            .collect::<Vec<_>>();
        if shown.is_empty() {
            "none".to_string()
        } else {
            shown.join(", ")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_ground(_: [f32; 2]) -> Option<f32> {
        None
    }

    /// A list with the zones out of reach left out gives the nearest the
    /// whole list gives, from anywhere, on the 200 m circle too.
    #[test]
    fn the_zones_in_reach_give_the_same_nearest() {
        let mut state = 0x2026_1226u32;
        let mut draw = |span: f32| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((state >> 8) as f32 / 16_777_216.0 - 0.5) * span
        };
        let mut zones: Vec<MarkerZone> = (0..56)
            .map(|_| MarkerZone {
                centre: [draw(2_000.0), draw(2_000.0)],
                height: 10.0,
            })
            .collect();
        zones.push(MarkerZone {
            centre: [SELECT_RADIUS, 0.0],
            height: 10.0,
        });
        let mut found = 0;
        for step in 0..2_000 {
            let car = if step == 0 {
                [0.0, 0.0]
            } else {
                [draw(2_400.0), draw(2_400.0)]
            };
            let nearest = |list: &mut dyn Iterator<Item = &MarkerZone>| {
                let mut slot = Nearest::default();
                for &zone in list {
                    slot.consider(zone, car);
                }
                (slot.zone, slot.distance2.to_bits())
            };
            let whole = nearest(&mut zones.iter());
            let near = nearest(
                &mut zones
                    .iter()
                    .filter(|zone| in_reach(zone.centre, car).is_some()),
            );
            assert_eq!(whole, near);
            found += usize::from(whole.0.is_some());
        }
        assert!(found > 500 && found < 2_000, "{found}");
    }
}
