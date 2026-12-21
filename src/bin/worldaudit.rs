#![allow(dead_code)]

#[path = "../surface_height.rs"]
mod surface_height;
#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../world.rs"]
mod world;
#[path = "../world_collision.rs"]
mod world_collision;
#[path = "../world_region.rs"]
mod world_region;
#[path = "../world_scene.rs"]
mod world_scene;
#[path = "../world_semantics.rs"]
mod world_semantics;
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[path = "../world_topology.rs"]
mod world_topology;
#[path = "../world_tpk.rs"]
mod world_tpk;

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::time::Instant;

const FIRST_PRIMARY: usize = 26;
const LAST_PRIMARY: usize = 280;
const RESIDENCY_MARGIN: f32 = 64.0;
const CELL_SIZE: f32 = 24.0;
const SHOW_RACE_EVENT_OBJECTS: bool = false;

#[derive(Clone, Copy, Debug)]
struct Rect {
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
}

impl Rect {
    fn expanded(self, margin: f32) -> Self {
        Self {
            min_x: self.min_x - margin,
            min_y: self.min_y - margin,
            max_x: self.max_x + margin,
            max_y: self.max_y + margin,
        }
    }

    fn intersects(self, other: Self) -> bool {
        self.max_x >= other.min_x
            && other.max_x >= self.min_x
            && self.max_y >= other.min_y
            && other.max_y >= self.min_y
    }
}

#[derive(Default, Clone)]
struct Coverage {
    visual: Vec<bool>,
    collision: Vec<bool>,
    columns: usize,
    rows: usize,
}

#[derive(Default, Clone)]
struct AuditRow {
    record: usize,
    name: String,
    section: u32,
    residents: usize,
    supplements: usize,
    containers: usize,
    definitions: usize,
    meshes: usize,
    objects: usize,
    visible_objects: usize,
    unique_triangles: usize,
    visible_triangles: usize,
    drive_triangles: usize,
    live_drive_triangles: usize,
    collision_triangles: usize,
    unresolved_solids: usize,
    missing_textures: usize,
    covered_cells: usize,
    visual_only_cells: usize,
    collision_only_cells: usize,
}

struct SupplementalRecord {
    record: usize,
    bytes: Vec<u8>,
    sections: Vec<(usize, Vec<Rect>)>,
}

#[derive(Default)]
struct FamilyCensus {
    definitions: usize,
    instances: usize,
    nonzero_hierarchy: usize,
    active_preculler: usize,
    max_radius: f32,
    max_xy_span: f32,
    flags: BTreeMap<u16, usize>,
}

fn section_local_object_bounds(section: &world::SectionSummary) -> Vec<Rect> {
    section
        .instances
        .iter()
        .filter_map(|instance| {
            let definition = section.scenery_defs.get(instance.info_index as usize)?;
            if !world_semantics::is_local_world_object(&definition.name) {
                return None;
            }
            let (min, max) = world_semantics::bounds_xy(instance.bounds_min, instance.bounds_max)?;
            Some(Rect {
                min_x: min[0],
                min_y: min[1],
                max_x: max[0],
                max_y: max[1],
            })
        })
        .collect()
}

fn transform_position(point: [f32; 3], position: [f32; 3], rotation: [[f32; 3]; 3]) -> [f32; 3] {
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

fn triangle_upness(triangle: &[[f32; 3]; 3]) -> f32 {
    let ab = [
        triangle[1][0] - triangle[0][0],
        triangle[1][1] - triangle[0][1],
        triangle[1][2] - triangle[0][2],
    ];
    let ac = [
        triangle[2][0] - triangle[0][0],
        triangle[2][1] - triangle[0][1],
        triangle[2][2] - triangle[0][2],
    ];
    let normal = [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ];
    let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2])
        .sqrt()
        .max(0.000_001);
    (normal[2] / length).abs()
}

