//! The car's visible damage (item 192, research note N74,
//! `tools/research-next/n74_handover_spec.json` and its 17 packets).
//!
//! **The original's**:
//! - **Who has it**: a car whose `GLOBALB.BUN` record's `+0x844` is 0, the
//!   31 regular models, gets the 0x170-byte damage object at `car+0x958`
//!   (`0x601110`, `0x63A360`); the 15 traffic models (class 2) none, and
//!   their hits stop at `0x593BF0`'s null test. The player's and the racers'
//!   cars alike.
//! - **A hit** (`0x5A0B00`, the car's impulse at a point): the impulse
//!   scaled by `min(1, (1/1.85) / inverse mass)`, its length times 0.013
//!   (`0x7FBEEC`) at the contact point in the body's frame (`0x593BF0`,
//!   the body matrix's inverse: about the centre of gravity). Admitted with
//!   the race's damage switch on (`0x89E7D2`) and the strength 0.05 or more
//!   (`0x637C70`, `0x7A677C`).
//! - **The surface**: 32 cells round the car's plan, by the contact's x and
//!   y against the car's box (`0x60C1D0`, [`cell`]); the hit's cell takes
//!   the strength and the four on each side half as much again each
//!   (`0x7A6778`), round the ring. A cell is a byte, 0 to 128, its level
//!   over 128 (`0x610F30`, `0x610A70`).
//! - **The parts**: 15 named markers (`0x8036F8`, [`PARTS`]) each take the
//!   cell under it (`0x610E00`, on the fitted parts' markers, the last of a
//!   name kept); its tier is how many of its three thresholds the cell's
//!   level reaches (`0x610EA0`), packed two bits a part. A hit that would
//!   change a tier while its whole strength is under 0.2 (`0x7A6780`) puts
//!   the cell back.
//! - **Shown** only while the object is active (`+0x8`, `0x63A4B0`), which
//!   two things set: a drag's crash, the car totaled (`0x59FB70` under the
//!   drag's `0x89E7D8`), and the hard-hit Jump Camera, the human's alone
//!   (`0x5A0107..0x5A012D`: every cell full, [`Damage::fill`], then shown).
//!   Then each part whose tier changed bursts its effect
//!   (`0x633EF0` to `0x61FB00`: `CARFX_BREAK_*`, at 0.1, 0.4 or 1 by the
//!   tier, [`TIER_AMPLITUDES`]) and the six windows draw `WINDOW`,
//!   `WINDOW_DAMAGE0`, `1` or `2` by theirs (`0x615280`, `0x802740`, over
//!   the faces that name `WINDOW_FRONT` to `WINDOW_RIGHT_REAR`).
//! - **Repair** (`0x637D70`, then `0x63A4B0(0)`): every car's before a
//!   race's start or finish placement (`0x430430`), and the player's at
//!   every end of the Jump Camera's modes 6 and 7 (`0x5FFE70`,
//!   `0x5FFECC..0x5FFEE8`); the object is built again with the model.
//! - The damage switch is on in every race but a drift (`0x4FF070`,
//!   `0x53FEB0` clear it where they set the drift's `0x89E7D9`), and in
//!   free roam (`0x5404A0` copies `0x7FAA44`, 1).
//!
//! **Not built**: the six float levels the hit also adds to (`0x61CDD0`,
//! the damage object's `+0x100`), which nothing seen reads (N74: no named
//! `DAMAGE_*` solid in any of the 57 packs, no bend); the second window
//! ladder (`0x802750`, `WINDOW2_*`), which no car's faces name; the
//! secondary state `0x633D50` keeps.

