#[path = "../track_streamer.rs"]
mod track_streamer;

#[path = "../world_topology.rs"]
mod world_topology;

use std::env;
use std::fs;

#[derive(Clone, Copy, Debug)]
struct Rect {
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
}

fn grid_rect(h: &world_topology::TopologyHeader) -> Rect {
    let max = h.grid_max();

    Rect {
        min_x: h.grid_origin[0],
        min_y: h.grid_origin[1],
        max_x: max[0],
        max_y: max[1],
    }
}

fn tight_rect(h: &world_topology::TopologyHeader) -> Rect {
    Rect {
        min_x: h.bounds_min[0],
        min_y: h.bounds_min[1],
        max_x: h.bounds_max[0],
        max_y: h.bounds_max[1],
    }
}

fn intersects(a: Rect, b: Rect) -> bool {
    a.max_x >= b.min_x && b.max_x >= a.min_x && a.max_y >= b.min_y && b.max_y >= a.min_y
}

fn overlap_size(a: Rect, b: Rect) -> [f32; 2] {
    [
        (a.max_x.min(b.max_x) - a.min_x.max(b.min_x)).max(0.0),
        (a.max_y.min(b.max_y) - a.min_y.max(b.min_y)).max(0.0),
    ]
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);

    let l4ra_path = args
        .next()
        .ok_or("Usage: spatialcheck <L4RA.BUN> <STREAML4RA.BUN> <record-index>")?;

    let stream_path = args.next().ok_or("missing STREAML4RA.BUN")?;

    let target_index: usize = args.next().ok_or("missing record index")?.parse()?;

    let l4ra = fs::read(l4ra_path)?;

    let stream = fs::read(stream_path)?;

    let directory = track_streamer::parse_track_streamer(&l4ra)?;

    let target_record = directory
        .record(target_index)
        .ok_or_else(|| format!("record {} missing", target_index))?;

    let target_slice = target_record.stream_slice(&stream)?;

    let target_header = world_topology::parse_topology_header(target_slice)?;

    let target_grid = grid_rect(&target_header);

    let target_tight = tight_rect(&target_header);

    println!("NFSU2 SPATIAL NEIGHBOR CHECK");

    println!("============================");

    println!();

    println!(
        "Target: rec={} name={} section={}",
        target_record.index, target_record.name, target_record.section_number,
    );

    println!(
        "Grid : ({:.3},{:.3}) .. ({:.3},{:.3})",
        target_grid.min_x, target_grid.min_y, target_grid.max_x, target_grid.max_y,
    );

    println!(
        "Tight: ({:.3},{:.3}) .. ({:.3},{:.3})",
        target_tight.min_x, target_tight.min_y, target_tight.max_x, target_tight.max_y,
    );

    println!();

    println!("rec name sec  grid-grid  target-grid/tight  tight-tight  tight overlap");

    println!("--- ---- ---  ---------  -----------------  -----------  ----------------");

    let mut grid_hits = 0usize;

    let mut target_grid_tight_hits = 0usize;

    let mut tight_hits = 0usize;

    for index in 26usize..=280 {
        if index == target_index {
            continue;
        }

        let record = directory
            .record(index)
            .ok_or_else(|| format!("record {} missing", index))?;

        let slice = record.stream_slice(&stream)?;

        let header = world_topology::parse_topology_header(slice)?;

        let candidate_grid = grid_rect(&header);

        let candidate_tight = tight_rect(&header);

        let gg = intersects(target_grid, candidate_grid);

        let gt = intersects(target_grid, candidate_tight);

        let tt = intersects(target_tight, candidate_tight);

        if gg {
            grid_hits += 1;
        }

        if gt {
            target_grid_tight_hits += 1;
        }

        if tt {
            tight_hits += 1;
        }

        // Print the coarse neighborhood.
        // The columns then tell us how strong the
        // spatial relationship actually is.
        if gg {
            let overlap = overlap_size(target_tight, candidate_tight);

            println!(
                "{:3} {:<4} {:3}  {:9}  {:17}  {:11}  {:7.3} x {:7.3}",
                record.index,
                record.name,
                record.section_number,
                if gg { "yes" } else { "no" },
                if gt { "yes" } else { "no" },
                if tt { "yes" } else { "no" },
                overlap[0],
                overlap[1],
            );
        }
    }

    println!();

    println!("Grid/grid candidates       : {}", grid_hits);

    println!("Target-grid/tight candidates: {}", target_grid_tight_hits);

    println!("Tight/tight overlaps       : {}", tight_hits);

    Ok(())
}
