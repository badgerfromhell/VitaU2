//! Precooks stream records on the PC into the per-record files the Vita
//! loads, and reports what they cost.
//!
//! This is an explicit step, never a side effect of a run: cooking on the
//! PC is something one does on purpose. The output files are named by the
//! same source fingerprint the Vita computes, so a file copied to the
//! folder `record_cook::COOKED_RECORD_DIRECTORY` names
//! (`<data folder>/cooked/vN/`) is found by the device as if it had
//! cooked it itself. The cook itself is `cook_driver`'s, which a setup
//! program calls too; this is its command line.
//!
//! Usage:
//!   cookall <L4RA.BUN> <STREAML4RA.BUN> <game-root> <out-dir>
//!           [--records 26-280] [--only P34,G37] [--jobs N]
//!           [--verify] [--report] [--dry-run]
//!
//! `--verify` decodes every written file and compares it with the cook it
//! came from. `--report` prints per-record sizes by section and texture
//! tier, and the map totals; that report is what decides how much card the
//! whole map needs. `--dry-run` cooks and reports without writing.
//!
//! The region's stream excerpt (`STREAML4RA.vsx`) is written beside its
//! records: a card without the original streams reads nothing else.
//!
//! Region G's `L4RG.BUN` and `STREAML4RG.BUN` (the test tracks, item 80)
//! cook the same way: the records default to the region's own sections
//! (`track_region`), its own routes decide the terrain, and its fingerprint
//! keeps its files apart from Bayview's in the same directory.
//!
//! It always ends with the breakable props: how many the map cooked, and
//! whether any instance was cooked into two records or none of its faces
//! were found. The install has 514; each should be cooked once.
//! Then each panorama and far row section the cook kept (item 90), its
//! batches, triangles and records: what a drivable section's visible list
//! can show. A panorama and a far row's objects are cooked on their own,
//! from their own record (`A99`, `M42`), never into a primary one
//! (`record_cook::cook_held`, N5): every held record a visible list names
//! is cooked with the primary records, and its line gives what holding it
//! costs the Vita, its vertices and its textures.

#![allow(dead_code)]

#[path = "../car_light.rs"]
mod car_light;
#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../collision_source.rs"]
mod collision_source;
#[path = "../cook_driver.rs"]
mod cook_driver;
#[path = "../crc32.rs"]
mod crc32;
#[path = "../drivable_sections.rs"]
#[allow(dead_code)]
mod drivable_sections;
#[path = "../drive_backing.rs"]
mod drive_backing;
#[path = "../dyno_rollers.rs"]
#[allow(dead_code)]
mod dyno_rollers;
#[path = "../original_barriers.rs"]
mod original_barriers;
#[path = "../race_barriers.rs"]
mod race_barriers;
#[path = "../record_cook.rs"]
mod record_cook;
#[path = "../region_cook.rs"]
mod region_cook;
#[path = "../region_geometry.rs"]
mod region_geometry;
#[path = "../route_network.rs"]
mod route_network;
#[path = "../scenery_groups.rs"]
mod scenery_groups;
#[path = "../scenery_woosh.rs"]
#[allow(dead_code)]
mod scenery_woosh;
#[path = "../sky.rs"]
mod sky;
#[path = "../smokeables.rs"]
mod smokeables;
#[path = "../surface_height.rs"]
mod surface_height;
#[path = "../texture_anim.rs"]
#[allow(dead_code)]
mod texture_anim;
#[path = "../track_region.rs"]
mod track_region;
#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../vecmath.rs"]
mod vecmath;
#[path = "../vita_residency.rs"]
mod vita_residency;
#[path = "../vita_stream.rs"]
mod vita_stream;
#[path = "../vita_supplements.rs"]
mod vita_supplements;
#[path = "../world.rs"]
mod world;
#[path = "../world_anim.rs"]
mod world_anim;
#[path = "../world_collision.rs"]
mod world_collision;
#[path = "../world_effects.rs"]
mod world_effects;
#[path = "../world_flares.rs"]
mod world_flares;
#[path = "../world_lights.rs"]
mod world_lights;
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

