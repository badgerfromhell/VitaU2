//! Skid marks and tyre smoke (item 66), as the original lays and emits them.
//!
//! Read in `tools/research-run43/SKIDS.md`. A wheel lays a mark while it
//! slides, or while it works its friction circle hard under a heavy load, on
//! the ground and moving (`0x59DBB0`); marks are strips of up to eight points
//! out of a pool of 128, the oldest unseen recycled first (`0x5E6E70`,
//! `0x5DC680`, `0x5D3250`), drawn a quad a segment in the surface's skid
//! texture at up to half opacity, 5 cm up, faded out with distance
//! (`0x5D7D50`, `0x5D30D0`). Smoke is two effects a wheel (`0x5F5730`): skid
//! smoke from the slide on every wheel, and a spew from wheelspin on the
//! rears, their intensity in [`skid_smoke`] and [`wheelspin_spew`].
//!
//! Each strip is laid on one surface and drawn in its skid texture
//! (`SKID_ROAD`, `SKID_DIRT`, `SKID_GRASS`, `car_surface`): a wheel's
//! surface changing starts a new strip, and the smoke's ranges are its
//! surface's (item 66).

/// A strip's most points (`0x5E6E70`).
pub const STRIP_POINTS: usize = 8;
/// The pool (`0x5D3250`, from `0x5FF627`).
pub const POOL: usize = 128;
/// The wheels that lay marks: the player's car's four, then four a racer
/// (item 181: the pool and its strips are shared, each wheel its own strip),
/// for up to seven racers.
pub const WHEELS: usize = 32;

/// A racer's wheel's slot: the player's car holds 0 to 3.
pub fn racer_wheel(racer: usize, wheel: usize) -> Option<usize> {
    let slot = 4 + 4 * racer + wheel;
    (wheel < 4 && slot < WHEELS).then_some(slot)
}
/// `0x7881F4`: friction use times load, kN, past which a gripping wheel marks.
const HARD_WORK_KN: f32 = 8.0;
/// A mark needs the contact moving at least this fast, m/s.
const MOVING: f32 = 1.0;
/// `0x786348`: a gripping wheel marks a third as dark as a sliding one.
const GRIP_SHADE: f32 = 1.0 / 3.0;
/// The lightest a mark is laid.
const LIGHTEST: f32 = 0.3;
/// `0x7A4630`: a turn sharper than this, as `1 - cos`, ends a strip.
const TURN_ENDS: f32 = 0.2;
/// `0x7A462C`, `0x7A4628`, `0x7A4624`: the last point slides forward instead
/// of a new one while the turn is under 0.002 or the segment under 0.25 m,
/// up to 3 m.
const STRAIGHT: f32 = 0.002;
const SHORT: f32 = 0.25;
const LONGEST: f32 = 3.0;
/// `0x7A4638`: a point more than 4 m from the car is refused.
const FAR_FROM_CAR: f32 = 4.0;
/// `0x7A4634`: marks sit this far above the road.
pub const LIFT: f32 = 0.05;
/// `0x7A463C`, `0x7A4640`: a strip's size on screen, `H / distance`, under
/// which it is not drawn, and over which it is drawn whole.
const GONE: f32 = 4.0;
const WHOLE: f32 = 10.0;

/// One point of a strip: where, half its width across, and how dark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub centre: [f32; 3],
    pub across: [f32; 3],
    pub alpha: f32,
}

#[derive(Clone, Debug, Default)]
struct Strip {
    points: Vec<Point>,
    /// The frame it was last drawn or grown: the pool gives up the oldest.
    used: u64,
    /// The surface it is laid on (`car_surface`).
    surface: u8,
    /// The game's seconds when it last grew, for a life (item 111).
    grown: f32,
}

