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
                    | if batch.cube_hidden { CUBE_HIDDEN } else { 0 },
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

    /// Whether `test` sees the record's sphere, its radius times `slack`.
    pub fn seen(&self, slack: f32, test: impl Fn([f32; 3], f32) -> bool) -> bool {
        self.sphere
            .is_some_and(|(centre, radius)| test(centre, radius * slack))
    }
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