fn point_in_triangle(point: [f32; 2], triangle: &[[f32; 3]; 3]) -> bool {
    let sign = |p: [f32; 2], a: [f32; 3], b: [f32; 3]| {
        (p[0] - b[0]) * (a[1] - b[1]) - (a[0] - b[0]) * (p[1] - b[1])
    };
    let d0 = sign(point, triangle[0], triangle[1]);
    let d1 = sign(point, triangle[1], triangle[2]);
    let d2 = sign(point, triangle[2], triangle[0]);
    let has_negative = d0 < 0.0 || d1 < 0.0 || d2 < 0.0;
    let has_positive = d0 > 0.0 || d1 > 0.0 || d2 > 0.0;
    !(has_negative && has_positive)
}

fn orientation(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn segments_intersect(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) -> bool {
    let ab_c = orientation(a, b, c);
    let ab_d = orientation(a, b, d);
    let cd_a = orientation(c, d, a);
    let cd_b = orientation(c, d, b);
    ab_c * ab_d <= 0.0 && cd_a * cd_b <= 0.0
}

fn triangle_intersects_cell(triangle: &[[f32; 3]; 3], min: [f32; 2], max: [f32; 2]) -> bool {
    if triangle.iter().any(|point| {
        point[0] >= min[0] && point[0] <= max[0] && point[1] >= min[1] && point[1] <= max[1]
    }) {
        return true;
    }

    let corners = [
        [min[0], min[1]],
        [max[0], min[1]],
        [max[0], max[1]],
        [min[0], max[1]],
    ];
    if corners
        .iter()
        .any(|&corner| point_in_triangle(corner, triangle))
    {
        return true;
    }

    let triangle_edges = [
        (
            [triangle[0][0], triangle[0][1]],
            [triangle[1][0], triangle[1][1]],
        ),
        (
            [triangle[1][0], triangle[1][1]],
            [triangle[2][0], triangle[2][1]],
        ),
        (
            [triangle[2][0], triangle[2][1]],
            [triangle[0][0], triangle[0][1]],
        ),
    ];
    let cell_edges = [
        (corners[0], corners[1]),
        (corners[1], corners[2]),
        (corners[2], corners[3]),
        (corners[3], corners[0]),
    ];
    triangle_edges.iter().any(|&(a, b)| {
        cell_edges
            .iter()
            .any(|&(c, d)| segments_intersect(a, b, c, d))
    })
}

fn coverage_for_bounds(bounds: Rect) -> Coverage {
    let columns = (((bounds.max_x - bounds.min_x) / CELL_SIZE).ceil() as usize).max(1);
    let rows = (((bounds.max_y - bounds.min_y) / CELL_SIZE).ceil() as usize).max(1);
    Coverage {
        visual: vec![false; columns * rows],
        collision: vec![false; columns * rows],
        columns,
        rows,
    }
}

fn mark_coverage(
    cells: &mut [bool],
    columns: usize,
    rows: usize,
    bounds: Rect,
    triangle: &[[f32; 3]; 3],
) {
    let tri_min_x = triangle.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min);
    let tri_max_x = triangle
        .iter()
        .map(|p| p[0])
        .fold(f32::NEG_INFINITY, f32::max);
    let tri_min_y = triangle.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
    let tri_max_y = triangle
        .iter()
        .map(|p| p[1])
        .fold(f32::NEG_INFINITY, f32::max);
    if tri_max_x < bounds.min_x
        || tri_min_x > bounds.max_x
        || tri_max_y < bounds.min_y
        || tri_min_y > bounds.max_y
    {
        return;
    }

    let first_x = (((tri_min_x - bounds.min_x) / CELL_SIZE).floor() as isize)
        .clamp(0, columns as isize - 1) as usize;
    let last_x = (((tri_max_x - bounds.min_x) / CELL_SIZE).floor() as isize)
        .clamp(0, columns as isize - 1) as usize;
    let first_y = (((tri_min_y - bounds.min_y) / CELL_SIZE).floor() as isize)
        .clamp(0, rows as isize - 1) as usize;
    let last_y = (((tri_max_y - bounds.min_y) / CELL_SIZE).floor() as isize)
        .clamp(0, rows as isize - 1) as usize;

    for y in first_y..=last_y {
        for x in first_x..=last_x {
            let min = [
                bounds.min_x + x as f32 * CELL_SIZE,
                bounds.min_y + y as f32 * CELL_SIZE,
            ];
            let max = [
                (min[0] + CELL_SIZE).min(bounds.max_x),
                (min[1] + CELL_SIZE).min(bounds.max_y),
            ];
            if triangle_intersects_cell(triangle, min, max) {
                cells[y * columns + x] = true;
            }
        }
    }
}

