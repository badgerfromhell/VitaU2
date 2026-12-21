//! The shops' floor reflection (item 65; the shop room's floor is fairly
//! reflective, the ceiling showing in it on the PC;
//! `tools/research-shop-lights/REPORT.md`).
//!
//! What the original does, read from the executable and the sets'
//! own files:
//!
//! - **A solid's effect is chosen by its mesh header's flag word**
//!   (`0x00134900` word 3), once, as the mesh is finished (`0x5C58A0`): the
//!   table at `0x800464` takes the first row whose mask the word has, bit
//!   `0x01` to `IDI_WORLDBONE_FX`, `0x40` to `IDI_WORLDREFLECT_FX`, `0x80` to
//!   `IDI_CAR_FX`, and none to `IDI_WORLD_FX`. In every set `DISC01..03` and
//!   `BACKDROP_FLOOR` have `0x40`; `BACKDROP` and `PLATFORMBASE` have none.
//!   In Bayview 1,605 of 10,704 solids have it: the `TRN_*_ROADA_C` roads,
//!   the `TRN_*_TERRAIN` terrain, a puddle and the ocean
//!   (`meshflagprobe`).
//! - **`IDI_WORLDREFLECT_FX`** is `ps_1_1`: `rgb = 2 t0 v0 + t1 (t0.a
//!   v0.a)`, alpha 1. `t1` is read at the pixel's own screen position
//!   (`oT1.xy = 0.5 (x + w, w - y)`, `oT1.zw = (z, w)`) from the reflection
//!   target, 320 x 240 with its own depth (`0x5BA060` makes it, `0x5C21E0`
//!   gives view 4 its size), which view 4 draws. So a floor's reflectivity
//!   is its texture's alpha (255 on every set texture) times its **vertex
//!   alpha**: `PaintShop01`'s floor 0 to 50 (0.18 on most), `DISC01` 115
//!   (0.45), the other sets' floors 110 (0.43), the platform's base 0.
//! - **The room is drawn twice** (`0x4A7330`, the front end's `0x32C72D8F`
//!   draw message and `0xFC946BFA`, the reflection's, which `0x566400` posts
//!   by the view's number): `BACKDROP` and `PLATFORMBASE` with their matrix's
//!   z scale -1 about z = 0 (`0x78E004..0x78E00C`, the translation) into view
//!   4. `BACKDROP_FLOOR` and the discs are the mirror and are not. The car is
//!   mirrored by `0x630DE0` about `0x7F45A8`, 0.15 m, the disc's top. Both
//!   only with the road reflection's detail over 1 (`0x5CAAD0`,
//!   `0x870CD4`; the lamps' coronas mirrored take any detail). At detail 3
//!   in game, and not in the front end, the target is then filtered across
//!   and down by the bloom's two four-tap tables (`0x5C7E40`: `0x7FF1CC`,
//!   `0x7FF19C`); a shop's is the plain 320 x 240, magnified.
//!
//! - **The mirrored room is drawn whole**: `0x4A7330(msg, 1)` submits
//!   `BACKDROP` (`+0x88`, bound at `0x4A719A`) and `PLATFORMBASE` (`+0x70`,
//!   `0x4A7190`) through the world's `0x5C5930`, which in any target but the
//!   frame (`*0x870848` nonzero, `0x5C5A1C`) takes every effect but the
//!   car's to effect 7, `IDI_WORLDNOFOG_FX`: `sat(2 t0 v0)` with no fog,
//!   pool or reflection, each material under its pack's own state (opaque,
//!   tested, blended, added). `PLATFORMBASE` is drawn only there, turned
//!   with the platform (`0x8363F0`, `0x4D82D0`); the frame's pass
//!   (`0x4A7330(msg, 0)`) draws `BACKDROP`, `BACKDROP_FLOOR`, the three
//!   discs and the car lot's locks.
//!
//! Ours: the target is the rearview mirror's 256 x 256, shared since a shop
//! never shows the mirror; the room's mirrored faces take every pass, the
//! opaque, the cutouts, the translucent materials and the added glows, the
//! car's its solid faces and light; the reflection is added with the pool's
//! blend at the frame's alpha, which the floor's draws leave holding
//! `t0.a v0.a` as the road's do (`main.rs`), where the original's pixel
//! shader reads the target itself. `PLATFORMBASE` is the mirror's alone
//! (`shop_set::MIRRORED_ONLY`), turned with the showroom's platform; a
//! shop's stands still, as the port turns the car there and not the
//! platform.