use cook_driver::RecordReport;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

const USAGE: &str = "Usage: cookall <L4RA.BUN> <STREAML4RA.BUN> <game-root> <out-dir> \
[--records A-B] [--only NAME,...] [--jobs N] [--verify] [--report] [--dry-run] [--movies <MOVIES dir> <out dir>]";

struct Options {
    l4ra: String,
    stream: String,
    game_root: String,
    out_dir: String,
    records: Option<(usize, usize)>,
    only: Vec<String>,
    jobs: usize,
    verify: bool,
    report: bool,
    dry_run: bool,
    /// The movies' cook after the records' (item 170): `moviecook` run on
    /// the source directory into its own output, so one command prepares a
    /// dry install.
    movies: Option<(String, String)>,
}

fn parse_options() -> Result<Options, String> {
    let mut args = env::args().skip(1);
    let mut positional = Vec::new();
    let mut options = Options {
        l4ra: String::new(),
        stream: String::new(),
        game_root: String::new(),
        out_dir: String::new(),
        records: None,
        only: Vec::new(),
        jobs: 1,
        verify: false,
        report: false,
        dry_run: false,
        movies: None,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--records" => {
                let value = args.next().ok_or("--records needs A-B")?;
                let (a, b) = value.split_once('-').ok_or("--records needs A-B")?;
                options.records = Some((
                    a.parse().map_err(|_| "--records: bad start")?,
                    b.parse().map_err(|_| "--records: bad end")?,
                ));
            }
            "--only" => {
                let value = args.next().ok_or("--only needs names")?;
                options.only = value.split(',').map(|s| s.trim().to_uppercase()).collect();
            }
            "--jobs" => {
                options.jobs = args
                    .next()
                    .ok_or("--jobs needs a count")?
                    .parse()
                    .map_err(|_| "--jobs: bad count")?;
            }
            "--verify" => options.verify = true,
            "--report" => options.report = true,
            "--dry-run" => options.dry_run = true,
            "--movies" => {
                let source = args.next().ok_or("--movies needs <MOVIES dir> <out dir>")?;
                let out = args.next().ok_or("--movies needs <MOVIES dir> <out dir>")?;
                options.movies = Some((source, out));
            }
            other if other.starts_with("--") => return Err(format!("unknown option {other}")),
            other => positional.push(other.to_string()),
        }
    }
    if positional.len() != 4 {
        return Err(USAGE.to_string());
    }
    options.l4ra = positional[0].clone();
    options.stream = positional[1].clone();
    options.game_root = positional[2].clone();
    options.out_dir = positional[3].clone();
    options.jobs = options.jobs.max(1);
    Ok(options)
}

