//! Where does the invisible drivable geometry come from, and is it decoded
//! right?
//!
//! Reported from hardware once the developer view could finally draw it: a
//! great deal of unrendered collision that looks like roads and pavements,
//! with many pieces "just segments slanted up".
//!
//! A `0x34134` polygon is 32 bytes - eight of surface/flags/material/unknown,
//! then twelve `i16` at 1/8 of a world unit. Twelve values, four corners,
//! three axes: both an axis-major arrangement (all four X, then all four Y,
//! then all four Z) and a vertex-major one (x,y,z per corner) fit exactly, and
//! reading the wrong one produces quads whose corners are scrambled between
//! axes - which looks like a road with a corner pulled into the sky.
//!
//! The game ships its own answer. Chunk `0x34137` is a uniform 32-unit grid
//! over the section, each cell naming a run of `0x34136` references into the
//! polygon list. A polygon referenced by a cell must lie in that cell. That is
//! an independent check on the XY half of the decode, written by the original
//! tools, and this probe runs it against both arrangements.
//!
//! It also reports what the polygons are: how many are flat enough to stand
//! on, how they are tilted, and how the accepted ones sit against the rendered
//! road, so "is this the original road layer" has an answer with numbers.
//!
//! Usage:
//!   collisionlayout <L4RA.BUN> <STREAML4RA.BUN> [record ...]

#![allow(dead_code)]

#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../world_collision.rs"]
mod world_collision;
#[path = "../world_topology.rs"]
mod world_topology;

use std::collections::BTreeMap;
use std::env;
use std::fs;

use world_collision::VertexLayout;

/// Matches GRID_CELL_SIZE in world_topology.rs.
const GRID_CELL_SIZE: f32 = 32.0;

/// How far a polygon may miss the cell that references it and still count as
/// agreeing with the grid.
///
/// A cell references every polygon that reaches into it, so the test is
/// overlap rather than containment. Coordinates are quantized to 1/8 and a
/// quad touching a cell edge can round outward, so the tolerance has to clear
/// the quantum; one unit is still 1/32 of the cell being tested.
const CELL_TOLERANCE: f32 = 1.0;

struct Agreement {
    references: usize,
    inside: usize,
    worst: f32,
    /// References whose upper sixteen bits are exactly the sub-cells the
    /// polygon covers, under each of the two obvious bit orderings.
    mask_exact: [usize; 2],
    /// References whose bits at least cover them, which is what a broad phase
    /// needs to stay correct.
    mask_covers: [usize; 2],
    mask_bits: usize,
}

/// Which of a cell's sixteen sub-cells a polygon's XY footprint reaches.
///
/// Each 0x34136 reference carries sixteen bits above its polygon index, and
/// every one of them is set in about 13.6% of references - far too uniform for
/// a flag word, and about 2.2 bits per reference, which is what a small quad
/// covering a 4x4 split of a 32-unit cell would occupy.
fn subcell_mask(
    polygon: &world_collision::CollisionPolygon,
    min: [f32; 2],
    row_major: bool,
) -> u16 {
    let step = GRID_CELL_SIZE / 4.0;
    let mut mask = 0u16;
    let mut span = [(0i32, 0i32); 2];
    for axis in 0..2 {
        let low = polygon
            .vertices
            .iter()
            .fold(f32::INFINITY, |low, vertex| low.min(vertex[axis]));
        let high = polygon
            .vertices
            .iter()
            .fold(f32::NEG_INFINITY, |high, vertex| high.max(vertex[axis]));
        span[axis] = (
            (((low - min[axis]) / step).floor() as i32).clamp(0, 3),
            (((high - min[axis]) / step).ceil() as i32 - 1).clamp(0, 3),
        );
    }
    for column in span[0].0..=span[0].1 {
        for row in span[1].0..=span[1].1 {
            let bit = if row_major {
                row * 4 + column
            } else {
                column * 4 + row
            };
            mask |= 1 << bit;
        }
    }
    mask
}