/// The skid marks on the road.
#[derive(Clone, Debug)]
pub struct Skids {
    strips: Vec<Strip>,
    /// Each wheel's strip while it is laying one.
    laying: [Option<usize>; WHEELS],
    frame: u64,
    /// The game's seconds, for the marks' life.
    clock: f32,
    /// Item 111 (ours): seconds a mark lasts after it last
    /// grew, fading out over the last quarter, or none, the original's.
    life: Option<f32>,
}

impl Default for Skids {
    fn default() -> Self {
        Self {
            strips: Vec::new(),
            laying: [None; WHEELS],
            frame: 0,
            clock: 0.0,
            life: None,
        }
    }
}

/// The share of a mark's life it fades out over (ours).
const FADE_SHARE: f32 = 0.25;

/// A quad for the draw: its corners, its alpha, 0 to 127, and the surface
/// whose texture it takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkidQuad {
    pub corners: [[f32; 3]; 4],
    pub alpha: u8,
    pub surface: u8,
}

/// Whether a wheel lays a mark (`0x59DBB0`).
pub fn marks(sliding: bool, friction_use: f32, load: f32, in_contact: bool, speed: f32) -> bool {
    in_contact && speed > MOVING && (sliding || friction_use * load / 1000.0 > HARD_WORK_KN)
}

/// A mark's half-width vector and alpha for a wheel of `width` moving at
/// `velocity` (world, horizontal) with its axle along `axle` (world, unit).
pub fn cross_section(
    width: f32,
    velocity: [f32; 2],
    axle: [f32; 2],
    sliding: bool,
) -> ([f32; 2], f32) {
    let speed = velocity[0].hypot(velocity[1]).max(1e-6);
    let across = [-velocity[1] / speed, velocity[0] / speed];
    let rolling = (axle[0] * across[0] + axle[1] * across[1]).abs();
    let half = width * rolling.max(0.5) * 0.5;
    let alpha = if sliding {
        rolling
    } else {
        rolling * GRIP_SHADE
    };
    ([across[0] * half, across[1] * half], alpha.max(LIGHTEST))
}

impl Skids {
    /// The next frame: what was drawn or grown this frame counts as used.
    pub fn next_frame(&mut self) {
        self.frame += 1;
    }

    /// `dt` seconds of the game's time: the marks age (not in a menu).
    pub fn tick(&mut self, dt: f32) {
        self.clock += dt.max(0.0);
        let (clock, life) = (self.clock, self.life);
        let laying = self.laying;
        for (index, strip) in self.strips.iter_mut().enumerate() {
            if life.is_some_and(|life| clock - strip.grown > life) && !laying.contains(&Some(index))
            {
                strip.points.clear();
            }
        }
    }

    /// Item 111's life: a mark's seconds (none for the original's, which
    /// never fade). The strips are the original's pool, [`POOL`].
    pub fn set_life(&mut self, life: Option<f32>) {
        self.life = life.filter(|life| *life > 0.0);
    }

    /// A wheel stopped laying: its strip is finished.
    pub fn end(&mut self, wheel: usize) {
        if let Some(slot) = self.laying.get_mut(wheel) {
            *slot = None;
        }
    }

    /// Everything gone, for a teleport or a car switch.
    pub fn clear(&mut self) {
        self.strips.clear();
        self.laying = [None; WHEELS];
    }

    pub fn strip_count(&self) -> usize {
        self.strips.len()
    }

