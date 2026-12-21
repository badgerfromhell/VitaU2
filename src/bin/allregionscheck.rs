#[path = "../track_streamer.rs"]
mod track_streamer;

#[path = "../world_topology.rs"]
mod world_topology;

#[path = "../world.rs"]
mod world;

#[path = "../world_tpk.rs"]
mod world_tpk;

#[path = "../world_texture_decode.rs"]
mod world_texture_decode;

#[path = "../world_scene.rs"]
mod world_scene;

#[path = "../world_region.rs"]
mod world_region;

use std::collections::{BTreeMap, HashMap};

use std::env;
use std::fs;
use std::time::Instant;

const FIRST_PRIMARY: usize = 26;
const LAST_PRIMARY: usize = 280;

#[derive(Clone, Copy)]
struct Rect {
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
}

impl Rect {
    fn intersects(self, other: Self) -> bool {
        self.max_x >= other.min_x
            && other.max_x >= self.min_x
            && self.max_y >= other.min_y
            && other.max_y >= self.min_y
    }
}

struct Fingerprint(u64);

impl Fingerprint {
    fn new() -> Self {
        Self(0xCBF2_9CE4_8422_2325)
    }

    fn bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= byte as u64;
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01B3);
        }
    }

    fn u16(&mut self, value: u16) {
        self.bytes(&value.to_le_bytes());
    }

    fn u32(&mut self, value: u32) {
        self.bytes(&value.to_le_bytes());
    }

    fn u64(&mut self, value: u64) {
        self.bytes(&value.to_le_bytes());
    }

    fn usize(&mut self, value: usize) {
        self.u64(value as u64);
    }

    fn f32(&mut self, value: f32) {
        self.u32(value.to_bits());
    }

    fn string(&mut self, value: &str) {
        self.usize(value.len());
        self.bytes(value.as_bytes());
    }

    fn finish(self) -> u64 {
        self.0
    }
}

fn section_fingerprint(section: &world_region::RegionSection) -> u64 {
    let mut out = Fingerprint::new();

    out.u32(section.section_number as u32);
    out.usize(section.definition_count);
    out.usize(section.unresolved_definitions.len());
    for (hash, name) in &section.unresolved_definitions {
        out.u32(*hash);
        out.string(name);
    }
    out.usize(section.meshes.len());

    for mesh in &section.meshes {
        out.u32(mesh.hash);
        out.string(&mesh.name);
        out.bytes(&[mesh.auxiliary_geometry as u8]);
        out.usize(mesh.vertices.len());

        for vertex in &mesh.vertices {
            for value in vertex.position {
                out.f32(value);
            }

            out.u32(vertex.colour);
            out.f32(vertex.uv[0]);
            out.f32(vertex.uv[1]);
        }

        out.usize(mesh.indices.len());

        for &index in &mesh.indices {
            out.u16(index);
        }

        out.usize(mesh.materials.len());

        for material in &mesh.materials {
            out.u32(material.texture_hash);
            out.u32(material.shader);
            out.u32(material.flags);
            out.usize(material.index_offset);
            out.usize(material.index_count);
        }
    }

    out.usize(section.objects.len());

    for object in &section.objects {
        out.string(&object.scenery_name);
        out.usize(object.info_index);
        out.usize(object.mesh_index);
        out.u32(object.solid_hash);
        out.u16(object.flags);
        out.u32(object.preculler_index as u32);

        for value in object.position {
            out.f32(value);
        }

        for row in object.rotation {
            for value in row {
                out.f32(value);
            }
        }
    }

    out.finish()
}