fn print_rows(label: &str, mut rows: Vec<AuditRow>) {
    rows.sort_by_key(|row| (row.drive_triangles, row.visible_triangles));
    println!("\n{label}");
    println!("rec name sec res sup con defs mesh obj visobj uniqtri vistri owndrv livedrv coltri solidmiss texmiss cells v-only c-only");
    for row in rows.into_iter().take(24) {
        println!(
            "{:3} {:4} {:3} {:3} {:3} {:3} {:4} {:4} {:4} {:6} {:7} {:6} {:7} {:6} {:6} {:9} {:7} {:5} {:6} {:6}",
            row.record,
            row.name,
            row.section,
            row.residents,
            row.supplements,
            row.containers,
            row.definitions,
            row.meshes,
            row.objects,
            row.visible_objects,
            row.unique_triangles,
            row.visible_triangles,
            row.drive_triangles,
            row.live_drive_triangles,
            row.collision_triangles,
            row.unresolved_solids,
            row.missing_textures,
            row.covered_cells,
            row.visual_only_cells,
            row.collision_only_cells,
        );
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let l4ra_path = args
        .next()
        .ok_or("Usage: worldaudit <L4RA.BUN> <STREAML4RA.BUN> <Y0.BUN> [region ...]")?;
    let stream_path = args.next().ok_or("missing STREAML4RA.BUN")?;
    let y0_path = args.next().ok_or("missing Y0.BUN")?;
    let requested_names = args.collect::<BTreeSet<_>>();
    let started = Instant::now();

    println!("NFSU2 WORLD COMPLETENESS AUDIT");
    println!("==============================");
    println!("Coverage cell size: {CELL_SIZE:.0} world units");

    let l4ra = fs::read(l4ra_path)?;
    let stream = fs::read(stream_path)?;
    let y0 = fs::read(y0_path)?;
    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    let requested_records = requested_names
        .iter()
        .map(|name| {
            directory
                .find_name(name)
                .map(|record| record.index)
                .ok_or_else(|| format!("requested region {name} was not found"))
        })
        .collect::<Result<BTreeSet<_>, _>>()?;

    let auxiliary_bytes = directory
        .records
        .iter()
        .take(FIRST_PRIMARY)
        .filter(|record| {
            record.name != "Y0" && (record.name.starts_with('X') || record.name.starts_with('Y'))
        })
        .map(|record| record.stream_slice(&stream).map(<[u8]>::to_vec))
        .collect::<Result<Vec<_>, _>>()?;
    let auxiliary_inputs = auxiliary_bytes
        .iter()
        .map(Vec::as_slice)
        .collect::<Vec<_>>();

    let primary_bytes = (FIRST_PRIMARY..=LAST_PRIMARY)
        .map(|record_index| {
            directory
                .record(record_index)
                .ok_or_else(|| format!("primary record {record_index} missing"))?
                .stream_slice(&stream)
                .map(<[u8]>::to_vec)
        })
        .collect::<Result<Vec<_>, String>>()?;
    let mut bounds = Vec::with_capacity(primary_bytes.len());
    for bytes in &primary_bytes {
        let header = world_topology::parse_topology_header(bytes)?;
        bounds.push(Rect {
            min_x: header.bounds_min[0],
            min_y: header.bounds_min[1],
            max_x: header.bounds_max[0],
            max_y: header.bounds_max[1],
        });
    }

    let mut supplemental_records = Vec::<SupplementalRecord>::new();
    let mut topology_records = 0usize;
    let mut scenery_only_records = 0usize;
    let mut panorama_only_records = 0usize;
    let mut family_census = BTreeMap::<world_semantics::ObjectFamily, FamilyCensus>::new();
    for record in directory.payload_records() {
        let bytes = record.stream_slice(&stream)?.to_vec();
        let has_topology = world_topology::parse_topology_header(&bytes).is_ok();
        if has_topology {
            topology_records += 1;
        }
        let mut sections = Vec::new();
        let mut record_instances = 0usize;
        let Ok(scenery_count) = world::scenery_container_count(&bytes) else {
            continue;
        };
        for scenery_index in 0..scenery_count {
            let Ok(section) = world::inspect_section(&bytes, scenery_index) else {
                continue;
            };
            record_instances += section.instances.len();
            for definition in &section.scenery_defs {
                let family = world_semantics::object_family(&definition.name);
                let census = family_census.entry(family).or_default();
                census.definitions += 1;
                census.nonzero_hierarchy += usize::from(definition.hierarchy_key != 0);
                census.max_radius = census.max_radius.max(definition.radius.abs());
            }
            for instance in &section.instances {
                let Some(definition) = section.scenery_defs.get(instance.info_index as usize)
                else {
                    continue;
                };
                let family = world_semantics::object_family(&definition.name);
                let census = family_census.entry(family).or_default();
                census.instances += 1;
                census.active_preculler += usize::from(instance.preculler_index >= 0);
                *census.flags.entry(instance.flags).or_default() += 1;
                if let Some((min, max)) =
                    world_semantics::bounds_xy(instance.bounds_min, instance.bounds_max)
                {
                    census.max_xy_span = census
                        .max_xy_span
                        .max((max[0] - min[0]).max(max[1] - min[1]));
                }
            }
            if has_topology {
                continue;
            }
            let object_bounds = section_local_object_bounds(&section);
            if !object_bounds.is_empty() {
                sections.push((scenery_index, object_bounds));
            }
        }
        if !has_topology && record_instances != 0 {
            scenery_only_records += 1;
            if sections.is_empty() {
                panorama_only_records += 1;
            }
        }
        if !sections.is_empty() {
            supplemental_records.push(SupplementalRecord {
                record: record.index,
                bytes,
                sections,
            });
        }
    }

    println!(
        "Record roles: {topology_records} topology primaries · {scenery_only_records} scenery-only records · {panorama_only_records} panorama/non-local only"
    );
    println!("Original scenery naming/metadata census:");
    for (family, census) in &family_census {
        println!(
            "  {:<16} defs {:>5} · instances {:>6} · hierarchy {:>5} · preculler {:>6} · max radius {:>8.1} · max XY span {:>8.1} · flag forms {}",
            family.label(),
            census.definitions,
            census.instances,
            census.nonzero_hierarchy,
            census.active_preculler,
            census.max_radius,
            census.max_xy_span,
            census.flags.len(),
        );
    }

    let mut neighborhoods = BTreeMap::<Vec<usize>, Vec<usize>>::new();
    for target in FIRST_PRIMARY..=LAST_PRIMARY {
        if !requested_records.is_empty() && !requested_records.contains(&target) {
            continue;
        }
        let expanded = bounds[target - FIRST_PRIMARY].expanded(RESIDENCY_MARGIN);
        let residents = bounds
            .iter()
            .enumerate()
            .filter(|(_, candidate)| expanded.intersects(**candidate))
            .map(|(offset, _)| offset + FIRST_PRIMARY)
            .collect::<Vec<_>>();
        neighborhoods.entry(residents).or_default().push(target);
    }

    println!(
        "Primary regions: {} · supplemental records: {} · unique resident sets: {}",
        primary_bytes.len(),
        supplemental_records.len(),
        neighborhoods.len()
    );

    let mut rows = Vec::<AuditRow>::with_capacity(primary_bytes.len());
    let mut material_census = BTreeMap::<
        String,
        BTreeMap<
            (
                bool,
                world_semantics::WorldAlphaMode,
                u32,
                u32,
                String,
                String,
            ),
            usize,
        >,
    >::new();
    let mut unresolved_census = BTreeMap::<String, Vec<(u32, String)>>::new();
    let mut resident_unresolved_census = BTreeMap::<String, Vec<(i32, u32, String)>>::new();
    for (set_index, (resident_indices, targets)) in neighborhoods.iter().enumerate() {
        let mut region_inputs = Vec::<(&[u8], usize)>::new();
        for &record_index in resident_indices {
            let bytes = &primary_bytes[record_index - FIRST_PRIMARY];
            for scenery_index in 0..world::scenery_container_count(bytes)? {
                region_inputs.push((bytes, scenery_index));
            }
        }
        let primary_section_count = region_inputs.len();
        let wanted_supplement_bounds = targets
            .iter()
            .map(|target| bounds[*target - FIRST_PRIMARY].expanded(RESIDENCY_MARGIN))
            .collect::<Vec<_>>();
        let mut selected_supplements = BTreeSet::<usize>::new();
        for supplemental in &supplemental_records {
            for (scenery_index, object_bounds) in &supplemental.sections {
                if wanted_supplement_bounds.iter().any(|bounds| {
                    object_bounds
                        .iter()
                        .any(|object_bounds| bounds.intersects(*object_bounds))
                }) {
                    region_inputs.push((supplemental.bytes.as_slice(), *scenery_index));
                    selected_supplements.insert(supplemental.record);
                }
            }
        }
        let region = world_region::build_world_region_allowing_missing_textures(
            &region_inputs,
            &y0,
            &auxiliary_inputs,
        )?;

        let mut collision_triangles = Vec::<[[f32; 3]; 3]>::new();
        for &record_index in resident_indices {
            let collision = world_collision::parse_world_collision(
                &primary_bytes[record_index - FIRST_PRIMARY],
            )?;
            for polygon in &collision.polygons {
                collision_triangles.extend(
                    polygon
                        .triangles()
                        .filter(|triangle| triangle_upness(triangle) >= 0.5),
                );
            }
        }

        for &target in targets {
            let record = directory.record(target).ok_or("target record missing")?;
            let target_bounds = bounds[target - FIRST_PRIMARY];
            let wanted_target_bounds = target_bounds.expanded(RESIDENCY_MARGIN);
            let mut row = AuditRow {
                record: target,
                name: record.name.clone(),
                section: record.section_number,
                residents: resident_indices.len(),
                supplements: selected_supplements.len(),
                containers: world::scenery_container_count(&primary_bytes[target - FIRST_PRIMARY])?,
                ..AuditRow::default()
            };
            let mut coverage = coverage_for_bounds(target_bounds);

            for section in &region.sections {
                resident_unresolved_census
                    .entry(record.name.clone())
                    .or_default()
                    .extend(
                        section
                            .unresolved_definitions
                            .iter()
                            .map(|(hash, name)| (section.section_number, *hash, name.clone())),
                    );
            }

            for (section_index, section) in region.sections.iter().enumerate() {
                let target_section = section.section_number == record.section_number as i32;
                if target_section {
                    row.definitions += section.definition_count;
                    row.meshes += section.meshes.len();
                    row.objects += section.objects.len();
                    row.unique_triangles += section.total_triangles();
                    row.unresolved_solids += section.unresolved_definitions.len();
                    unresolved_census
                        .entry(record.name.clone())
                        .or_default()
                        .extend(section.unresolved_definitions.iter().cloned());
                    row.missing_textures += region
                        .missing_texture_bindings
                        .iter()
                        .filter(|(owner, _)| *owner == section.section_number)
                        .count();
                }

                for object in &section.objects {
                    if !world::scenery_visible_in_free_roam(object.flags)
                        || (!SHOW_RACE_EVENT_OBJECTS
                            && world_semantics::is_race_event_object(&object.scenery_name))
                    {
                        continue;
                    }
                    if section_index >= primary_section_count {
                        let Some((min, max)) =
                            world_semantics::bounds_xy(object.bounds_min, object.bounds_max)
                        else {
                            continue;
                        };
                        let object_bounds = Rect {
                            min_x: min[0],
                            min_y: min[1],
                            max_x: max[0],
                            max_y: max[1],
                        };
                        if !world_semantics::is_local_world_object(&object.scenery_name)
                            || !wanted_target_bounds.intersects(object_bounds)
                        {
                            continue;
                        }
                    }
                    if target_section {
                        row.visible_objects += 1;
                    }
                    let mesh = &section.meshes[object.mesh_index];
                    let label = format!("{} {}", object.scenery_name, mesh.name);
                    for material in &mesh.materials {
                        let end = material.index_offset.saturating_add(material.index_count);
                        let Some(indices) = mesh.indices.get(material.index_offset..end) else {
                            continue;
                        };
                        let texture_name = region
                            .texture_for_section(section_index, material.texture_hash)
                            .map(|texture| texture.name.as_str());
                        let drive_surface =
                            surface_height::is_drive_surface_material(&label, texture_name);
                        let alpha_mode = world_semantics::world_alpha_mode(
                            &object.scenery_name,
                            &mesh.name,
                            texture_name,
                            material.shader,
                            material.flags,
                        );
                        if target_section {
                            *material_census
                                .entry(record.name.clone())
                                .or_default()
                                .entry((
                                    drive_surface,
                                    alpha_mode,
                                    material.shader,
                                    material.flags,
                                    label.clone(),
                                    texture_name.unwrap_or("<missing>").to_string(),
                                ))
                                .or_default() += indices.len() / 3;
                        }
                        for indices in indices.chunks_exact(3) {
                            let mut triangle = [[0.0; 3]; 3];
                            for vertex_index in 0..3 {
                                let vertex = &mesh.vertices[indices[vertex_index] as usize];
                                triangle[vertex_index] = transform_position(
                                    vertex.position,
                                    object.position,
                                    object.rotation,
                                );
                            }
                            if target_section {
                                row.visible_triangles += 1;
                                if drive_surface {
                                    row.drive_triangles += 1;
                                }
                            }
                            if drive_surface {
                                row.live_drive_triangles += 1;
                            }
                            if drive_surface && triangle_upness(&triangle) >= 0.5 {
                                mark_coverage(
                                    &mut coverage.visual,
                                    coverage.columns,
                                    coverage.rows,
                                    target_bounds,
                                    &triangle,
                                );
                            }
                        }
                    }
                }
            }

            for triangle in &collision_triangles {
                mark_coverage(
                    &mut coverage.collision,
                    coverage.columns,
                    coverage.rows,
                    target_bounds,
                    triangle,
                );
            }
            row.collision_triangles =
                world_collision::parse_world_collision(&primary_bytes[target - FIRST_PRIMARY])?
                    .polygons
                    .iter()
                    .flat_map(|polygon| polygon.triangles())
                    .filter(|triangle| triangle_upness(triangle) >= 0.5)
                    .count();
            for (&visual, &collision) in coverage.visual.iter().zip(&coverage.collision) {
                if visual || collision {
                    row.covered_cells += 1;
                }
                if visual && !collision {
                    row.visual_only_cells += 1;
                }
                if collision && !visual {
                    row.collision_only_cells += 1;
                }
            }
            rows.push(row);
        }

        if (set_index + 1) % 20 == 0 || set_index + 1 == neighborhoods.len() {
            println!(
                "Audited {}/{} resident sets ({} regions)",
                set_index + 1,
                neighborhoods.len(),
                rows.len(),
            );
        }
    }

    print_rows("Lowest drive-surface counts", rows.clone());

    let mut mismatch_rows = rows.clone();
    mismatch_rows
        .sort_by_key(|row| std::cmp::Reverse(row.visual_only_cells + row.collision_only_cells));
    println!("\nLargest visual/collision coverage disagreements");
    println!("rec name drvtri coltri cells v-only c-only mismatch%");
    for row in mismatch_rows.into_iter().take(24) {
        let mismatch = row.visual_only_cells + row.collision_only_cells;
        let percentage = if row.covered_cells == 0 {
            0.0
        } else {
            mismatch as f32 * 100.0 / row.covered_cells as f32
        };
        println!(
            "{:3} {:4} {:6} {:6} {:5} {:6} {:6} {:8.1}",
            row.record,
            row.name,
            row.drive_triangles,
            row.collision_triangles,
            row.covered_cells,
            row.visual_only_cells,
            row.collision_only_cells,
            percentage,
        );
    }

    println!("\nNamed diagnostic regions");
    for wanted in ["N31", "R27", "J25", "O36", "P22", "O26"] {
        if let Some(row) = rows.iter().find(|row| row.name == wanted) {
            println!(
                "{} rec={} own-drive={} live-drive={} collision={} cells={} visual-only={} collision-only={} visible-triangles={} missing-solids={} missing-textures={}",
                row.name,
                row.record,
                row.drive_triangles,
                row.live_drive_triangles,
                row.collision_triangles,
                row.covered_cells,
                row.visual_only_cells,
                row.collision_only_cells,
                row.visible_triangles,
                row.unresolved_solids,
                row.missing_textures,
            );
        }
    }

    if !requested_names.is_empty() {
        let mut solid_owners = BTreeMap::<u32, BTreeSet<String>>::new();
        for record in directory.payload_records() {
            let Ok(bytes) = record.stream_slice(&stream) else {
                continue;
            };
            let Ok(solids) = world::inspect_solids(bytes) else {
                continue;
            };
            for solid in solids {
                solid_owners
                    .entry(solid.hash)
                    .or_default()
                    .insert(record.name.clone());
            }
        }

        println!("\nMaterial census (largest placed ranges first)");
        for name in &requested_names {
            println!("\n{name}");
            if let Some(definitions) = unresolved_census.get(name) {
                for (hash, definition) in definitions {
                    println!("UNRESOLVED SOLID {hash:08X} {definition}");
                }
            }
            if let Some(definitions) = resident_unresolved_census.get_mut(name) {
                definitions.sort();
                definitions.dedup();
                for (section, hash, definition) in definitions {
                    let owners = solid_owners
                        .get(hash)
                        .map(|names| names.iter().cloned().collect::<Vec<_>>().join(","))
                        .unwrap_or_else(|| "<not found in parsed solid banks>".to_string());
                    println!(
                        "RESIDENT UNRESOLVED section={section} solid={hash:08X} owners={owners} {definition}"
                    );
                }
            }
            let mut materials = material_census
                .get(name)
                .into_iter()
                .flat_map(|entries| entries.iter())
                .map(
                    |((drive, alpha, shader, flags, label, texture), triangles)| {
                        (
                            *triangles,
                            *drive,
                            *alpha,
                            *shader,
                            *flags,
                            label.as_str(),
                            texture.as_str(),
                        )
                    },
                )
                .collect::<Vec<_>>();
            materials.sort_by_key(|entry| std::cmp::Reverse(entry.0));
            println!("triangles drive alpha shader flags texture | object / mesh");
            for (triangles, drive, alpha, shader, flags, label, texture) in
                materials.into_iter().take(60)
            {
                println!(
                    "{:9} {:5} {:16?} {shader:08X} {flags:08X} {} | {}",
                    triangles,
                    if drive { "yes" } else { "no" },
                    alpha,
                    texture,
                    label,
                );
            }
        }
    }

    let zero_drive = rows.iter().filter(|row| row.drive_triangles == 0).count();
    let zero_collision = rows
        .iter()
        .filter(|row| row.collision_triangles == 0)
        .count();
    let visual_only = rows.iter().map(|row| row.visual_only_cells).sum::<usize>();
    let collision_only = rows
        .iter()
        .map(|row| row.collision_only_cells)
        .sum::<usize>();
    println!("\nSummary");
    println!("Regions audited          : {}", rows.len());
    println!("Zero drive-surface       : {zero_drive}");
    println!("Zero upward collision    : {zero_collision}");
    println!("Visual-only cells        : {visual_only}");
    println!("Collision-only cells     : {collision_only}");
    println!("Elapsed                   : {:.2?}", started.elapsed());
    println!("Note: coverage disagreements are diagnostic leads, not automatic proof of a defect.");
    Ok(())
}