/// `0x7FBEEC`: the impulse's length to a hit's strength.
pub const IMPULSE_SCALE: f32 = 0.013;
/// `0x7A677C`: the least strength admitted.
pub const ADMISSION: f32 = 0.05;
/// `0x7A6778`: each step round the ring halves the strength.
pub const NEIGHBOUR_SHARE: f32 = 0.5;
/// `0x637D1B`: four cells each side.
pub const NEIGHBOURS: usize = 4;
/// The ring's cells (`+0x14..+0x33`).
pub const CELLS: usize = 32;
/// `0x784540`, `0x787AF0`: a cell's byte over its level.
pub const CELL_SCALE: f32 = 128.0;
/// `0x7A6780`: a hit under this strength changes no tier.
pub const TIER_GATE: f32 = 0.2;
/// `0x7881F4`: the plan's bins each way.
pub const GRID: f64 = 8.0;
/// `0x637D45`: the hard-hit Jump Camera's fill adds a whole level to each
/// cell.
pub const FILL_LEVEL: f32 = 1.0;
/// `0x637D40`: its strength, far over [`TIER_GATE`].
pub const FILL_STRENGTH: f32 = 9999.0;
/// `0x803914`: a changed part's burst by its new tier.
pub const TIER_AMPLITUDES: [f32; 4] = [0.0, 0.1, 0.4, 1.0];

/// One of the 15 descriptors at `0x8036F8` (36 bytes each): the marker
/// whose position picks its cell, its thresholds and its effect.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    /// The marker's name (`+0x4`, its hash; the name out of `bStringHash`
    /// over the car geometry's and the executable's strings).
    pub marker: &'static str,
    pub hash: u32,
    /// `+0xC..+0x14`, low to high.
    pub thresholds: [f32; 3],
    /// `+0x1C`: the effect `0x61FB00` is asked for, `CARFX_*` by number
    /// ([`EFFECTS`]).
    pub effect: usize,
}

/// `0x8036F8..0x803914`. The research packet named the second and third the
/// rear and the front plate; their hashes are `FRONT_LICENSE_PLATE` and
/// `REAR_LICENSE_PLATE`, whose effects are 17 and 18 in that order.
pub const PARTS: [Part; 15] = [
    Part {
        marker: "LEFT_SIDE_MIRROR",
        hash: 0xC4EC_23C8,
        thresholds: [0.25, 0.5, 0.75],
        effect: 15,
    },
    Part {
        marker: "RIGHT_SIDE_MIRROR",
        hash: 0x0BEA_251B,
        thresholds: [0.25, 0.5, 0.75],
        effect: 16,
    },
    Part {
        marker: "FRONT_LICENSE_PLATE",
        hash: 0xAA35_C17F,
        thresholds: [0.25, 0.5, 0.75],
        effect: 17,
    },
    Part {
        marker: "REAR_LICENSE_PLATE",
        hash: 0xC805_F7E0,
        thresholds: [0.25, 0.5, 0.75],
        effect: 18,
    },
    Part {
        marker: "LEFT_HEADLIGHT",
        hash: 0x9DB9_0133,
        thresholds: [0.25, 0.35, 0.5],
        effect: 19,
    },
    Part {
        marker: "RIGHT_HEADLIGHT",
        hash: 0xD090_91C6,
        thresholds: [0.25, 0.35, 0.5],
        effect: 20,
    },
    Part {
        marker: "LEFT_BRAKELIGHT",
        hash: 0x31A6_6786,
        thresholds: [0.25, 0.45, 0.65],
        effect: 21,
    },
    Part {
        marker: "RIGHT_BRAKELIGHT",
        hash: 0xBF70_0A79,
        thresholds: [0.25, 0.45, 0.65],
        effect: 22,
    },
    Part {
        marker: "FRONT_WINDOW",
        hash: 0x6EC7_E79F,
        thresholds: [0.15, 0.3, 0.45],
        effect: 24,
    },
    Part {
        marker: "REAR_WINDOW",
        hash: 0x3F68_F920,
        thresholds: [0.05, 0.1, 0.15],
        effect: 25,
    },
    Part {
        marker: "LEFT_FRONT_WINDOW",
        hash: 0x3DF2_8F69,
        thresholds: [0.05, 0.1, 0.15],
        effect: 26,
    },
    Part {
        marker: "LEFT_REAR_WINDOW",
        hash: 0xE898_CFAA,
        thresholds: [0.05, 0.1, 0.15],
        effect: 27,
    },
    Part {
        marker: "RIGHT_FRONT_WINDOW",
        hash: 0x64B0_BB1C,
        thresholds: [0.05, 0.1, 0.15],
        effect: 28,
    },
    Part {
        marker: "RIGHT_REAR_WINDOW",
        hash: 0x2F96_D0FD,
        thresholds: [0.05, 0.1, 0.15],
        effect: 29,
    },
    Part {
        marker: "RADIATOR",
        hash: 0x6810_0815,
        thresholds: [0.7, 0.85, 0.95],
        effect: 6,
    },
];

