//! The world's batches as the culls read them (ours, REPORT-cpu 2.10,
//! 2026-10-24). v74's runs spent 2 to 3.5 ms a frame culling the main
//! view and 4 to 5.5 ms on the car's reflection cube, three faces a frame,
//! each walking every resident batch: a `RetainedBatch` is about 100 bytes
//! with its two lists, and 39.5% of them are the other detail level's
//! (run 0200's records, `cullreplay`), which every cull steps over.
//!
//! So each record keeps, for each detail level, the batches it shows packed
//! into 28 bytes each ([`CullEntry`]), in the batches' order, and one sphere
//! holding every batch a sphere test decides, which the cube and the
//! rearview mirror test before the record's batches (the cube's tests a
//! face 3,194 to 1,623 along run 0200, the same 127 batches seen). The
//! picture is the same: the entries carry every field a cull reads, and
//! each view's test is one a sphere holding another passes whenever the one
//! inside does, the radius widened where a test's side planes weigh it
//! short ([`side_slack`]); the proofs are the tests here, over random
//! spheres. The main view gains 7% from the sphere and does not take it.
//!
//! The main view's batches come out one list a pass ([`Pass`]), the cutouts'
//! with their distances from the eye, which orders them ([`far_first`]).
//! Until 2026-12-26 they came out in one list, and every pass stepped over
//! the other passes' batches: runs 0434 to 0449's pass times put that at
//! about 0.5 us a batch in the backdrop's two sweeps, 0.4 in the opaque pass
//! and 0.1 in the added one, of 500 to 1,100 batches a frame, with the sort
//! and the log's triangle count reading every batch once more each.

use crate::view_cone::{far_row_placement, ViewCone};
use crate::world_semantics::WorldAlphaMode;

/// The pass of the frame that draws a batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Pass {
    Backdrop,
    Opaque,
    Cutout,
    Blend,
}

impl Pass {
    /// A batch's: distant scenery's own, else its alpha mode's.
    pub fn of(backdrop: bool, alpha_mode: u8) -> Self {
        if backdrop {
            Self::Backdrop
        } else if alpha_mode == WorldAlphaMode::Blend as u8 {
            Self::Blend
        } else if alpha_mode == WorldAlphaMode::Cutout as u8 {
            Self::Cutout
        } else {
            Self::Opaque
        }
    }
}

/// One batch as a cull reads it, its index into the record's batches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CullEntry {
    pub center: [f32; 3],
    pub radius: f32,
    pub index: u32,
    /// The prop it is, [`NO_PROP`] for none.
    pub prop: u16,
    pub precull: u16,
    pub section: u16,
    flags: u8,
}

/// [`CullEntry::prop`] for a batch that is no prop.
pub const NO_PROP: u16 = u16::MAX;
const ANIMATED: u8 = 1;
const BACKDROP: u8 = 2;
const CUBE_HIDDEN: u8 = 4;
/// The [`Pass`], in the bits from here.
const PASS_SHIFT: u8 = 3;

impl CullEntry {
    pub fn animated(&self) -> bool {
        self.flags & ANIMATED != 0
    }

    pub fn backdrop(&self) -> bool {
        self.flags & BACKDROP != 0
    }

    pub fn prop(&self) -> Option<u16> {
        (self.prop != NO_PROP).then_some(self.prop)
    }

    pub fn pass(&self) -> Pass {
        match self.flags >> PASS_SHIFT {
            0 => Pass::Backdrop,
            1 => Pass::Opaque,
            2 => Pass::Cutout,
            _ => Pass::Blend,
        }
    }

    /// Left out of the car's reflection cube (`0x5D6AD0`, item 14).
    pub fn cube_hidden(&self) -> bool {
        self.flags & CUBE_HIDDEN != 0
    }
}

