//! The world lit per vertex in every pass that has the light (item 60's
//! rest; `tools/research-light-floor/REPORT.md`, "One real difference").
//!
//! The original lights every world draw from the file's vertex colour:
//! `IDI_WORLD_FX` is `mov oD0, v1` and `mul r0,t0,v0; add r0.xyz,r0,r0`,
//! sat(2 t v) in colour and t.a v.a in alpha, and its NOFOG, NODEPTH,
//! HEADLIGHT and REFLECT variants pass `v1` the same way. The texture's pack
//! bytes set the rest (`0x5BCC30`, `tools/research-run41-42/LIGHTS.md` 1.1):
//!
//! | pack blend | alpha test | blend | depth write |
//! |---|---|---|---|
//! | 0 | off | none | on |
//! | 0 | 1: ALPHAREF 95, GREATER, on t.a v.a | none | on |
//! | 1, 3, 4 | never set (no such texture, `texfind.py`) | SRCALPHA/INVSRCALPHA | off |
//! | 2 | | SRCALPHA/ONE, no fog | off |
//!
//! Blend 2 takes `IDI_WORLDNOFOG_FX` (`0x5C5930`), which passes `v1` as
//! the others do: an added glow is `sat(2 t v)` added at `t.a v.a`, its
//! vertices' own colour, and no fog.
//!
//! The port drew only the opaque world that way (item 62, A3): its alpha-
//! tested, translucent and added materials, the props, the animated parts
//! and the panoramas took one colour a batch, the cook's mean of its faces'
//! light (the cutouts in up to six luma bands, the glows their mesh's mean
//! colour). The cook keeps every textured vertex's light
//! (`PreparedRetainedWorld::vertex_lights`, schema 11 on), so each of those
//! draws now reads its own vertices' through the program for its pass. The
//! one colour stays for a draw with no program (a card without the shader
//! compiler).
//!
//! A translucent material writes no depth, so the port's fog, depth layers
//! drawn over the frame (N7, `rain::FogDraw::slices`), would fog it by the
//! surface behind it. While the fog is drawn, its batches are drawn after
//! the layers through a program that fogs them at their own depth, as the
//! original's fog does each surface before its blend ([`fog_mix`]).

use crate::region_cook::RetainedBatch;
use crate::world_semantics::WorldAlphaMode;

/// The original's alpha reference, 95 of 255, the test passing above it.
#[cfg(test)]
pub const ALPHA_REFERENCE: u8 = 95;

/// Which per-vertex program draws a batch; the number is the bridge's
/// (`nfsu2_draw_world_lit_as`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum LitProgram {
    /// Blend 0, no test: `world_lit_f`, no blend, depth written.
    Opaque = 0,
    /// Blend 0, test 1: `world_cutout_f`, the test at 95, no blend, depth
    /// written.
    Cutout = 1,
    /// Blend 1, 3 or 4: `world_lit_f` blended SRCALPHA/INVSRCALPHA, no test,
    /// no depth written.
    Translucent = 2,
    /// Blend 2: `world_lit_f` added SRCALPHA/ONE, no depth written, no fog.
    Added = 3,
}

impl LitProgram {
    /// Whether the original writes depth for it (`0x5BCD19..0x5BCD86`).
    pub fn writes_depth(self) -> bool {
        matches!(self, LitProgram::Opaque | LitProgram::Cutout)
    }
}

/// Which of the three programs the device made at boot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Programs {
    pub opaque: bool,
    pub cutout: bool,
    pub translucent: bool,
    pub added: bool,
}

impl Programs {
    pub fn has(self, program: LitProgram) -> bool {
        match program {
            LitProgram::Opaque => self.opaque,
            LitProgram::Cutout => self.cutout,
            LitProgram::Translucent => self.translucent,
            LitProgram::Added => self.added,
        }
    }
}

/// The program the original's state for a world batch maps to: its pass
/// (the cook's alpha mode from the pack bytes) and, for the cutout pass,
/// whether its texture is one of blend 1, 3 or 4 (`world_semantics::
/// translucent_texture`, which the cooked batch does not keep). The same
/// for the static world, a prop, an animated part and a panorama: each is a
/// world solid to the original. `None` for an untextured batch, whose
/// colour is in its vertices already.
pub fn program_for(batch: &RetainedBatch, translucent: bool) -> Option<LitProgram> {
    batch.texture?;
    match batch.alpha_mode {
        mode if mode == WorldAlphaMode::OpaqueOrCutout as u8 => Some(LitProgram::Opaque),
        mode if mode == WorldAlphaMode::Cutout as u8 => Some(if translucent {
            LitProgram::Translucent
        } else {
            LitProgram::Cutout
        }),
        mode if mode == WorldAlphaMode::Blend as u8 => Some(LitProgram::Added),
        _ => None,
    }
}

