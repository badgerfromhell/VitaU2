//! The Car Specialties shop's Trunk Audio row (`tools/research-specialties/
//! TRUNK_AUDIO.md`, built on research note N22): the car's four trunk layouts
//! (car slot 34, database type 60, the car's own), the twelve component
//! positions a layout may offer (car slots 35 to 46, owner `AUDIO`), where a
//! component sits and how the trunk's contents are lit.
//!
//! - **Positions** (`0x6103F0`): STANDARD offers 2, TUNED 4, CUSTOM 5; the
//!   SUVs 4, 6 and 12; CUSTOM offers 6 on nine cars. The layout's LOD A
//!   solid carries a `MARKER_AUDIO_COMP_i` for each.
//! - **Sizes**: positions 0, 1 and 6 to 9 small (database type 61), 2, 3,
//!   10 and 11 medium (62), 4 and 5 large (63).
//! - **Placement**: a component at its marker's whole matrix times the car's
//!   (`0x6309CD`), its rotation applied, unlike an exhaust's.
//! - **What draws** (`0x6306C6`): the player's car only; the layout's two
//!   groups; each component's group 1 (`_PAINT_A`) with a TUNED or CUSTOM
//!   layout, else group 0; the fitted component in the front end and a
//!   magazine shoot's camera, elsewhere its size's empty mesh.
//! - **Light**: the car's harmonic times `0.9 f`, `f` the trunk's open
//!   fraction as last drawn, so shut it is black; a CUSTOM layout adds the
//!   trunk neon's colour at `1.5 f` to the constant term.
//!
//! Prices (`0x501920`): a layout is item 30, a component item 31. Changing
//! the layout puts every position back to NO COMPONENTS (`0x55C170`,
//! `0x55C230`). No sound reads any of it.

use crate::car_light::Harmonic;

/// The car slot of the layout.
pub const LAYOUT_SLOT: u16 = 34;
/// The components' car slots, positions 0 to 11.
pub const POSITION_SLOTS: [u16; 12] = [35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46];
/// Each position's size: 0 small, 1 medium, 2 large (`0x802960`).
pub const SIZE: [u8; 12] = [0, 0, 1, 1, 2, 2, 0, 0, 0, 0, 1, 1];
/// The layout's database type, the car's own parts.
pub const LAYOUT_TYPE: u8 = 60;
/// A layout's level: CUSTOM, which a trunk neon and the audio paint want.
pub const CUSTOM: u8 = 3;
/// The shop items: a layout's price row and a component's.
pub const LAYOUT_ITEM: u32 = 30;
pub const COMPONENT_ITEM: u32 = 31;

/// The markers a layout's solid seats its components at.
pub const MARKERS: [&str; 12] = [
    "MARKER_AUDIO_COMP_0",
    "MARKER_AUDIO_COMP_1",
    "MARKER_AUDIO_COMP_2",
    "MARKER_AUDIO_COMP_3",
    "MARKER_AUDIO_COMP_4",
    "MARKER_AUDIO_COMP_5",
    "MARKER_AUDIO_COMP_6",
    "MARKER_AUDIO_COMP_7",
    "MARKER_AUDIO_COMP_8",
    "MARKER_AUDIO_COMP_9",
    "MARKER_AUDIO_COMP_10",
    "MARKER_AUDIO_COMP_11",
];

/// The `CarTypeInfo` types whose CUSTOM layout offers six positions: the
/// CIVIC, CELICA, SUPRA, RSX, 350Z, GTO, MUSTANGGT, LANCEREVO8, IMPREZAWRX.
const CUSTOM_SIX: [usize; 9] = [5, 13, 15, 18, 22, 25, 26, 28, 30];
/// The SUVs: HUMMER, NAVIGATOR, ESCALADE.
const SUVS: [usize; 3] = [8, 9, 10];

/// A position's database type.
pub fn database_type(position: usize) -> u8 {
    61 + SIZE[position.min(11)]
}

