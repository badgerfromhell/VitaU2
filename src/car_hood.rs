//! The hood opening on the paint screen's engine (after runs 0071 to
//! 0078, the engine trim's colours could not be seen with the bonnet
//! shut). The original opens it: entering the Engine
//! area's swatches, `0x55CC50` calls `0x4C1860(0, 1, 1.0)`, which asks the
//! garage's car (`0x61F820`) for part 0, the hood, to open, and leaving
//! closes it (`0x563410`, `0x4C1860(0, 0, 1.0)`).
//!
//! The motion is each car's own, `CARS/<CAR>/PARTS_ANIMATIONS.bin`:
//!
//! - an animation bank per part and style, `<CAR>_ZAM_HOOD_REG` for a hood
//!   hinged at its rear (`0x433AD0` names them: REG, FRONT and four splits
//!   for the hood, REG for the trunk, REG, SCISSOR, SUICIDE and WIDE1..4 for
//!   each door), whose `_q` is a raw node of one quaternion a frame at 30
//!   frames a second, 31 frames for the hood, and whose `_t` holds nothing;
//! - chunk `0x37100` (`0x4381A4` loads it), the pivots: a matrix each at
//!   `+0x10` (the hood's REG), `+0x50` (FRONT), ... `+0x310` (the trunk),
//!   read by part and style in `0x433F40`. With the animation's translation
//!   zero (`0x434190` tests it), the pivot's is the hinge: the 240SX's hood
//!   turns about (0.856, 0, 0.623), its rear edge's top.
//!
//! So the hood's faces go `p -> pivot + R(q) (p - pivot)`. The engine's
//! regular hood only: split hoods are not fitted in the runtime, and the
//! speeds `0x434190` scales by are left at 1.

use crate::world_anim::{self, Matrix};

/// The chunk of pivots.
const PIVOTS: u32 = 0x0003_7100;
/// The hood's REG pivot matrix in the aligned payload.
const HOOD_REG_AT: usize = 0x10;
/// The part animations play at the world's 30 frames a second.
pub const FRAMES_PER_SECOND: f32 = 30.0;

/// A car's opening: its hinge, its rotation a frame and, for a scissor or
/// wide door, its push (`0x6235C4..0x624184`, DOORS_HOODS.md E).
#[derive(Clone, Debug, PartialEq)]
pub struct HoodOpen {
    pub pivot: [f32; 3],
    /// `x, y, z, w` a frame, frame 0 shut.
    pub keys: Vec<[f32; 4]>,
    /// The `_t` track, a point a frame, where the bank has one (SCISSOR and
    /// WIDE doors): the hinge carried out, `d = t - pivot`.
    pub moves: Vec<[f32; 3]>,
    /// The pivot's 3x3 inverted, where the part and style apply it (the
    /// hood in every style, SCISSOR and WIDE doors: `0x623A6A..0x623ADC`);
    /// the split hoods' first key is that rotation. Identity otherwise.
    pub inverse: [[f32; 3]; 3],
}

const IDENTITY3: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn invert3(m: [[f32; 3]; 3]) -> Option<[[f32; 3]; 3]> {
    let c = |r: usize, k: usize| m[r][k];
    let det = c(0, 0) * (c(1, 1) * c(2, 2) - c(1, 2) * c(2, 1))
        - c(0, 1) * (c(1, 0) * c(2, 2) - c(1, 2) * c(2, 0))
        + c(0, 2) * (c(1, 0) * c(2, 1) - c(1, 1) * c(2, 0));
    if det.abs() < 1e-8 {
        return None;
    }
    let inv = 1.0 / det;
    Some([
        [
            (c(1, 1) * c(2, 2) - c(1, 2) * c(2, 1)) * inv,
            (c(0, 2) * c(2, 1) - c(0, 1) * c(2, 2)) * inv,
            (c(0, 1) * c(1, 2) - c(0, 2) * c(1, 1)) * inv,
        ],
        [
            (c(1, 2) * c(2, 0) - c(1, 0) * c(2, 2)) * inv,
            (c(0, 0) * c(2, 2) - c(0, 2) * c(2, 0)) * inv,
            (c(0, 2) * c(1, 0) - c(0, 0) * c(1, 2)) * inv,
        ],
        [
            (c(1, 0) * c(2, 1) - c(1, 1) * c(2, 0)) * inv,
            (c(0, 1) * c(2, 0) - c(0, 0) * c(2, 1)) * inv,
            (c(0, 0) * c(1, 1) - c(0, 1) * c(1, 0)) * inv,
        ],
    ])
}