/// One record's culls' view of its batches.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecordCull {
    /// The sphere holding every batch a sphere test decides (not a
    /// backdrop, not an animated part), either detail level's; `None` with
    /// none.
    pub sphere: Option<([f32; 3], f32)>,
    /// The batches each detail level shows (`world_scene::lod_shown`), the
    /// normal's and the high's.
    shown: [Vec<CullEntry>; 2],
}

/// One batch as [`RecordCull::build`] reads it.
#[derive(Clone, Copy, Debug)]
pub struct BatchShape {
    pub center: [f32; 3],
    pub radius: f32,
    pub backdrop: bool,
    /// `world_semantics::WorldAlphaMode`'s.
    pub alpha_mode: u8,
    pub anim_part: bool,
    pub prop: Option<u16>,
    pub section: u16,
    pub precull: u16,
    pub lod: u8,
    pub cube_hidden: bool,
}

impl RecordCull {
    pub fn build(batches: impl IntoIterator<Item = BatchShape>) -> Self {
        let mut plain = Vec::new();
        let mut shown: [Vec<CullEntry>; 2] = Default::default();
        for (index, batch) in batches.into_iter().enumerate() {
            if !batch.backdrop && !batch.anim_part {
                plain.push((batch.center, batch.radius));
            }
            let entry = CullEntry {
                center: batch.center,
                radius: batch.radius,
                index: index as u32,
                prop: batch.prop.unwrap_or(NO_PROP),
                precull: batch.precull,
                section: batch.section,
                flags: if batch.anim_part { ANIMATED } else { 0 }
                    | if batch.backdrop { BACKDROP } else { 0 }
                    | if batch.cube_hidden { CUBE_HIDDEN } else { 0 }
                    | (Pass::of(batch.backdrop, batch.alpha_mode) as u8) << PASS_SHIFT,
            };
            for (high, list) in shown.iter_mut().enumerate() {
                if crate::world_scene::lod_shown(batch.lod, high == 1) {
                    list.push(entry);
                }
            }
        }
        for list in &mut shown {
            list.shrink_to_fit();
        }
        Self {
            sphere: enclosing(&plain),
            shown,
        }
    }

    /// The batches shown at the detail level (`world_scene::lod_shown`'s
    /// `high`), in their order.
    pub fn shown(&self, high: bool) -> &[CullEntry] {
        &self.shown[usize::from(high)]
    }

    /// The main view's lists of the record into `out`, cleared first: the
    /// batches the world's cone sees (with `held`, the far rows' by the
    /// backdrop's cone too), each pass's in the batches' order, and the props
    /// and parts drawn with a matrix of their own. Reads nothing that changes while
    /// the frame culls, so the records' lists can be made on any threads
    /// (`fork_join`), one record each.
    ///
    /// `prop` is a prop's state by its index, `scene` whether the camera's
    /// drivable section lists a section and `hidden` whether the preculler's
    /// mask hides a batch.
    pub fn view(
        &self,
        high: bool,
        held: bool,
        (world, backdrop): (&ViewCone, &ViewCone),
        prop: impl Fn(usize) -> PropShown,
        scene: impl Fn(u16) -> bool,
        hidden: impl Fn(u16) -> bool,
        out: &mut ViewList,
    ) {
        out.clear();
        for batch in self.shown(high) {
            let index = batch.index as usize;
            // An animated part draws with its motion.
            if batch.animated() {
                out.animated.push(index);
                continue;
            }
            // A standing prop draws with the world, a loose one with its
            // own matrix, and a gone one not at all.
            if let Some(which) = batch.prop() {
                match prop(usize::from(which)) {
                    PropShown::Loose => {
                        out.loose.push(index);
                        continue;
                    }
                    PropShown::Gone => continue,
                    PropShown::Standing => {}
                }
            }
            if batch.backdrop() {
                if batch.section == 0 || scene(batch.section) {
                    out.panorama |= batch.section != 0;
                    out.backdrop.push(index);
                }
            } else if held && batch.section != 0 {
                // A far row's batch (item 90, N5): drawn while the
                // camera's list names its scene (`0x5E96B0`), at any
                // distance, through the world's projection inside its
                // far plane and the backdrop's past it.
                if !scene(batch.section) {
                    continue;
                }
                let (near, beyond) = far_row_placement(world, backdrop, batch.center, batch.radius);
                if !(near || beyond) {
                    continue;
                }
                if hidden(batch.precull) {
                    out.hidden += 1;
                    continue;
                }
                if near {
                    out.draw(batch, world.eye);
                }
                if beyond {
                    out.far.push(index);
                }
            } else if world.sees(batch.center, batch.radius) {
                if hidden(batch.precull) {
                    out.hidden += 1;
                } else {
                    out.draw(batch, world.eye);
                }
            }
        }
    }