/// The windows' parts: `0x615280` loops parts 8 to 13.
pub const FIRST_WINDOW: usize = 8;
pub const WINDOWS: usize = 6;

/// The texture names the windows' faces carry, which the car's renderer
/// maps to the window's tier's texture (`0x638190`: `+0x708` to `+0x758`,
/// each a 16-byte slot whose `+4` `0x615280` writes), parts 8 to 13 in
/// order.
pub const WINDOW_FACES: [&str; WINDOWS] = [
    "WINDOW_FRONT",
    "WINDOW_REAR",
    "WINDOW_LEFT_FRONT",
    "WINDOW_LEFT_REAR",
    "WINDOW_RIGHT_FRONT",
    "WINDOW_RIGHT_REAR",
];

/// [`WINDOW_FACES`]' hashes, the slots' `+0` in `0x638190`.
pub const WINDOW_FACE_HASHES: [u32; WINDOWS] = [
    0x7B22_0DDF,
    0x1B07_63A0,
    0xE7E4_EF49,
    0x4CDE_BFCA,
    0x60F8_B13C,
    0x0AB8_8F5D,
];

/// The window (0 to 5) a face's texture name puts it in.
pub fn window_of_face(texture_hash: u32) -> Option<usize> {
    WINDOW_FACE_HASHES
        .iter()
        .position(|&hash| hash == texture_hash)
}

/// `0x802740`: a window's texture by its tier, all four in `GLOBALB.BUN`.
pub const WINDOW_TEXTURES: [&str; 4] = [
    "WINDOW",
    "WINDOW_DAMAGE0",
    "WINDOW_DAMAGE1",
    "WINDOW_DAMAGE2",
];

/// `0x4027C0`: the car effects by number (8 bytes each, the name first).
pub const EFFECTS: [&str; 30] = [
    "CARFX_NONE",
    "CARFX_DRIVE_OVER",
    "CARFX_DRIVE_OVER2",
    "CARFX_SKID_SMOKE",
    "CARFX_TIRE_SPEW",
    "CARFX_BOTTOM_OUT",
    "CARFX_DAM_RADIATOR",
    "CARFX_DAM_ENGINE",
    "CARFX_BLOWN_TIRE",
    "CARFX_DRIVE_ON_FLAT_TIRE",
    "CARFX_NITRO",
    "CARFX_EXHAUST_SMOKE",
    "CARFX_EXHAUST_BLOWOFF",
    "CARFX_NOS_BLOWOFF",
    "CARFX_NOS_BLOWOFF_TIRES",
    "CARFX_BREAK_SIDE_MIRROR_LEFT",
    "CARFX_BREAK_SIDE_MIRROR_RIGHT",
    "CARFX_BREAK_LICENSE_PLATE_FRONT",
    "CARFX_BREAK_LICENSE_PLATE_RIGHT",
    "CARFX_BREAK_HEADLIGHT_LEFT",
    "CARFX_BREAK_HEADLIGHT_RIGHT",
    "CARFX_BREAK_BRAKELIGHT_LEFT",
    "CARFX_BREAK_BRAKELIGHT_RIGHT",
    "CARFX_BREAK_BRAKELIGHT_CENTRE",
    "CARFX_BREAK_WINDSHIELD",
    "CARFX_BREAK_WINDOW_REAR",
    "CARFX_BREAK_WINDOW_LEFT_FRONT",
    "CARFX_BREAK_WINDOW_LEFT_REAR",
    "CARFX_BREAK_WINDOW_RIGHT_FRONT",
    "CARFX_BREAK_WINDOW_RIGHT_REAR",
];

