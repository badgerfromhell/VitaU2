use crate::world::{self, WorldMaterialRange, WorldVertex};

use crate::world_texture_decode::{self, DecodedWorldTexture};

use crate::world_tpk;

use std::collections::{BTreeSet, HashMap};

use std::error::Error;
use std::fmt;

#[derive(Debug)]
pub struct WorldSceneError(String);

impl fmt::Display for WorldSceneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for WorldSceneError {}

type Result<T> = std::result::Result<T, WorldSceneError>;

fn err(message: impl Into<String>) -> WorldSceneError {
    WorldSceneError(message.into())
}

/// The world detail a face is drawn at (N64; the original's main view
/// draws a definition's high mesh, `+0x20`, at World Detail 2 or 3 and its
/// normal mesh, `+0x24`, below): at both, the high only, the normal only.
pub const LOD_BOTH: u8 = 0;
pub const LOD_HIGH: u8 = 1;
pub const LOD_NORMAL: u8 = 2;

/// Whether a face of `lod` is drawn at the high world detail or not.
pub fn lod_shown(lod: u8, high: bool) -> bool {
    match lod {
        LOD_HIGH => high,
        LOD_NORMAL => !high,
        _ => true,
    }
}

/// The determinant of a scenery instance's rotation matrix.
///
/// Negative means the instance is mirrored. Bayview reuses buildings by
/// reflecting them, so this is common rather than exotic.
pub fn rotation_determinant(rotation: [[f32; 3]; 3]) -> f32 {
    rotation[0][0] * (rotation[1][1] * rotation[2][2] - rotation[1][2] * rotation[2][1])
        - rotation[0][1] * (rotation[1][0] * rotation[2][2] - rotation[1][2] * rotation[2][0])
        + rotation[0][2] * (rotation[1][0] * rotation[2][1] - rotation[1][1] * rotation[2][0])
}

/// Restores a triangle's source winding after a transform that may reflect it.
///
/// Applying a mirrored instance transform on the CPU reverses triangle facing,
/// which inverts the normal derived from the placed points. Everything
/// downstream that asks a signed question of that normal then gets the opposite
/// answer: a wall faces into the building instead of out of it, and a floor
/// reads as a ceiling.
///
/// Measured over five districts before this was applied on the Vita: 10.1% of
/// structural faces came from mirrored instances, 72.0% of those faced inward,
/// and every drive-surface face on a mirrored instance - 204 of them - read as
/// down-facing and was rejected outright by the signed wheel test. The PC
/// viewer had this fix and the Vita runtime did not, so the two disagreed about
/// which way a tenth of the world's walls point.
pub fn preserve_winding_after_transform(
    points: &mut [[f32; 3]; 3],
    uvs: &mut [[f32; 2]; 3],
    determinant: f32,
) {
    if determinant < 0.0 {
        points.swap(1, 2);
        uvs.swap(1, 2);
    }
}

#[derive(Debug, Clone)]
pub struct SceneMesh {
    pub hash: u32,
    pub name: String,

    pub auxiliary_geometry: bool,
    /// Its solid's cube bit (`world::SolidSummary::cube_hidden`, item 14).
    pub cube_hidden: bool,

    pub vertices: Vec<WorldVertex>,

    pub indices: Vec<u16>,

    pub materials: Vec<WorldMaterialRange>,
}

#[derive(Debug, Clone)]
pub struct SceneObject {
    pub scenery_name: String,

    pub radius: f32,
    pub hierarchy_key: u32,

    pub info_index: usize,
    pub mesh_index: usize,
    pub solid_hash: u32,
    /// Where the instance sits in its section's `0x00034103`. With the
    /// section number this is what the original's scenery overrides and
    /// groups name an instance by; see `scenery_groups`.
    pub instance_index: usize,

    pub flags: u16,
    pub preculler_index: i32,
    /// The race barriers' set it belongs to, which a cook sets
    /// (`race_barriers`); 0 for the static world.
    pub barrier: u16,
    /// The world detail it is drawn at (N64, [`LOD_BOTH`]): a cook copies
    /// an instance whose normal mesh differs from its high one.
    pub lod: u8,
    /// Its definition's normal mesh (`+0x24`) where it differs from the high
    /// one and resolves.
    pub normal_mesh: Option<usize>,

    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],

    pub position: [f32; 3],
    pub rotation: [[f32; 3]; 3],
}

