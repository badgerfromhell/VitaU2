#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../vita_residency.rs"]
mod vita_residency;
#[path = "../vita_stream.rs"]
mod vita_stream;
#[path = "../world.rs"]
mod world;
#[path = "../world_topology.rs"]
mod world_topology;

use std::collections::BTreeMap;
use std::env;
use std::fs;

fn transformed_bounds(
    solid: &world::SolidSummary,
    instance: &world::SceneryInstance,
    transpose: bool,
) -> ([f32; 3], [f32; 3]) {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];

    for vertex in &solid.vertex_data {
        let point = vertex.position;
        let mut placed = instance.position;
        for output in 0..3 {
            for input in 0..3 {
                let value = if transpose {
                    instance.rotation[input][output]
                } else {
                    instance.rotation[output][input]
                };
                placed[output] += value * point[input];
            }
            min[output] = min[output].min(placed[output]);
            max[output] = max[output].max(placed[output]);
        }
    }

    (min, max)
}

fn bounds_error(actual: ([f32; 3], [f32; 3]), expected: ([f32; 3], [f32; 3])) -> f64 {
    let mut error = 0.0f64;
    for axis in 0..3 {
        error += (actual.0[axis] - expected.0[axis]).abs() as f64;
        error += (actual.1[axis] - expected.1[axis]).abs() as f64;
    }
    error
}

fn audit_instance_layout(section: &world::SectionSummary) {
    for (rotation, transpose) in [("column", false), ("row", true)] {
        let mut matched = 0usize;
        let mut total_error = 0.0f64;

        for instance in &section.instances {
            let Some(definition) = section.scenery_defs.get(instance.info_index as usize) else {
                continue;
            };
            let Some(solid) = section
                .local_solids
                .iter()
                .find(|solid| solid.hash == definition.solid_hash)
            else {
                continue;
            };
            if solid.vertex_data.is_empty() {
                continue;
            }

            total_error += bounds_error(
                transformed_bounds(solid, instance, transpose),
                (instance.bounds_min, instance.bounds_max),
            );
            matched += 1;
        }

        println!(
            "      audit rotation={} matched={} mean_bounds_error={:.3}",
            rotation,
            matched,
            if matched == 0 {
                f64::INFINITY
            } else {
                total_error / matched as f64
            },
        );
    }
}