/// The mesh header's flag word: `0x00134900`'s u32 3.
pub const MESH_FLAGS_FIELD: usize = 3;

/// The flag `0x5C58A0`'s table gives `IDI_WORLDREFLECT_FX`.
pub const REFLECT_FLAG: u32 = 0x40;

/// The effects a mesh flag chooses between (`0x5C58A0`; the record order of
/// `0x7FF850..`: world 0, worldreflect 2, worldbone 4, car 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    World,
    WorldReflect,
    WorldBone,
    Car,
}

/// The table at `0x800464`: a mask and its effect, in the order the first
/// hit wins.
pub const EFFECT_TABLE: [(u32, Effect); 3] = [
    (0x01, Effect::WorldBone),
    (REFLECT_FLAG, Effect::WorldReflect),
    (0x80, Effect::Car),
];

/// The effect a mesh with these flags is drawn by.
pub fn effect_for(flags: u32) -> Effect {
    EFFECT_TABLE
        .iter()
        .find(|(mask, _)| flags & mask != 0)
        .map_or(Effect::World, |&(_, effect)| effect)
}

/// Whether a mesh with these flags is drawn by `IDI_WORLDREFLECT_FX`.
pub fn reflects(flags: u32) -> bool {
    effect_for(flags) == Effect::WorldReflect
}

/// The room's mirror plane in the set's frame (`0x4A7330`'s translation,
/// `0x78E004`, `0x78E008`, `0x78E00C`: 0, 0, 0).
pub const ROOM_PLANE: f32 = 0.0;

/// The car's (`0x630DE0`: `z' = 2 x 0x7F45A8 - z`): the disc's top, 0.15.
pub const CAR_PLANE: f32 = 0.15;

/// The reflection target's size in the original (`0x5BA060`, `0x5C21E0`).
pub const ORIGINAL_TARGET: [u32; 2] = [320, 240];

/// The z reflection about the plane `z = plane`, column-major as the
/// runtime's matrices: `z' = 2 plane - z`, x and y as they were.
pub fn mirror(plane: f32) -> [f32; 16] {
    #[rustfmt::skip]
    let matrix = [
        1.0, 0.0, 0.0, 0.0,
        0.0, 1.0, 0.0, 0.0,
        0.0, 0.0, -1.0, 0.0,
        0.0, 0.0, 2.0 * plane, 1.0,
    ];
    matrix
}

/// A floor pixel's reflectivity, the weight `IDI_WORLDREFLECT_FX` gives
/// the target: `t0.a v0.a`, each over 255.
pub fn reflectivity(texture_alpha: u8, vertex_alpha: u8) -> f32 {
    f32::from(texture_alpha) / 255.0 * (f32::from(vertex_alpha) / 255.0)
}

/// What the floor shows where it reflects: `2 t0 v0 + t1 (t0.a v0.a)` per
/// channel, as the framebuffer clamps it. `lit` is `2 t0 v0`.
pub fn reflected(lit: f32, mirrored: f32, reflectivity: f32) -> f32 {
    (lit + mirrored * reflectivity).clamp(0.0, 1.0)
}

/// The composite's quad over the whole screen, clip space: (x, y, u, v)
/// from top left round clockwise. The target holds the mirrored room as the
/// main view would draw it, so a screen position reads the same position of
/// the target (`oT1.xy = 0.5 (x + w, w - y)`): v is 0 at the top.
pub const fn composite_quad() -> [[f32; 4]; 4] {
    [
        [-1.0, 1.0, 0.0, 0.0],
        [1.0, 1.0, 1.0, 0.0],
        [1.0, -1.0, 1.0, 1.0],
        [-1.0, -1.0, 0.0, 1.0],
    ]
}