#[derive(Debug)]
pub struct WorldScene {
    pub section_number: i32,

    pub definition_count: usize,

    pub meshes: Vec<SceneMesh>,

    pub objects: Vec<SceneObject>,

    pub textures: Vec<DecodedWorldTexture>,
}

impl WorldScene {
    pub fn texture(&self, hash: u32) -> Option<&DecodedWorldTexture> {
        self.textures.iter().find(|t| t.hash == hash)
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

    pub fn total_rgba_bytes(&self) -> usize {
        self.textures.iter().map(|t| t.rgba.len()).sum()
    }
}

pub fn build_world_scene(
    world_bytes: &[u8],
    scenery_index: usize,
    tpk_bytes: &[u8],
) -> Result<WorldScene> {
    let section = world::inspect_section(world_bytes, scenery_index)
        .map_err(|e| err(format!("world parse: {e}")))?;

    if section.resolved_count != section.scenery_defs.len() {
        return Err(err(format!(
            "only {}/{} scenery solids resolved",
            section.resolved_count,
            section.scenery_defs.len(),
        )));
    }

    if !section.instance_indices_sane {
        return Err(err("invalid scenery instance indices"));
    }

    if !section.mesh_checks_sane {
        return Err(err("solid mesh validation failed"));
    }

    // ------------------------------------------
    // Build one unique SceneMesh per referenced
    // solid.
    // ------------------------------------------

    let mut meshes = Vec::<SceneMesh>::new();

    let mut mesh_by_hash = HashMap::<u32, usize>::new();

    for def in &section.scenery_defs {
        if mesh_by_hash.contains_key(&def.solid_hash) {
            continue;
        }

        let solid = section
            .local_solids
            .iter()
            .find(|s| s.hash == def.solid_hash)
            .ok_or_else(|| err(format!("solid {:08X} disappeared", def.solid_hash)))?;

        let mesh_index = meshes.len();

        meshes.push(SceneMesh {
            hash: solid.hash,

            name: solid.name.clone(),

            auxiliary_geometry: false,
            cube_hidden: solid.cube_hidden,

            vertices: solid.vertex_data.clone(),

            indices: solid.index_data.clone(),

            materials: solid.material_ranges.clone(),
        });

        mesh_by_hash.insert(solid.hash, mesh_index);
    }

    // ------------------------------------------
    // Turn scenery instances into renderable
    // objects referencing those meshes.
    // ------------------------------------------

    let mut objects = Vec::with_capacity(section.instances.len());

    for (instance_index, instance) in section.instances.iter().enumerate() {
        let info_index = instance.info_index as usize;

        let def = section
            .scenery_defs
            .get(info_index)
            .ok_or_else(|| err(format!("bad scenery info index {}", info_index)))?;

        let mesh_index = *mesh_by_hash
            .get(&def.solid_hash)
            .ok_or_else(|| err(format!("mesh {:08X} missing", def.solid_hash)))?;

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
            normal_mesh: None,

            bounds_min: instance.bounds_min,

            bounds_max: instance.bounds_max,

            position: instance.position,

            rotation: instance.rotation,
        });
    }

    // ------------------------------------------
    // Collect every texture actually used by
    // the resolved meshes.
    // ------------------------------------------

    let mut texture_hashes = BTreeSet::<u32>::new();

    for mesh in &meshes {
        for material in &mesh.materials {
            texture_hashes.insert(material.texture_hash);
        }
    }

    let tpk =
        world_tpk::parse_world_tpk(tpk_bytes).map_err(|e| err(format!("world TPK parse: {e}")))?;

    let mut textures = Vec::with_capacity(texture_hashes.len());

    for hash in texture_hashes {
        let entry = tpk
            .entry(hash)
            .ok_or_else(|| err(format!("texture {:08X} missing from world TPK", hash)))?;

        let texture = world_texture_decode::decode_world_texture(tpk_bytes, &tpk, entry)
            .map_err(|e| err(format!("texture {:08X}: {e}", hash)))?;

        textures.push(texture);
    }

    Ok(WorldScene {
        section_number: section.section_number,

        definition_count: section.scenery_defs.len(),

        meshes,
        objects,
        textures,
    })
}

