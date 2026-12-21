#[path = "../track_streamer.rs"]
mod track_streamer;

use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);

    let path = args
        .next()
        .ok_or("Usage: streamercheck <L4RA.BUN> [record-name ...]")?;

    let requested_names = args.collect::<Vec<_>>();

    let data = fs::read(&path)?;

    let streamer = track_streamer::parse_track_streamer(&data)?;

    if !requested_names.is_empty() {
        for name in requested_names {
            if name.eq_ignore_ascii_case("ALL") {
                for record in &streamer.records {
                    println!(
                        "{} rec={} section={} stream=0x{:08X} span=0x{:08X}",
                        record.name,
                        record.index,
                        record.section_number,
                        record.stream_offset,
                        record.stream_span,
                    );
                }

                continue;
            }

            if name.eq_ignore_ascii_case("AUX") {
                for record in streamer.records.iter().take(26) {
                    println!(
                        "{} rec={} section={} stream=0x{:08X} span=0x{:08X}",
                        record.name,
                        record.index,
                        record.section_number,
                        record.stream_offset,
                        record.stream_span,
                    );
                }

                continue;
            }

            let record = streamer
                .find_name(&name)
                .ok_or_else(|| format!("record {name} missing"))?;

            println!(
                "{} rec={} section={} stream=0x{:08X} span=0x{:08X}",
                record.name,
                record.index,
                record.section_number,
                record.stream_offset,
                record.stream_span,
            );
        }

        return Ok(());
    }

    println!("NFSU2 TRACKSTREAMER CHECK");

    println!("=========================");

    println!();

    println!("34110 payload : 0x{:08X}", streamer.payload_offset);

    println!(
        "34110 bytes   : 0x{:08X} ({})",
        streamer.payload_size, streamer.payload_size
    );

    println!("record size   : 0x{:X}", track_streamer::RECORD_SIZE);

    println!("record count  : {}", streamer.records.len());

    println!();

    println!(
        "idx  rec@       name      section  stream@     span        raw+0C     raw+10     raw+1C     raw+20"
    );

    println!(
        "---  ----------  --------  -------  ----------  ----------  ----------  ----------  ----------  ----------"
    );

    for index in 80usize..=84 {
        let Some(r) = streamer.record(index) else {
            break;
        };

        println!(
            "{:3}  0x{:08X}  {:<8}  {:7}  0x{:08X}  0x{:08X}  0x{:08X}  0x{:08X}  0x{:08X}  0x{:08X}",
            r.index,
            r.record_offset,
            r.name,
            r.section_number,
            r.stream_offset,
            r.stream_span,
            r.raw_0c,
            r.raw_10,
            r.raw_1c,
            r.raw_20,
        );
    }

    println!();

    let e26 = streamer.find_name("E26").ok_or("E26 missing")?;

    let regression = e26.index == 82
        && e26.section_number == 526
        && e26.stream_offset == 0x03EA_1000
        && e26.stream_span == 0x0001_2010;

    println!("E26 regression: {}", regression);

    Ok(())
}