fn grid_cell_rect(
    header: &world_topology::TopologyHeader,
    cell: usize,
    row_major: bool,
) -> ([f32; 2], [f32; 2]) {
    let (column, row) = if row_major {
        let width = header.grid_width_cells.max(1) as usize;
        (cell % width, cell / width)
    } else {
        let height = header.grid_height_cells.max(1) as usize;
        (cell / height, cell % height)
    };
    let min = [
        header.grid_origin[0] + column as f32 * GRID_CELL_SIZE,
        header.grid_origin[1] + row as f32 * GRID_CELL_SIZE,
    ];
    (min, [min[0] + GRID_CELL_SIZE, min[1] + GRID_CELL_SIZE])
}

/// Whether a quad read in this corner order is a simple polygon rather than a
/// bowtie.
///
/// The four corners are the same points whatever order they are stored in, so
/// planarity cannot tell a quad from a crossed one. Splitting a quad into
/// triangles the wrong way makes two crossing triangles, and a crossed quad
/// drawn or driven on looks exactly like a flat piece of road with a corner
/// pulled into the sky. If the corners are stored as a triangle strip, the
/// order that closes the loop is 0,1,3,2 rather than 0,1,2,3.
fn quad_is_simple(vertices: &[[f32; 3]; 4], order: [usize; 4]) -> bool {
    let p = |slot: usize| vertices[order[slot]];
    let first = normal([p(0), p(1), p(2)]);
    let second = normal([p(0), p(2), p(3)]);
    let dot = first[0] * second[0] + first[1] * second[1] + first[2] * second[2];
    let lengths = (first[0] * first[0] + first[1] * first[1] + first[2] * first[2]).sqrt()
        * (second[0] * second[0] + second[1] * second[1] + second[2] * second[2]).sqrt();
    // A degenerate half is not evidence either way, so it is not a failure.
    lengths <= 0.000_1 || dot > 0.0
}