/// The program a world batch is drawn through when the world is lit
/// (`lit`: the scene's light on, no developer tint, not a car part): its
/// state's, when the device has it.
pub fn draw_for(
    batch: &RetainedBatch,
    translucent: bool,
    lit: bool,
    programs: Programs,
) -> Option<LitProgram> {
    program_for(batch, translucent).filter(|&program| lit && programs.has(program))
}

/// The light a batch's draw reads: its own vertices' run of the record's
/// light buffer, in the textured buffer's order. `None` when the run leaves
/// the buffer.
#[cfg(test)]
pub fn batch_lights<'a>(vertex_lights: &'a [u32], batch: &RetainedBatch) -> Option<&'a [u32]> {
    let end = batch.vertex_offset.checked_add(batch.vertex_count)?;
    vertex_lights.get(batch.vertex_offset..end)
}

/// The alpha weight the program is given (`uTint.a`): the opaque world's
/// as the road reflection wants it (item 57), whole for the others, whose
/// alpha is their coverage.
pub fn alpha_weight(program: LitProgram, opaque_weight: f32) -> f32 {
    match program {
        LitProgram::Opaque => opaque_weight,
        LitProgram::Cutout | LitProgram::Translucent | LitProgram::Added => 1.0,
    }
}

/// The level an added glow's vertices are drawn at (`uTint.rgb`): the
/// Emissive glow setting (canon 1), and the player's garage beam brought
/// up by `world_semantics::GARAGE_BEAM_SCALE` (the Author's ruling). The
/// cook keeps no object name, so the beam is told by its batch's colour,
/// `world_semantics::added_tint` of its mesh's mean (`tint`, 0x00RRGGBB),
/// against the mean of its vertices' light (`baked`, the cook's RGBA8):
/// the same mean, unless the scale raised it.
pub fn added_level(tint: u32, baked: u32, emissive: f32) -> f32 {
    let tint_bytes = [(tint >> 16) as u8, (tint >> 8) as u8, tint as u8];
    let baked_bytes = [baked as u8, (baked >> 8) as u8, (baked >> 16) as u8];
    let brightest = (0..3).max_by_key(|&i| tint_bytes[i]).unwrap_or(0);
    let (raised, mean) = (
        f32::from(tint_bytes[brightest]),
        f32::from(baked_bytes[brightest]),
    );
    let scale = if raised >= 16.0 && raised >= 2.0 * mean {
        crate::world_semantics::GARAGE_BEAM_SCALE
    } else {
        1.0
    };
    emissive * scale
}

/// While an added pass draws (blend byte 2, `IDI_WORLDNOFOG_FX`): the
/// Emissive glow level its glows take per vertex, and whether the player's
/// garage beam is told apart and raised ([`added_level`]). The world's
/// passes tell it; a shop's set does not: the original draws the set's
/// solids through the world's submit (`0x4A7330` into `0x5C5930`, draw
/// flags 0), whose blend-2 branch takes effect 7 for them as for the city,
/// with nothing raised, and the set's faces keep a white tint, which
/// [`added_level`] would read as a beam over any dim glow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AddedDraw {
    pub emissive: f32,
    pub beams: bool,
}

impl AddedDraw {
    /// The level a glow of this tint and baked light is drawn at.
    pub fn level(self, tint: u32, baked: u32) -> f32 {
        if self.beams {
            added_level(tint, baked, self.emissive)
        } else {
            self.emissive
        }
    }
}

/// The fog's factor as `world_fog_v.cg` and `pool_v.cg` take it from their
/// `uFog` (far, 1 / (far - near), lowest, strength) at the clip's w, the
/// view depth: `rain::FogDraw::factor`'s. For the host's tests.
#[cfg(test)]
pub fn shader_fog(fog: [f32; 4], depth: f32) -> f32 {
    let whole = ((fog[0] - depth) * fog[1]).clamp(fog[2], 1.0);
    1.0 - (1.0 - whole) * fog[3]
}

/// One pixel as the program computes it, channels 0 to 1: the texel `t`,
/// the vertex's light `v` (interpolated), the level in `tint`'s rgb and the
/// alpha's weight in its a. `None` where the cutout's test discards it.
/// For the host's tests; the device runs the Cg.
#[cfg(test)]
pub fn shade(program: LitProgram, t: [f32; 4], v: [f32; 4], tint: [f32; 4]) -> Option<[f32; 4]> {
    let coverage = t[3] * v[3];
    if program == LitProgram::Cutout && coverage <= f32::from(ALPHA_REFERENCE) / 255.0 {
        return None;
    }
    let channel = |i: usize| (2.0 * t[i] * v[i] * tint[i]).clamp(0.0, 1.0);
    Some([channel(0), channel(1), channel(2), coverage * tint[3]])
}

/// What `shade` leaves in the frame over `under`: the translucent program
/// blends at its alpha, the others write what passed.
#[cfg(test)]
pub fn over(program: LitProgram, shaded: [f32; 4], under: [f32; 4]) -> [f32; 4] {
    match program {
        LitProgram::Translucent => {
            let a = shaded[3];
            std::array::from_fn(|i| shaded[i] * a + under[i] * (1.0 - a))
        }
        LitProgram::Added => {
            let a = shaded[3];
            std::array::from_fn(|i| {
                if i < 3 {
                    (under[i] + shaded[i] * a).min(1.0)
                } else {
                    (under[i] + a).min(1.0)
                }
            })
        }
        LitProgram::Opaque | LitProgram::Cutout => shaded,
    }
}

