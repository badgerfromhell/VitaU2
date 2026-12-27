use crate::world;

use crate::world_scene::{SceneMesh, SceneObject};

use crate::world_texture_decode::{self, DecodedWorldTexture};

use crate::world_tpk;

use std::collections::{BTreeMap, HashMap};

use std::error::Error;
use std::fmt;

#[derive(Debug)]
pub struct WorldRegionError(String);

impl fmt::Display for WorldRegionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for WorldRegionError {}

type Result<T> = std::result::Result<T, WorldRegionError>;

fn err(message: impl Into<String>) -> WorldRegionError {
    WorldRegionError(message.into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionTextureSource {
    Shared,
    Local,
    Auxiliary,
}

#[derive(Clone, Copy, Debug)]
pub struct RegionTextureBinding {
    pub hash: u32,
    pub texture_index: usize,
    pub source: RegionTextureSource,
}

#[derive(Debug)]
pub struct RegionSection {
    pub section_number: i32,
    pub definition_count: usize,

    // Scenery definitions whose solid was not present in the
    // resident or auxiliary geometry banks supplied to this build.
    // Keeping these visible to diagnostics is essential: silently
    // dropping one can look like an empty road or missing building.
    pub unresolved_definitions: Vec<(u32, String)>,
    /// Instances dropped because their definition resolved to no solid, with
    /// the position the instance carried. An `ANM_*` group is the usual case.
    pub unresolved_instances: Vec<(String, [f32; 3])>,

    pub meshes: Vec<SceneMesh>,

    pub objects: Vec<SceneObject>,

    /// The section's preculler masks, 128 bytes each, which an object's
    /// `preculler_index` names (item 155). See `preculler`.
    pub precull_masks: Vec<u8>,

    /// Its distant aggregates (`world_semantics::is_distant_lod_aggregate`)
    /// are drawn: a far row's own record alone, which the original draws
    /// where a visible list names it (`record_cook::cook_held`).
    pub distant_aggregates: bool,

    // Maps this section's material texture hashes
    // to decoded textures in WorldRegion::textures.
    //
    // Local bindings remain owned by this section.
    pub texture_bindings: Vec<RegionTextureBinding>,
}

impl RegionSection {
    pub fn texture_binding(&self, hash: u32) -> Option<&RegionTextureBinding> {
        self.texture_bindings.iter().find(|b| b.hash == hash)
    }

    pub fn total_vertices(&self) -> usize {
        self.meshes.iter().map(|m| m.vertices.len()).sum()
    }

    pub fn total_indices(&self) -> usize {
        self.meshes.iter().map(|m| m.indices.len()).sum()
    }

    pub fn total_triangles(&self) -> usize {
        self.total_indices() / 3
    }

    pub fn total_material_ranges(&self) -> usize {
        self.meshes.iter().map(|m| m.materials.len()).sum()
    }
}

#[derive(Debug)]
pub struct WorldRegion {
    pub sections: Vec<RegionSection>,

    // One decoded copy per unique texture hash
    // across every resident section.
    pub textures: Vec<DecodedWorldTexture>,

    // Material hashes which had no entry in any resident,
    // shared, or auxiliary TPK. Strict builds reject these;
    // the PC inspection runtime may retain the geometry and
    // use its deterministic fallback colour instead.
    pub missing_texture_bindings: Vec<(i32, u32)>,
}

impl WorldRegion {
    pub fn texture(&self, hash: u32) -> Option<&DecodedWorldTexture> {
        self.textures.iter().find(|t| t.hash == hash)
    }

    pub fn texture_for_section(
        &self,
        section_index: usize,
        hash: u32,
    ) -> Option<&DecodedWorldTexture> {
        let section = self.sections.get(section_index)?;

        let binding = section.texture_binding(hash)?;

        self.textures.get(binding.texture_index)
    }

    pub fn total_meshes(&self) -> usize {
        self.sections.iter().map(|s| s.meshes.len()).sum()
    }

    pub fn total_objects(&self) -> usize {
        self.sections.iter().map(|s| s.objects.len()).sum()
    }

    pub fn total_vertices(&self) -> usize {
        self.sections
            .iter()
            .map(RegionSection::total_vertices)
            .sum()
    }

    pub fn total_indices(&self) -> usize {
        self.sections.iter().map(RegionSection::total_indices).sum()
    }

    pub fn total_triangles(&self) -> usize {
        self.total_indices() / 3
    }

    pub fn total_material_ranges(&self) -> usize {
        self.sections
            .iter()
            .map(RegionSection::total_material_ranges)
            .sum()
    }

    pub fn total_rgba_bytes(&self) -> usize {
        self.textures.iter().map(|t| t.rgba.len()).sum()
    }
}

fn build_section(
    section: &world::SectionSummary,
    solid_by_hash: &HashMap<u32, (&world::SolidSummary, bool)>,
) -> Result<RegionSection> {
    if !section.instance_indices_sane {
        return Err(err(format!(
            "section {} has invalid instance indices",
            section.section_number
        )));
    }

    if !section.mesh_checks_sane {
        return Err(err(format!(
            "section {} failed mesh checks",
            section.section_number
        )));
    }

    let mut meshes = Vec::<SceneMesh>::new();

    let mut unresolved_definitions = Vec::<(u32, String)>::new();
    let mut unresolved_instances = Vec::<(String, [f32; 3])>::new();

    let mut mesh_by_hash = HashMap::<u32, usize>::new();

    // Each definition's high mesh and, where it differs, its normal one
    // (N64), which an unresolved normal mesh leaves out quietly.
    let wanted = section.scenery_defs.iter().flat_map(|def| {
        std::iter::once((def, def.solid_hash, true))
            .chain((def.normal_hash != def.solid_hash).then_some((def, def.normal_hash, false)))
    });
    for (def, hash, high) in wanted {
        if mesh_by_hash.contains_key(&hash) {
            continue;
        }

        // Bayview sections can reference solids owned by a
        // resident neighbour or by an auxiliary X record.
        let Some((solid, auxiliary_geometry)) = solid_by_hash.get(&hash).copied() else {
            if high
                && !unresolved_definitions
                    .iter()
                    .any(|(hash, _)| *hash == def.solid_hash)
            {
                unresolved_definitions.push((def.solid_hash, def.name.clone()));
            }
            continue;
        };

        let mesh_index = meshes.len();

        meshes.push(SceneMesh {
            hash: solid.hash,

            name: solid.name.clone(),

            auxiliary_geometry,
            cube_hidden: solid.cube_hidden,

            vertices: solid.vertex_data.clone(),

            indices: solid.index_data.clone(),

            materials: solid.material_ranges.clone(),
        });

        mesh_by_hash.insert(solid.hash, mesh_index);
    }

    let mut objects = Vec::with_capacity(section.instances.len());

    for (instance_index, instance) in section.instances.iter().enumerate() {
        let info_index = instance.info_index as usize;

        let def = section.scenery_defs.get(info_index).ok_or_else(|| {
            err(format!(
                "section {} bad info index {}",
                section.section_number, info_index,
            ))
        })?;

        let Some(&mesh_index) = mesh_by_hash.get(&def.solid_hash) else {
            // Record where the dropped instance was. An `ANM_*` definition has
            // no solid because it is an animation group rather than geometry,
            // and its instance position is the only thing in the data that says
            // where the animated object belongs - without this the whole
            // placement is invisible to every probe.
            unresolved_instances.push((def.name.clone(), instance.position));
            continue;
        };

        objects.push(SceneObject {
            scenery_name: def.name.clone(),

            radius: def.radius,

            hierarchy_key: def.hierarchy_key,

            info_index,
            mesh_index,

            solid_hash: def.solid_hash,

            instance_index,

            flags: instance.flags,

            preculler_index: instance.preculler_index,
            barrier: 0,
            lod: 0,
            normal_mesh: (def.normal_hash != def.solid_hash)
                .then(|| mesh_by_hash.get(&def.normal_hash).copied())
                .flatten(),

            bounds_min: instance.bounds_min,

            bounds_max: instance.bounds_max,

            position: instance.position,

            rotation: instance.rotation,
        });
    }

    Ok(RegionSection {
        section_number: section.section_number,

        definition_count: section.scenery_defs.len(),

        unresolved_definitions,
        unresolved_instances,

        meshes,
        objects,

        precull_masks: section.precull_masks.clone(),

        distant_aggregates: false,

        texture_bindings: Vec::new(),
    })
}

pub fn build_world_region(
    section_inputs: &[(&[u8], usize)],
    tpk_bytes: &[u8],
) -> Result<WorldRegion> {
    build_world_region_with_auxiliary_textures(section_inputs, tpk_bytes, &[])
}

pub fn build_world_region_with_auxiliary_textures(
    section_inputs: &[(&[u8], usize)],
    tpk_bytes: &[u8],
    auxiliary_tpk_bytes: &[&[u8]],
) -> Result<WorldRegion> {
    build_world_region_impl(section_inputs, tpk_bytes, auxiliary_tpk_bytes, &[], false)
}

pub fn build_world_region_allowing_missing_textures(
    section_inputs: &[(&[u8], usize)],
    tpk_bytes: &[u8],
    auxiliary_tpk_bytes: &[&[u8]],
) -> Result<WorldRegion> {
    build_world_region_impl(section_inputs, tpk_bytes, auxiliary_tpk_bytes, &[], true)
}

/// As [`build_world_region_with_auxiliary_textures`], plus texture-only packs
/// that live outside the world stream.
///
/// The world references 17 texture hashes that no world TPK contains, across
/// 544 material bindings. They resolve from `GLOBAL/GLOBALB.BUN`
/// (`HEADLIGHTGLOW`, 223 bindings), `GLOBAL/InGameCommon.bun`
/// (`SFX_LIGHT_BEAMA`/`B`, `SFX_NEONBARB`, `SFX_SMOKE_B_CS`, `STARTLINE`,
/// `OBJ_TRACKBARRIERB_*`, 297 bindings) and `GLOBAL/GlobalTexturesNA.bin`
/// (`ADS_BESTBUY_BBH_A`, 10 bindings). Without them those materials fall back
/// to the magenta missing-texture colour, which is what the purple light cones
/// in the world are.
///
/// These are kept separate from `auxiliary_tpk_bytes` because that list is
/// also parsed for solids, and a global pack's solids do not pass world mesh
/// checks.
pub fn build_world_region_with_global_textures(
    section_inputs: &[(&[u8], usize)],
    tpk_bytes: &[u8],
    auxiliary_tpk_bytes: &[&[u8]],
    global_tpk_bytes: &[&[u8]],
) -> Result<WorldRegion> {
    build_world_region_impl(
        section_inputs,
        tpk_bytes,
        auxiliary_tpk_bytes,
        global_tpk_bytes,
        true,
    )
}

fn build_world_region_impl(
    section_inputs: &[(&[u8], usize)],
    tpk_bytes: &[u8],
    auxiliary_tpk_bytes: &[&[u8]],
    global_tpk_bytes: &[&[u8]],
    allow_missing_textures: bool,
) -> Result<WorldRegion> {
    // A record with no scenery sections of its own (four of Region C's)
    // is an empty world, its collision the record's alone.
    if section_inputs.is_empty() {
        return Ok(WorldRegion {
            sections: Vec::new(),
            textures: Vec::new(),
            missing_texture_bindings: Vec::new(),
        });
    }

    let mut sections = Vec::with_capacity(section_inputs.len());

    let mut parsed_sections = Vec::<world::SectionSummary>::with_capacity(section_inputs.len());

    for &(bytes, scenery_index) in section_inputs {
        parsed_sections.push(
            world::inspect_section(bytes, scenery_index)
                .map_err(|e| err(format!("world parse: {e}")))?,
        );
    }

    let mut auxiliary_solids = Vec::<world::SolidSummary>::new();

    for bytes in auxiliary_tpk_bytes {
        let mut solids =
            world::inspect_solids(bytes).map_err(|e| err(format!("auxiliary solid parse: {e}")))?;

        auxiliary_solids.append(&mut solids);
    }

    let mut solid_by_hash = HashMap::<u32, (&world::SolidSummary, bool)>::new();

    // Prefer resident-owned solids when hashes also occur in
    // an auxiliary bank. This preserves ordinary local section
    // ownership while filling definitions whose geometry lives
    // only in X0/X1/... records.
    for section in &parsed_sections {
        for solid in &section.local_solids {
            solid_by_hash.entry(solid.hash).or_insert((solid, false));
        }
    }

    for solid in &auxiliary_solids {
        solid_by_hash.entry(solid.hash).or_insert((solid, true));
    }

    let mut wanted_by_section = Vec::<BTreeMap<u32, bool>>::with_capacity(section_inputs.len());

    // ------------------------------------------
    // Build geometry first.
    //
    // Keep each section's requested texture set
    // separate so local TPK ownership is not lost.
    // ------------------------------------------

    for parsed_section in &parsed_sections {
        let section = build_section(parsed_section, &solid_by_hash)?;

        let mut wanted = BTreeMap::<u32, bool>::new();

        for mesh in &section.meshes {
            for material in &mesh.materials {
                wanted
                    .entry(material.texture_hash)
                    .and_modify(|required| {
                        *required |= !mesh.auxiliary_geometry;
                    })
                    .or_insert(!mesh.auxiliary_geometry);
            }
        }

        wanted_by_section.push(wanted);

        sections.push(section);
    }

    // ------------------------------------------
    // Shared Y0 is parsed once.
    //
    // Shared textures are globally deduplicated.
    // Local textures are decoded from and bound
    // specifically to their owning section.
    //
    // We deliberately do NOT guess precedence if
    // a required hash exists in both sources.
    // ------------------------------------------

    let shared_tpk =
        world_tpk::parse_world_tpk(tpk_bytes).map_err(|e| err(format!("world TPK parse: {e}")))?;

    let mut textures = Vec::<DecodedWorldTexture>::new();

    let mut shared_slots = HashMap::<u32, usize>::new();

    let mut auxiliary_slots = HashMap::<u32, usize>::new();

    let mut missing_texture_bindings = Vec::<(i32, u32)>::new();

    let global_tpks = global_tpk_bytes
        .iter()
        .enumerate()
        .filter_map(|(index, bytes)| {
            world_tpk::parse_world_tpk(bytes)
                .ok()
                .map(|tpk| (index, tpk))
        })
        .collect::<Vec<_>>();

    let auxiliary_tpks = auxiliary_tpk_bytes
        .iter()
        .enumerate()
        .filter_map(|(index, bytes)| {
            world_tpk::parse_world_tpk(bytes)
                .ok()
                .map(|tpk| (index, tpk))
        })
        .collect::<Vec<_>>();

    let resident_tpks = section_inputs
        .iter()
        .map(|(bytes, _)| world_tpk::parse_world_tpk(bytes).ok())
        .collect::<Vec<_>>();

    for section_index in 0..sections.len() {
        let (section_bytes, _) = section_inputs[section_index];

        let local_tpk = resident_tpks[section_index].as_ref();

        for (&hash, &required) in &wanted_by_section[section_index] {
            let shared_entry = shared_tpk.entry(hash);

            let local_entry = local_tpk.as_ref().and_then(|tpk| tpk.entry(hash));

            let (texture_index, source) = match (shared_entry, local_entry) {
                (Some(entry), None) => {
                    let index = if let Some(&existing) = shared_slots.get(&hash) {
                        existing
                    } else {
                        let texture = world_texture_decode::decode_world_texture(
                            tpk_bytes,
                            &shared_tpk,
                            entry,
                        )
                        .map_err(|e| err(format!("shared texture {:08X}: {e}", hash)))?;

                        let index = textures.len();

                        textures.push(texture);

                        shared_slots.insert(hash, index);

                        index
                    };

                    (index, RegionTextureSource::Shared)
                }

                (None, Some(entry)) => {
                    let local_tpk = local_tpk.as_ref().expect("local entry requires local TPK");

                    let texture =
                        world_texture_decode::decode_world_texture(section_bytes, local_tpk, entry)
                            .map_err(|e| {
                                err(format!(
                                    "section {} local texture {:08X}: {e}",
                                    sections[section_index].section_number, hash
                                ))
                            })?;

                    let index = textures.len();

                    textures.push(texture);

                    (index, RegionTextureSource::Local)
                }

                (Some(_), Some(_)) => {
                    return Err(
                            err(format!(
                                "section {} texture {:08X} exists in both local and shared TPK; precedence unknown",
                                sections[
                                    section_index
                                ]
                                .section_number,
                                hash
                            ))
                        );
                }

                (None, None) => {
                    let resident = resident_tpks
                        .iter()
                        .enumerate()
                        .filter(|(input_index, _)| *input_index != section_index)
                        .find_map(|(input_index, tpk)| {
                            let tpk = tpk.as_ref()?;

                            tpk.entry(hash)
                                .map(|entry| (section_inputs[input_index].0, tpk, entry))
                        });

                    let auxiliary = auxiliary_tpks.iter().find_map(|(input_index, tpk)| {
                        tpk.entry(hash)
                            .map(|entry| (auxiliary_tpk_bytes[*input_index], tpk, entry))
                    });

                    // Consulted last: a world-owned texture always wins over a
                    // global pack of the same hash.
                    let global = global_tpks.iter().find_map(|(input_index, tpk)| {
                        tpk.entry(hash)
                            .map(|entry| (global_tpk_bytes[*input_index], tpk, entry))
                    });

                    let Some((source_bytes, source_tpk, entry)) = resident.or(auxiliary).or(global)
                    else {
                        if !required {
                            continue;
                        }

                        if allow_missing_textures {
                            missing_texture_bindings
                                .push((sections[section_index].section_number, hash));
                            continue;
                        }

                        return Err(
                                err(format!(
                                    "section {} texture {:08X} missing from local, shared, and auxiliary TPKs",
                                    sections[
                                        section_index
                                    ]
                                    .section_number,
                                    hash
                                ))
                            );
                    };

                    let index = if let Some(&existing) = auxiliary_slots.get(&hash) {
                        existing
                    } else {
                        let texture = world_texture_decode::decode_world_texture(
                            source_bytes,
                            source_tpk,
                            entry,
                        )
                        .map_err(|e| err(format!("auxiliary texture {:08X}: {e}", hash)))?;

                        let index = textures.len();

                        textures.push(texture);

                        auxiliary_slots.insert(hash, index);

                        index
                    };

                    (index, RegionTextureSource::Auxiliary)
                }
            };

            sections[section_index]
                .texture_bindings
                .push(RegionTextureBinding {
                    hash,
                    texture_index,
                    source,
                });
        }
    }

    Ok(WorldRegion {
        sections,
        textures,
        missing_texture_bindings,
    })
}
