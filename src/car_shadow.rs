//! The car's shadow on the ground, as the original draws it (item 40).
//!
//! `0x6162E0` lays a 4 by 4 grid of points over the car's footprint, puts
//! each on the ground under it, and draws the car's own `<CAR>_SHADOWIG`
//! texture (named in `0x638190`) across the grid in three strips. The
//! 240SX's is 128 by 64, black, the silhouette in its alpha with the car's
//! length along u. Read from `SPEED2.EXE`, logic and compiled
//! constants only:
//!
//! - the footprint is the car's box, its parts' with 0.1 m round it for
//!   every car alike ([`footprint`]), scaled about the car's origin by 1.05
//!   both ways (`0x7A6698`, `0x7A669C`) and by `1 + 0.75 f` more as the car
//!   rises (`0x7A6668`), where `f` is its height above the ground over 0 to
//!   3 m (`0x7A6660`, `0x7A6664`), held to 0..1;
//! - every point sits 0.04 m above the ground under it (`0x7A66B4`), and
//!   the four inner ones 0.08 m more (`0x7A66AC`);
//! - u runs along the car's length and v across it, a third of the texture
//!   to a step;
//! - a strip is drawn only while fewer than four of its two rows' points
//!   missed the ground;
//! - the colour is grey `0x80` with alpha `2 * 114 * A * (1 - f)`, held to
//!   254. `A` is `|up_z|`, the car's up axis's height (`0x620AE0`'s `+0x28`
//!   of the car's world matrix, `tools/research-run95/NEON.md` A.6), which
//!   the caller folds into `strength`: the shadow fades as the car rolls.
//!
//! The neon's light on the ground is drawn on the same grid (`car_neon`).
//!
//! Not the original's: a point that finds no ground takes the ground under
//! the car's origin, where the original takes the nearest wheel's plane.

/// `0x784358`: the pad round the box of a car's parts (`0x634EF6`).
const BOX_PAD: f32 = 0.1;
/// The footprint's scale about the car's origin, along and across.
const FOOTPRINT_SCALE: [f32; 2] = [1.05, 1.05];
/// How much bigger the shadow grows as the car rises through the fade.
const GROWTH: f32 = 0.75;
const FADE_FROM: f32 = 0.0;
const FADE_TO: f32 = 3.0;
const LIFT: f32 = 0.04;
const INNER_LIFT: f32 = 0.08;
/// Before the doubling.
const BASE_ALPHA: f32 = 114.0;

/// The points of the grid: four across the car by four along it.
const POINTS: usize = 16;
/// The vertices of the whole grid: three strips of three quads.
pub const MOST_VERTICES: usize = 54;

/// The low and high corners of the ground a car's grid is laid over, along
/// and across, for the box `low` to `high` of its parts in its own frame:
/// `0x634800`, which builds every car's renderer, the player's, a racer's
/// and traffic's, pads that box as it ends (`0x634EF6`), and the grid takes
/// it so (`0x620AE0` at `0x62214F`, `0x6162E0`).
pub fn footprint(low: [f32; 2], high: [f32; 2]) -> ([f32; 2], [f32; 2]) {
    (
        low.map(|side| side - BOX_PAD),
        high.map(|side| side + BOX_PAD),
    )
}

/// The ground as a plane, for a car whose stand found one already
/// (`traffic::Traffic::stand`): a point on it and its rise along x and y.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub point: [f32; 3],
    pub slope: [f32; 2],
}

impl Plane {
    pub fn height(&self, at: [f32; 2]) -> f32 {
        self.point[2]
            + (at[0] - self.point[0]) * self.slope[0]
            + (at[1] - self.point[1]) * self.slope[1]
    }
}

/// The grid laid on the ground, on the stack: what the frame loop keeps and
/// writes its vertices from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    points: [[f32; 3]; POINTS],
    /// Each row's points over no ground.
    misses: [u8; 4],
    pub alpha: u8,
    /// `f`, the fade with the car's height over the ground, 0 on it to 1 at
    /// 3 m: the neon's glow fades with it (`car_neon::glow_alpha`).
    pub fade: f32,
}