/// What `world_fog_f` makes of a shaded pixel before its blend: the colour
/// taken toward the fog's, `factor` of the surface's own kept
/// (`rain::FogDraw::factor` at its view depth), the alpha untouched.
#[cfg(test)]
pub fn fog_mix(shaded: [f32; 4], factor: f32, colour: [f32; 3]) -> [f32; 4] {
    std::array::from_fn(|i| {
        if i < 3 {
            colour[i] + (shaded[i] - colour[i]) * factor
        } else {
            shaded[3]
        }
    })
}

/// A packed RGBA8 light (`region_cook::rgba8`'s order) as 0 to 1.
#[cfg(test)]
pub fn unpack(rgba: u32) -> [f32; 4] {
    rgba.to_le_bytes().map(|byte| f32::from(byte) / 255.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::region_cook::{
        self, prepare_retained_world, rgba8, PreparedRetainedWorld, NO_BATCH_PRECULL,
    };
    use crate::region_geometry::SourceTri;
    use crate::world_semantics;

    const ALL: Programs = Programs {
        opaque: true,
        cutout: true,
        translucent: true,
        added: true,
    };

    fn batch(mode: WorldAlphaMode) -> RetainedBatch {
        RetainedBatch {
            texture: Some(0),
            alpha_mode: mode as u8,
            backdrop: false,
            tint: 0,
            debug_class: 0,
            prop: None,
            anim_part: None,
            barrier: 0,
            lod: 0,
            section: 0,
            precull: NO_BATCH_PRECULL,
            cube_hidden: false,
            baked_light: 0,
            vertex_offset: 0,
            vertex_count: 3,
            triangle_count: 1,
            center: [0.0; 3],
            radius: 1.0,
        }
    }

    /// One textured face of the given alpha mode at `x`, its three
    /// vertices' light `lights` (0xAARRGGBB as the file stores them).
    fn face(x: f32, mode: WorldAlphaMode, lights: [u32; 3]) -> SourceTri {
        SourceTri {
            tint: 0x00FF_FFFF,
            light: crate::world_lights::face_light(lights),
            vertex_light: lights,
            p: [[x, 0.0, 0.0], [x + 0.5, 0.0, 0.0], [x, 0.5, 0.0]],
            uv: [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            texture: Some(0),
            base_color: [255, 255, 255],
            car_surface: None,
            preserve_alpha: mode != WorldAlphaMode::OpaqueOrCutout,
            alpha_mode: mode as u8,
            backdrop: false,
            drive_surface: false,
            drive_surface_priority: 0,
            body_collision: false,
            body_one_sided: false,
            body_ledge_departure: false,
            collision_source: 0,
            original_collision: false,
            route_partition: false,
            prop: None,
            anim_part: None,
            barrier: 0,
            lod: 0,
            section: 0,
            precull: crate::region_geometry::NO_PRECULL,
            cube_hidden: false,
        }
    }

    fn cooked(triangles: &[SourceTri]) -> PreparedRetainedWorld {
        prepare_retained_world(triangles).unwrap()
    }

    /// Every world solid with a texture takes its state's program: the
    /// static world, a prop, an animated part and a panorama alike, the
    /// added glows theirs; an untextured batch none.
    #[test]
    fn each_world_draw_takes_its_states_program() {
        use WorldAlphaMode::{Blend, Cutout, OpaqueOrCutout};
        assert_eq!(
            program_for(&batch(OpaqueOrCutout), false),
            Some(LitProgram::Opaque)
        );
        assert_eq!(program_for(&batch(Cutout), false), Some(LitProgram::Cutout));
        assert_eq!(
            program_for(&batch(Cutout), true),
            Some(LitProgram::Translucent)
        );
        assert_eq!(program_for(&batch(Blend), false), Some(LitProgram::Added));
        assert_eq!(program_for(&batch(Blend), true), Some(LitProgram::Added));
        assert!(!LitProgram::Added.writes_depth());
        for mode in [OpaqueOrCutout, Cutout, Blend] {
            let plain = program_for(&batch(mode), false);
            for kind in [
                RetainedBatch {
                    prop: Some(3),
                    ..batch(mode)
                },
                RetainedBatch {
                    anim_part: Some(0),
                    ..batch(mode)
                },
                RetainedBatch {
                    backdrop: true,
                    section: 7,
                    ..batch(mode)
                },
            ] {
                assert_eq!(program_for(&kind, false), plain);
                // The light pass never took these: they were the one colour.
                assert!(!region_cook::batch_takes_light_pass(&kind));
            }
            let untextured = RetainedBatch {
                texture: None,
                ..batch(mode)
            };
            assert_eq!(program_for(&untextured, false), None);
        }
    }

    /// A program the device did not make, an unlit scene or a developer
    /// tint leaves the batch its one colour.
    #[test]
    fn a_missing_program_keeps_the_one_colour() {
        let cutout = batch(WorldAlphaMode::Cutout);
        assert_eq!(
            draw_for(&cutout, false, true, ALL),
            Some(LitProgram::Cutout)
        );
        assert_eq!(draw_for(&cutout, false, false, ALL), None);
        let no_cutout = Programs {
            cutout: false,
            ..ALL
        };
        assert_eq!(draw_for(&cutout, false, true, no_cutout), None);
        assert_eq!(
            draw_for(&cutout, true, true, no_cutout),
            Some(LitProgram::Translucent)
        );
        assert_eq!(draw_for(&cutout, true, true, Programs::default()), None);
    }

    /// A cutout batch's draw reads each of its vertices' own light, not the
    /// batch's: a cell's cutouts are one batch however their light differs
    /// (the cook banded them, up to six by luma, until schema 23), and its
    /// one colour is their mean.
    #[test]
    fn a_cutout_batch_is_lit_per_vertex_not_by_its_mean() {
        // One cell's worth of cutout faces, enough to fill bands, lit from
        // dark to bright along x.
        let triangles = (0..400)
            .map(|i| {
                let level = |k: u32| 0xFF00_0000 | (k * 0x0001_0101);
                let k = (i * 255 / 399) as u32;
                face(
                    (i % 20) as f32,
                    WorldAlphaMode::Cutout,
                    [
                        level(k),
                        level(k.saturating_sub(10)),
                        level((k + 10).min(255)),
                    ],
                )
            })
            .collect::<Vec<_>>();
        let prepared = cooked(&triangles);
        let cutouts: Vec<_> = prepared
            .batches
            .iter()
            .filter(|b| b.alpha_mode == WorldAlphaMode::Cutout as u8)
            .collect();
        assert_eq!(cutouts.len(), 1, "one batch a cell and texture");
        for batch in cutouts {
            assert_eq!(draw_for(batch, false, true, ALL), Some(LitProgram::Cutout));
            let lights = batch_lights(&prepared.vertex_lights, batch).unwrap();
            assert_eq!(lights.len(), batch.vertex_count);
            // The vertices' own, in the textured buffer's order.
            for (index, light) in lights.iter().enumerate() {
                let vertex = batch.vertex_offset + index;
                assert_eq!(*light, prepared.vertex_lights[vertex]);
            }
            let distinct = lights
                .iter()
                .map(|light| light & 0x00FF_FFFF)
                .collect::<std::collections::BTreeSet<_>>();
            assert!(distinct.len() > 1, "its vertices differ");
            // What a vertex draws is its own light doubled, not the mean.
            let mean = unpack(batch.baked_light);
            let t = [0.5, 0.5, 0.5, 1.0];
            let by_vertex = lights
                .iter()
                .map(|&light| shade(LitProgram::Cutout, t, unpack(light), [1.0; 4]).unwrap())
                .collect::<Vec<_>>();
            let by_mean = shade(LitProgram::Cutout, t, mean, [1.0; 4]).unwrap();
            assert!(by_vertex
                .iter()
                .any(|pixel| (pixel[0] - by_mean[0]).abs() > 0.01));
            for (pixel, &light) in by_vertex.iter().zip(lights) {
                assert!((pixel[0] - unpack(light)[0]).abs() < 1e-6);
            }
        }
    }

    /// A prop's draw and an animated part's read their own vertices' light
    /// from the record's buffer, as the static world's do.
    #[test]
    fn a_prop_and_an_animated_part_are_lit_per_vertex() {
        let dark = 0xFF10_1010;
        let bright = 0xFFE0_C080;
        let mut prop = face(0.0, WorldAlphaMode::OpaqueOrCutout, [dark, bright, dark]);
        prop.prop = Some(0);
        let mut part = face(200.0, WorldAlphaMode::Cutout, [bright, dark, bright]);
        part.anim_part = Some(0);
        let world = face(400.0, WorldAlphaMode::OpaqueOrCutout, [bright; 3]);
        let prepared = cooked(&[prop, part, world]);
        let find = |pick: &dyn Fn(&RetainedBatch) -> bool| {
            *prepared.batches.iter().find(|b| pick(b)).unwrap()
        };
        let prop_batch = find(&|b| b.prop.is_some());
        let part_batch = find(&|b| b.anim_part.is_some());
        assert_eq!(
            draw_for(&prop_batch, false, true, ALL),
            Some(LitProgram::Opaque)
        );
        assert_eq!(
            draw_for(&part_batch, false, true, ALL),
            Some(LitProgram::Cutout)
        );
        assert_eq!(
            batch_lights(&prepared.vertex_lights, &prop_batch).unwrap(),
            [
                region_cook::rgba8_from_argb(dark),
                region_cook::rgba8_from_argb(bright),
                region_cook::rgba8_from_argb(dark)
            ]
        );
        assert_eq!(
            batch_lights(&prepared.vertex_lights, &part_batch).unwrap(),
            [
                region_cook::rgba8_from_argb(bright),
                region_cook::rgba8_from_argb(dark),
                region_cook::rgba8_from_argb(bright)
            ]
        );
        // Its one colour was their mean, which no vertex has.
        let mean = prop_batch.baked_light & 0x00FF_FFFF;
        assert!(batch_lights(&prepared.vertex_lights, &prop_batch)
            .unwrap()
            .iter()
            .all(|light| light & 0x00FF_FFFF != mean));
        // A run past the buffer is refused, not read.
        let past = RetainedBatch {
            vertex_offset: prepared.vertex_lights.len() - 1,
            ..prop_batch
        };
        assert_eq!(batch_lights(&prepared.vertex_lights, &past), None);
    }

    /// The original's sum: sat(2 t v) at level 1, t.a v.a in alpha, the
    /// cutout discarding at 95 of 255 and passing above it, the
    /// translucent blending at t.a v.a and never tested.
    #[test]
    fn the_programs_draw_the_originals_sum() {
        let t = [0.6, 0.25, 1.0, 1.0];
        let v = unpack(rgba8(128, 64, 200, 255));
        let lit = shade(LitProgram::Opaque, t, v, [1.0; 4]).unwrap();
        assert!((lit[0] - (2.0 * 0.6 * 128.0 / 255.0)).abs() < 1e-6);
        assert!((lit[1] - (2.0 * 0.25 * 64.0 / 255.0)).abs() < 1e-6);
        assert_eq!(lit[2], 1.0, "saturated, as the 8-bit target clamps");
        // The cutout's test on the texel's alpha times the vertex's.
        let at = |texel_alpha: u8, vertex_alpha: u8| {
            shade(
                LitProgram::Cutout,
                [0.5, 0.5, 0.5, f32::from(texel_alpha) / 255.0],
                unpack(rgba8(255, 255, 255, vertex_alpha)),
                [1.0; 4],
            )
        };
        assert_eq!(at(95, 255), None);
        assert!(at(96, 255).is_some());
        assert_eq!(at(0, 255), None);
        assert!(at(255, 255).is_some());
        // A vertex alpha of 170 (the terrain's 0xAA) raises the texel's
        // threshold: 140 of 255 passes no more.
        assert_eq!(at(140, 170), None);
        assert!(at(143, 170).is_some());
        // Blend 1: no test, its alpha t.a v.a, blended over the frame.
        let thin = shade(
            LitProgram::Translucent,
            [1.0, 1.0, 1.0, 0.2],
            unpack(rgba8(255, 255, 255, 128)),
            [1.0; 4],
        )
        .unwrap();
        let expected = 0.2 * 128.0 / 255.0;
        assert!((thin[3] - expected).abs() < 1e-6);
        let frame = over(LitProgram::Translucent, thin, [0.0, 0.0, 0.0, 0.0]);
        assert!((frame[0] - thin[0] * expected).abs() < 1e-6);
        assert_eq!(over(LitProgram::Cutout, lit, [0.0; 4]), lit);
        // The weights: the opaque world's alpha the reflection's, the rest
        // their coverage whole.
        assert_eq!(alpha_weight(LitProgram::Opaque, 0.0), 0.0);
        assert_eq!(alpha_weight(LitProgram::Cutout, 0.0), 1.0);
        assert_eq!(alpha_weight(LitProgram::Translucent, 0.0), 1.0);
        assert!(LitProgram::Opaque.writes_depth() && LitProgram::Cutout.writes_depth());
        assert!(!LitProgram::Translucent.writes_depth());
    }

    /// The translucent set is the pack's blend 1, 3 and 4, which the cutout
    /// pass holds: the race barriers' panel among them (item 198).
    #[test]
    fn the_barrier_panel_is_translucent() {
        assert!(world_semantics::translucent_texture(0x0DE3_9984));
        let panel = batch(WorldAlphaMode::Cutout);
        assert_eq!(
            draw_for(
                &panel,
                world_semantics::translucent_texture(0x0DE3_9984),
                true,
                ALL
            ),
            Some(LitProgram::Translucent)
        );
    }

    /// What the cooked faces take from the race pack, `InGameCommon.bun`,
    /// blends as its byte says: the start line's paint and the barriers'
    /// second panel were tested at 95/255 and wrote depth, not in the table.
    #[test]
    fn the_race_pack_s_world_textures_follow_their_byte() {
        let Ok(pack) = std::fs::read("../nfsu2/GLOBAL/InGameCommon.bun") else {
            return;
        };
        for (hash, name) in [
            (0x0DE3_9984, "SFX_SMOKE_B_CS"),
            (0x944F_4C9C, "OBJ_TRACKBARRIERB_B_BC"),
            (0x96D3_5495, "STARTLINE"),
        ] {
            let entry = region_cook::tpk_containers(&pack)
                .into_iter()
                .filter_map(|tpk| crate::world_tpk::parse_world_tpk(tpk).ok())
                .find_map(|tpk| tpk.entry(hash).cloned())
                .expect(name);
            assert_eq!((entry.name.as_str(), entry.blend), (name, 1));
            assert_eq!(
                draw_for(
                    &batch(WorldAlphaMode::Cutout),
                    world_semantics::translucent_texture(hash),
                    true,
                    ALL
                ),
                Some(LitProgram::Translucent),
                "{name}"
            );
        }
    }

    /// An added glow (blend 2) reads its vertices' own colour, as
    /// `IDI_WORLDNOFOG_FX` passes them, and adds `sat(2 t v)` at `t.a v.a`:
    /// where it took its mesh's mean colour and its texture's alpha alone.
    /// The level is the Emissive glow setting's, the garage beam's raised.
    #[test]
    fn an_added_glow_is_lit_per_vertex_and_added() {
        let lights = [0x80FF_4020, 0x8020_40FF, 0x80FF_4020];
        let mean = world_semantics::mean_colour(lights);
        let glow = SourceTri {
            tint: world_semantics::added_tint("XO_NeonSign", mean),
            ..face(0.0, WorldAlphaMode::Blend, lights)
        };
        let prepared = cooked(&[glow]);
        let batch = prepared.batches[0];
        assert_eq!(batch.alpha_mode, WorldAlphaMode::Blend as u8);
        assert_eq!(draw_for(&batch, false, true, ALL), Some(LitProgram::Added));
        let no_added = Programs {
            added: false,
            ..ALL
        };
        assert_eq!(draw_for(&batch, false, true, no_added), None);
        let own = batch_lights(&prepared.vertex_lights, &batch).unwrap();
        assert_eq!(own[0], region_cook::rgba8_from_argb(lights[0]));
        assert_eq!(own[1], region_cook::rgba8_from_argb(lights[1]));
        assert_ne!(own[0] & 0x00FF_FFFF, own[1] & 0x00FF_FFFF);
        // Added at t.a v.a over what is there.
        let t = [0.5, 0.5, 0.5, 0.8];
        let v = unpack(own[0]);
        let pixel = shade(LitProgram::Added, t, v, [1.0; 4]).unwrap();
        let coverage = 0.8 * f32::from(0x80u8) / 255.0;
        assert!((pixel[3] - coverage).abs() < 1e-6);
        assert!((pixel[0] - 1.0).abs() < 1e-6, "sat(2 x 0.5 x 1)");
        let under = [0.1, 0.1, 0.1, 0.0];
        let frame = over(LitProgram::Added, pixel, under);
        assert!((frame[0] - (0.1 + coverage)).abs() < 1e-6);
        assert!((frame[2] - (0.1 + pixel[2] * coverage)).abs() < 1e-6);
        assert_eq!(alpha_weight(LitProgram::Added, 0.0), 1.0);
        // The level: the setting's, for a glow drawn in its own colour.
        assert_eq!(added_level(batch.tint, batch.baked_light, 1.0), 1.0);
        assert_eq!(added_level(batch.tint, batch.baked_light, 0.5), 0.5);
        // The garage beam's purple, raised by the Author's ruling.
        let purple = [0xFF2E_0050; 3];
        let beam = SourceTri {
            tint: world_semantics::added_tint(
                "XO_ShopBeam_GARAGE_00",
                world_semantics::mean_colour(purple),
            ),
            ..face(0.0, WorldAlphaMode::Blend, purple)
        };
        let beam = cooked(&[beam]).batches[0];
        assert_eq!(
            added_level(beam.tint, beam.baked_light, 1.0),
            world_semantics::GARAGE_BEAM_SCALE
        );
        // A dim glow is not mistaken for it.
        let dim = [0xFF01_0102; 3];
        let dim = SourceTri {
            tint: world_semantics::mean_colour(dim),
            ..face(0.0, WorldAlphaMode::Blend, dim)
        };
        let dim = cooked(&[dim]).batches[0];
        assert_eq!(added_level(dim.tint, dim.baked_light, 1.0), 1.0);
    }

    /// A translucent surface drawn after the fog's layers through the fog
    /// program takes the fog of its own depth over what lies behind it
    /// fogged at its own, as the original's per-surface fog gives; drawn
    /// before the layers, writing no depth, it took the far surface's.
    #[test]
    fn a_translucent_surface_is_fogged_at_its_own_depth() {
        let fog = crate::rain::FogDraw {
            far: 250.0,
            near: 20.0,
            inverse: 1.0 / 230.0,
            lower: 0.1,
            colour: [140, 150, 160],
            strength: 1.0,
        };
        let colour = fog.colour.map(|byte| f32::from(byte) / 255.0);
        let fogged = |pixel: [f32; 4], depth: f32| fog_mix(pixel, fog.factor(depth), colour);
        // The port's layers: each one in front of what the depth buffer
        // holds, blended over it in the fog's colour (`draw_fog_layers`).
        let layers = fog.slices(crate::rain::FOG_LAYERS);
        let layered = |pixel: [f32; 4], depth: f32| {
            layers
                .iter()
                .filter(|layer| layer.distance <= depth)
                .fold(pixel, |under, layer| {
                    let layer = [colour[0], colour[1], colour[2], layer.alpha];
                    over(LitProgram::Translucent, layer, under)
                })
        };
        let fence = shade(
            LitProgram::Translucent,
            [0.05, 0.05, 0.05, 0.6],
            [1.0, 1.0, 1.0, 1.0],
            [1.0; 4],
        )
        .unwrap();
        let wall = [0.9, 0.8, 0.7, 0.0];
        let (near, far) = (40.0, 220.0);
        // The original: each surface fogged at its own depth, then blended.
        let canon = over(
            LitProgram::Translucent,
            fogged(fence, near),
            fogged(wall, far),
        );
        // Now: the wall under the layers, the fence after them through the
        // fog program.
        let now = over(
            LitProgram::Translucent,
            fogged(fence, near),
            layered(wall, far),
        );
        // Before: the fence over the wall, then the layers in front of the
        // wall's depth, since the fence wrote none.
        let before = layered(over(LitProgram::Translucent, fence, wall), far);
        for i in 0..3 {
            assert!((now[i] - canon[i]).abs() < 0.02, "{i}: {now:?} {canon:?}");
        }
        assert!((0..3).any(|i| (before[i] - canon[i]).abs() > 0.1));
        // Nearer than the fog's start, the surface keeps its own colour.
        let clear = fogged(fence, 10.0);
        assert!((0..4).all(|i| (clear[i] - fence[i]).abs() < 1e-6));
    }

    /// The headlamps' pool on a translucent surface in the fog. The
    /// original adds it inside the surface's own draw
    /// (`IDI_WORLDHEADLIGHT_FX`, `sat(2 t0 (t1 t2 HeadlightColor + v0))`),
    /// fogs that at the surface's depth and blends it once. The port draws
    /// the surface fogged after the layers, then the pool's term after it,
    /// at the texel's alpha and the same fog (`pool_v.cg`'s `uFog`): the
    /// same sum below the saturation. Before, the term went down first and
    /// the surface's blend dimmed it by 1 - a. The term weighed by t0.a v0.a,
    /// the alpha the surface's own draw blends at (`pool_lit_v.cg`): by the
    /// texel's alpha alone it overshot where the vertex's is under 1.
    #[test]
    fn a_translucent_surfaces_pool_in_the_fog_comes_after_it() {
        let fog = crate::rain::FogDraw {
            far: 250.0,
            near: 20.0,
            inverse: 1.0 / 230.0,
            lower: 0.1,
            colour: [140, 150, 160],
            strength: 0.8,
        };
        let packed = [fog.far, fog.inverse, fog.lower, fog.strength];
        let colour = fog.colour.map(|byte| f32::from(byte) / 255.0);
        for depth in [5.0, 40.0, 120.0, 240.0, 400.0] {
            assert!((shader_fog(packed, depth) - fog.factor(depth)).abs() < 1e-5);
            // The bridge's (0, 0, 1, 0) leaves the term whole.
            assert_eq!(shader_fog([0.0, 0.0, 1.0, 0.0], depth), 1.0);
        }
        let depth = 90.0;
        let factor = fog.factor(depth);
        let t: [f32; 4] = [0.3, 0.25, 0.2, 0.6];
        let v: [f32; 4] = [0.35, 0.35, 0.35, 0.7];
        // The beam's t1 t2 HeadlightColor at the pixel.
        let beam: [f32; 3] = [0.4, 0.38, 0.33];
        let behind = [0.2, 0.25, 0.3, 0.0];
        let a = t[3] * v[3];
        let canon: [f32; 3] = std::array::from_fn(|i| {
            let lit = (2.0 * t[i] * (beam[i] + v[i])).min(1.0);
            let fogged = colour[i] + (lit - colour[i]) * factor;
            fogged * a + behind[i] * (1.0 - a)
        });
        let surface = fog_mix(
            shade(LitProgram::Translucent, t, v, [1.0; 4]).unwrap(),
            factor,
            colour,
        );
        let term: [f32; 3] =
            std::array::from_fn(|i| 2.0 * t[i] * beam[i] * t[3] * v[3] * shader_fog(packed, depth));
        let under = over(LitProgram::Translucent, surface, behind);
        let now: [f32; 3] = std::array::from_fn(|i| (under[i] + term[i]).min(1.0));
        // Before: the term on what lay behind, fogged there by the layers,
        // then the surface over it.
        let behind_depth = 200.0;
        let ratio = fog.factor(behind_depth) / factor;
        let before = over(
            LitProgram::Translucent,
            surface,
            std::array::from_fn(|i| {
                if i < 3 {
                    behind[i] + term[i] * ratio
                } else {
                    0.0
                }
            }),
        );
        // Weighed by the texel's alpha alone (`pool_v.cg`'s 1 for v0.a).
        let texel_only: [f32; 3] = std::array::from_fn(|i| (under[i] + term[i] / v[3]).min(1.0));
        for i in 0..3 {
            assert!((now[i] - canon[i]).abs() < 1e-5, "{i}: {now:?} {canon:?}");
            assert!(before[i] < canon[i] - 0.01, "{i}: {before:?} {canon:?}");
            assert!(
                texel_only[i] > canon[i] + 0.01,
                "{i}: {texel_only:?} {canon:?}"
            );
        }
    }

    /// The headlamps' pool on an alpha-tested surface (blend 0, test 1).
    /// The original adds it inside the surface's own draw under its test,
    /// `sat(2 t0 (t1 t2 HeadlightColor + v0))` written whole where t0.a v0.a
    /// is over 95/255 and nowhere else. The port draws the surface through
    /// `world_cutout_f` and then the term through `pool_cutout_f` under the
    /// same test: the same pixels, the same sum below the saturation.
    /// Weighed by the texel's alpha, as before, the term came short on the
    /// surface wherever t0.a is under 1, and lit the air around it wherever
    /// the test failed and t0.a is not 0.
    #[test]
    fn an_alpha_tested_surfaces_pool_is_whole_where_the_test_passes() {
        let reference = f32::from(ALPHA_REFERENCE) / 255.0;
        let beam: [f32; 3] = [0.3, 0.28, 0.24];
        let behind: [f32; 4] = [0.2, 0.25, 0.3, 1.0];
        let rgb = [0.3, 0.32, 0.25];
        let mut passed = 0;
        let mut failed = 0;
        for (ta, va) in [
            (1.0, 1.0),
            (0.6, 1.0),
            (0.8, 0.5),
            (0.5, 0.75),
            (0.38, 1.0),
            (0.36, 1.0),
            (0.5, 0.5),
            (0.2, 1.0),
            (0.0, 1.0),
        ] {
            let t: [f32; 4] = [rgb[0], rgb[1], rgb[2], ta];
            let v: [f32; 4] = [0.3, 0.3, 0.3, va];
            let tested = ta * va > reference;
            let canon: [f32; 3] = std::array::from_fn(|i| {
                if tested {
                    (2.0 * t[i] * (beam[i] + v[i])).min(1.0)
                } else {
                    behind[i]
                }
            });
            let surface = shade(LitProgram::Cutout, t, v, [1.0; 4]);
            assert_eq!(surface.is_some(), tested, "{ta} {va}");
            let under = surface.map_or(behind, |shaded| over(LitProgram::Cutout, shaded, behind));
            let term: [f32; 3] = std::array::from_fn(|i| 2.0 * t[i] * beam[i]);
            let now: [f32; 3] = std::array::from_fn(|i| {
                if tested {
                    (under[i] + term[i]).min(1.0)
                } else {
                    under[i]
                }
            });
            let texel_weighed: [f32; 3] =
                std::array::from_fn(|i| (under[i] + term[i] * ta).min(1.0));
            for i in 0..3 {
                assert!(
                    (now[i] - canon[i]).abs() < 1e-5,
                    "{ta} {va} {i}: {now:?} {canon:?}"
                );
                if ta > 0.0 && ta < 1.0 {
                    assert!(
                        texel_weighed[i] > canon[i] + 1e-3 || texel_weighed[i] < canon[i] - 1e-3
                    );
                }
            }
            if tested {
                passed += 1;
            } else {
                failed += 1;
            }
        }
        assert_eq!((passed, failed), (5, 4));
    }

    /// A shop set's blend-2 materials (`BACKDROP`'s `SFX_NEONBARC`,
    /// `SFX_FLARE_GLOWA`, `CRLOT_WINDOW` and `HEADLIGHTGLOW`): the added
    /// program, no depth written, at the Emissive level alone. The set's
    /// faces keep a white tint, which the beam test would take for the
    /// garage beam on PerfShop01's green neon.
    #[test]
    fn a_shop_sets_glow_is_added_at_the_emissive_level_alone() {
        // PerfShop01's SFX_NEONBARC, vertex colour (88, 155, 126).
        let neon = [0xFF58_9B7E; 3];
        let glow = SourceTri {
            tint: 0x00FF_FFFF,
            ..face(0.0, WorldAlphaMode::Blend, neon)
        };
        let batch = cooked(&[glow]).batches[0];
        assert_eq!(draw_for(&batch, false, true, ALL), Some(LitProgram::Added));
        assert!(!LitProgram::Added.writes_depth());
        let world = AddedDraw {
            emissive: 1.0,
            beams: true,
        };
        assert!(world.level(batch.tint, batch.baked_light) > 1.0);
        let set = AddedDraw {
            emissive: 1.0,
            beams: false,
        };
        assert_eq!(set.level(batch.tint, batch.baked_light), 1.0);
        let dimmed = AddedDraw {
            emissive: 0.5,
            beams: false,
        };
        assert_eq!(dimmed.level(batch.tint, batch.baked_light), 0.5);
    }
}
