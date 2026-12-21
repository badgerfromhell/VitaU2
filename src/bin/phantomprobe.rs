//! Is there invisible drivable collision above the visible road?
//!
//! Reported from hardware: the car drives on a surface that registers contact
//! but has no rendered road under it, sitting above the visible road, and can
//! be reversed down "an invisible ramp" to end up below the road texture.
//!
//! Two independent drive-surface populations feed the wheel query:
//!
//!   * triangles derived from **visible** scenery meshes, which are rendered;
//!   * triangles derived from the original `0x34134` topology collision
//!     polygons, which are **never rendered**.
//!
//! The second population is invisible by construction, and in `main.rs` it is
//! given `drive_surface_priority = 4` against 3 for visible road, 2 for
//! pavement and 1 for anything else, so it also outranks the road it overlaps.
//!
//! This probe samples a grid of XY points across a section and compares the
//! highest visible drive surface against the highest invisible one at the same
//! point. If the invisible population sits above the visible road, that is the
//! phantom surface.
//!
//! Usage:
//!   phantomprobe <L4RA.BUN> <STREAML4RA.BUN> <Y0-stream.bin> [section-name ...]

#![allow(dead_code)]

#[path = "../drive_backing.rs"]
mod drive_backing;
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

use std::env;
use std::fs;

/// Matches `build_physics_triangles` in main.rs: an original collision polygon
/// becomes a drive surface at this up-normal threshold.
const DRIVE_UP_MIN: f32 = 0.28;
/// Sampling pitch in world units.
const SAMPLE_STEP: f32 = 2.0;

fn triangle_normal(p: &[[f32; 3]; 3]) -> [f32; 3] {
    let ab = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
    let ac = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
    [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ]
}

fn up_component(p: &[[f32; 3]; 3]) -> f32 {
    let n = triangle_normal(p);
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if length <= 0.0001 {
        0.0
    } else {
        n[2].abs() / length
    }
}

/// Must match ORIGINAL_COLLISION_BACKING_TOLERANCE in main.rs.
const BACKING_TOLERANCE: f32 = 1.0;

struct Surfaces {
    /// Rendered triangles the runtime also classifies as drivable.
    visible: Vec<[[f32; 3]; 3]>,
    /// Original collision the rendered-backing rule still admits as drivable.
    admitted: Vec<[[f32; 3]; 3]>,
    /// Every rendered triangle, drivable or not. An invisible collision
    /// surface with rendered geometry at the same height is a classification
    /// gap; one with nothing rendered near it is genuinely phantom.
    rendered: Vec<[[f32; 3]; 3]>,
    invisible: Vec<[[f32; 3]; 3]>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let usage = "Usage: phantomprobe <L4RA.BUN> <STREAML4RA.BUN> <Y0-stream.bin> [section ...]";
    let l4ra = args.next().ok_or(usage)?;
    let stream_path = args.next().ok_or(usage)?;
    let y0_path = args.next().ok_or(usage)?;
    let wanted: Vec<String> = args.collect();

    let directory_bytes = fs::read(&l4ra)?;
    let stream_bytes = fs::read(&stream_path)?;
    let y0_bytes = fs::read(&y0_path)?;
    let directory = track_streamer::parse_track_streamer(&directory_bytes)?;

    let targets: Vec<usize> = if wanted.is_empty() {
        (26..=280).collect()
    } else {
        wanted
            .iter()
            .filter_map(|name| {
                directory
                    .records
                    .iter()
                    .position(|record| record.name.eq_ignore_ascii_case(name))
            })
            .collect()
    };

    println!("NFSU2 PHANTOM DRIVE-SURFACE PROBE");
    println!("=================================");
    println!("Sections: {}", targets.len());
    println!(
        "Compares the highest VISIBLE drive surface against the highest\n\
         INVISIBLE original-collision drive surface at the same XY.\n"
    );
    println!(
        "{:>6} {:>8} {:>8} {:>9} {:>8} {:>9} {:>9} {:>8}",
        "sect", "samples", "both", "before", "after", "share", "med_gap", "max_gap"
    );