impl Grid {
    /// The grid of a car whose model origin stands at `origin`, its forward
    /// and left axes over the ground's plane `forward` and `left` (the first
    /// two components of its matrix's first two rows), with its body's
    /// footprint from `low` to `high` in its own frame (x along, y across).
    /// `ground` is the ground's height under a point, if there is any.
    /// `None` when there is no ground under the car, no strip has ground or
    /// the shadow has faded out; `strength` scales the alpha, 1 for the
    /// original's.
    pub fn lay(
        origin: [f32; 3],
        [forward, left]: [[f32; 2]; 2],
        low: [f32; 2],
        high: [f32; 2],
        strength: f32,
        ground: &mut dyn FnMut([f32; 2]) -> Option<f32>,
    ) -> Option<Grid> {
        let under = ground([origin[0], origin[1]])?;
        let height = origin[2] - under;
        let fade = ((height - FADE_FROM) / (FADE_TO - FADE_FROM)).clamp(0.0, 1.0);
        let alpha = (2.0 * BASE_ALPHA * (1.0 - fade) * strength.clamp(0.0, 1.0)).min(254.0);
        if alpha < 1.0 {
            return None;
        }
        let grow = 1.0 + GROWTH * fade;
        let scale = [FOOTPRINT_SCALE[0] * grow, FOOTPRINT_SCALE[1] * grow];
        let mut grid = Grid {
            points: [[0.0; 3]; POINTS],
            misses: [0; 4],
            alpha: alpha as u8,
            fade,
        };
        for row in 0..4 {
            for column in 0..4 {
                let along = low[0] * scale[0] + (high[0] - low[0]) * scale[0] * column as f32 / 3.0;
                let across = low[1] * scale[1] + (high[1] - low[1]) * scale[1] * row as f32 / 3.0;
                let x = origin[0] + forward[0] * along + left[0] * across;
                let y = origin[1] + forward[1] * along + left[1] * across;
                let index = row * 4 + column;
                let floor = match ground([x, y]) {
                    Some(height) => height,
                    None => {
                        grid.misses[row] += 1;
                        under
                    }
                };
                let inner = ((index >> 1) ^ index) & 5 == 5;
                grid.points[index] = [x, y, floor + LIFT + if inner { INNER_LIFT } else { 0.0 }];
            }
        }
        (grid.vertex_count() > 0).then_some(grid)
    }

    fn strip_shown(&self, row: usize) -> bool {
        self.misses[row] + self.misses[row + 1] < 4
    }

    /// How many vertices [`Grid::vertices`] gives.
    pub fn vertex_count(&self) -> usize {
        (0..3).filter(|&row| self.strip_shown(row)).count() * (MOST_VERTICES / 3)
    }

    /// Position and texture coordinate, three to a triangle.
    pub fn vertices(&self) -> impl Iterator<Item = ([f32; 3], [f32; 2])> + '_ {
        (0..3)
            .filter(|&row| self.strip_shown(row))
            .flat_map(move |row| {
                (0..3).flat_map(move |column| {
                    let a = row * 4 + column;
                    let (b, c, d) = (a + 1, a + 4, a + 5);
                    [a, c, b, b, c, d].into_iter().map(move |index| {
                        (
                            self.points[index],
                            [(index % 4) as f32 / 3.0, (index / 4) as f32 / 3.0],
                        )
                    })
                })
            })
    }
}

/// The grid's points and the triangles drawn across them.
#[derive(Clone, Debug, PartialEq)]
pub struct Shadow {
    /// Position and texture coordinate, three to a triangle.
    pub vertices: Vec<([f32; 3], [f32; 2])>,
    pub alpha: u8,
    /// [`Grid::fade`].
    pub fade: f32,
}