fn f32_at(bytes: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

impl HoodOpen {
    /// Out of a car's `PARTS_ANIMATIONS.bin`: the `0x37100` chunk's hood
    /// pivot and `<CAR>_ZAM_HOOD_REG_q`.
    pub fn parse(bytes: &[u8], car: &str) -> Option<Self> {
        Self::parse_bank(bytes, &format!("{car}_ZAM_HOOD_REG_q"), HOOD_REG_AT)
    }

    /// Any opening's: the pivot matrix at `pivot_at` in the `0x37100`
    /// chunk's aligned payload (`0x433F40`'s table) and the bank `bank`
    /// (`car_openings`).
    pub fn parse_bank(bytes: &[u8], bank: &str, pivot_at: usize) -> Option<Self> {
        Self::parse_styled(bytes, bank, pivot_at, false)
    }

    /// [`Self::parse_bank`] with the bank's `_t` track (`bank` names the
    /// `_q`) and, when `inverse`, the pivot's 3x3 inverted.
    pub fn parse_styled(bytes: &[u8], bank: &str, pivot_at: usize, inverse: bool) -> Option<Self> {
        let mut rotation = IDENTITY3;
        let mut pivot = None;
        let mut at = 0usize;
        while at + 8 <= bytes.len() {
            let id = u32::from_le_bytes(bytes[at..at + 4].try_into().ok()?);
            let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().ok()?) as usize;
            if id == PIVOTS {
                let base = (at + 8 + 0xF) & !0xF;
                let m = base + pivot_at;
                pivot = Some([
                    f32_at(bytes, m + 48)?,
                    f32_at(bytes, m + 52)?,
                    f32_at(bytes, m + 56)?,
                ]);
                for (r, row) in rotation.iter_mut().enumerate() {
                    for (k, value) in row.iter_mut().enumerate() {
                        *value = f32_at(bytes, m + 16 * r + 4 * k)?;
                    }
                }
            }
            at += 8 + size;
        }
        let keys = world_anim::Scene::raw_track(bytes, bank)?
            .into_iter()
            .filter(|key| key.len() == 4)
            .map(|key| [key[0], key[1], key[2], key[3]])
            .collect::<Vec<_>>();
        let moves = bank
            .strip_suffix("_q")
            .and_then(|stem| world_anim::Scene::raw_track(bytes, &format!("{stem}_t")))
            .unwrap_or_default()
            .into_iter()
            .filter(|key| key.len() == 3)
            .map(|key| [key[0], key[1], key[2]])
            .collect();
        let inverse = if inverse {
            invert3(rotation).unwrap_or(IDENTITY3)
        } else {
            IDENTITY3
        };
        (!keys.is_empty()).then_some(Self {
            pivot: pivot?,
            keys,
            moves,
            inverse,
        })
    }

    /// The last frame, fully open.
    pub fn open_frame(&self) -> f32 {
        self.keys.len().saturating_sub(1) as f32
    }

    /// The rotation at `frame`, the keys blended normalised-linear with the
    /// hemisphere test (`0x6E4450`, N22), the first and last held.
    fn key(&self, frame: f32) -> [f32; 4] {
        let last = self.keys.len() - 1;
        let frame = frame.clamp(0.0, last as f32);
        let low = frame.floor() as usize;
        let high = (low + 1).min(last);
        let t = frame - low as f32;
        let (a, mut b) = (self.keys[low], self.keys[high]);
        let dot = a[0] * b[0] + a[2] * b[2] + a[1] * b[1] + a[3] * b[3];
        if dot <= 0.0 {
            b = b.map(|c| -c);
        }
        let q: [f32; 4] = std::array::from_fn(|c| a[c] * (1.0 - t) + b[c] * t);
        let length = q.iter().map(|c| c * c).sum::<f32>().sqrt();
        if length > 1e-12 {
            q.map(|c| c / length)
        } else {
            a
        }
    }

    /// The push at `frame` (`0x6E7390`, linear), `d = t - pivot`; none when
    /// the track is absent or its point is nought (`0x4343D2`).
    fn push(&self, frame: f32) -> [f32; 3] {
        let Some(last) = self.moves.len().checked_sub(1) else {
            return [0.0; 3];
        };
        let frame = frame.clamp(0.0, last as f32);
        let low = frame.floor() as usize;
        let high = (low + 1).min(last);
        let t = frame - low as f32;
        let at: [f32; 3] =
            std::array::from_fn(|c| self.moves[low][c] * (1.0 - t) + self.moves[high][c] * t);
        if at.iter().all(|c| c.abs() < 1e-6) {
            return [0.0; 3];
        }
        std::array::from_fn(|c| at[c] - self.pivot[c])
    }

    /// The part's faces from shut to `frame`, a row-vector matrix:
    /// `x' = (x - h) R1i R2 + h + d` (`0x6235C4..0x624184`).
    pub fn motion(&self, frame: f32) -> Matrix {
        let to = |t: [f32; 3]| world_anim::pose_matrix([1.0; 3], [0.0, 0.0, 0.0, 1.0], t);
        let rotation = world_anim::pose_matrix([1.0; 3], self.key(frame), [0.0; 3]);
        let mut inverse = to([0.0; 3]);
        for r in 0..3 {
            for k in 0..3 {
                inverse[r][k] = self.inverse[r][k];
            }
        }
        let [x, y, z] = self.pivot;
        let d = self.push(frame);
        world_anim::multiply(
            &world_anim::multiply(
                &world_anim::multiply(&to([-x, -y, -z]), &inverse),
                &rotation,
            ),
            &to([x + d[0], y + d[1], z + d[2]]),
        )
    }
}