/// Places a scene-local vertex into world space.
///
/// The instance orientation block is three consecutive basis vectors, not a
/// row-major matrix, so this is `point * R + T` in the Black Box row-vector
/// convention. `R * point` produces the transpose and mirrors every instance.
///
/// Lived in three places — main.rs, phantomprobe and deckprobe — which is two
/// too many for a convention that is this easy to get backwards.
pub fn transform_scene_position(
    point: [f32; 3],
    position: [f32; 3],
    rotation: [[f32; 3]; 3],
) -> [f32; 3] {
    [
        position[0]
            + rotation[0][0] * point[0]
            + rotation[1][0] * point[1]
            + rotation[2][0] * point[2],
        position[1]
            + rotation[0][1] * point[0]
            + rotation[1][1] * point[1]
            + rotation[2][1] * point[2],
        position[2]
            + rotation[0][2] * point[0]
            + rotation[1][2] * point[1]
            + rotation[2][2] * point[2],
    ]
}

#[cfg(test)]
mod transform_tests {
    use super::*;

    /// The rows are basis vectors, so a rotation that maps local +X to world
    /// +Y must move a point along +X to +Y — not to -Y, which is what the
    /// transposed reading gives.
    #[test]
    fn rotation_rows_are_basis_vectors_not_a_row_major_matrix() {
        let quarter_turn = [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let placed = transform_scene_position([2.0, 0.0, 0.0], [10.0, 20.0, 3.0], quarter_turn);
        assert_eq!(placed, [10.0, 22.0, 3.0]);
    }

    #[test]
    fn identity_is_a_translation() {
        let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let placed = transform_scene_position([1.0, 2.0, 3.0], [10.0, 20.0, 30.0], identity);
        assert_eq!(placed, [11.0, 22.0, 33.0]);
    }
}

#[cfg(test)]
mod winding_tests {
    use super::{preserve_winding_after_transform, rotation_determinant};

    const IDENTITY: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    /// A mirror in x, which is how Bayview reuses a building on the other side
    /// of a street.
    const MIRROR_X: [[f32; 3]; 3] = [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

    fn up_component(points: &[[f32; 3]; 3]) -> f32 {
        let ab = [
            points[1][0] - points[0][0],
            points[1][1] - points[0][1],
            points[1][2] - points[0][2],
        ];
        let ac = [
            points[2][0] - points[0][0],
            points[2][1] - points[0][1],
            points[2][2] - points[0][2],
        ];
        ab[0] * ac[1] - ab[1] * ac[0]
    }

    #[test]
    fn an_unmirrored_instance_has_a_positive_determinant() {
        assert!(rotation_determinant(IDENTITY) > 0.0);
    }

    #[test]
    fn a_mirrored_instance_has_a_negative_determinant() {
        assert!(rotation_determinant(MIRROR_X) < 0.0);
    }

    #[test]
    fn a_quarter_turn_is_not_mistaken_for_a_mirror() {
        let yaw = [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        assert!((rotation_determinant(yaw) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn an_unmirrored_triangle_is_left_alone() {
        let mut points = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let mut uvs = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        let before = points;
        preserve_winding_after_transform(&mut points, &mut uvs, 1.0);
        assert_eq!(points, before);
        assert_eq!(uvs, [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]);
    }

    /// The point of the whole thing: a face that pointed up before the mirror
    /// still points up after it, so a floor cannot become a ceiling.
    #[test]
    fn a_mirrored_triangle_keeps_the_side_it_faces() {
        let source = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let mirrored = source.map(|p| [-p[0], p[1], p[2]]);
        assert!(up_component(&source) > 0.0);
        assert!(up_component(&mirrored) < 0.0, "the mirror inverts it");

        let mut points = mirrored;
        let mut uvs = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        preserve_winding_after_transform(&mut points, &mut uvs, rotation_determinant(MIRROR_X));
        assert!(up_component(&points) > 0.0, "and the fix restores it");
    }

    #[test]
    fn the_texture_follows_the_corner_it_belongs_to() {
        let mut points = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let mut uvs = [[0.1, 0.1], [0.9, 0.1], [0.1, 0.9]];
        preserve_winding_after_transform(&mut points, &mut uvs, -1.0);
        assert_eq!(points[1], [0.0, 1.0, 0.0]);
        assert_eq!(uvs[1], [0.1, 0.9]);
        assert_eq!(points[2], [1.0, 0.0, 0.0]);
        assert_eq!(uvs[2], [0.9, 0.1]);
    }
}