    /// `0x5E6E70`: a point for `wheel`, the car standing at `car`.
    pub fn lay(&mut self, wheel: usize, point: Point, car: [f32; 3], surface: u8) {
        if wheel >= WHEELS {
            return;
        }
        let away = (0..3)
            .map(|axis| (point.centre[axis] - car[axis]).powi(2))
            .sum::<f32>()
            .sqrt();
        if away > FAR_FROM_CAR {
            return;
        }
        // A point far from its strip's last, after a teleport or a reset,
        // starts a strip of its own rather than joining across the gap; so
        // does a change of surface.
        let strip = match self.laying[wheel] {
            Some(index)
                if self.strips[index].points.len() < STRIP_POINTS
                    && self.strips[index].surface == surface
                    && self.strips[index].points.last().is_none_or(|last| {
                        (last.centre[0] - point.centre[0]).hypot(last.centre[1] - point.centre[1])
                            <= FAR_FROM_CAR
                    }) =>
            {
                index
            }
            _ => self.new_strip(wheel, None, surface),
        };
        let points = &self.strips[strip].points;
        if let (Some(last), Some(before)) = (points.last(), points.len().checked_sub(2)) {
            let before = points[before];
            let segment = [
                last.centre[0] - before.centre[0],
                last.centre[1] - before.centre[1],
            ];
            let step = [
                point.centre[0] - last.centre[0],
                point.centre[1] - last.centre[1],
            ];
            let (length, moved) = (segment[0].hypot(segment[1]), step[0].hypot(step[1]));
            let turn = if length > 1e-4 && moved > 1e-4 {
                1.0 - (segment[0] * step[0] + segment[1] * step[1]) / (length * moved)
            } else {
                0.0
            };
            if turn > TURN_ENDS {
                // A sharp turn starts a new strip at the last point.
                let joint = *last;
                let strip = self.new_strip(wheel, Some(joint), surface);
                self.strips[strip].points.push(point);
                self.strips[strip].used = self.frame;
                self.strips[strip].grown = self.clock;
                return;
            }
            let run = length + moved;
            if run <= LONGEST && (turn < STRAIGHT || run < SHORT) {
                let strip = &mut self.strips[strip];
                *strip.points.last_mut().expect("a last point") = point;
                strip.used = self.frame;
                strip.grown = self.clock;
                return;
            }
        } else if let Some(last) = points.last() {
            let moved = (point.centre[0] - last.centre[0]).hypot(point.centre[1] - last.centre[1]);
            if moved < SHORT {
                let strip = &mut self.strips[strip];
                *strip.points.last_mut().expect("a last point") = point;
                strip.used = self.frame;
                strip.grown = self.clock;
                return;
            }
        }
        let strip = &mut self.strips[strip];
        strip.points.push(point);
        strip.used = self.frame;
        strip.grown = self.clock;
    }

    /// A strip for `wheel`, the pool's oldest recycled when it is full,
    /// starting from `from` when a strip carries on. A strip whose life ran
    /// out is taken first.
    fn new_strip(&mut self, wheel: usize, from: Option<Point>, surface: u8) -> usize {
        let free = (0..self.strips.len()).find(|&index| {
            self.strips[index].points.is_empty() && !self.laying.contains(&Some(index))
        });
        let index = if let Some(free) = free {
            self.strips[free] = Strip::default();
            free
        } else if self.strips.len() < POOL {
            self.strips.push(Strip::default());
            self.strips.len() - 1
        } else {
            let oldest = (0..self.strips.len())
                .filter(|index| !self.laying.contains(&Some(*index)))
                .min_by_key(|&index| self.strips[index].used)
                .unwrap_or(0);
            self.strips[oldest] = Strip::default();
            oldest
        };
        self.strips[index].grown = self.clock;
        if let Some(point) = from {
            self.strips[index].points.push(point);
        }
        self.strips[index].surface = surface;
        self.strips[index].used = self.frame;
        self.laying[wheel] = Some(index);
        index
    }

