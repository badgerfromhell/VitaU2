use std::collections::BTreeMap;
use std::env;
use std::fs;

#[derive(Default)]
struct Info {
    count: usize,
    total_payload: u64,
    max_payload: u32,
}

fn u32le(data: &[u8], off: usize) -> Option<u32> {
    let b = data.get(off..off + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn walk(
    data: &[u8],
    start: usize,
    end: usize,
    depth: usize,
    stats: &mut BTreeMap<u32, Info>,
    invalid: &mut usize,
) {
    let mut pos = start;

    while pos + 8 <= end {
        let Some(id) = u32le(data, pos) else {
            break;
        };

        let Some(size) = u32le(data, pos + 4) else {
            break;
        };

        let payload_start = pos + 8;
        let Some(payload_end) = payload_start.checked_add(size as usize) else {
            *invalid += 1;
            break;
        };

        if payload_end > end || payload_end > data.len() {
            *invalid += 1;

            println!(
                "INVALID depth={} offset=0x{:08X} id=0x{:08X} size=0x{:X}",
                depth, pos, id, size
            );

            break;
        }

        let e = stats.entry(id).or_default();
        e.count += 1;
        e.total_payload += size as u64;
        e.max_payload = e.max_payload.max(size);

        if depth == 0 {
            println!(
                "TOP  0x{:08X}  id=0x{:08X}  size=0x{:08X} ({}) {}",
                pos,
                id,
                size,
                size,
                if id & 0x8000_0000 != 0 {
                    "CONTAINER"
                } else {
                    "LEAF"
                }
            );
        }

        if id & 0x8000_0000 != 0 && size != 0 {
            walk(data, payload_start, payload_end, depth + 1, stats, invalid);
        }

        pos = payload_end;
    }

    if pos != end {
        println!(
            "TAIL depth={} start=0x{:08X} end=0x{:08X} bytes={}",
            depth,
            pos,
            end,
            end - pos
        );

        *invalid += 1;
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() != 2 {
        eprintln!("Usage: cargo run --release --bin chunkcensus -- <FILE>");
        std::process::exit(1);
    }

    let path = &args[1];
    let data = fs::read(path).unwrap_or_else(|e| panic!("Could not read '{}': {}", path, e));

    println!("NFS BLACK BOX CHUNK CENSUS");
    println!("==========================");
    println!("File: {}", path);
    println!("Size: {} bytes (0x{:X})", data.len(), data.len());
    println!();

    println!("TOP LEVEL");
    println!("=========");

    let mut stats = BTreeMap::<u32, Info>::new();
    let mut invalid = 0usize;

    walk(&data, 0, data.len(), 0, &mut stats, &mut invalid);

    println!();
    println!("CHUNK ID CENSUS");
    println!("===============");

    for (id, info) in &stats {
        println!(
            "0x{:08X}  count={:6}  total_payload={:10}  max_payload={:10}",
            id, info.count, info.total_payload, info.max_payload
        );
    }

    println!();
    println!("SUMMARY");
    println!("=======");
    println!("Unique IDs: {}", stats.len());
    println!(
        "Total chunks: {}",
        stats.values().map(|x| x.count).sum::<usize>()
    );
    println!("Invalid/tails: {}", invalid);
}