/// Where the hood is: shut at 0, open at the last frame, moving toward the
/// one asked for at 30 frames a second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hood {
    pub frame: f32,
}

impl Hood {
    /// One step of `dt` seconds toward open or shut; whether it moved.
    pub fn step(&mut self, open: bool, last_frame: f32, dt: f32) -> bool {
        let target = if open { last_frame } else { 0.0 };
        let was = self.frame;
        let step = FRAMES_PER_SECOND * dt.max(0.0);
        self.frame = if self.frame < target {
            (self.frame + step).min(target)
        } else {
            (self.frame - step).max(target)
        };
        self.frame != was
    }

    /// Whether it stands shut.
    pub fn shut(&self) -> bool {
        self.frame <= 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(car: &str) -> Option<HoodOpen> {
        let bytes = std::fs::read(format!("../nfsu2/CARS/{car}/PARTS_ANIMATIONS.bin")).ok()?;
        HoodOpen::parse(&bytes, car)
    }

    /// The 240SX's hood turns about its rear edge's top and opens upward:
    /// its front edge, (2.161, 0, 0.648) shut, climbs by more than half a
    /// metre over the 31 frames, while the hinge stays.
    #[test]
    fn the_hood_opens_up_about_its_hinge() {
        let Some(hood) = read("240SX") else {
            return;
        };
        assert!((hood.pivot[0] - 0.856).abs() < 1e-3 && (hood.pivot[2] - 0.623).abs() < 1e-3);
        assert_eq!(hood.keys.len(), 31);
        assert_eq!(hood.keys[0], [0.0, 0.0, 0.0, 1.0]);
        let shut = world_anim::transform(&hood.motion(0.0), [2.161, 0.0, 0.648]);
        assert!((shut[0] - 2.161).abs() < 1e-4 && (shut[2] - 0.648).abs() < 1e-4);
        let open = world_anim::transform(&hood.motion(hood.open_frame()), [2.161, 0.0, 0.648]);
        assert!(open[2] - 0.648 > 0.5, "the front at {open:?}");
        let hinge = world_anim::transform(&hood.motion(hood.open_frame()), hood.pivot);
        assert!((0..3).all(|k| (hinge[k] - hood.pivot[k]).abs() < 1e-4));
        // The Miata's too, at its own hinge.
        let miata = read("MIATA").expect("the Miata's");
        assert!((miata.pivot[0] - 0.371).abs() < 1e-3);
    }

    /// Asked open it runs to the last frame in about a second, and back.
    #[test]
    fn the_hood_runs_open_and_shut() {
        let mut hood = Hood::default();
        let mut steps = 0;
        while hood.step(true, 30.0, 1.0 / 60.0) {
            steps += 1;
        }
        assert_eq!(hood.frame, 30.0);
        assert!((59..=61).contains(&steps), "{steps}");
        assert!(!hood.shut());
        while hood.step(false, 30.0, 1.0 / 60.0) {}
        assert!(hood.shut());
    }
}