/// Whether the reflection is drawn this frame: in a shop's set, with the
/// option on, nothing to hold the frame rate for, and the target made.
pub fn shown(option: bool, held: bool, in_shop: bool, target_ready: bool) -> bool {
    option && held && in_shop && target_ready
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `0x5C58A0`'s table: the first mask the flags have wins, and none is
    /// `IDI_WORLD_FX`.
    #[test]
    fn a_mesh_flag_chooses_its_effect() {
        assert_eq!(effect_for(0), Effect::World);
        assert_eq!(effect_for(0x10), Effect::World);
        assert_eq!(effect_for(0x40), Effect::WorldReflect);
        assert_eq!(effect_for(0x01), Effect::WorldBone);
        assert_eq!(effect_for(0x80), Effect::Car);
        assert_eq!(effect_for(0x41), Effect::WorldBone, "the first row wins");
        assert_eq!(effect_for(0xC0), Effect::WorldReflect);
        assert!(reflects(0x40) && reflects(0x50));
        assert!(!reflects(0) && !reflects(0x80) && !reflects(0x41));
    }

    /// The mirror turns z about its plane and nothing else; twice is the
    /// identity.
    #[test]
    fn the_mirror_turns_z_about_its_plane() {
        let apply = |m: &[f32; 16], p: [f32; 3]| {
            std::array::from_fn::<f32, 3, _>(|row| {
                m[row] * p[0] + m[4 + row] * p[1] + m[8 + row] * p[2] + m[12 + row]
            })
        };
        let room = mirror(ROOM_PLANE);
        assert_eq!(apply(&room, [1.0, 2.0, 5.3]), [1.0, 2.0, -5.3]);
        let car = mirror(CAR_PLANE);
        let up = apply(&car, [0.5, -1.0, 1.0]);
        assert!((up[2] - -0.7).abs() < 1e-6, "{up:?}");
        assert_eq!(apply(&car, [0.0, 0.0, CAR_PLANE]), [0.0, 0.0, CAR_PLANE]);
        let back = apply(&car, apply(&car, [3.0, 4.0, 0.3]));
        assert!((back[2] - 0.3).abs() < 1e-6 && back[0] == 3.0 && back[1] == 4.0);
    }

    /// The Graphics Shop's floor at its vertex alpha 47 adds 18% of what the
    /// target holds; the discs' 115 adds 45%; an opaque texture is 1.
    #[test]
    fn reflectivity_is_the_two_alphas() {
        assert!((reflectivity(255, 47) - 0.184).abs() < 1e-3);
        assert!((reflectivity(255, 115) - 0.451).abs() < 1e-3);
        assert_eq!(reflectivity(255, 0), 0.0);
        assert_eq!(reflectivity(255, 255), 1.0);
        assert!((reflectivity(128, 128) - 0.2519).abs() < 1e-3);
        // A white ceiling lamp over an olive floor of 0.3: the sum, clamped.
        assert!((reflected(0.3, 1.0, 0.184) - 0.484).abs() < 1e-6);
        assert_eq!(reflected(0.9, 1.0, 0.45), 1.0);
    }

    /// The quad covers the screen and reads the target upright.
    #[test]
    fn the_composite_covers_the_screen() {
        let quad = composite_quad();
        assert_eq!(quad[0], [-1.0, 1.0, 0.0, 0.0], "top left reads (0, 0)");
        assert_eq!(quad[2], [1.0, -1.0, 1.0, 1.0], "bottom right reads (1, 1)");
        for corner in quad {
            assert_eq!(corner[2], (corner[0] + 1.0) / 2.0);
            assert_eq!(corner[3], (1.0 - corner[1]) / 2.0);
        }
        assert_eq!(ORIGINAL_TARGET, [320, 240]);
    }

    #[test]
    fn it_shows_in_a_shop_with_everything_ready() {
        assert!(shown(true, true, true, true));
        assert!(!shown(false, true, true, true));
        assert!(!shown(true, false, true, true));
        assert!(!shown(true, true, false, true));
        assert!(!shown(true, true, true, false));
    }
}