/// `0x60C1D0`: the ring's cell of a point at `x`, `y` across the car's box
/// (0 to 1 inside it). The native compares in the x87's width; f64 here.
pub fn cell_of_normalized(x: f64, y: f64) -> usize {
    let bin = |value: f64| ((value * GRID).trunc() as i64).clamp(0, 7) as usize;
    let (xi, yi) = (bin(x), bin(y));
    if x > y {
        if x > 1.0 - y {
            8 - yi
        } else {
            16 - xi
        }
    } else if x > 1.0 - y {
        24 + xi
    } else {
        16 + yi
    }
}

/// [`cell_of_normalized`] of a point in the car's frame against its box's
/// plan, `min` and `max` its x and y; `None` for a box with no width.
pub fn cell(point: [f32; 2], min: [f32; 2], max: [f32; 2]) -> Option<usize> {
    let across = |axis: usize| {
        let span = f64::from(max[axis]) - f64::from(min[axis]);
        (span > 0.0).then(|| (f64::from(point[axis]) - f64::from(min[axis])) / span)
    };
    Some(cell_of_normalized(across(0)?, across(1)?))
}

/// `0x610EA0`'s count: how many of a part's thresholds `level` reaches.
pub fn tier(level: f32, thresholds: [f32; 3]) -> u32 {
    thresholds
        .iter()
        .filter(|&&threshold| threshold <= level)
        .count() as u32
}

/// A part's tier changed to a nonzero one while shown: its effect at the
/// tier's amplitude (`0x61FB00(effect, amplitude, 0, 0)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burst {
    pub part: usize,
    pub effect: usize,
    pub amplitude: f32,
}

/// One car's damage object (`car+0x958`).
#[derive(Clone, Debug, PartialEq)]
pub struct Damage {
    /// `+0x14..+0x33`.
    cells: [u8; CELLS],
    /// `+0x34`: their sum.
    sum: u16,
    /// `+0x58`, `+0x60`: the box's plan, x and y.
    min: [f32; 2],
    max: [f32; 2],
    /// `+0xE8`: each part's cell, `None` with no marker.
    part_cells: [Option<u8>; PARTS.len()],
    /// `+0xE0`: the tiers as last worked out, two bits a part.
    tiers: u32,
    /// `+0xE4`: the tiers as last shown.
    shown: u32,
    /// `+0x8`.
    active: bool,
}

impl Damage {
    /// A new object (`0x63A360`) on the car's box plan, its parts on the
    /// fitted parts' markers, `(hash, x, y)` in the car's frame, in their
    /// order (`0x610E00`: a later marker of a name overwrites).
    pub fn new(
        min: [f32; 2],
        max: [f32; 2],
        markers: impl IntoIterator<Item = (u32, [f32; 2])>,
    ) -> Self {
        let mut part_cells = [None; PARTS.len()];
        for (hash, at) in markers {
            if let Some(index) = PARTS.iter().position(|part| part.hash == hash) {
                part_cells[index] = cell(at, min, max).map(|cell| cell as u8);
            }
        }
        Damage {
            cells: [0; CELLS],
            sum: 0,
            min,
            max,
            part_cells,
            tiers: 0,
            shown: 0,
            active: false,
        }
    }

    pub fn active(&self) -> bool {
        self.active
    }

    pub fn cells(&self) -> &[u8; CELLS] {
        &self.cells
    }

    pub fn sum(&self) -> u16 {
        self.sum
    }

    pub fn part_cell(&self, part: usize) -> Option<usize> {
        self.part_cells
            .get(part)
            .copied()
            .flatten()
            .map(usize::from)
    }

    /// A part's tier as last shown.
    pub fn shown_tier(&self, part: usize) -> u32 {
        (self.shown >> (2 * part)) & 3
    }

    /// A part's tier as last worked out, shown or not.
    pub fn tier(&self, part: usize) -> u32 {
        (self.tiers >> (2 * part)) & 3
    }

    /// The texture a window (0 to 5) draws, [`WINDOW_TEXTURES`]' index.
    pub fn window_texture(&self, window: usize) -> usize {
        self.shown_tier(FIRST_WINDOW + window) as usize
    }

