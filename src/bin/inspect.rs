use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::PathBuf;

#[derive(Default)]
struct Stats {
    runs: usize,
    triangles: usize,
    material_hashes: BTreeSet<u32>,
    parts: BTreeSet<String>,
    tpk_names: BTreeSet<String>,
}

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() != 3 {
        eprintln!("Usage:\n  cargo run --release --bin inspect -- <GEOMETRY.BIN> <TEXTURES.BIN>");
        std::process::exit(1);
    }

    let geometry_path = PathBuf::from(&args[1]);
    let textures_path = PathBuf::from(&args[2]);

    println!("NFSU2 PC MATERIAL/SHADER INSPECTOR");
    println!("=================================");
    println!();

    let geometry_bytes = fs::read(&geometry_path).expect("Could not read GEOMETRY.BIN");

    let texture_bytes = fs::read(&textures_path).expect("Could not read TEXTURES.BIN");

    let parts = gizmo_nfs::parse_geometry(&geometry_bytes).expect("Geometry parser failed");

    let stock = gizmo_nfs::select_stock_car(&parts);

    let entries = gizmo_nfs::Tpk::directory(&texture_bytes).expect("TPK directory parser failed");

    println!("Geometry: {}", geometry_path.display());

    println!("Textures: {}", textures_path.display());

    println!();

    println!(
        "All geometry: {} parts, {} vertices, {} triangles",
        parts.len(),
        parts.iter().map(|p| p.positions.len()).sum::<usize>(),
        parts.iter().map(|p| p.triangle_count()).sum::<usize>()
    );

    println!(
        "Stock: {} parts, {} vertices, {} triangles",
        stock.len(),
        stock.iter().map(|p| p.positions.len()).sum::<usize>(),
        stock.iter().map(|p| p.triangle_count()).sum::<usize>()
    );

    println!("TPK: {} declared textures", entries.len());

    // ---------------------------------------------------------
    // DECODE TEXTURE NAMES
    // ---------------------------------------------------------

    let mut texture_names = BTreeMap::<u32, String>::new();

    let mut decoded = 0usize;
    let mut failed = 0usize;

    for entry in &entries {
        match gizmo_nfs::Tpk::decode_one(&texture_bytes, entry) {
            Ok(texture) => {
                decoded += 1;

                texture_names.insert(texture.hash.0, texture.name);
            }

            Err(_) => {
                failed += 1;
            }
        }
    }

    println!("TPK decoded: {}  failed: {}", decoded, failed);

    println!();
    println!("MATERIAL RUNS");
    println!("=============");
    println!();

    // ---------------------------------------------------------
    // AGGREGATES
    // ---------------------------------------------------------

    let mut material_stats = BTreeMap::<u32, Stats>::new();

    let mut shader_stats = BTreeMap::<u32, Stats>::new();

    let mut total_runs = 0usize;
    let mut total_run_triangles = 0usize;

    // ---------------------------------------------------------
    // PRINT EACH MATERIAL RUN
    // ---------------------------------------------------------

    for part in &stock {
        println!("PART {}", part.name);
        let centroid = gizmo_nfs::placement::part_centroid(part);
        let apply = gizmo_nfs::placement::should_place(&part.transform, &centroid);
        println!(
            "  bbox {:?}..{:?} centroid {:?} det {:.5} translation {:?} place {}",
            part.bbox_min,
            part.bbox_max,
            centroid,
            gizmo_nfs::placement::det3(&part.transform),
            part.transform[3],
            apply,
        );

        if part.materials.is_empty() {
            println!("  no material ranges ({} triangles)", part.triangle_count());

            println!();
            continue;
        }

        for (n, material) in part.materials.iter().enumerate() {
            total_runs += 1;

            let material_hash = material.hash.0;

            let shader_hash = material.shader.0;

            let triangles = material.index_count / 3;

            total_run_triangles += triangles;

            let tpk_name = texture_names.get(&material_hash);

            println!(
                "  [{}] MAT 0x{:08X}  SHADER 0x{:08X}",
                n, material_hash, shader_hash
            );

            println!(
                "      indices {}..{}  triangles {}",
                material.index_offset,
                material.index_offset.saturating_add(material.index_count),
                triangles
            );

            match tpk_name {
                Some(name) => {
                    println!("      TPK: {}", name);
                }

                None => {
                    println!("      TPK: -");
                }
            }

            // Material stats.
            {
                let s = material_stats.entry(material_hash).or_default();

                s.runs += 1;
                s.triangles += triangles;

                s.material_hashes.insert(material_hash);

                s.parts.insert(part.name.clone());

                if let Some(name) = tpk_name {
                    s.tpk_names.insert(name.clone());
                }
            }

            // Shader stats.
            {
                let s = shader_stats.entry(shader_hash).or_default();

                s.runs += 1;
                s.triangles += triangles;

                s.material_hashes.insert(material_hash);

                s.parts.insert(part.name.clone());

                if let Some(name) = tpk_name {
                    s.tpk_names.insert(name.clone());
                }
            }
        }

        println!();
    }

    // ---------------------------------------------------------
    // MATERIAL SUMMARY, LARGEST FIRST
    // ---------------------------------------------------------

    println!();
    println!("MATERIAL HASH SUMMARY");
    println!("=====================");
    println!();

    let mut materials: Vec<(u32, &Stats)> = material_stats
        .iter()
        .map(|(&hash, stats)| (hash, stats))
        .collect();

    materials.sort_by_key(|(_, s)| Reverse(s.triangles));

    for (hash, s) in materials {
        let tpk = if s.tpk_names.is_empty() {
            String::from("-")
        } else {
            s.tpk_names.iter().cloned().collect::<Vec<_>>().join(", ")
        };

        println!(
            "MAT 0x{:08X}  tris:{:<5} runs:{:<3} parts:{:<3} TPK:{}",
            hash,
            s.triangles,
            s.runs,
            s.parts.len(),
            tpk
        );
    }

    // ---------------------------------------------------------
    // SHADER SUMMARY, LARGEST FIRST
    // ---------------------------------------------------------

    println!();
    println!("SHADER HASH SUMMARY");
    println!("===================");
    println!();

    let mut shaders: Vec<(u32, &Stats)> = shader_stats
        .iter()
        .map(|(&hash, stats)| (hash, stats))
        .collect();

    shaders.sort_by_key(|(_, s)| Reverse(s.triangles));

    for (hash, s) in shaders {
        println!("SHADER 0x{:08X}", hash);

        println!("  triangles: {}", s.triangles);

        println!("  runs: {}", s.runs);

        println!("  parts: {}", s.parts.len());

        print!("  material hashes:");

        for mat in &s.material_hashes {
            print!(" 0x{:08X}", mat);
        }

        println!();

        if !s.tpk_names.is_empty() {
            println!(
                "  TPK textures: {}",
                s.tpk_names.iter().cloned().collect::<Vec<_>>().join(", ")
            );
        }

        println!("  used by:");

        for part in s.parts.iter().take(12) {
            println!("    {}", part);
        }

        if s.parts.len() > 12 {
            println!("    ... +{} more", s.parts.len() - 12);
        }

        println!();
    }

    // ---------------------------------------------------------
    // FINAL SUMMARY
    // ---------------------------------------------------------

    println!("SUMMARY");
    println!("=======");

    println!("Material runs: {}", total_runs);

    println!("Material-run triangles: {}", total_run_triangles);

    println!("Unique material hashes: {}", material_stats.len());

    println!("Unique shader hashes: {}", shader_stats.len());
}