/// Whether a layout offers `position` (`0x6103F0`).
pub fn offered(car_type: usize, layout_level: u8, position: usize) -> bool {
    let Some(&slot) = POSITION_SLOTS.get(position) else {
        return false;
    };
    let suv = SUVS.contains(&car_type);
    match layout_level {
        0 => false,
        1 => slot <= 35 + if suv { 3 } else { 1 },
        2 => slot < if suv { 41 } else { 39 },
        3 if suv => slot < 47,
        3 if CUSTOM_SIX.contains(&car_type) => slot < 41,
        3 => slot < 40,
        _ => slot < 36,
    }
}

/// The positions a layout offers, in order.
pub fn positions(car_type: usize, layout_level: u8) -> Vec<usize> {
    (0..12)
        .filter(|&position| offered(car_type, layout_level, position))
        .collect()
}

/// A component's group: 1, its `_PAINT_A`, with a TUNED or CUSTOM layout.
pub fn component_group(layout_level: u8) -> usize {
    usize::from(layout_level > 1)
}

/// Whether the fitted components draw, not their empty meshes: in the front
/// end and while a magazine shoot's camera runs (`0x836352`).
pub fn real_components(front_end: bool, shoot_camera: bool) -> bool {
    front_end || shoot_camera
}

/// The empty mesh a position shows outside the front end.
pub fn empty_mesh(position: usize, group: usize) -> &'static str {
    match (SIZE[position.min(11)], group) {
        (0, 0) => "AUDIO_COMP_EMPTY_SMALL_A",
        (0, _) => "AUDIO_COMP_EMPTY_SMALL_PAINT_A",
        (1, 0) => "AUDIO_COMP_EMPTY_MEDIUM_A",
        (1, _) => "AUDIO_COMP_EMPTY_MEDIUM_PAINT_A",
        (_, 0) => "AUDIO_COMP_EMPTY_LARGE_A",
        _ => "AUDIO_COMP_EMPTY_LARGE_PAINT_A",
    }
}

/// `0x7A65E0`, `0x7A65E4`: the car's light's share and the trunk neon's
/// factor, each times the trunk's open fraction.
pub const LIGHT_SHARE: f32 = 0.9;
pub const NEON_SPILL: f32 = 1.5;

/// The trunk's contents' light (`0x6306C6..0x63084B`): the car's harmonic
/// (the light packet's forty floats `+0x120..+0x1BC`) times `0.9 f`, `f`
/// the trunk's open fraction; a CUSTOM layout's trunk neon (RGBA) adds
/// `(A / 256) (C / 256) 1.5 f` to the constant term's colour. The packet's
/// "brightness" `1.5 f` is no term of its own: `0x63072E` stores it over
/// `f` itself (`[esp+0x150]`) before the coefficients' loop, which took
/// `0.9 f` on the stack, so it is the factor the neon's colour is added at
/// (`0x630805`, `0x630821`, `0x63083E`), and the slot is an integer again
/// from `0x63087A`. Returns the light and that factor.
pub fn lighting(harmonic: &Harmonic, open: f32, custom_neon: Option<[u8; 4]>) -> (Harmonic, f32) {
    let mut lit = *harmonic;
    let share = LIGHT_SHARE * open;
    for coefficient in &mut lit.c {
        for value in coefficient.iter_mut() {
            *value *= share;
        }
    }
    let spill = NEON_SPILL * open;
    if let Some([r, g, b, a]) = custom_neon {
        let alpha = f32::from(a) / 256.0;
        for (k, channel) in [r, g, b].into_iter().enumerate() {
            lit.c[0][k] += alpha * (f32::from(channel) / 256.0) * spill;
        }
    }
    (lit, spill)
}

/// A point of a component's model placed at its marker, in the car's frame:
/// `[p, 1]` times the marker's matrix (row vectors).
pub fn place(marker: &crate::car_markers::Matrix, [x, y, z]: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|k| x * marker[0][k] + y * marker[1][k] + z * marker[2][k] + marker[3][k])
}