    /// The reflection cube's lists of the record, one a face, into `out`,
    /// cleared first: the batches `sees` says the face sees, in the batches'
    /// order. Animated parts, backdrops, the solids the cube leaves out and
    /// props not `standing` are none of them; `hidden` as [`Self::view`]'s,
    /// and as free of the thread that asks. `sees` is asked of the record's
    /// sphere first, so it must be exact (no slack).
    pub fn faces(
        &self,
        high: bool,
        sees: impl Fn(usize, [f32; 3], f32) -> bool,
        standing: impl Fn(usize) -> bool,
        hidden: impl Fn(u16) -> bool,
        out: &mut [Vec<usize>; 6],
    ) {
        out.iter_mut().for_each(Vec::clear);
        let record: [bool; 6] = std::array::from_fn(|face| self.seen(1.0, |c, r| sees(face, c, r)));
        if !record.contains(&true) {
            return;
        }
        for batch in self.shown(high) {
            // Nor a solid the original leaves out of views 16 to 21, the
            // roadside props (`0x5D6AD0`, `0x488EC0`; item 14).
            if batch.animated() || batch.backdrop() || batch.cube_hidden() {
                continue;
            }
            let faces: [bool; 6] =
                std::array::from_fn(|face| record[face] && sees(face, batch.center, batch.radius));
            if !faces.contains(&true)
                || batch
                    .prop()
                    .is_some_and(|prop| !standing(usize::from(prop)))
                || hidden(batch.precull)
            {
                continue;
            }
            for (list, _) in out.iter_mut().zip(faces).filter(|(_, seen)| *seen) {
                list.push(batch.index as usize);
            }
        }
    }

    /// Whether `test` sees the record's sphere, its radius times `slack`.
    pub fn seen(&self, slack: f32, test: impl Fn([f32; 3], f32) -> bool) -> bool {
        self.sphere
            .is_some_and(|(centre, radius)| test(centre, radius * slack))
    }
}

/// How a prop's batch draws in the main view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropShown {
    Standing,
    Loose,
    Gone,
}

/// One record's part of the main view ([`RecordCull::view`]), by the
/// batches' indices.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViewList {
    /// The batches drawn, each pass its own list.
    pub backdrop: Vec<usize>,
    pub opaque: Vec<usize>,
    /// The cutouts, each with its centre's distance from the eye, squared.
    pub cutouts: Vec<(f32, usize)>,
    pub blend: Vec<usize>,
    /// Past the world's far plane, through the backdrop's projection.
    pub far: Vec<usize>,
    pub loose: Vec<usize>,
    pub animated: Vec<usize>,
    /// How many the preculler's masks hid.
    pub hidden: usize,
    /// Whether a panorama's batch is in it.
    pub panorama: bool,
}

impl ViewList {
    /// Emptied, its buffers kept.
    pub fn clear(&mut self) {
        self.cutouts.clear();
        for list in [
            &mut self.backdrop,
            &mut self.opaque,
            &mut self.blend,
            &mut self.far,
            &mut self.loose,
            &mut self.animated,
        ] {
            list.clear();
        }
        self.hidden = 0;
        self.panorama = false;
    }