    let mut all_gaps = Vec::<f32>::new();
    let mut total_both = 0usize;
    let mut total_above = 0usize;
    let mut total_residual = 0usize;

    for target in targets {
        let Some(record) = directory.record(target) else {
            continue;
        };
        let Ok(payload) = record.stream_slice(&stream_bytes) else {
            continue;
        };
        let Ok(surfaces) = collect_surfaces(payload, &y0_bytes) else {
            continue;
        };
        if surfaces.visible.is_empty() || surfaces.invisible.is_empty() {
            continue;
        }

        let (samples, both, above, residual, mut gaps) = compare(&surfaces);
        total_both += both;
        total_above += above;
        total_residual += residual;
        if gaps.is_empty() {
            continue;
        }
        gaps.sort_by(f32::total_cmp);
        all_gaps.extend(gaps.iter().copied());
        let median = gaps[gaps.len() / 2];
        let p95 = gaps[(gaps.len() * 95 / 100).min(gaps.len() - 1)];
        let max = *gaps.last().unwrap();
        let _ = p95;
        println!(
            "{:>6} {:>8} {:>8} {:>9} {:>8} {:>8.0}% {:>9.2} {:>8.2}",
            record.name,
            samples,
            both,
            above,
            residual,
            if both > 0 {
                100.0 * above as f32 / both as f32
            } else {
                0.0
            },
            median,
            max
        );
    }

    println!();
    if total_both > 0 {
        println!(
            "BEFORE the rendered-backing rule: {}/{} sampled points ({:.0}%)",
            total_above,
            total_both,
            100.0 * total_above as f32 / total_both as f32
        );
        println!(
            "AFTER  the rendered-backing rule: {}/{} sampled points ({:.1}%)",
            total_residual,
            total_both,
            100.0 * total_residual as f32 / total_both as f32
        );
    }
    if !all_gaps.is_empty() {
        all_gaps.sort_by(f32::total_cmp);
        println!(
            "Gap when it is above: median {:.2} m, p95 {:.2} m, max {:.2} m",
            all_gaps[all_gaps.len() / 2],
            all_gaps[all_gaps.len() * 95 / 100],
            all_gaps.last().unwrap()
        );
        // A wheel sitting on a surface this far above the road is the reported
        // "invisible road in the air"; small values are ordinary kerb noise.
        let over_quarter = all_gaps.iter().filter(|gap| **gap >= 0.25).count();
        let over_half = all_gaps.iter().filter(|gap| **gap >= 0.50).count();
        println!(
            "Gaps >= 0.25 m: {} ({:.0}%)   >= 0.50 m: {} ({:.0}%)",
            over_quarter,
            100.0 * over_quarter as f32 / all_gaps.len() as f32,
            over_half,
            100.0 * over_half as f32 / all_gaps.len() as f32,
        );
    }

    Ok(())
}