    /// Every segment in view as a quad, `scale` the view's `H`
    /// (`256 / tan(fov / 2)`) and `sees` the view test.
    pub fn quads(
        &mut self,
        eye: [f32; 3],
        scale: f32,
        sees: impl Fn([f32; 3], f32) -> bool,
    ) -> Vec<SkidQuad> {
        let mut out = Vec::new();
        let frame = self.frame;
        let (clock, life) = (self.clock, self.life);
        for strip in &mut self.strips {
            if strip.points.len() < 2 {
                continue;
            }
            let left = life.map_or(1.0, |life| {
                ((life - (clock - strip.grown)) / (life * FADE_SHARE)).clamp(0.0, 1.0)
            });
            if left <= 0.0 {
                continue;
            }
            let count = strip.points.len() as f32;
            let centre: [f32; 3] = std::array::from_fn(|axis| {
                strip.points.iter().map(|p| p.centre[axis]).sum::<f32>() / count
            });
            let radius = strip
                .points
                .iter()
                .map(|p| {
                    (0..3)
                        .map(|axis| (p.centre[axis] - centre[axis]).powi(2))
                        .sum::<f32>()
                        .sqrt()
                })
                .fold(0.0f32, f32::max)
                + 0.5;
            if !sees(centre, radius) {
                continue;
            }
            let distance = (0..3)
                .map(|axis| (centre[axis] - eye[axis]).powi(2))
                .sum::<f32>()
                .sqrt()
                .max(0.01);
            let size = scale / distance;
            if size <= GONE {
                continue;
            }
            let fade = if size >= WHOLE {
                0.0
            } else {
                256.0 - (size - GONE) * 256.0 / (WHOLE - GONE)
            };
            // Drawn, so the pool keeps it over an unseen one (`0x5D7D50`).
            strip.used = frame;
            for pair in strip.points.windows(2) {
                let corner = |point: &Point, side: f32| -> [f32; 3] {
                    [
                        point.centre[0] + point.across[0] * side,
                        point.centre[1] + point.across[1] * side,
                        point.centre[2] + point.across[2] * side + LIFT,
                    ]
                };
                let alpha = ((pair[1].alpha * 255.0 - fade).max(0.0) / 2.0 * left) as u8;
                if alpha == 0 {
                    continue;
                }
                out.push(SkidQuad {
                    corners: [
                        corner(&pair[0], -1.0),
                        corner(&pair[0], 1.0),
                        corner(&pair[1], 1.0),
                        corner(&pair[1], -1.0),
                    ],
                    alpha,
                    surface: strip.surface,
                });
            }
        }
        out
    }
}

/// `0x5F5730`'s skid smoke on one wheel: the slide's speed `speed`
/// (`|(s, vy)|`, `s` the slip while sliding and 0 while gripping) over the
/// road's 5 to 40 m/s, times a ramp in how long it has lasted, `timer`,
/// which comes back updated.
pub fn skid_smoke(speed: f32, timer: &mut f32, dt: f32) -> f32 {
    skid_smoke_over(speed, (5.0, 40.0), timer, dt)
}

/// [`skid_smoke`] over a surface's own range (`car_surface`, row `+0x40`,
/// `+0x44`): dirt's and grass's 5 to 20 m/s.
pub fn skid_smoke_over(speed: f32, (low, high): (f32, f32), timer: &mut f32, dt: f32) -> f32 {
    if speed > low {
        *timer += dt;
    } else {
        *timer = 0.0;
    }
    let ramp = match *timer {
        t if t < 0.15 => 0.0,
        t if t < 0.7 => 0.25,
        t if t < 2.0 => 0.5,
        t if t < 4.0 => 0.75,
        _ => 1.0,
    };
    ((speed - low) / (high - low) * ramp).clamp(0.0, 1.0)
}

/// `0x5F5730`'s wheelspin spew on a rear wheel: its slip over the road's 2
/// to 200 m/s. Weak by design: 0.09 at 20 m/s.
pub fn wheelspin_spew(slip: f32) -> f32 {
    wheelspin_spew_over(slip, (2.0, 200.0))
}

