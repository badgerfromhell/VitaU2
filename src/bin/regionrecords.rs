//! A region's stream records (the test tracks' Region G beside Bayview's
//! A): each directory record's index, name, section number and span, and
//! whether it carries a topology header, which is what makes a record one
//! of the region's primary sections (Bayview's 255 are records 26 to 280).
//!
//! `--all` lists the records without a topology header too.
//!
//! Usage: regionrecords <L4Rx.BUN> <STREAML4Rx.BUN> [--all]

#![allow(dead_code)]

#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../world_topology.rs"]
mod world_topology;

use std::io::{Read, Seek, SeekFrom};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(bundle), Some(stream)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: regionrecords <L4Rx.BUN> <STREAML4Rx.BUN> [--all]");
        std::process::exit(2);
    };
    let all = args.iter().any(|arg| arg == "--all");
    let bytes = std::fs::read(bundle).expect("the region's bundle");
    let directory = track_streamer::parse_track_streamer(&bytes).expect("its directory");
    let mut file = std::fs::File::open(stream).expect("the region's stream");
    let mut primary = Vec::new();
    for record in &directory.records {
        let mut span = vec![0u8; record.stream_span as usize];
        let topology = file
            .seek(SeekFrom::Start(u64::from(record.stream_offset)))
            .and_then(|_| file.read_exact(&mut span))
            .ok()
            .and_then(|_| world_topology::parse_topology_header(&span).ok());
        if let Some(header) = &topology {
            primary.push(record.index);
            println!(
                "{:>4} {:<6} section {:>5} span {:>9}  topology grid {}x{} min ({:.1}, {:.1}) max ({:.1}, {:.1})",
                record.index,
                record.name,
                record.section_number,
                record.stream_span,
                header.grid_width_cells,
                header.grid_height_cells,
                header.bounds_min[0],
                header.bounds_min[1],
                header.bounds_max[0],
                header.bounds_max[1],
            );
        } else if all {
            println!(
                "{:>4} {:<6} section {:>5} span {:>9}  no topology",
                record.index, record.name, record.section_number, record.stream_span
            );
        }
    }
    println!(
        "records {}  with topology {}  first {:?} last {:?}  contiguous {}",
        directory.records.len(),
        primary.len(),
        primary.first(),
        primary.last(),
        primary.windows(2).all(|pair| pair[1] == pair[0] + 1),
    );
}