fn section_name(id: u32) -> &'static str {
    match id {
        record_cook::section::META => "meta",
        record_cook::section::PHYSICS => "physics",
        record_cook::section::TEXTURED_VERTS => "textured",
        record_cook::section::COLORED_VERTS => "colored",
        record_cook::section::BATCHES => "batches",
        record_cook::section::TEXTURE_REFS => "texrefs",
        record_cook::section::LOCAL_TEXTURES => "localtex",
        record_cook::section::NAMES => "names",
        record_cook::section::PROPS => "props",
        record_cook::section::ANIM_PARTS => "animparts",
        record_cook::section::FLARES => "flares",
        record_cook::section::LAMPS => "lamps",
        record_cook::section::EFFECTS => "effects",
        _ => "?",
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let options = parse_options()?;
    let started = Instant::now();

    // The region the bundle is: Bayview, or another the port holds, by its
    // file's name.
    let region = track_region::for_bundle(&options.l4ra);
    let inputs = cook_driver::Inputs::load(
        region,
        Path::new(&options.l4ra),
        Path::new(&options.stream),
        Path::new(&options.game_root),
        &mut |line| println!("{line}"),
    )?;
    let visible = inputs.visible();

    let targets = inputs.targets(options.records, &options.only, &mut |line| {
        println!("{line}")
    });
    if targets.is_empty() {
        return Err("no records selected".into());
    }
    println!(
        "cooking {} records with {} jobs into {}{}",
        targets.len(),
        options.jobs,
        options.out_dir,
        if options.dry_run { " (dry run)" } else { "" }
    );
    if !options.dry_run {
        fs::create_dir_all(&options.out_dir)?;
    }

    let cook_options = cook_driver::Options {
        jobs: options.jobs,
        verify: options.verify,
        write: !options.dry_run,
    };
    let (reports, failures, _) = cook_driver::cook_records(
        &inputs,
        &targets,
        &cook_options,
        Path::new(&options.out_dir),
        &AtomicBool::new(false),
        &mut |index, result| {
            match result {
            Ok(report) => println!(
                "{:>3}/{} rec {:03} {:<5} {:>6} KiB  tris {:>6}  phys {:>6}  tex {:>3} (S{} B{} L{})  {:>5} ms{}",
                index + 1,
                targets.len(),
                report.record,
                report.name,
                report.bytes / 1024,
                report.render_triangles,
                report.physics_triangles,
                report.textures,
                report.shared,
                report.bank,
                report.local,
                report.cook_millis,
                if report.verified { " verified" } else { "" }
            ),
            Err(error) => println!("rec {:03} FAILED: {error}", targets[index]),
        }
        },
    );

    if !options.dry_run {
        println!(
            "stream excerpt: {} KiB",
            inputs.write_excerpt(Path::new(&options.out_dir))? / 1024
        );
    }

    if options.report {
        print_report(&reports);
    }
    print_props(&reports);
    print_anim_parts(&reports);
    println!(
        "flares: {} in {} records",
        reports.iter().map(|report| report.flares).sum::<usize>(),
        reports.iter().filter(|report| report.flares > 0).count()
    );
    let markers = reports.iter().fold([0usize; 5], |mut sum, report| {
        for (total, count) in sum.iter_mut().zip(report.marker_flares) {
            *total += count;
        }
        sum
    });
    println!(
        "  of them the light markers': {} reflectors (10), {} (11), {} (12), {} blinking (13), {} (14)",
        markers[0], markers[1], markers[2], markers[3], markers[4]
    );
    println!(
        "lamps: {} in {} records",
        reports.iter().map(|report| report.lamps).sum::<usize>(),
        reports.iter().filter(|report| report.lamps > 0).count()
    );
    println!(
        "effects: {} in {} records",
        reports.iter().map(|report| report.effects).sum::<usize>(),
        reports.iter().filter(|report| report.effects > 0).count()
    );
    let mut barriers = BTreeMap::<u16, (usize, usize, usize)>::new();
    for report in &reports {
        for (&bits, &(batches, walls)) in &report.barriers {
            let entry = barriers.entry(bits).or_default();
            *entry = (entry.0 + batches, entry.1 + walls, entry.2 + 1);
        }
    }
    for (bits, (batches, walls, records)) in &barriers {
        println!(
            "race barriers 0x{bits:02X}: {batches} batches, {walls} physics triangles in {records} records"
        );
    }
    let mut panoramas = BTreeMap::<u16, (usize, usize, Vec<&str>)>::new();
    for report in &reports {
        for (&section, &(batches, triangles)) in &report.panoramas {
            let entry = panoramas.entry(section).or_default();
            entry.0 += batches;
            entry.1 += triangles;
            entry.2.push(&report.name);
        }
    }
    for (section, (batches, triangles, records)) in &panoramas {
        println!(
            "held section {section}: {batches} batches, {triangles} triangles in {}",
            records.join(", ")
        );
    }
    // What each held record costs to hold (N5): its vertex buffers and its
    // textures as uploaded, and how many drivable sections draw it.
    let mut held = (0usize, 0usize, 0usize);
    for report in reports.iter().filter(|report| report.panorama) {
        let lists = visible.map_or(0, |visible| {
            visible
                .visible
                .iter()
                .filter(|(_, seen)| report.panoramas.keys().any(|scene| seen.contains(scene)))
                .count()
        });
        println!(
            "held record {} ({}): {} tris, vertices {} KiB, textures {} ({} S, {} B, {} L) {} KiB uploaded, file {} KiB, drawn from {} drivable sections",
            report.name,
            report.record,
            report.render_triangles,
            report.gpu_vertex_bytes / 1024,
            report.textures,
            report.shared,
            report.bank,
            report.local,
            report.texture_gpu_bytes / 1024,
            report.bytes / 1024,
            lists,
        );
        held.0 += report.render_triangles;
        held.1 += report.gpu_vertex_bytes;
        held.2 += report.texture_gpu_bytes;
    }
    if held.0 > 0 {
        println!(
            "held records all at once: {} tris, vertices {} KiB, textures {} KiB",
            held.0,
            held.1 / 1024,
            held.2 / 1024
        );
    }
    let total: usize = reports.iter().map(|r| r.bytes).sum();
    println!(
        "done: {} cooked, {} failed, {} MiB total, {:.1} s",
        reports.len(),
        failures.len(),
        total / (1024 * 1024),
        started.elapsed().as_secs_f32()
    );
    for failure in &failures {
        println!("  failed {failure}");
    }
    if !failures.is_empty() {
        return Err(format!("{} records failed", failures.len()).into());
    }
    // The movies, by the movie cook beside this binary; skipped with a line
    // when it or ffmpeg is not there, and never on a dry run.
    if let Some((source, out)) = options.movies.as_ref().filter(|_| !options.dry_run) {
        let tool =
            env::current_exe()?.with_file_name(format!("moviecook{}", env::consts::EXE_SUFFIX));
        match std::process::Command::new(&tool)
            .args([source, out])
            .status()
        {
            Ok(status) if status.success() => println!("movies: cooked into {out}"),
            Ok(status) => return Err(format!("movies: moviecook ended {status}").into()),
            Err(error) => println!("movies: skipped, {} not run: {error}", tool.display()),
        }
    }
    Ok(())
}