/// The shadow of a car turned by `heading`: [`Grid::lay`] and its vertices.
pub fn build(
    origin: [f32; 3],
    heading: f32,
    low: [f32; 2],
    high: [f32; 2],
    strength: f32,
    ground: &mut dyn FnMut([f32; 2]) -> Option<f32>,
) -> Option<Shadow> {
    let (sin, cos) = heading.sin_cos();
    let axes = [[cos, sin], [-sin, cos]];
    let grid = Grid::lay(origin, axes, low, high, strength, ground)?;
    let mut vertices = Vec::with_capacity(MOST_VERTICES);
    vertices.extend(grid.vertices());
    Some(Shadow {
        vertices,
        alpha: grid.alpha,
        fade: grid.fade,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOW: [f32; 2] = [-2.2, -0.85];
    const HIGH: [f32; 2] = [2.2, 0.85];

    fn flat(height: f32) -> impl FnMut([f32; 2]) -> Option<f32> {
        move |_| Some(height)
    }

    /// The box of a car's parts takes 0.1 m on every side, and its shadow's
    /// rim lies 1.05 times that far out.
    #[test]
    fn a_footprint_is_the_parts_box_padded() {
        let (low, high) = footprint([-2.0, -0.9], [2.2, 0.9]);
        for (got, expected) in [low[0], low[1], high[0], high[1]]
            .into_iter()
            .zip([-2.1, -1.0, 2.3, 1.0])
        {
            assert!((got - expected).abs() < 1.0e-6);
        }
        let shadow = build([0.0; 3], 0.0, low, high, 1.0, &mut flat(0.0)).unwrap();
        let far = |axis: usize| {
            let along = shadow.vertices.iter().map(|vertex| vertex.0[axis]);
            along.fold(f32::MIN, f32::max)
        };
        assert!((far(0) - 2.3 * 1.05).abs() < 1.0e-4);
        assert!((far(1) - 1.0 * 1.05).abs() < 1.0e-4);
    }

    #[test]
    fn on_flat_ground_the_grid_lies_on_the_ground_under_the_footprint() {
        let shadow = build([10.0, 20.0, 0.6], 0.0, LOW, HIGH, 1.0, &mut flat(0.0)).unwrap();
        assert_eq!(shadow.vertices.len(), 54, "three strips of three quads");
        let fade = 0.6 / 3.0;
        let reach = 2.2 * 1.05 * (1.0 + 0.75 * fade);
        let xs = shadow.vertices.iter().map(|v| v.0[0]);
        let (min_x, max_x) = xs.fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
        assert!((min_x - (10.0 - reach)).abs() < 1.0e-4 && (max_x - (10.0 + reach)).abs() < 1.0e-4);
        // The rim 4 cm up, the inner points 12.
        for (position, uv) in &shadow.vertices {
            let rim = uv[0] == 0.0 || uv[0] == 1.0 || uv[1] == 0.0 || uv[1] == 1.0;
            let expected = if rim { 0.04 } else { 0.12 };
            assert!(
                (position[2] - expected).abs() < 1.0e-5,
                "{position:?} {uv:?}"
            );
        }
        assert_eq!(shadow.alpha, (228.0 * (1.0 - fade)) as u8);
    }

    #[test]
    fn it_fades_and_grows_as_the_car_rises() {
        let low = build([0.0, 0.0, 0.5], 0.0, LOW, HIGH, 1.0, &mut flat(0.0)).unwrap();
        let high = build([0.0, 0.0, 2.0], 0.0, LOW, HIGH, 1.0, &mut flat(0.0)).unwrap();
        assert!(high.alpha < low.alpha);
        let span = |s: &Shadow| {
            s.vertices.iter().map(|v| v.0[0]).fold(f32::MIN, f32::max)
                - s.vertices.iter().map(|v| v.0[0]).fold(f32::MAX, f32::min)
        };
        assert!(span(&high) > span(&low));
        assert!(build([0.0, 0.0, 3.5], 0.0, LOW, HIGH, 1.0, &mut flat(0.0)).is_none());
        assert!(build([0.0, 0.0, 0.5], 0.0, LOW, HIGH, 0.0, &mut flat(0.0)).is_none());
        assert!(build([0.0, 0.0, 0.5], 0.0, LOW, HIGH, 1.0, &mut |_| None).is_none());
    }

    #[test]
    fn it_turns_with_the_car_and_u_runs_along_it() {
        let shadow = build(
            [0.0, 0.0, 0.5],
            std::f32::consts::FRAC_PI_2,
            LOW,
            HIGH,
            1.0,
            &mut flat(0.0),
        )
        .unwrap();
        // Facing +y, the car's length lies along y, and so does u.
        let along_u = shadow
            .vertices
            .iter()
            .find(|v| v.1 == [1.0, 0.0])
            .unwrap()
            .0;
        let at_origin = shadow
            .vertices
            .iter()
            .find(|v| v.1 == [0.0, 0.0])
            .unwrap()
            .0;
        assert!(along_u[1] - at_origin[1] > 4.0);
        assert!((along_u[0] - at_origin[0]).abs() < 1.0e-4);
    }

    /// A row of points over no ground drops the strips on either side of it,
    /// as the original does; the rest still draws.
    #[test]
    fn strips_over_missing_ground_are_left_out() {
        let mut ground = |point: [f32; 2]| if point[1] > 0.9 { None } else { Some(0.0) };
        let shadow = build([0.0, 0.0, 0.5], 0.0, LOW, HIGH, 1.0, &mut ground).unwrap();
        assert_eq!(shadow.vertices.len(), 36, "the last strip is gone");
    }
}