    /// Whether any window draws other than `WINDOW`.
    pub fn any_window(&self) -> bool {
        (0..WINDOWS).any(|window| self.window_texture(window) != 0)
    }

    /// `0x610EA0`: every mapped part's tier from its cell; all 0 with the
    /// damage switch off.
    fn work_out(&self, enabled: bool) -> u32 {
        let mut packed = 0;
        for (index, part) in PARTS.iter().enumerate() {
            let Some(cell) = self.part_cells[index] else {
                continue;
            };
            let level = if enabled {
                f32::from(self.cells[usize::from(cell)]) / CELL_SCALE
            } else {
                0.0
            };
            packed |= tier(level, part.thresholds) << (2 * index);
        }
        packed
    }

    /// `0x610A70`: a cell set to `level`, the sum kept.
    fn store(&mut self, cell: usize, level: f32) {
        let byte = (level * CELL_SCALE) as u8;
        self.sum = self
            .sum
            .wrapping_add(u16::from(byte))
            .wrapping_sub(u16::from(self.cells[cell]));
        self.cells[cell] = byte;
    }

    /// `0x610F30`: `delta` added to a cell's level, 0 to 1; put back if it
    /// changes a tier while the hit's whole strength `full` is under the
    /// gate.
    fn paint(&mut self, cell: usize, delta: f32, full: f32, enabled: bool) {
        let old = f32::from(self.cells[cell]) / CELL_SCALE;
        let level = (delta + old).clamp(0.0, 1.0);
        if old == level {
            return;
        }
        self.store(cell, level);
        let tiers = self.work_out(enabled);
        if tiers != self.tiers {
            if full < TIER_GATE {
                self.store(cell, old);
                return;
            }
            self.tiers = tiers;
        }
    }

    /// `0x633EF0`: while active, the tiers worked out again, and each part
    /// whose shown tier changes to a nonzero one bursts.
    fn refresh(&mut self, enabled: bool, bursts: &mut Vec<Burst>) {
        if !self.active {
            return;
        }
        self.tiers = self.work_out(enabled);
        if self.tiers == self.shown {
            return;
        }
        for (index, part) in PARTS.iter().enumerate() {
            let shift = 2 * index;
            let new = (self.tiers >> shift) & 3;
            if new != (self.shown >> shift) & 3 {
                // Tier 1 also calls `0x4031C0`, a bare `ret 4`.
                if part.effect != 0 && new != 0 {
                    bursts.push(Burst {
                        part: index,
                        effect: part.effect,
                        amplitude: TIER_AMPLITUDES[new as usize],
                    });
                }
                self.shown = (self.shown & !(3 << shift)) | (new << shift);
            }
        }
    }

    /// `0x593BF0` and `0x637C70`: an impulse of length `impulse` (after
    /// `0x5A0B00`'s mass scale) at `local`, in the body's frame about its
    /// centre of gravity. `enabled` is the race's damage switch
    /// (`0x89E7D2`). The bursts it shows, if active.
    pub fn hit(&mut self, local: [f32; 3], impulse: f32, enabled: bool) -> Vec<Burst> {
        let mut bursts = Vec::new();
        let strength = IMPULSE_SCALE * impulse;
        if !enabled || strength.is_nan() || strength < ADMISSION {
            return bursts;
        }
        let Some(centre) = cell([local[0], local[1]], self.min, self.max) else {
            return bursts;
        };
        self.paint(centre, strength, strength, enabled);
        let mut share = strength;
        for step in 1..=NEIGHBOURS {
            share *= NEIGHBOUR_SHARE;
            self.paint((centre + step) % CELLS, share, strength, enabled);
            self.paint((centre + CELLS - step) % CELLS, share, strength, enabled);
        }
        self.refresh(enabled, &mut bursts);
        bursts
    }

    /// `0x63A4B0`: shown or not; turned on, what changed bursts.
    pub fn activate(&mut self, on: bool, enabled: bool) -> Vec<Burst> {
        let mut bursts = Vec::new();
        if self.active != on {
            self.active = on;
            if on {
                self.refresh(enabled, &mut bursts);
            }
        }
        bursts
    }