/// The animated parts over every record cooked: which records carry them,
/// each placement's part once, and none without a batch.
fn print_anim_parts(reports: &[RecordReport]) {
    let mut owners = BTreeMap::<(u16, u16), Vec<&str>>::new();
    let mut empty = 0usize;
    for report in reports {
        for &(placement, node, batches) in &report.anim_parts {
            owners
                .entry((placement, node))
                .or_default()
                .push(report.name.as_str());
            empty += usize::from(batches == 0);
        }
    }
    let cooked = reports
        .iter()
        .map(|report| report.anim_parts.len())
        .sum::<usize>();
    let mut records = reports
        .iter()
        .filter(|report| !report.anim_parts.is_empty())
        .map(|report| format!("{} ({})", report.name, report.anim_parts.len()))
        .collect::<Vec<_>>();
    records.sort();
    println!(
        "animated parts: {cooked} cooked, {} distinct, {} in more than one record, {empty} without a batch; in {}",
        owners.len(),
        owners.values().filter(|records| records.len() > 1).count(),
        records.join(", ")
    );
}

/// The breakable props over every record cooked: each instance once, with
/// faces.
fn print_props(reports: &[RecordReport]) {
    let mut owners = BTreeMap::<(u16, u16), Vec<&str>>::new();
    let mut faceless = Vec::new();
    for report in reports {
        for &(section, instance, _, has_faces) in &report.props {
            owners
                .entry((section, instance))
                .or_default()
                .push(report.name.as_str());
            if !has_faces {
                faceless.push(format!("{} {section}/{instance}", report.name));
            }
        }
    }
    let cooked = reports
        .iter()
        .map(|report| report.props.len())
        .sum::<usize>();
    let twice = owners
        .iter()
        .filter(|(_, records)| records.len() > 1)
        .collect::<Vec<_>>();
    println!(
        "props: {cooked} cooked in {} records, {} instances, {} in more than one record, {} without faces",
        reports.iter().filter(|report| !report.props.is_empty()).count(),
        owners.len(),
        twice.len(),
        faceless.len()
    );
    for ((section, instance), records) in twice.iter().take(10) {
        println!("  {section}/{instance} in {}", records.join(", "));
    }
    for entry in faceless.iter().take(10) {
        println!("  no faces: {entry}");
    }
}