/// Twice the area of a quad read in this corner order, which is the quantity a
/// bowtie loses: its two halves wind against each other.
fn quad_area(vertices: &[[f32; 3]; 4], order: [usize; 4]) -> f32 {
    let p = |slot: usize| vertices[order[slot]];
    [normal([p(0), p(1), p(2)]), normal([p(0), p(2), p(3)])]
        .iter()
        .map(|n| (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() / 2.0)
        .sum()
}

fn agreement(
    header: &world_topology::TopologyHeader,
    collision: &world_collision::WorldCollision,
    row_major: bool,
) -> Agreement {
    let mut result = Agreement {
        references: 0,
        inside: 0,
        worst: 0.0,
        mask_exact: [0; 2],
        mask_covers: [0; 2],
        mask_bits: 0,
    };
    for (index, cell) in collision.grid.iter().enumerate() {
        let (min, max) = grid_cell_rect(header, index, row_major);
        let start = cell.reference_start as usize;
        let end = start + cell.reference_count as usize;
        for reference in collision.references.get(start..end).unwrap_or(&[]) {
            let Some(polygon) = collision.polygons.get(reference.polygon_index as usize) else {
                continue;
            };
            result.references += 1;
            // The gap between the polygon's XY footprint and the cell, on the
            // axis that separates them furthest. Zero means they overlap.
            let mut escape: f32 = 0.0;
            for axis in 0..2 {
                let low = polygon
                    .vertices
                    .iter()
                    .fold(f32::INFINITY, |low, vertex| low.min(vertex[axis]));
                let high = polygon
                    .vertices
                    .iter()
                    .fold(f32::NEG_INFINITY, |high, vertex| high.max(vertex[axis]));
                escape = escape.max(min[axis] - high).max(low - max[axis]);
            }
            if escape <= CELL_TOLERANCE {
                result.inside += 1;
            }
            result.worst = result.worst.max(escape);
            result.mask_bits += reference.flags.count_ones() as usize;
            for (slot, order) in [true, false].into_iter().enumerate() {
                let mask = subcell_mask(polygon, min, order);
                if mask == reference.flags {
                    result.mask_exact[slot] += 1;
                }
                if mask & !reference.flags == 0 {
                    result.mask_covers[slot] += 1;
                }
            }
        }
    }
    result
}

fn normal(triangle: [[f32; 3]; 3]) -> [f32; 3] {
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
    [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ]
}

/// How far the fourth corner sits off the plane of the first three.
///
/// A quad the original tools emitted should be very nearly planar. Reading the
/// corners in the wrong order does not change the four points, but reading the
/// axes in the wrong order does, and the result is rarely flat.
fn planarity(polygon: &world_collision::CollisionPolygon) -> f32 {
    let v = polygon.vertices;
    let n = normal([v[0], v[1], v[2]]);
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if length <= 0.000_1 {
        return 0.0;
    }
    let d = [v[3][0] - v[0][0], v[3][1] - v[0][1], v[3][2] - v[0][2]];
    ((n[0] * d[0] + n[1] * d[1] + n[2] * d[2]) / length).abs()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let usage = "Usage: collisionlayout <L4RA.BUN> <STREAML4RA.BUN> [record ...]";
    let directory_path = args.next().ok_or(usage)?;
    let stream_path = args.next().ok_or(usage)?;
    let wanted: Vec<String> = args.map(|name| name.to_ascii_uppercase()).collect();

    let directory_bytes = fs::read(&directory_path)?;
    let stream_bytes = fs::read(&stream_path)?;
    let directory = track_streamer::parse_track_streamer(&directory_bytes)?;

    println!("NFSU2 COLLISION LAYOUT CHECK");
    println!("============================");
    println!();
    println!("The 0x34137 grid is the original tools' own index over the 0x34134");
    println!("polygons. A polygon a cell references must lie inside that cell.");
    println!();

    let mut totals = [(0usize, 0usize, 0.0f32); 2];
    let mut records = 0usize;
    let mut column_major_wins = 0usize;
    let mut mask_exact = [0usize; 2];
    let mut mask_covers = [0usize; 2];
    let mut mask_bits = 0usize;
    let mut simple_fan = 0usize;
    let mut simple_strip = 0usize;
    let mut area_fan = 0.0f64;
    let mut area_strip = 0.0f64;
    // Everything below is measured with the layout the runtime uses.
    let mut flat = 0usize;
    let mut steep = 0usize;
    let mut upright = 0usize;
    let mut planar = 0usize;
    let mut polygons_seen = 0usize;
    let mut tilt_buckets = [0usize; 10];
    let mut worst_planarity = 0.0f32;
    // What the four header fields hold, split by how the polygon is tilted.
    // A field that separates flat ground from upright walls is describing a
    // physical surface; one that is uniform is describing something else.
    let mut surface_census = BTreeMap::<u16, [usize; 3]>::new();
    let mut material_census = BTreeMap::<u16, [usize; 3]>::new();
    let mut flag_bits = [[0usize; 3]; 16];
    let mut unknown_census = BTreeMap::<u16, usize>::new();
    let mut reference_flag_bits = [0usize; 16];
    let mut references_seen = 0usize;

    for index in 0..directory.records.len() {
        let Some(record) = directory.record(index) else {
            continue;
        };
        if !wanted.is_empty() && !wanted.contains(&record.name.to_ascii_uppercase()) {
            continue;
        }
        let Ok(slice) = record.stream_slice(&stream_bytes) else {
            continue;
        };
        let Ok(header) = world_topology::parse_topology_header(slice) else {
            continue;
        };
        let mut row = Vec::<String>::new();
        let mut parsed_any = false;
        for (slot, layout) in [VertexLayout::AxisMajor, VertexLayout::VertexMajor]
            .into_iter()
            .enumerate()
        {
            let Ok(collision) = world_collision::parse_world_collision_with_layout(slice, layout)
            else {
                row.push("parse failed".to_string());
                continue;
            };
            parsed_any = true;
            let result = agreement(&header, &collision, true);
            if agreement(&header, &collision, false).inside > result.inside {
                column_major_wins += 1;
            }
            for slot in 0..2 {
                mask_exact[slot] += result.mask_exact[slot];
                mask_covers[slot] += result.mask_covers[slot];
            }
            mask_bits += result.mask_bits;
            totals[slot].0 += result.inside;
            totals[slot].1 += result.references;
            totals[slot].2 = totals[slot].2.max(result.worst);
            row.push(format!(
                "{:6.2}% (worst {:8.1} m)",
                100.0 * result.inside as f32 / result.references.max(1) as f32,
                result.worst,
            ));

            if layout != VertexLayout::AxisMajor {
                continue;
            }
            for reference in &collision.references {
                references_seen += 1;
                for bit in 0..16 {
                    if reference.flags & (1 << bit) != 0 {
                        reference_flag_bits[bit] += 1;
                    }
                }
            }
            for polygon in &collision.polygons {
                polygons_seen += 1;
                if quad_is_simple(&polygon.vertices, [0, 1, 2, 3]) {
                    simple_fan += 1;
                }
                if quad_is_simple(&polygon.vertices, [0, 1, 3, 2]) {
                    simple_strip += 1;
                }
                area_fan += quad_area(&polygon.vertices, [0, 1, 2, 3]) as f64;
                area_strip += quad_area(&polygon.vertices, [0, 1, 3, 2]) as f64;
                let deviation = planarity(polygon);
                worst_planarity = worst_planarity.max(deviation);
                if deviation <= 0.125 {
                    planar += 1;
                }
                let n = normal([
                    polygon.vertices[0],
                    polygon.vertices[1],
                    polygon.vertices[2],
                ]);
                let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                if length <= 0.000_1 {
                    continue;
                }
                let up = (n[2] / length).abs();
                if up >= 0.985 {
                    flat += 1;
                } else if up >= 0.28 {
                    steep += 1;
                } else {
                    upright += 1;
                }
                let bucket = ((up * 10.0) as usize).min(9);
                tilt_buckets[bucket] += 1;

                let class = if up >= 0.985 {
                    0
                } else if up >= 0.28 {
                    1
                } else {
                    2
                };
                surface_census.entry(polygon.surface).or_default()[class] += 1;
                material_census.entry(polygon.material).or_default()[class] += 1;
                *unknown_census.entry(polygon.unknown).or_default() += 1;
                for bit in 0..16 {
                    if polygon.flags & (1 << bit) != 0 {
                        flag_bits[bit][class] += 1;
                    }
                }
            }
        }
        if !parsed_any {
            continue;
        }
        records += 1;
        if !wanted.is_empty() || records <= 12 {
            println!(
                "  {:<8} axis-major {}   vertex-major {}",
                record.name, row[0], row[1]
            );
        }
    }

    println!();
    println!("Records with collision: {records}");
    for (slot, name) in [(0, "axis-major  (current)"), (1, "vertex-major")] {
        let (inside, references, worst) = totals[slot];
        println!(
            "  {name:<22} {:6.2}% of {} references land in their own cell, worst escape {:.1} m",
            100.0 * inside as f32 / references.max(1) as f32,
            references,
            worst,
        );
    }

    println!(
        "  grid read row-major throughout; a column-major reading does better in \
{column_major_wins} of {records} records"
    );

    println!();
    println!("Corner order, which decides quad or bowtie:");
    println!(
        "  0,1,2,3 (fan, current)  {simple_fan} simple ({:.1}%), total area {:.0} m2",
        100.0 * simple_fan as f32 / polygons_seen.max(1) as f32,
        area_fan,
    );
    println!(
        "  0,1,3,2 (strip)         {simple_strip} simple ({:.1}%), total area {:.0} m2",
        100.0 * simple_strip as f32 / polygons_seen.max(1) as f32,
        area_strip,
    );

    println!();
    println!("Shape of the polygons under the layout the runtime uses:");
    println!("  polygons              {polygons_seen}");
    println!(
        "  planar within 1/8 u   {planar} ({:.1}%)",
        100.0 * planar as f32 / polygons_seen.max(1) as f32
    );
    println!("  worst out-of-plane    {worst_planarity:.2} m");
    println!(
        "  flat   (up >= 0.985)  {flat} ({:.1}%)",
        100.0 * flat as f32 / polygons_seen.max(1) as f32
    );
    println!(
        "  sloped (0.28..0.985)  {steep} ({:.1}%)",
        100.0 * steep as f32 / polygons_seen.max(1) as f32
    );
    println!(
        "  upright (< 0.28)      {upright} ({:.1}%)",
        100.0 * upright as f32 / polygons_seen.max(1) as f32
    );
    let census = |name: &str, table: &BTreeMap<u16, [usize; 3]>| {
        println!();
        println!("{name} values, by how the polygon is tilted:");
        println!(
            "  {:>8}  {:>9}  {:>9}  {:>9}   {:>7}",
            "value", "flat", "sloped", "upright", "share"
        );
        let mut rows: Vec<(&u16, &[usize; 3])> = table.iter().collect();
        rows.sort_by_key(|(_, counts)| std::cmp::Reverse(counts.iter().sum::<usize>()));
        for (value, counts) in rows.iter().take(16) {
            let total: usize = counts.iter().sum();
            println!(
                "  {:>8}  {:>9}  {:>9}  {:>9}   {:>6.2}%",
                format!("0x{value:04X}"),
                counts[0],
                counts[1],
                counts[2],
                100.0 * total as f32 / polygons_seen.max(1) as f32,
            );
        }
        println!("  distinct values: {}", table.len());
    };
    census("surface", &surface_census);
    census("material", &material_census);

    println!();
    println!("flags bits, by how the polygon is tilted:");
    println!(
        "  {:>8}  {:>9}  {:>9}  {:>9}   {:>7}",
        "bit", "flat", "sloped", "upright", "share"
    );
    for (bit, counts) in flag_bits.iter().enumerate() {
        let total: usize = counts.iter().sum();
        if total == 0 {
            continue;
        }
        println!(
            "  {:>8}  {:>9}  {:>9}  {:>9}   {:>6.2}%",
            format!("0x{:04X}", 1u32 << bit),
            counts[0],
            counts[1],
            counts[2],
            100.0 * total as f32 / polygons_seen.max(1) as f32,
        );
    }

    let mask_references = totals[0].1.max(1);
    println!();
    println!("The sixteen bits above each reference index, as a 4x4 sub-cell mask:");
    println!(
        "  average bits set       {:.2} of 16",
        mask_bits as f32 / mask_references as f32
    );
    for (slot, name) in [(0, "row-major"), (1, "column-major")] {
        println!(
            "  {name:<14} exact {:6.2}%   covers the footprint {:6.2}%",
            100.0 * mask_exact[slot] as f32 / mask_references as f32,
            100.0 * mask_covers[slot] as f32 / mask_references as f32,
        );
    }

    println!();
    println!("reference flags over {references_seen} grid references:");
    for (bit, count) in reference_flag_bits.iter().enumerate() {
        if *count == 0 {
            continue;
        }
        println!(
            "  0x{:04X}  {:>9}  {:>6.2}%",
            1u32 << bit,
            count,
            100.0 * *count as f32 / references_seen.max(1) as f32,
        );
    }

    println!();
    print!(
        "the fourth header field takes {} values:",
        unknown_census.len()
    );
    let mut unknowns: Vec<(&u16, &usize)> = unknown_census.iter().collect();
    unknowns.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
    for (value, count) in unknowns.iter().take(8) {
        print!(
            " 0x{value:04X}x{:.1}%",
            100.0 * **count as f32 / polygons_seen.max(1) as f32
        );
    }
    println!();

    println!();
    println!("  |up| histogram, 0.0 (vertical) to 1.0 (flat):");
    for (bucket, count) in tilt_buckets.iter().enumerate() {
        println!(
            "    {:.1}-{:.1}  {:8}  {:5.1}%",
            bucket as f32 / 10.0,
            (bucket + 1) as f32 / 10.0,
            count,
            100.0 * *count as f32 / polygons_seen.max(1) as f32,
        );
    }

    Ok(())
}