/// [`wheelspin_spew`] over a surface's own range (row `+0x4C`, `+0x50`):
/// dirt's gravel from 1.5 to 10 m/s of wheelspin.
pub fn wheelspin_spew_over(slip: f32, (low, high): (f32, f32)) -> f32 {
    if slip <= low {
        return 0.0;
    }
    ((slip - low) / (high - low)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f32, y: f32) -> Point {
        Point {
            centre: [x, y, 0.0],
            across: [0.0, 0.1, 0.0],
            alpha: 1.0,
        }
    }

    /// A sliding wheel marks; a rolling one only under a heavy, hard-worked
    /// load; a slow or airborne one never.
    #[test]
    fn a_wheel_marks_when_it_slides_or_works_hard() {
        assert!(marks(true, 0.2, 3000.0, true, 10.0));
        assert!(!marks(false, 0.9, 3000.0, true, 10.0));
        assert!(marks(false, 1.0, 9000.0, true, 10.0));
        assert!(!marks(true, 1.0, 9000.0, true, 0.5));
        assert!(!marks(true, 1.0, 9000.0, false, 10.0));
    }

    /// Rolling straight marks the tyre's full width darkest; sideways half
    /// as wide; a gripping wheel a third as dark, never under 0.3.
    #[test]
    fn a_mark_is_as_wide_as_the_tyre_rolls() {
        let (across, alpha) = cross_section(0.2, [10.0, 0.0], [0.0, 1.0], true);
        assert!((across[1] - 0.1).abs() < 1e-6 && alpha == 1.0);
        let (across, alpha) = cross_section(0.2, [10.0, 0.0], [1.0, 0.0], true);
        assert!((across[0].hypot(across[1]) - 0.05).abs() < 1e-6 && alpha == 0.3);
        let (_, alpha) = cross_section(0.2, [10.0, 0.0], [0.0, 1.0], false);
        assert!((alpha - 1.0 / 3.0).abs() < 1e-6);
    }

    /// A straight line keeps sliding its last point until 3 m, a turn past
    /// 37 degrees starts a new strip, and a full strip another.
    #[test]
    fn strips_grow_merge_and_break() {
        let mut skids = Skids::default();
        let car = [0.0, 0.0, 0.0];
        for step in 0..3 {
            skids.lay(0, point(step as f32 * 0.1, 0.0), car, 1);
        }
        assert_eq!(skids.strips[0].points.len(), 1, "under 0.25 m it slides");
        skids.lay(0, point(1.0, 0.0), [1.0, 0.0, 0.0], 1);
        skids.lay(0, point(2.0, 0.0), [2.0, 0.0, 0.0], 1);
        assert!(skids.strips[0].points.len() <= 3);
        // A right angle ends the strip and starts one from its last point.
        skids.lay(0, point(2.0, 2.0), [2.0, 2.0, 0.0], 1);
        assert_eq!(skids.strip_count(), 2);
        assert_eq!(skids.strips[1].points[0].centre, [2.0, 0.0, 0.0]);
        // Too far from the car is refused.
        skids.lay(0, point(50.0, 50.0), [0.0, 0.0, 0.0], 1);
        assert_eq!(skids.strip_count(), 2);
        // A jump, as after a teleport, starts a strip of its own.
        skids.lay(0, point(90.0, 90.0), [90.0, 90.0, 0.0], 1);
        assert_eq!(skids.strip_count(), 3);
        skids.end(0);
        assert_eq!(skids.laying[0], None);
    }

    /// The pool holds 128 and recycles the oldest.
    #[test]
    fn the_pool_recycles_the_oldest() {
        let mut skids = Skids::default();
        for index in 0..(POOL + 5) {
            skids.next_frame();
            let x = index as f32 * 10.0;
            skids.lay(0, point(x, 0.0), [x, 0.0, 0.0], 1);
            skids.lay(0, point(x + 1.0, 0.0), [x + 1.0, 0.0, 0.0], 1);
            skids.end(0);
        }
        assert_eq!(skids.strip_count(), POOL);
    }

    /// Near, a mark is drawn at half its alpha; far, faded; farther, not.
    #[test]
    fn marks_fade_with_distance() {
        let mut skids = Skids::default();
        skids.lay(0, point(0.0, 0.0), [0.0, 0.0, 0.0], 1);
        skids.lay(0, point(1.0, 0.0), [1.0, 0.0, 0.0], 1);
        let scale = 406.0;
        let all = |_: [f32; 3], _: f32| true;
        let near = skids.quads([0.5, -10.0, 1.5], scale, all);
        assert_eq!(near.len(), 1);
        assert_eq!(near[0].alpha, 127);
        let mid = skids.quads([0.5, -70.0, 1.5], scale, all);
        assert!(mid.len() == 1 && mid[0].alpha < 127);
        assert!(skids.quads([0.5, -150.0, 1.5], scale, all).is_empty());
    }

    /// The smoke's intensities.
    #[test]
    fn smoke_rises_with_the_slide_and_its_time() {
        let mut timer = 0.0;
        assert_eq!(skid_smoke(30.0, &mut timer, 0.1), 0.0, "under 0.15 s");
        let mut timer = 1.0;
        let i = skid_smoke(22.5, &mut timer, 0.1);
        assert!((i - 0.25).abs() < 1e-5, "{i}");
        let mut timer = 5.0;
        assert_eq!(skid_smoke(60.0, &mut timer, 0.1), 1.0);
        assert_eq!(skid_smoke(3.0, &mut timer, 0.1), 0.0);
        assert_eq!(timer, 0.0);
        assert!((wheelspin_spew(20.0) - 0.0909).abs() < 1e-3);
        assert_eq!(wheelspin_spew(1.0), 0.0);
        // Dirt's ranges: smoke from 5 to 20 m/s, gravel from 1.5 to 10.
        let mut timer = 5.0;
        assert_eq!(skid_smoke_over(12.5, (5.0, 20.0), &mut timer, 0.1), 0.5);
        assert_eq!(wheelspin_spew_over(5.75, (1.5, 10.0)), 0.5);
    }

    /// A wheel running off the road onto dirt starts a strip on the dirt,
    /// and each quad names its strip's surface for its texture.
    #[test]
    fn a_change_of_surface_starts_a_strip() {
        let mut skids = Skids::default();
        for step in 0..10 {
            let x = step as f32 * 0.5;
            skids.lay(
                0,
                point(x, 0.0),
                [x, 0.0, 0.0],
                if step < 5 { 1 } else { 8 },
            );
        }
        assert_eq!(skids.strip_count(), 2);
        let quads = skids.quads([2.0, -5.0, 2.0], 406.0, |_, _| true);
        assert!(quads.iter().any(|quad| quad.surface == 1), "{quads:?}");
        assert!(quads.iter().any(|quad| quad.surface == 8), "{quads:?}");
    }

    /// Item 111 (ours): with a life, a mark is whole for three
    /// quarters of it, fades over the last quarter and is gone after; its
    /// strip is taken again first. With none, the original's, it stays.
    #[test]
    fn a_mark_lives_its_life_and_goes() {
        let all = |_: [f32; 3], _: f32| true;
        let eye = [0.5, -10.0, 1.5];
        let mut skids = Skids::default();
        skids.set_life(Some(10.0));
        skids.lay(0, point(0.0, 0.0), [0.0, 0.0, 0.0], 1);
        skids.lay(0, point(1.0, 0.0), [1.0, 0.0, 0.0], 1);
        skids.end(0);
        skids.tick(7.0);
        assert_eq!(skids.quads(eye, 406.0, all)[0].alpha, 127);
        skids.tick(1.75);
        let fading = skids.quads(eye, 406.0, all)[0].alpha;
        assert!((60..=66).contains(&fading), "{fading}");
        skids.tick(1.5);
        assert!(skids.quads(eye, 406.0, all).is_empty());
        skids.lay(1, point(5.0, 0.0), [5.0, 0.0, 0.0], 1);
        assert_eq!(skids.strip_count(), 1, "the spent strip is taken again");
        // The original's: no life.
        let mut kept = Skids::default();
        kept.lay(0, point(0.0, 0.0), [0.0, 0.0, 0.0], 1);
        kept.lay(0, point(1.0, 0.0), [1.0, 0.0, 0.0], 1);
        kept.tick(3600.0);
        assert_eq!(kept.quads(eye, 406.0, all).len(), 1);
    }
}