fn texture_fingerprint(texture: &world_texture_decode::DecodedWorldTexture) -> u64 {
    let mut out = Fingerprint::new();

    out.u32(texture.hash);
    out.u16(texture.width);
    out.u16(texture.height);
    out.string(&texture.name);
    out.bytes(&texture.rgba);

    out.finish()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);

    let l4ra_path = args
        .next()
        .ok_or("Usage: allregionscheck <L4RA.BUN> <STREAML4RA.BUN> <Y0-stream.bin>")?;

    let stream_path = args.next().ok_or("missing STREAML4RA.BUN")?;

    let y0_path = args.next().ok_or("missing Y0-stream.bin")?;

    let started = Instant::now();

    println!("NFSU2 ALL-REGIONS VALIDATION");

    println!("============================");

    println!("Loading world files once...");

    let l4ra = fs::read(l4ra_path)?;
    let stream = fs::read(stream_path)?;
    let y0 = fs::read(y0_path)?;

    let directory = track_streamer::parse_track_streamer(&l4ra)?;

    let auxiliary_inputs = directory
        .records
        .iter()
        .take(FIRST_PRIMARY)
        .filter(|record| {
            record.name != "Y0" && (record.name.starts_with('X') || record.name.starts_with('Y'))
        })
        .map(|record| record.stream_slice(&stream))
        .collect::<Result<Vec<_>, _>>()?;

    let mut bounds = Vec::<Rect>::with_capacity(LAST_PRIMARY - FIRST_PRIMARY + 1);

    for record_index in FIRST_PRIMARY..=LAST_PRIMARY {
        let record = directory
            .record(record_index)
            .ok_or_else(|| format!("primary record {} missing", record_index))?;

        let bytes = record.stream_slice(&stream)?;

        let header = world_topology::parse_topology_header(bytes)?;

        if header.section_number != record.section_number {
            return Err(format!(
                "record {} section mismatch: directory {} topology {}",
                record_index, record.section_number, header.section_number,
            )
            .into());
        }

        bounds.push(Rect {
            min_x: header.bounds_min[0],
            min_y: header.bounds_min[1],
            max_x: header.bounds_max[0],
            max_y: header.bounds_max[1],
        });
    }

    let mut neighborhoods = BTreeMap::<Vec<usize>, Vec<usize>>::new();

    for target_index in FIRST_PRIMARY..=LAST_PRIMARY {
        let target_bounds = bounds[target_index - FIRST_PRIMARY];

        let residents = bounds
            .iter()
            .enumerate()
            .filter(|(offset, candidate)| {
                let record_index = offset + FIRST_PRIMARY;

                record_index == target_index || target_bounds.intersects(**candidate)
            })
            .map(|(offset, _)| offset + FIRST_PRIMARY)
            .collect::<Vec<_>>();

        if !residents.contains(&target_index) {
            return Err(format!("target {} absent from its resident set", target_index).into());
        }

        neighborhoods
            .entry(residents)
            .or_default()
            .push(target_index);
    }

    println!("Primary targets       : {}", bounds.len());

    println!("Unique neighborhoods  : {}", neighborhoods.len());

    println!("Auxiliary asset banks  : {}", auxiliary_inputs.len());

    println!();

    let mut section_fingerprints = HashMap::<i32, u64>::new();

    let mut texture_fingerprints = HashMap::<(u8, i32, u32), u64>::new();

    let mut failures = Vec::<String>::new();

    let mut validated_targets = 0usize;
    let mut validated_sets = 0usize;
    let mut max_residents = 0usize;
    let mut max_triangles = 0usize;
    let mut max_textures = 0usize;
    let mut max_rgba = 0usize;

    for (set_number, (resident_indices, targets)) in neighborhoods.iter().enumerate() {
        let region_inputs = resident_indices
            .iter()
            .map(|&record_index| {
                let record = directory
                    .record(record_index)
                    .expect("validated primary record");

                record.stream_slice(&stream).map(|bytes| (bytes, 0usize))
            })
            .collect::<Result<Vec<_>, _>>()?;

        let region = match world_region::build_world_region_with_auxiliary_textures(
            &region_inputs,
            &y0,
            &auxiliary_inputs,
        ) {
            Ok(region) => region,

            Err(error) => {
                failures.push(format!(
                    "targets {:?} residents {:?}: {}",
                    targets, resident_indices, error,
                ));

                continue;
            }
        };

        if region.sections.len() != resident_indices.len() {
            failures.push(format!(
                "targets {:?}: section count {} != resident count {}",
                targets,
                region.sections.len(),
                resident_indices.len(),
            ));

            continue;
        }

        let mut region_failed = false;

        for (section_index, section) in region.sections.iter().enumerate() {
            let record_index = resident_indices[section_index];

            let record = directory
                .record(record_index)
                .expect("validated primary record");

            if section.section_number != record.section_number as i32 {
                failures.push(format!(
                    "targets {:?}: rec {} expected section {}, got {}",
                    targets, record_index, record.section_number, section.section_number,
                ));

                region_failed = true;
            }

            let fingerprint = section_fingerprint(section);

            if let Some(&previous) = section_fingerprints.get(&section.section_number) {
                if previous != fingerprint {
                    failures.push(format!(
                        "section {} geometry changed across resident sets: {:016X} != {:016X}",
                        section.section_number, previous, fingerprint,
                    ));

                    region_failed = true;
                }
            } else {
                section_fingerprints.insert(section.section_number, fingerprint);
            }

            for mesh in &section.meshes {
                for material in &mesh.materials {
                    let Some(binding) = section.texture_binding(material.texture_hash) else {
                        if mesh.auxiliary_geometry {
                            continue;
                        }

                        failures.push(format!(
                            "section {} material {:08X} has no binding",
                            section.section_number, material.texture_hash,
                        ));

                        region_failed = true;
                        continue;
                    };

                    let Some(texture) = region.textures.get(binding.texture_index) else {
                        failures.push(format!(
                            "section {} texture slot {} is out of range",
                            section.section_number, binding.texture_index,
                        ));

                        region_failed = true;
                        continue;
                    };

                    if texture.hash != binding.hash || binding.hash != material.texture_hash {
                        failures.push(format!(
                            "section {} texture binding mismatch: material {:08X}, binding {:08X}, decoded {:08X}",
                            section.section_number,
                            material.texture_hash,
                            binding.hash,
                            texture.hash,
                        ));

                        region_failed = true;
                    }

                    let (source_code, owner_section) = match binding.source {
                        world_region::RegionTextureSource::Shared => (0u8, 0i32),

                        world_region::RegionTextureSource::Local => (1u8, section.section_number),

                        world_region::RegionTextureSource::Auxiliary => (2u8, 0i32),
                    };

                    let key = (source_code, owner_section, texture.hash);

                    let fingerprint = texture_fingerprint(texture);

                    if let Some(&previous) = texture_fingerprints.get(&key) {
                        if previous != fingerprint {
                            failures.push(format!(
                                "texture {:?} changed across resident sets: {:016X} != {:016X}",
                                key, previous, fingerprint,
                            ));

                            region_failed = true;
                        }
                    } else {
                        texture_fingerprints.insert(key, fingerprint);
                    }
                }
            }
        }

        if !region_failed {
            validated_sets += 1;
            validated_targets += targets.len();
        }

        max_residents = max_residents.max(resident_indices.len());

        max_triangles = max_triangles.max(region.total_triangles());

        max_textures = max_textures.max(region.textures.len());

        max_rgba = max_rgba.max(region.total_rgba_bytes());

        if (set_number + 1) % 20 == 0 || set_number + 1 == neighborhoods.len() {
            println!(
                "Validated {}/{} unique sets ({} targets)...",
                set_number + 1,
                neighborhoods.len(),
                validated_targets,
            );
        }
    }

    println!();
    println!(
        "Validated targets      : {}/{}",
        validated_targets,
        bounds.len()
    );
    println!(
        "Validated neighborhoods: {}/{}",
        validated_sets,
        neighborhoods.len()
    );
    println!("Stable sections        : {}", section_fingerprints.len());
    println!("Stable texture sources : {}", texture_fingerprints.len());
    println!("Max resident sections  : {}", max_residents);
    println!("Max resident triangles : {}", max_triangles);
    println!("Max resident textures  : {}", max_textures);
    println!("Max decoded RGBA bytes  : {}", max_rgba);
    println!("Elapsed                 : {:.2?}", started.elapsed());

    if !failures.is_empty() {
        println!();
        println!("FAILURES ({})", failures.len());

        for failure in &failures {
            println!("  {}", failure);
        }

        return Err(format!(
            "all-regions validation failed with {} errors",
            failures.len()
        )
        .into());
    }

    println!();
    println!("ALL 255 PRIMARY REGIONS PASS");

    Ok(())
}