    /// How many batches the passes draw.
    pub fn drawn(&self) -> usize {
        self.backdrop.len() + self.opaque.len() + self.cutouts.len() + self.blend.len()
    }

    /// `batch` into its pass's list.
    fn draw(&mut self, batch: &CullEntry, eye: [f32; 3]) {
        let index = batch.index as usize;
        match batch.pass() {
            Pass::Backdrop => self.backdrop.push(index),
            Pass::Opaque => self.opaque.push(index),
            Pass::Blend => self.blend.push(index),
            Pass::Cutout => {
                let offset = [
                    batch.center[0] - eye[0],
                    batch.center[1] - eye[1],
                    batch.center[2] - eye[2],
                ];
                let distance =
                    offset[0] * offset[0] + offset[1] * offset[1] + offset[2] * offset[2];
                self.cutouts.push((distance, index));
            }
        }
    }
}

/// The cutouts of every record, far to near by their distance: the order
/// they draw in.
pub fn far_first(cutouts: &mut [(f32, (usize, usize))]) {
    cutouts.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
}

/// A sphere holding every sphere given: the middle of their box, out to the
/// farthest's far side.
pub fn enclosing(spheres: &[([f32; 3], f32)]) -> Option<([f32; 3], f32)> {
    let mut low = [f32::INFINITY; 3];
    let mut high = [f32::NEG_INFINITY; 3];
    for &(centre, radius) in spheres {
        for axis in 0..3 {
            low[axis] = low[axis].min(centre[axis] - radius);
            high[axis] = high[axis].max(centre[axis] + radius);
        }
    }
    if spheres.is_empty() || low.iter().chain(&high).any(|value| !value.is_finite()) {
        return None;
    }
    let middle: [f32; 3] = std::array::from_fn(|axis| 0.5 * (low[axis] + high[axis]));
    let radius = spheres
        .iter()
        .map(|&(centre, radius)| {
            let d: [f32; 3] = std::array::from_fn(|axis| centre[axis] - middle[axis]);
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() + radius
        })
        .fold(0.0f32, f32::max);
    // A hair over, for the rounding of the sum against the batches' own.
    Some((middle, radius * (1.0 + 1e-5) + 1e-3))
}