fn collect_surfaces(payload: &[u8], y0_bytes: &[u8]) -> Result<Surfaces, String> {
    let mut visible = Vec::new();
    let mut rendered = Vec::new();
    let mut invisible = Vec::new();
    let mut admitted = Vec::new();

    // Visible drive surfaces, the same classification the runtime applies.
    if let Ok(region) =
        world_region::build_world_region_allowing_missing_textures(&[(payload, 0)], y0_bytes, &[])
    {
        for (section_index, section) in region.sections.iter().enumerate() {
            for object in &section.objects {
                let Some(mesh) = section.meshes.get(object.mesh_index) else {
                    continue;
                };
                for range in &mesh.materials {
                    let texture_name = region
                        .texture_for_section(section_index, range.texture_hash)
                        .map(|texture| texture.name.as_str());
                    let object_mesh_name = format!("{} {}", object.scenery_name, mesh.name);
                    let drivable =
                        surface_height::drive_surface_priority(&object_mesh_name, texture_name) > 0;
                    let end = range.index_offset + range.index_count;
                    if end > mesh.indices.len() {
                        continue;
                    }
                    for chunk in mesh.indices[range.index_offset..end].chunks_exact(3) {
                        let points = [
                            transform(mesh, object, chunk[0] as usize),
                            transform(mesh, object, chunk[1] as usize),
                            transform(mesh, object, chunk[2] as usize),
                        ];
                        if up_component(&points) < DRIVE_UP_MIN {
                            continue;
                        }
                        rendered.push(points);
                        if drivable {
                            visible.push(points);
                        }
                    }
                }
            }
        }
    }

    // Invisible drive surfaces from the original topology collision, split
    // by whether the runtime's rendered-backing rule now admits them.
    let backing = drive_backing::RenderedDriveBacking::build(visible.iter().copied());
    if let Ok(collision) = world_collision::parse_world_collision(payload) {
        for polygon in collision
            .polygons
            .iter()
            .filter(|polygon| polygon.visible_in_free_roam())
        {
            for points in polygon.triangles() {
                if up_component(&points) < DRIVE_UP_MIN {
                    continue;
                }
                invisible.push(points);
                let centroid = [
                    (points[0][0] + points[1][0] + points[2][0]) / 3.0,
                    (points[0][1] + points[1][1] + points[2][1]) / 3.0,
                    (points[0][2] + points[1][2] + points[2][2]) / 3.0,
                ];
                if backing.allows_drive_surface(centroid, BACKING_TOLERANCE) {
                    admitted.push(points);
                }
            }
        }
    }

    Ok(Surfaces {
        visible,
        admitted,
        rendered,
        invisible,
    })
}

/// Places one of a mesh's vertices, via the shared scene transform.
fn transform(
    mesh: &world_scene::SceneMesh,
    object: &world_scene::SceneObject,
    index: usize,
) -> [f32; 3] {
    world_scene::transform_scene_position(
        mesh.vertices[index].position,
        object.position,
        object.rotation,
    )
}

fn compare(surfaces: &Surfaces) -> (usize, usize, usize, usize, Vec<f32>) {
    let bounds = surfaces
        .visible
        .iter()
        .chain(surfaces.invisible.iter())
        .flat_map(|points| points.iter())
        .fold(
            ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]),
            |(min, max), p| {
                (
                    [min[0].min(p[0]), min[1].min(p[1])],
                    [max[0].max(p[0]), max[1].max(p[1])],
                )
            },
        );

    let mut samples = 0usize;
    let mut both = 0usize;
    let mut above = 0usize;
    let mut residual = 0usize;
    let mut gaps = Vec::new();

    let mut y = bounds.0[1];
    while y <= bounds.1[1] {
        let mut x = bounds.0[0];
        while x <= bounds.1[0] {
            samples += 1;
            let point = [x, y];
            let visible_top = highest(&surfaces.visible, point);
            let invisible_top = highest(&surfaces.invisible, point);
            if let (Some(v), Some(i)) = (visible_top, invisible_top) {
                both += 1;
                if highest(&surfaces.admitted, point).is_some_and(|a| a > v + 0.02)
                    && !any_rendered_near(&surfaces.rendered, point, i, 0.50)
                {
                    residual += 1;
                }
                if i > v + 0.02 {
                    // Only count it as phantom if nothing is rendered near
                    // that height at all. Rendered-but-not-classified is a
                    // different defect with a different fix.
                    if !any_rendered_near(&surfaces.rendered, point, i, 0.50) {
                        above += 1;
                        gaps.push(i - v);
                    }
                }
            }
            x += SAMPLE_STEP;
        }
        y += SAMPLE_STEP;
    }

    (samples, both, above, residual, gaps)
}

fn any_rendered_near(
    triangles: &[[[f32; 3]; 3]],
    point: [f32; 2],
    height: f32,
    tolerance: f32,
) -> bool {
    triangles.iter().any(|points| {
        surface_height::triangle_height_at_xy(points, point)
            .is_some_and(|value| (value - height).abs() <= tolerance)
    })
}

fn highest(triangles: &[[[f32; 3]; 3]], point: [f32; 2]) -> Option<f32> {
    triangles
        .iter()
        .filter_map(|points| surface_height::triangle_height_at_xy(points, point))
        .fold(None, |best: Option<f32>, height| {
            Some(best.map_or(height, |value| value.max(height)))
        })
}
