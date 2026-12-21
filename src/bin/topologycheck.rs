//! Every world section of a region parsed: its topology header, grid and
//! collision. Bayview's baseline is 255 of 255, 153,625 polygons and
//! 246,175 triangles.
//!
//! Usage: topologycheck <L4RA.BUN> <STREAML4RA.BUN>; any region's pair, its
//! sections taken from `track_region` by the bundle's name.

#[path = "../track_region.rs"]
#[allow(dead_code)]
mod track_region;

#[path = "../track_streamer.rs"]
mod track_streamer;

#[path = "../world_topology.rs"]
mod world_topology;

#[path = "../world_collision.rs"]
mod world_collision;

use std::env;
use std::fs;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.001
}

fn snapped_32(value: f32) -> bool {
    let cells = value / world_topology::GRID_CELL_SIZE;

    near(cells, cells.round())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);

    let l4ra_path = args
        .next()
        .ok_or("Usage: topologycheck <L4RA.BUN> <STREAML4RA.BUN>")?;

    let stream_path = args.next().ok_or("missing STREAML4RA.BUN")?;

    let region = track_region::for_bundle(&l4ra_path);

    let l4ra = fs::read(l4ra_path)?;

    let stream = fs::read(stream_path)?;

    let directory = track_streamer::parse_track_streamer(&l4ra)?;

    let mut parsed = 0usize;

    let mut self_match = 0usize;

    let mut snapped = 0usize;

    let mut positive_grid = 0usize;

    let mut inside_grid = 0usize;

    let mut zw_pattern = 0usize;

    let mut collision_parsed = 0usize;

    let mut collision_grid_match = 0usize;

    let mut collision_polygons = 0usize;

    let mut collision_triangles = 0usize;

    let mut failures = Vec::<String>::new();

    println!("NFSU2 PRIMARY TOPOLOGY CHECK");

    println!("============================");

    println!();

    // The region's world sections (Bayview's phase-1 census: records 26 to
    // 280, its 255).
    for index in region.primary.clone() {
        let record = directory
            .record(index)
            .ok_or_else(|| format!("record {index} missing"))?;

        let slice = record.stream_slice(&stream)?;

        let header = match world_topology::parse_topology_header(slice) {
            Ok(v) => v,

            Err(e) => {
                failures.push(format!("rec {:3} {:<8}: parse: {}", index, record.name, e,));

                continue;
            }
        };

        parsed += 1;

        let self_ok = header.section_number == record.section_number;

        if self_ok {
            self_match += 1;
        }

        let snap_ok = snapped_32(header.grid_origin[0]) && snapped_32(header.grid_origin[1]);

        if snap_ok {
            snapped += 1;
        }

        let grid_ok = header.grid_width_cells > 0 && header.grid_height_cells > 0;

        if grid_ok {
            positive_grid += 1;
        }

        let inside_ok = header.bounds_inside_grid(0.01);

        if inside_ok {
            inside_grid += 1;
        }

        let zw_ok = near(header.bounds_min[2], -127.0)
            && near(header.bounds_max[2], 127.0)
            && near(header.bounds_min[3], 0.0)
            && near(header.bounds_max[3], 0.0);

        if zw_ok {
            zw_pattern += 1;
        }

        match world_collision::parse_world_collision(slice) {
            Ok(collision) => {
                collision_parsed += 1;
                collision_polygons += collision.polygons.len();
                collision_triangles += collision
                    .polygons
                    .iter()
                    .map(|polygon| polygon.triangles().count())
                    .sum::<usize>();

                let expected_cells =
                    header.grid_width_cells as usize * header.grid_height_cells as usize;

                if collision.grid.len() == expected_cells {
                    collision_grid_match += 1;
                } else {
                    failures.push(format!(
                        "rec {:3} {:<8}: collision grid {} != {}x{}",
                        index,
                        record.name,
                        collision.grid.len(),
                        header.grid_width_cells,
                        header.grid_height_cells,
                    ));
                }
            }

            Err(error) => {
                failures.push(format!(
                    "rec {:3} {:<8}: collision: {}",
                    index, record.name, error,
                ));
            }
        }

        if !(self_ok && snap_ok && grid_ok && inside_ok) {
            failures.push(
                format!(
                    "rec {:3} {:<8} sec={} hdr={} grid={}x{} origin=({:.3},{:.3}) self={} snap={} grid={} inside={} zw={}",
                    index,
                    record.name,
                    record.section_number,
                    header.section_number,
                    header.grid_width_cells,
                    header.grid_height_cells,
                    header.grid_origin[0],
                    header.grid_origin[1],
                    self_ok,
                    snap_ok,
                    grid_ok,
                    inside_ok,
                    zw_ok,
                )
            );
        }

        if (80..=86).contains(&index) {
            let grid_max = header.grid_max();

            println!(
                "{:3} {:<4} sec={} grid=({:.0},{:.0}) {}x{} -> ({:.0},{:.0}) bounds=({:.3},{:.3})..({:.3},{:.3})",
                index,
                record.name,
                header.section_number,
                header.grid_origin[0],
                header.grid_origin[1],
                header.grid_width_cells,
                header.grid_height_cells,
                grid_max[0],
                grid_max[1],
                header.bounds_min[0],
                header.bounds_min[1],
                header.bounds_max[0],
                header.bounds_max[1],
            );
        }
    }

    println!();
    println!("=== ALL PRIMARY SECTIONS ===");

    println!("Expected primary : {} ({})", region.sections(), region.name);

    println!("Headers parsed   : {}", parsed);

    println!("Self section OK  : {}", self_match);

    println!("32-unit origins  : {}", snapped);

    println!("Positive grids   : {}", positive_grid);

    println!("Bounds in grids  : {}", inside_grid);

    println!("Z/W pattern OK   : {}", zw_pattern);

    println!("Collision parsed : {}", collision_parsed);

    println!("Collision grids  : {}", collision_grid_match);

    println!("Collision polygons: {}", collision_polygons);

    println!("Collision triangles: {}", collision_triangles);

    println!("Failures         : {}", failures.len());

    if !failures.is_empty() {
        println!();
        println!("=== FIRST FAILURES ===");

        for failure in failures.iter().take(20) {
            println!("{failure}");
        }
    }

    println!();

    let xy_grid_match = parsed == 255
        && self_match == 255
        && snapped == 255
        && positive_grid == 255
        && inside_grid == 255;

    println!("FULL XY GRID MODEL MATCH: {}", xy_grid_match);

    println!(
        "FULL COLLISION MODEL MATCH: {}",
        collision_parsed == 255 && collision_grid_match == 255
    );

    println!("Fixed Z/W pattern universal: {}", zw_pattern == 255);

    Ok(())
}