    /// `0x637D30`, the hard-hit Jump Camera's (`0x5A0124`): every cell
    /// full (`0x610F30(cell, 1.0, 9999.0)`), then the tail jump's refresh,
    /// so an object already shown bursts here.
    pub fn fill(&mut self, enabled: bool) -> Vec<Burst> {
        for cell in 0..CELLS {
            self.paint(cell, FILL_LEVEL, FILL_STRENGTH, enabled);
        }
        let mut bursts = Vec::new();
        self.refresh(enabled, &mut bursts);
        bursts
    }

    /// `0x637D70` then `0x63A4B0(0)`: every cell cleared, the tiers shown
    /// again while still active, and off. Before a race's start or finish
    /// placement (`0x430430`) and at every end of the Jump Camera's modes 6
    /// and 7 (`0x5FFE70`, `0x5FFECC..0x5FFEE8`).
    pub fn repair(&mut self, enabled: bool) {
        self.cells = [0; CELLS];
        self.sum = 0;
        let mut bursts = Vec::new();
        self.refresh(enabled, &mut bursts);
        // Tiers falling to 0 burst nothing; the windows clear.
        debug_assert!(bursts.is_empty());
        self.active = false;
    }
}

/// `0x593BF0`'s point: `point - centre` in the body's frame, its rotation
/// `forward`, `left` and `up` (the inverse of the body's matrix).
pub fn body_point(point: [f32; 3], centre: [f32; 3], axes: [[f32; 3]; 3]) -> [f32; 3] {
    let offset = [
        point[0] - centre[0],
        point[1] - centre[1],
        point[2] - centre[2],
    ];
    axes.map(|axis| axis[0] * offset[0] + axis[1] * offset[1] + axis[2] * offset[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(name: &str) -> u32 {
        name.bytes().fold(0xFFFF_FFFFu32, |h, b| {
            h.wrapping_mul(33).wrapping_add(u32::from(b))
        })
    }

    /// The descriptors' hashes are their markers' names, and the effects'
    /// names are the table's.
    #[test]
    fn the_parts_are_their_markers() {
        for part in PARTS {
            assert_eq!(hash(part.marker), part.hash, "{}", part.marker);
        }
        assert_eq!(EFFECTS[24], "CARFX_BREAK_WINDSHIELD");
        assert_eq!(EFFECTS[PARTS[2].effect], "CARFX_BREAK_LICENSE_PLATE_FRONT");
        assert_eq!(hash(WINDOW_TEXTURES[1]), 0x0A15_5545);
        assert_eq!(hash(WINDOW_TEXTURES[0]), 0x834B_8017);
        for (face, want) in WINDOW_FACES.iter().zip(WINDOW_FACE_HASHES) {
            assert_eq!(hash(face), want, "{face}");
        }
        assert_eq!(window_of_face(0x60F8_B13C), Some(4));
        assert_eq!(window_of_face(0x834B_8017), None);
    }

    /// `n74_cells_spec.json`'s eleven vectors.
    #[test]
    fn the_cells_are_the_packets() {
        for (x, y, want) in [
            (0.1, 0.1, 16),
            (0.9, 0.1, 9),
            (0.1, 0.9, 24),
            (0.9, 0.9, 31),
            (0.5, 0.5, 20),
            (0.5, 0.25, 12),
            (0.25, 0.5, 20),
            (-0.25, 0.5, 20),
            (1.25, 0.5, 4),
            (0.5, -0.25, 12),
            (0.5, 1.25, 28),
        ] {
            assert_eq!(cell_of_normalized(x, y), want, "{x} {y}");
        }
        assert_eq!(
            cell([1.0, 0.0], [-2.0, -1.0], [2.0, 1.0]),
            Some(cell_of_normalized(0.75, 0.5))
        );
        assert_eq!(cell([0.0, 0.0], [1.0, 0.0], [1.0, 1.0]), None);
    }

    /// `n74_states_spec.json`: a part's tier by its cell's byte.
    #[test]
    fn the_tiers_are_the_packets() {
        let mirror = PARTS[0].thresholds;
        let front = PARTS[8].thresholds;
        let rear = PARTS[9].thresholds;
        let radiator = PARTS[14].thresholds;
        for (thresholds, byte, want) in [
            (mirror, 31, 0),
            (mirror, 32, 1),
            (mirror, 63, 1),
            (mirror, 64, 2),
            (mirror, 95, 2),
            (mirror, 96, 3),
            (front, 19, 0),
            (front, 20, 1),
            (front, 38, 1),
            (front, 39, 2),
            (front, 57, 2),
            (front, 58, 3),
            (rear, 6, 0),
            (rear, 7, 1),
            (rear, 13, 2),
            (rear, 20, 3),
            (radiator, 89, 0),
            (radiator, 90, 1),
            (radiator, 109, 2),
            (radiator, 122, 3),
        ] {
            assert_eq!(
                tier(f32::from(byte as u8) / CELL_SCALE, thresholds),
                want,
                "{byte}"
            );
        }
    }

    /// A car with only its windscreen's marker, on cell 20 (the box's
    /// middle).
    fn windscreen() -> Damage {
        Damage::new([-1.0, -1.0], [1.0, 1.0], [(PARTS[8].hash, [0.0, 0.0])])
    }

    /// `n74_surface_paint_spec.json`'s five cases on the windscreen's cell.
    #[test]
    fn the_paint_is_the_packets() {
        let mut damage = windscreen();
        assert_eq!(damage.part_cell(8), Some(20));
        for (old, delta, full, byte, tier) in [
            (0u8, 0.15f32, 0.15f32, 19u8, 0u32),
            (19, 0.01, 0.1, 19, 0),
            (19, 0.01, 0.2, 20, 1),
            (0, 0.2, 0.2, 25, 1),
            (128, 1.0, 1.0, 128, 3),
        ] {
            damage.cells = [0; CELLS];
            damage.cells[20] = old;
            damage.sum = u16::from(old);
            damage.tiers = damage.work_out(true);
            damage.paint(20, delta, full, true);
            assert_eq!(damage.cells[20], byte, "{old} {delta} {full}");
            assert_eq!(damage.tier(8), tier);
            assert_eq!(damage.sum, u16::from(byte));
        }
    }

    /// A hit's strength is the impulse at 0.013, from 0.05 (3.85 or more);
    /// the four cells each side take half again each, round the ring.
    #[test]
    fn a_hit_spreads_round_the_ring() {
        let mut damage = windscreen();
        // Cell 20: the box's middle.
        assert!(damage.hit([0.0, 0.0, 0.0], 3.8, true).is_empty());
        assert_eq!(damage.sum(), 0);
        damage.hit([0.0, 0.0, 0.0], 10.0, true);
        let strength = 0.13f32;
        let cells = damage.cells();
        assert_eq!(cells[20], (strength * 128.0) as u8);
        let mut share = strength;
        for step in 1..=4 {
            share *= 0.5;
            let byte = (share * 128.0) as u8;
            assert_eq!(cells[20 + step], byte, "{step}");
            assert_eq!(cells[20 - step], byte, "{step}");
        }
        assert_eq!(cells[25], 0);
        // Off in a drift: nothing.
        let mut off = windscreen();
        off.hit([0.0, 0.0, 0.0], 100.0, false);
        assert_eq!(off.sum(), 0);
        // Cell 31's neighbours wrap to 0 and on.
        let mut corner = windscreen();
        corner.hit([0.9, 0.9, 0.0], 50.0, true);
        assert!(corner.cells()[0] > 0 && corner.cells()[3] > 0 && corner.cells()[4] == 0);
    }

    /// Hidden until the drag's crash: hits change nothing shown; then each
    /// part bursts at its tier's amplitude and the window draws its texture
    /// (N74's MIATA vectors: byte 20 `WINDOW_DAMAGE0`, 39 `1`, 58 `2`).
    #[test]
    fn shown_from_the_crash() {
        let mut damage = windscreen();
        assert!(damage.hit([0.0, 0.0, 0.0], 30.0, true).is_empty());
        let byte = damage.cells()[20];
        assert_eq!(byte, (0.39f32 * 128.0) as u8);
        assert_eq!(damage.tier(8), 2);
        assert_eq!(damage.window_texture(0), 0);
        let bursts = damage.activate(true, true);
        assert_eq!(
            bursts,
            vec![Burst {
                part: 8,
                effect: 24,
                amplitude: 0.4
            }]
        );
        assert_eq!(damage.window_texture(0), 2);
        assert!(damage.activate(true, true).is_empty());
        // A further hit past the next threshold bursts again, at 1.
        let bursts = damage.hit([0.0, 0.0, 0.0], 20.0, true);
        assert_eq!(bursts[0].amplitude, 1.0);
        assert_eq!(damage.window_texture(0), 3);
        for (byte, texture) in [(19u8, 0), (20, 1), (39, 2), (58, 3)] {
            let mut damage = windscreen();
            damage.cells[20] = byte;
            damage.activate(true, true);
            assert_eq!(damage.window_texture(0), texture, "{byte}");
        }
    }

    /// `0x637D70` then `0x63A4B0(0)`: cleared, the windows back, off.
    #[test]
    fn a_repair_clears() {
        let mut damage = windscreen();
        damage.hit([0.0, 0.0, 0.0], 60.0, true);
        damage.activate(true, true);
        assert!(damage.any_window());
        damage.repair(true);
        assert_eq!(damage.sum(), 0);
        assert!(!damage.any_window());
        assert!(!damage.active());
        assert_eq!(damage.cells(), &[0; CELLS]);
    }

    /// `0x637D30` on a hidden object: full, nothing shown until
    /// `0x63A4B0(1)`; a repair clears it.
    #[test]
    fn a_fill_wrecks_once_shown() {
        let mut damage = windscreen();
        assert!(damage.fill(true).is_empty());
        assert_eq!(damage.cells(), &[128; CELLS]);
        assert_eq!(damage.sum(), 4096);
        assert_eq!(damage.tier(8), 3);
        assert_eq!(damage.window_texture(0), 0);
        let burst = Burst {
            part: 8,
            effect: 24,
            amplitude: 1.0,
        };
        assert_eq!(damage.activate(true, true), vec![burst]);
        assert_eq!(damage.window_texture(0), 3);
        damage.repair(true);
        assert_eq!(damage.sum(), 0);
        assert!(!damage.active());
        assert_eq!(damage.window_texture(0), 0);
        // Already shown (a drag's Totaled first): the fill bursts itself.
        let mut shown = windscreen();
        assert!(shown.activate(true, true).is_empty());
        assert_eq!(shown.fill(true), vec![burst]);
        assert!(shown.activate(true, true).is_empty());
        // The switch off: full cells, no tier (`0x610EA0`), nothing shown.
        let mut off = windscreen();
        off.fill(false);
        assert_eq!(off.sum(), 4096);
        assert_eq!(off.tier(8), 0);
        assert!(off.activate(true, false).is_empty());
    }

    /// Every part's marker fitted: the fill shows all 15 at 1.0, each its
    /// own effect, the radiator's 6 among them.
    #[test]
    fn a_fill_bursts_every_part() {
        let markers = PARTS.iter().enumerate().map(|(index, part)| {
            let angle = index as f32 * std::f32::consts::TAU / PARTS.len() as f32;
            (part.hash, [0.8 * angle.cos(), 0.8 * angle.sin()])
        });
        let mut damage = Damage::new([-1.0, -1.0], [1.0, 1.0], markers);
        assert!(damage.fill(true).is_empty());
        let bursts = damage.activate(true, true);
        assert_eq!(bursts.len(), 15);
        for (index, burst) in bursts.iter().enumerate() {
            assert_eq!(burst.part, index);
            assert_eq!(burst.effect, PARTS[index].effect);
            assert_eq!(burst.amplitude, 1.0);
        }
        assert!(bursts.iter().any(|burst| burst.effect == 6));
    }

    /// The body's frame: forward, left, up.
    #[test]
    fn the_point_is_the_bodys() {
        let axes = [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        assert_eq!(
            body_point([10.0, 22.0, 1.0], [10.0, 20.0, 0.5], axes),
            [2.0, 0.0, 0.5]
        );
    }
}