fn audit_visibility(section: &world::SectionSummary) {
    let mut flags = BTreeMap::<u16, usize>::new();
    let mut interesting = BTreeMap::<(String, u16, i32), usize>::new();

    for instance in &section.instances {
        *flags.entry(instance.flags).or_default() += 1;
        let Some(definition) = section.scenery_defs.get(instance.info_index as usize) else {
            continue;
        };
        let upper = definition.name.to_ascii_uppercase();
        if upper.contains("BARRIER")
            || upper.contains("BLOCK")
            || upper.contains("WALL")
            || upper.contains("CONE")
        {
            *interesting
                .entry((
                    definition.name.clone(),
                    instance.flags,
                    instance.preculler_index,
                ))
                .or_default() += 1;
        }
    }

    println!("      instance flags: {:?}", flags);
    for ((name, flags, preculler), count) in interesting {
        println!(
            "      visibility candidate count={} flags=0x{:04X} preculler={} {}",
            count, flags, preculler, name,
        );
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let l4ra_path = args.next().ok_or(
        "Usage: worldmulticheck <L4RA.BUN> <STREAML4RA.BUN> <region... | --flag HEX | --solid HASH | --name TEXT | --object TEXT | --point REGION X Y [RADIUS]>",
    )?;
    let stream_path = args.next().ok_or("missing STREAML4RA.BUN")?;
    let names = args.collect::<Vec<_>>();
    if names.is_empty() {
        return Err("at least one region is required".into());
    }

    let directory = track_streamer::parse_track_streamer(&fs::read(l4ra_path)?)?;

    if names.len() == 2 && names[0] == "--solid" {
        let wanted = u32::from_str_radix(names[1].trim_start_matches("0x"), 16)?;
        println!("solid {wanted:08X}");
        for record in directory.payload_records() {
            let Ok(bytes) = vita_stream::read_stream_record(&stream_path, record) else {
                continue;
            };
            let Ok(solids) = world::inspect_solids(&bytes) else {
                continue;
            };
            for solid in solids.iter().filter(|solid| solid.hash == wanted) {
                println!(
                    "  record={:3} {:<4} {} vertices={} triangles={}",
                    record.index, record.name, solid.name, solid.vertices, solid.triangles,
                );
            }
        }
        return Ok(());
    }

    if names.len() == 2 && names[0] == "--name" {
        let wanted = names[1].to_ascii_uppercase();
        println!("solid names containing {wanted}");
        for record in directory.payload_records() {
            let Ok(bytes) = vita_stream::read_stream_record(&stream_path, record) else {
                continue;
            };
            let Ok(solids) = world::inspect_solids(&bytes) else {
                continue;
            };
            for solid in solids
                .iter()
                .filter(|solid| solid.name.to_ascii_uppercase().contains(&wanted))
            {
                println!(
                    "  record={:3} {:<4} {:08X} {} vertices={} triangles={}",
                    record.index,
                    record.name,
                    solid.hash,
                    solid.name,
                    solid.vertices,
                    solid.triangles,
                );
            }
        }
        return Ok(());
    }

    if names.len() == 2 && names[0] == "--object" {
        let wanted = names[1].to_ascii_uppercase();
        let mut matches = BTreeMap::<(String, u32, u16), usize>::new();
        for record in directory.payload_records() {
            let Ok(bytes) = vita_stream::read_stream_record(&stream_path, record) else {
                continue;
            };
            let Ok(container_count) = world::scenery_container_count(&bytes) else {
                continue;
            };
            for index in 0..container_count {
                let Ok(section) = world::inspect_section(&bytes, index) else {
                    continue;
                };
                for instance in &section.instances {
                    let Some(definition) = section.scenery_defs.get(instance.info_index as usize)
                    else {
                        continue;
                    };
                    if !definition.name.to_ascii_uppercase().contains(&wanted) {
                        continue;
                    }
                    *matches
                        .entry((
                            definition.name.clone(),
                            definition.solid_hash,
                            instance.flags,
                        ))
                        .or_default() += 1;
                }
            }
        }
        println!("object names containing {wanted}");
        for ((name, solid, flags), count) in matches {
            println!("  {count:5} flags=0x{flags:04X} solid={solid:08X} {name}");
        }
        return Ok(());
    }

    if (names.len() == 4 || names.len() == 5) && names[0] == "--point" {
        let target = directory
            .find_name(&names[1])
            .ok_or_else(|| format!("record {} missing", names[1]))?;

        let x = names[2].parse::<f32>()?;

        let y = names[3].parse::<f32>()?;

        let radius = names
            .get(4)
            .map(|value| value.parse::<f32>())
            .transpose()?
            .unwrap_or(40.0);

        let residency = vita_residency::VitaResidencyIndex::build(&directory, &stream_path)?;

        let residents = residency.tight_overlap_record_indices(target.index)?;

        let guarded = residency.overlap_record_indices_with_margin(target.index, 64.0)?;

        let target_bounds = residency
            .section(target.index)
            .map(|section| section.bounds())
            .ok_or("target is not a primary world region")?;

        println!(
            "point ({x:.2}, {y:.2}) radius={radius:.2} target={} topology=({:.1},{:.1})..({:.1},{:.1}) tight={residents:?} margin64={guarded:?}",
            target.name,
            target_bounds.0[0],
            target_bounds.0[1],
            target_bounds.1[0],
            target_bounds.1[1],
        );

        let mut matches = Vec::<String>::new();

        for record in directory.payload_records() {
            let Ok(bytes) = vita_stream::read_stream_record(&stream_path, record) else {
                continue;
            };

            let Ok(container_count) = world::scenery_container_count(&bytes) else {
                continue;
            };

            for container_index in 0..container_count {
                let Ok(section) = world::inspect_section(&bytes, container_index) else {
                    continue;
                };

                for instance in &section.instances {
                    if instance.bounds_max[0] < x - radius
                        || instance.bounds_min[0] > x + radius
                        || instance.bounds_max[1] < y - radius
                        || instance.bounds_min[1] > y + radius
                    {
                        continue;
                    }

                    let Some(definition) = section.scenery_defs.get(instance.info_index as usize)
                    else {
                        continue;
                    };

                    let upper = definition.name.to_ascii_uppercase();

                    if !upper.contains("ROAD")
                        && !upper.contains("TERRAIN")
                        && !upper.contains("TUNNEL")
                        && !upper.contains("OVERPASS")
                        && !upper.contains("BRIDGE")
                        && !upper.starts_with("TRN_")
                    {
                        continue;
                    }

                    let topology = residency
                        .section(record.index)
                        .map(|section| section.bounds())
                        .unwrap_or(([0.0; 2], [0.0; 2]));

                    matches.push(
                        format!(
                            "  resident={} guarded={} record={:3} {:<4} section={:4} layer={} flags=0x{:04X} topology=({:.1},{:.1})..({:.1},{:.1}) bounds=({:.1},{:.1})..({:.1},{:.1}) {}",
                            if residents.contains(
                                &record.index
                            ) {
                                "yes"
                            } else {
                                "NO "
                            },
                            if guarded.contains(
                                &record.index
                            ) {
                                "yes"
                            } else {
                                "NO "
                            },
                            record.index,
                            record.name,
                            section.section_number,
                            container_index,
                            instance.flags,
                            topology.0[0],
                            topology.0[1],
                            topology.1[0],
                            topology.1[1],
                            instance.bounds_min[0],
                            instance.bounds_min[1],
                            instance.bounds_max[0],
                            instance.bounds_max[1],
                            definition.name,
                        )
                    );
                }
            }
        }

        matches.sort();

        for line in matches {
            println!("{line}");
        }

        return Ok(());
    }

    if names.len() == 2 && names[0] == "--flag" {
        let wanted = u16::from_str_radix(names[1].trim_start_matches("0x"), 16)?;
        let mut definitions = BTreeMap::<String, usize>::new();
        for record in directory.payload_records() {
            let Ok(bytes) = vita_stream::read_stream_record(&stream_path, record) else {
                continue;
            };
            let Ok(container_count) = world::scenery_container_count(&bytes) else {
                continue;
            };
            for index in 0..container_count {
                let Ok(section) = world::inspect_section(&bytes, index) else {
                    continue;
                };
                for instance in &section.instances {
                    if instance.flags != wanted {
                        continue;
                    }
                    let Some(definition) = section.scenery_defs.get(instance.info_index as usize)
                    else {
                        continue;
                    };
                    *definitions.entry(definition.name.clone()).or_default() += 1;
                }
            }
        }
        println!("instance flag 0x{wanted:04X}");
        for (name, count) in definitions {
            println!("  {count:5} {name}");
        }
        return Ok(());
    }

    for name in names {
        let record = directory
            .find_name(&name)
            .ok_or_else(|| format!("record {name} missing"))?;
        let bytes = vita_stream::read_stream_record(&stream_path, record)?;
        let count = world::scenery_container_count(&bytes)?;
        if let Ok(topology) = world_topology::parse_topology_header(&bytes) {
            println!(
                "{} record={} scenery_containers={} topology=({:.1},{:.1})..({:.1},{:.1})",
                name,
                record.index,
                count,
                topology.bounds_min[0],
                topology.bounds_min[1],
                topology.bounds_max[0],
                topology.bounds_max[1],
            );
        } else {
            println!(
                "{} record={} scenery_containers={} topology=<supplemental>",
                name, record.index, count,
            );
        }

        for index in 0..count {
            let section = world::inspect_section(&bytes, index)?;
            println!(
                "  [{}] section={} defs={} instances={} local_solids={} resolved={}/{} triangles={} unreferenced={}",
                index,
                section.section_number,
                section.scenery_defs.len(),
                section.instances.len(),
                section.local_solids.len(),
                section.resolved_count,
                section.scenery_defs.len(),
                section.resolved_triangles,
                section.unreferenced_solids.len(),
            );
            let referenced = section
                .scenery_defs
                .iter()
                .map(|definition| definition.solid_hash)
                .collect::<std::collections::HashSet<_>>();

            println!("      definitions:");
            for definition in &section.scenery_defs {
                println!("      {:08X} {}", definition.solid_hash, definition.name,);
            }
            println!("      local solids:");
            for solid in &section.local_solids {
                println!(
                    "      {:08X} {:>5} tris {}{}",
                    solid.hash,
                    solid.triangles,
                    solid.name,
                    if referenced.contains(&solid.hash) {
                        ""
                    } else {
                        " [unreferenced]"
                    },
                );
            }
            audit_instance_layout(&section);
            audit_visibility(&section);
        }
    }

    Ok(())
}