/// A direction (a normal) turned by the marker's rotation.
pub fn turn(marker: &crate::car_markers::Matrix, [x, y, z]: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|k| x * marker[0][k] + y * marker[1][k] + z * marker[2][k])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `0x6103F0`: the 240SX (type 3) 2, 4 and 5; the Mustang GT (26) six
    /// on CUSTOM; the Hummer (8) 4, 6 and 12; nothing at level 0.
    #[test]
    fn a_layout_offers_its_positions() {
        assert_eq!(positions(3, 0).len(), 0);
        assert_eq!(positions(3, 1), vec![0, 1]);
        assert_eq!(positions(3, 2), vec![0, 1, 2, 3]);
        assert_eq!(positions(3, 3).len(), 5);
        assert_eq!(positions(26, 3).len(), 6);
        assert_eq!([1, 2, 3].map(|level| positions(8, level).len()), [4, 6, 12]);
        assert_eq!(database_type(4), 63);
        assert_eq!(database_type(10), 62);
        assert_eq!(empty_mesh(4, 1), "AUDIO_COMP_EMPTY_LARGE_PAINT_A");
        assert!(!real_components(false, false));
        assert_eq!(component_group(2), 1);
    }

    /// The light: shut it is black; open, 0.9 of the car's; a CUSTOM red
    /// trunk neon at alpha 64 adds 0.25 x 0.996 x 1.5 to the constant red
    /// alone (the spill `1.5 f`, `0x63072E`).
    #[test]
    fn the_trunk_lights_its_contents_by_its_opening() {
        let mut car = Harmonic::default();
        car.c[0] = [1.0, 1.0, 1.0, 1.0];
        car.c[3] = [0.5, 0.5, 0.5, 0.5];
        let (shut, brightness) = lighting(&car, 0.0, Some([255, 0, 0, 64]));
        assert!(shut.c.iter().flatten().all(|&value| value == 0.0));
        assert_eq!(brightness, 0.0);
        let (open, brightness) = lighting(&car, 1.0, None);
        assert!((open.c[3][0] - 0.45).abs() < 1e-6);
        assert!((brightness - 1.5).abs() < 1e-6);
        let (neon, _) = lighting(&car, 1.0, Some([255, 0, 0, 64]));
        assert!((neon.c[0][0] - (0.9 + 0.25 * 255.0 / 256.0 * 1.5)).abs() < 1e-6);
        let (half, spill) = lighting(&car, 0.5, Some([0, 0, 255, 255]));
        assert!((spill - 0.75).abs() < 1e-6);
        assert!((half.c[0][2] - (0.45 + 255.0 / 256.0 * 255.0 / 256.0 * 0.75)).abs() < 1e-6);
        assert!((neon.c[0][1] - 0.9).abs() < 1e-6);
    }

    /// Against the data: each of the 240SX's, Mustang GT's and Hummer's
    /// layouts carries a marker for exactly the positions it offers.
    #[test]
    fn the_layouts_markers_are_the_offered_positions() {
        for (car, car_type) in [("240SX", 3), ("MUSTANGGT", 26), ("HUMMER", 8)] {
            let Ok(bytes) = std::fs::read(format!("../nfsu2/CARS/{car}/GEOMETRY.BIN")) else {
                return;
            };
            let markers = crate::car_markers::parse_markers(&bytes);
            for level in 1..=3u8 {
                let solid = format!("{car}_KIT0{level}_TRUNK_AUDIO_A");
                let solid_hash = crate::car_parts_db::bstring_hash(&solid);
                let present: Vec<usize> = (0..12)
                    .filter(|&position| {
                        let hash = crate::car_markers::marker_hash(MARKERS[position]);
                        markers
                            .iter()
                            .any(|marker| marker.solid_hash == solid_hash && marker.hash == hash)
                    })
                    .collect();
                assert_eq!(present, positions(car_type, level), "{solid}");
            }
        }
    }
}