/// The radius's factor for a view whose side test is `|side| <= depth x
/// tan + radius` (`ViewCone::sees`, `rearview::sees`): that plane's normal
/// is `sqrt(1 + tan^2)` long, so the test reads the radius short by that
/// much, and a sphere holding another needs its radius that much longer to
/// pass wherever the one inside does.
pub fn side_slack(tans: &[f32]) -> f32 {
    let tan = tans.iter().copied().fold(0.0f32, f32::max);
    (1.0 + tan * tan).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small random generator, the tests' own.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> f32 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 40) as f32) / ((1u64 << 24) as f32)
        }

        fn range(&mut self, low: f32, high: f32) -> f32 {
            low + (high - low) * self.next()
        }

        fn vector(&mut self, extent: f32) -> [f32; 3] {
            std::array::from_fn(|_| self.range(-extent, extent))
        }
    }

    fn unit(v: [f32; 3]) -> [f32; 3] {
        let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        v.map(|axis| axis / length)
    }

    fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }

    /// A random orthonormal frame: right, up, forward.
    fn frame(rng: &mut Rng) -> ([f32; 3], [f32; 3], [f32; 3]) {
        let forward = unit(rng.vector(1.0));
        let right = unit(cross(forward, unit(rng.vector(1.0))));
        let up = cross(right, forward);
        (right, up, forward)
    }

    /// Random records of a few batches each, around `eye`, and every view
    /// `test` makes: wherever a batch passes, its record passes at `slack`.
    fn holds(slack: impl Fn(u32) -> f32, test: impl Fn(u32, [f32; 3], f32) -> bool) {
        let mut rng = Rng(0x5EED);
        let mut passed = 0;
        for view in 0..400u32 {
            for _ in 0..40 {
                let middle = rng.vector(260.0);
                let batches: Vec<BatchShape> = (0..1 + (rng.next() * 6.0) as usize)
                    .map(|_| BatchShape {
                        center: std::array::from_fn(|axis| middle[axis] + rng.range(-70.0, 70.0)),
                        radius: rng.range(0.1, 40.0),
                        backdrop: false,
                        alpha_mode: 0,
                        anim_part: false,
                        prop: None,
                        section: 0,
                        precull: 0,
                        lod: 0,
                        cube_hidden: false,
                    })
                    .collect();
                let record = RecordCull::build(batches.iter().copied());
                let (centre, radius) = record.sphere.unwrap();
                for batch in &batches {
                    let d: [f32; 3] = std::array::from_fn(|axis| batch.center[axis] - centre[axis]);
                    let reach = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() + batch.radius;
                    assert!(reach <= radius, "{reach} > {radius}");
                }
                if batches
                    .iter()
                    .any(|batch| test(view, batch.center, batch.radius))
                {
                    passed += 1;
                    assert!(
                        record.seen(slack(view), |c, r| test(view, c, r)),
                        "view {view}: a batch seen, its record not"
                    );
                }
            }
        }
        assert!(
            passed > 300,
            "{passed} records seen: the views see too little"
        );
    }

    /// The records' lists made on the helpers are the lists made in order,
    /// over random records of every kind of batch.
    #[test]
    fn the_views_on_helpers_match_the_views_in_order() {
        let mut rng = Rng(0xC0DE);
        let pool = crate::fork_join::ForkJoin::new(2, 64 * 1024, std::sync::Arc::new(|_| {}));
        let mut seen = [0usize; 8];
        let mut cube_seen = 0usize;
        for frame_number in 0..60 {
            let records: Vec<(RecordCull, bool)> = (0..18)
                .map(|_| {
                    let middle = rng.vector(400.0);
                    let record = RecordCull::build((0..160).map(|_| BatchShape {
                        center: std::array::from_fn(|axis| middle[axis] + rng.range(-90.0, 90.0)),
                        radius: rng.range(0.1, 40.0),
                        backdrop: rng.next() < 0.05,
                        alpha_mode: (rng.next() * 3.0) as u8,
                        anim_part: rng.next() < 0.03,
                        prop: (rng.next() < 0.2).then(|| (rng.next() * 30.0) as u16),
                        section: if rng.next() < 0.3 {
                            1 + (rng.next() * 9.0) as u16
                        } else {
                            0
                        },
                        precull: (rng.next() * 50.0) as u16,
                        lod: 0,
                        cube_hidden: false,
                    }));
                    (record, rng.next() < 0.3)
                })
                .collect();
            let (right, up, forward) = frame(&mut rng);
            let cone = |near: f32, far: f32| ViewCone {
                eye: [0.0; 3],
                forward,
                right,
                up,
                near,
                far,
                tan_half_height: 0.5,
                tan_half_width: 0.9,
            };
            let (world, backdrop) = (cone(0.5, 350.0), cone(0.5, 4000.0));
            // The cube's faces, each a cone of its own here.
            let cones: [ViewCone; 6] = std::array::from_fn(|_| {
                let (right, up, forward) = frame(&mut rng);
                ViewCone {
                    right,
                    up,
                    forward,
                    ..cone(0.5, 250.0)
                }
            });
            let faces = |slot: usize, out: &mut [Vec<usize>; 6]| {
                records[slot].0.faces(
                    true,
                    |face, centre, radius| {
                        let d = centre;
                        // The faces 1 and 4 not drawn this frame.
                        face % 3 != 1
                            && d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
                                < (250.0 + radius) * (250.0 + radius)
                            && d[0] * cones[face].forward[0]
                                + d[1] * cones[face].forward[1]
                                + d[2] * cones[face].forward[2]
                                > -radius
                    },
                    |prop| prop % 3 != 1,
                    |precull| precull % 7 == 3,
                    out,
                )
            };
            let cube: Vec<std::sync::Mutex<[Vec<usize>; 6]>> = (0..records.len())
                .map(|slot| std::sync::Mutex::new(std::array::from_fn(|_| vec![slot])))
                .collect();
            pool.run(records.len(), &|slot| {
                faces(slot, &mut cube[slot].lock().unwrap())
            });
            for (slot, made) in cube.into_iter().enumerate() {
                let mut in_order: [Vec<usize>; 6] = Default::default();
                faces(slot, &mut in_order);
                let made = made.into_inner().unwrap();
                assert_eq!(made, in_order, "record {slot}'s faces");
                assert!(made[1].is_empty() && made[4].is_empty());
                cube_seen += made[0].len();
            }
            let view = |slot: usize, out: &mut ViewList| {
                let (record, held) = &records[slot];
                record.view(
                    frame_number % 2 == 0,
                    *held,
                    (&world, &backdrop),
                    |prop| match prop % 3 {
                        0 => PropShown::Standing,
                        1 => PropShown::Loose,
                        _ => PropShown::Gone,
                    },
                    |section| section % 2 == 1,
                    |precull| precull % 7 == 3,
                    out,
                )
            };
            // The lists kept from frame to frame, as the main loop's are.
            let on_helpers: Vec<std::sync::Mutex<ViewList>> = (0..records.len())
                .map(|slot| {
                    std::sync::Mutex::new(ViewList {
                        backdrop: vec![slot; 3],
                        opaque: vec![slot; 2],
                        cutouts: vec![(1.0, slot); 4],
                        blend: vec![slot],
                        hidden: 9,
                        panorama: true,
                        ..ViewList::default()
                    })
                })
                .collect();
            pool.run(records.len(), &|slot| {
                view(slot, &mut on_helpers[slot].lock().unwrap())
            });
            for (slot, made) in on_helpers.into_iter().enumerate() {
                let mut in_order = ViewList::default();
                view(slot, &mut in_order);
                assert_eq!(made.into_inner().unwrap(), in_order, "record {slot}");
                for (sum, one) in seen.iter_mut().zip([
                    in_order.backdrop.len(),
                    in_order.opaque.len(),
                    in_order.cutouts.len(),
                    in_order.blend.len(),
                    in_order.far.len(),
                    in_order.loose.len(),
                    in_order.animated.len(),
                    in_order.hidden,
                ]) {
                    *sum += one;
                }
            }
        }
        assert!(seen.iter().all(|&count| count > 100), "{seen:?}");
        assert!(cube_seen > 100, "{cube_seen}");
    }

    /// The main view as it was until 2026-12-26: one list of the batches
    /// drawn, in their order, which each pass stepped through for its own.
    fn one_list(
        batches: &[BatchShape],
        held: bool,
        (world, backdrop): (&ViewCone, &ViewCone),
        scene: impl Fn(u16) -> bool,
        hidden: impl Fn(u16) -> bool,
    ) -> Vec<usize> {
        let mut visible = Vec::new();
        for (index, batch) in batches.iter().enumerate() {
            if batch.anim_part || batch.prop.is_some_and(|prop| prop % 3 != 0) {
                continue;
            }
            let drawn = if batch.backdrop {
                batch.section == 0 || scene(batch.section)
            } else if held && batch.section != 0 {
                scene(batch.section)
                    && far_row_placement(world, backdrop, batch.center, batch.radius).0
                    && !hidden(batch.precull)
            } else {
                world.sees(batch.center, batch.radius) && !hidden(batch.precull)
            };
            if drawn {
                visible.push(index);
            }
        }
        visible
    }

    /// Each pass's list is what the pass drew of the one list, in its order,
    /// and the cutouts of every record sort as they did from the batches.
    #[test]
    fn each_pass_draws_what_it_drew_of_one_list() {
        let mut rng = Rng(0xBA55);
        let mut drawn = [0usize; 4];
        for frame_number in 0..80 {
            let (right, up, forward) = frame(&mut rng);
            let cone = |far: f32| ViewCone {
                eye: [3.0, -7.0, 2.0],
                forward,
                right,
                up,
                near: 0.5,
                far,
                tan_half_height: 0.5,
                tan_half_width: 0.9,
            };
            let (world, backdrop) = (cone(350.0), cone(4000.0));
            let held = frame_number % 3 == 0;
            let mut cutouts = Vec::new();
            let mut old_cutouts = Vec::new();
            for slot in 0..12 {
                let middle = rng.vector(300.0);
                let batches: Vec<BatchShape> = (0..120)
                    .map(|_| BatchShape {
                        center: std::array::from_fn(|axis| middle[axis] + rng.range(-90.0, 90.0)),
                        radius: rng.range(0.1, 40.0),
                        backdrop: rng.next() < 0.1,
                        alpha_mode: (rng.next() * 3.0) as u8,
                        anim_part: rng.next() < 0.03,
                        prop: (rng.next() < 0.2).then(|| (rng.next() * 30.0) as u16),
                        section: (rng.next() * 4.0) as u16,
                        precull: (rng.next() * 50.0) as u16,
                        lod: 0,
                        cube_hidden: false,
                    })
                    .collect();
                let (scene, hidden) = (|s: u16| s % 2 == 1, |p: u16| p % 7 == 3);
                let mut list = ViewList::default();
                RecordCull::build(batches.iter().copied()).view(
                    true,
                    held,
                    (&world, &backdrop),
                    |prop| match prop % 3 {
                        0 => PropShown::Standing,
                        1 => PropShown::Loose,
                        _ => PropShown::Gone,
                    },
                    scene,
                    hidden,
                    &mut list,
                );
                let one = one_list(&batches, held, (&world, &backdrop), scene, hidden);
                let of = |pass: Pass| -> Vec<usize> {
                    one.iter()
                        .copied()
                        .filter(|&i| Pass::of(batches[i].backdrop, batches[i].alpha_mode) == pass)
                        .collect()
                };
                assert_eq!(list.drawn(), one.len());
                assert_eq!(list.backdrop, of(Pass::Backdrop));
                assert_eq!(list.opaque, of(Pass::Opaque));
                assert_eq!(list.blend, of(Pass::Blend));
                let indices: Vec<usize> = list.cutouts.iter().map(|&(_, i)| i).collect();
                assert_eq!(indices, of(Pass::Cutout));
                for (sum, one) in drawn.iter_mut().zip([
                    list.backdrop.len(),
                    list.opaque.len(),
                    list.cutouts.len(),
                    list.blend.len(),
                ]) {
                    *sum += one;
                }
                cutouts.extend(list.cutouts.iter().map(|&(d, i)| (d, (slot, i))));
                // The old order: the distance from the batch when sorted.
                old_cutouts.extend(of(Pass::Cutout).into_iter().map(|i| {
                    let offset: [f32; 3] =
                        std::array::from_fn(|axis| batches[i].center[axis] - world.eye[axis]);
                    let distance =
                        offset[0] * offset[0] + offset[1] * offset[1] + offset[2] * offset[2];
                    (distance, (slot, i))
                }));
            }
            far_first(&mut cutouts);
            old_cutouts.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
            assert_eq!(cutouts, old_cutouts);
            assert!(cutouts.windows(2).all(|pair| pair[0].0 >= pair[1].0));
        }
        assert!(drawn.iter().all(|&count| count > 500), "{drawn:?}");
    }

    /// The reflection cube's faces: their test is exact, no slack.
    #[test]
    fn the_cube_sees_a_record_wherever_it_sees_a_batch() {
        let cameras: Vec<crate::car_envmap::FaceCamera> = {
            let mut rng = Rng(11);
            (0..400)
                .map(|_| {
                    let (right, up, forward) = frame(&mut rng);
                    crate::car_envmap::FaceCamera {
                        eye: rng.vector(60.0),
                        right,
                        up,
                        forward,
                    }
                })
                .collect()
        };
        holds(
            |_| 1.0,
            |view, c, r| crate::car_envmap::sees(&cameras[view as usize], c, r),
        );
    }

    /// The rearview mirror, its size test too.
    #[test]
    fn the_mirror_sees_a_record_wherever_it_sees_a_batch() {
        let cameras: Vec<crate::rearview::Camera> = {
            let mut rng = Rng(13);
            (0..400)
                .map(|_| {
                    let (_, up, forward) = frame(&mut rng);
                    crate::rearview::camera(rng.vector(60.0), forward, up)
                })
                .collect()
        };
        let tan = (crate::rearview::fov() * 0.5).tan();
        holds(
            |_| side_slack(&[tan]),
            |view, c, r| crate::rearview::sees(&cameras[view as usize], c, r),
        );
    }

    /// The entries carry each batch's fields, each detail level its own
    /// batches in their order; the sphere holds both levels' plain
    /// batches, not a backdrop or an animated part.
    #[test]
    fn the_entries_are_the_batches_each_level_shows() {
        use crate::world_scene::{LOD_HIGH, LOD_NORMAL};
        let shape = |x: f32, backdrop, anim_part, prop, lod| BatchShape {
            center: [x, 0.0, 0.0],
            radius: 1.0,
            backdrop,
            alpha_mode: if x == 20.0 { 1 } else { 2 },
            anim_part,
            prop,
            section: 7,
            precull: 9,
            lod,
            cube_hidden: x == 30.0,
        };
        let record = RecordCull::build([
            shape(0.0, false, false, None, 0),
            shape(5_000.0, true, false, None, 0),
            shape(10.0, false, true, None, LOD_HIGH),
            shape(20.0, false, false, Some(4), LOD_NORMAL),
            shape(30.0, false, false, None, LOD_HIGH),
        ]);
        let indices = |high| {
            record
                .shown(high)
                .iter()
                .map(|entry| entry.index)
                .collect::<Vec<_>>()
        };
        assert_eq!(indices(true), [0, 1, 2, 4]);
        assert_eq!(indices(false), [0, 1, 3]);
        let normal = record.shown(false);
        assert!(normal[1].backdrop() && !normal[1].animated());
        assert_eq!(
            normal.iter().map(CullEntry::pass).collect::<Vec<_>>(),
            [Pass::Blend, Pass::Backdrop, Pass::Cutout]
        );
        assert_eq!(normal[2].prop(), Some(4));
        assert_eq!(normal[0].prop(), None);
        assert!(record.shown(true)[2].animated());
        // Item 14: the cube's bit carried, on its batch alone.
        let high = record.shown(true);
        assert!(high[3].cube_hidden() && !high[..3].iter().any(CullEntry::cube_hidden));
        assert_eq!((normal[2].section, normal[2].precull), (7, 9));
        assert_eq!(normal[2].center, [20.0, 0.0, 0.0]);
        let (centre, radius) = record.sphere.unwrap();
        // The backdrop far away and the animated part are not in it.
        assert!((centre[0] - 15.0).abs() < 1e-3, "{centre:?}");
        assert!((radius - 16.0).abs() < 0.01, "{radius}");
        assert_eq!(std::mem::size_of::<CullEntry>(), 28);
        assert_eq!(RecordCull::build([]), RecordCull::default());
        assert!(!RecordCull::default().seen(1.0, |_, _| true));
    }
}
