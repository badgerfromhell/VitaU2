#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../vita_stream.rs"]
mod vita_stream;

use std::env;
use std::fs;

#[derive(Default)]
struct Stats {
    chunks: usize,
    containers: usize,
    leaves: usize,
    invalid: usize,
    raw_bytes: usize,
}

fn read_u32_le(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset + 4)?;

    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn indent(depth: usize) -> String {
    "  ".repeat(depth)
}

fn fourcc_hint(id: u32) -> Option<String> {
    let bytes = id.to_le_bytes();

    if bytes.iter().all(|b| b.is_ascii_graphic() || *b == b' ') {
        Some(bytes.iter().map(|b| *b as char).collect())
    } else {
        None
    }
}

fn dump_range(data: &[u8], start: usize, end: usize, depth: usize, stats: &mut Stats) -> usize {
    let mut cursor = start;
    let mut local_count = 0usize;

    while cursor < end {
        let remaining = end - cursor;

        if remaining < 8 {
            println!(
                "{}RAW tail @ 0x{:08X}: {} bytes",
                indent(depth),
                cursor,
                remaining
            );

            stats.raw_bytes += remaining;
            break;
        }

        let Some(id) = read_u32_le(data, cursor) else {
            break;
        };

        let Some(size_u32) = read_u32_le(data, cursor + 4) else {
            break;
        };

        let size = size_u32 as usize;
        let payload_start = cursor + 8;

        let Some(payload_end) = payload_start.checked_add(size) else {
            println!(
                "{}INVALID @ 0x{:08X}: \
                 id=0x{:08X} size overflow",
                indent(depth),
                cursor,
                id
            );

            stats.invalid += 1;
            break;
        };

        if payload_end > end || payload_end > data.len() {
            println!(
                "{}INVALID @ 0x{:08X}: \
                 id=0x{:08X} size=0x{:X} \
                 would end at 0x{:08X}, \
                 parent ends at 0x{:08X}",
                indent(depth),
                cursor,
                id,
                size,
                payload_end,
                end
            );

            stats.invalid += 1;
            break;
        }

        let is_container = (id & 0x8000_0000) != 0;

        let type_name = if is_container { "CONTAINER" } else { "LEAF" };

        let ascii = fourcc_hint(id)
            .map(|s| format!(" '{}'", s))
            .unwrap_or_default();

        println!(
            "{}0x{:08X}  id=0x{:08X}{}  \
             size=0x{:08X} ({:>8})  {}",
            indent(depth),
            cursor,
            id,
            ascii,
            size,
            size,
            type_name
        );

        stats.chunks += 1;
        local_count += 1;

        if is_container {
            stats.containers += 1;

            if size != 0 {
                let children = dump_range(data, payload_start, payload_end, depth + 1, stats);

                if children == 0 {
                    println!("{}[container payload not parsed]", indent(depth + 1));
                }
            }
        } else {
            stats.leaves += 1;
        }

        cursor = payload_end;
    }

    local_count
}

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() != 2 && args.len() != 4 {
        eprintln!(
            "Usage:\n  \
             chunkdump <FILE>\n  \
             chunkdump <L4RA.BUN> <STREAML4RA.BUN> <record-name>"
        );

        std::process::exit(1);
    }

    let (label, data) = if args.len() == 2 {
        let path = &args[1];
        let bytes = fs::read(path).unwrap_or_else(|e| panic!("Could not read '{}': {}", path, e));

        (path.clone(), bytes)
    } else {
        let directory = track_streamer::parse_track_streamer(
            &fs::read(&args[1]).unwrap_or_else(|e| panic!("Could not read '{}': {}", args[1], e)),
        )
        .unwrap_or_else(|e| panic!("Could not parse '{}': {}", args[1], e));

        let record = directory
            .find_name(&args[3])
            .unwrap_or_else(|| panic!("Record '{}' is missing", args[3]));

        let bytes = vita_stream::read_stream_record(&args[2], record)
            .unwrap_or_else(|e| panic!("Could not read record '{}': {}", args[3], e));

        (
            format!(
                "{}:{} @ 0x{:08X}",
                args[2], record.name, record.stream_offset,
            ),
            bytes,
        )
    };

    println!("NFS BLACK BOX CHUNK DUMP");
    println!("========================");
    println!();

    println!("File: {}", label);
    println!("Size: {} bytes (0x{:X})", data.len(), data.len());

    println!();
    println!("CHUNK TREE");
    println!("==========");
    println!();

    let mut stats = Stats::default();

    dump_range(&data, 0, data.len(), 0, &mut stats);

    println!();
    println!("SUMMARY");
    println!("=======");
    println!();

    println!("Chunks:     {}", stats.chunks);

    println!("Containers: {}", stats.containers);

    println!("Leaves:     {}", stats.leaves);

    println!("Invalid:    {}", stats.invalid);

    println!("Raw bytes:  {}", stats.raw_bytes);
}
