//! Does the car geometry parser read `InGameCommon.bun`'s solid list, and
//! what is the GPS arrow (`MARKER_GPS_AID`, `0x43825817`) in it: its
//! materials, its vertex colours, and what its two textures look like?
//!
//! Research note O5c (`tools/research-open/OPEN.md`): 158 vertices, 82
//! triangles, two materials, `ARROW_MARKERA` (128 x 256 DXT1) and
//! `SFX_NEONBARA` (64 x 64 DXT3).
//!
//! Usage: gpsmarkerprobe <InGameCommon.bun>

#[allow(dead_code)]
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[allow(dead_code)]
#[path = "../world_tpk.rs"]
mod world_tpk;

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("Usage: gpsmarkerprobe <InGameCommon.bun>");
    let bytes = std::fs::read(&path).expect("read");
    let parts = gizmo_nfs::parse_geometry(&bytes).expect("parse");
    println!("{} parts", parts.len());
    for part in &parts {
        println!(
            "{:32} vertices {:5} indices {:5} materials {:?} colours {} uvs {}",
            part.name,
            part.positions.len(),
            part.indices.len(),
            part.materials
                .iter()
                .map(|m| (format!("{:08X}", m.hash.0), m.index_offset, m.index_count))
                .collect::<Vec<_>>(),
            part.colours.len(),
            part.uvs.len()
        );
    }
    let Some(arrow) = parts
        .iter()
        .find(|part| part.name.eq_ignore_ascii_case("MARKER_GPS_AID"))
    else {
        return;
    };
    // Its vertex colours, each distinct one and how many vertices carry it.
    let mut colours = std::collections::BTreeMap::<[u8; 4], usize>::new();
    for colour in &arrow.colours {
        *colours.entry(*colour).or_default() += 1;
    }
    println!("MARKER_GPS_AID vertex colours (as stored): {colours:?}");
    let (lo, hi) = arrow
        .positions
        .iter()
        .fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), p| {
            (
                std::array::from_fn(|k| lo[k].min(p[k])),
                std::array::from_fn(|k| hi[k].max(p[k])),
            )
        });
    println!("MARKER_GPS_AID bounds {lo:?} to {hi:?}");
    // Each texture's mean colour over its opaque texels, and its alpha.
    let packs = vec![bytes.clone()];
    for material in &arrow.materials {
        let hash = material.hash.0;
        let Some(texture) = world_texture_decode::find_in_packs(&packs, hash) else {
            println!("{hash:08X}: not in the bundle's packs");
            continue;
        };
        let (mut sum, mut n, mut alpha) = ([0f64; 3], 0usize, 0f64);
        for pixel in texture.rgba.chunks_exact(4) {
            alpha += f64::from(pixel[3]);
            if pixel[3] > 16 {
                for k in 0..3 {
                    sum[k] += f64::from(pixel[k]);
                }
                n += 1;
            }
        }
        let count = (texture.rgba.len() / 4).max(1) as f64;
        println!(
            "{hash:08X} {} {}x{} {:?}: mean rgb over {n} texels {:.0} {:.0} {:.0}, mean alpha {:.0}",
            texture.name,
            texture.width,
            texture.height,
            texture.format,
            sum[0] / n.max(1) as f64,
            sum[1] / n.max(1) as f64,
            sum[2] / n.max(1) as f64,
            alpha / count
        );
    }
}