fn print_report(reports: &[RecordReport]) {
    println!();
    println!(
        "{:>4} {:<5} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>7} {:>7} {:>6} {:>4} {:>4} {:>4}",
        "rec",
        "name",
        "KiB",
        "phys",
        "textrd",
        "colord",
        "batch",
        "localtx",
        "tris",
        "physt",
        "batches",
        "S",
        "B",
        "L"
    );
    let mut sections = BTreeMap::<u32, usize>::new();
    let (mut total, mut local_bytes, mut gpu_vertex_bytes, mut physics_bytes) = (0, 0, 0, 0);
    let (mut shared, mut bank, mut local) = (0, 0, 0);
    for report in reports {
        let kib = |id: u32| report.sections.get(&id).copied().unwrap_or(0) / 1024;
        println!(
            "{:>4} {:<5} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>7} {:>7} {:>6} {:>4} {:>4} {:>4}",
            report.record,
            report.name,
            report.bytes / 1024,
            kib(record_cook::section::PHYSICS),
            kib(record_cook::section::TEXTURED_VERTS),
            kib(record_cook::section::COLORED_VERTS),
            kib(record_cook::section::BATCHES),
            kib(record_cook::section::LOCAL_TEXTURES),
            report.render_triangles,
            report.physics_triangles,
            report.batches,
            report.shared,
            report.bank,
            report.local,
        );
        for (id, bytes) in &report.sections {
            *sections.entry(*id).or_default() += bytes;
        }
        total += report.bytes;
        local_bytes += report.local_bytes;
        gpu_vertex_bytes += report.gpu_vertex_bytes;
        physics_bytes += report.physics_bytes;
        shared += report.shared;
        bank += report.bank;
        local += report.local;
    }
    println!();
    println!(
        "records {}  total {} MiB",
        reports.len(),
        total / (1024 * 1024)
    );
    for (id, bytes) in &sections {
        println!(
            "  {:<9} {:>8} KiB  ({:.1}%)",
            section_name(*id),
            bytes / 1024,
            *bytes as f64 * 100.0 / total.max(1) as f64
        );
    }
    println!(
        "  texture refs: shared {shared}  bank {bank}  local {local}  (local payload {} MiB)",
        local_bytes / (1024 * 1024)
    );
    println!(
        "  resident cost if all loaded: GPU vertices {} MiB, physics {} MiB",
        gpu_vertex_bytes / (1024 * 1024),
        physics_bytes / (1024 * 1024)
    );
    let mut largest = reports.iter().collect::<Vec<_>>();
    largest.sort_by_key(|report| std::cmp::Reverse(report.bytes));
    println!(
        "  largest: {}",
        largest
            .iter()
            .take(5)
            .map(|report| format!("{} {} KiB", report.name, report.bytes / 1024))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let slowest = reports.iter().map(|r| r.cook_millis).max().unwrap_or(0);
    let mean = reports.iter().map(|r| r.cook_millis).sum::<u64>() / reports.len().max(1) as u64;
    println!("  cook time: mean {mean} ms, max {slowest} ms");
}
