//! What an opponent car costs the heap: the question of item 160's
//! `OpponentCar`. A car loaded as the player's is (`PlayerCar`) reads its
//! whole geometry file and keeps its decoded parts for the shops' previews;
//! an opponent keeps what the draw and the mover read and lets the rest go.
//! This loads each car's source and stock model under a counting allocator
//! and prints, per car: the files' sizes, the heap the read holds, the
//! heap's peak while the model is built, what the built model (its triangles
//! and decoded textures) holds once the source is dropped, and the RGBA
//! bytes its textures take on the GPU (`upload_car_texture` uploads them
//! uncompressed, four bytes a texel).
//!
//! Host numbers: this heap's pointers are eight bytes where the Vita's are
//! four, so a structure of pointers is up to a third smaller there; flat
//! `f32` arrays are the same.
//!
//! Usage: `opponentcost [CAR ...]` (every car with a folder and a record,
//! else); run from the repository root, reading `nfsu2/`.

#![allow(dead_code)]

#[path = "../car_body.rs"]
mod car_body;
#[allow(dead_code)]
#[path = "../car_carbon.rs"]
mod car_carbon;
#[allow(dead_code)]
#[path = "../car_damage.rs"]
mod car_damage;
#[path = "../car_decals.rs"]
mod car_decals;
#[allow(dead_code)]
#[path = "../car_hood.rs"]
mod car_hood;
#[path = "../car_hull.rs"]
#[allow(dead_code)]
mod car_hull;
#[path = "../car_light.rs"]
#[allow(dead_code)]
mod car_light;
#[allow(dead_code)]
#[path = "../car_lod.rs"]
mod car_lod;
#[path = "../car_markers.rs"]
mod car_markers;
#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../car_openings.rs"]
#[allow(dead_code)]
mod car_openings;
#[path = "../car_paint.rs"]
mod car_paint;
#[path = "../car_parts_db.rs"]
mod car_parts_db;
#[allow(dead_code)]
#[path = "../car_rating.rs"]
mod car_rating;
#[path = "../car_rims.rs"]
mod car_rims;
#[path = "../car_suspension.rs"]
mod car_suspension;
#[path = "../car_trunk_audio.rs"]
#[allow(dead_code)]
mod car_trunk_audio;
#[path = "../car_vinyls.rs"]
mod car_vinyls;
#[path = "../geometry_pieces.rs"]
mod geometry_pieces;
#[allow(dead_code)]
#[path = "../language.rs"]
mod language;
#[path = "../player_car.rs"]
mod player_car;
#[path = "../shop_prices.rs"]
mod shop_prices;
#[path = "../sky.rs"]
#[allow(dead_code)]
mod sky;
#[allow(dead_code)]
#[path = "../world_anim.rs"]
mod world_anim;
#[path = "../world_texture_decode.rs"]
#[allow(dead_code)]
mod world_texture_decode;
#[path = "../world_tpk.rs"]
#[allow(dead_code)]
mod world_tpk;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The heap's live bytes and the most it has held since the last reset.
struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = System.alloc(layout);
        if !pointer.is_null() {
            let live = LIVE.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
            PEAK.fetch_max(live, Ordering::Relaxed);
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        System.dealloc(pointer, layout);
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let moved = System.realloc(pointer, layout, new_size);
        if !moved.is_null() {
            if new_size >= layout.size() {
                let live = LIVE.fetch_add(new_size - layout.size(), Ordering::Relaxed) + new_size
                    - layout.size();
                PEAK.fetch_max(live, Ordering::Relaxed);
            } else {
                LIVE.fetch_sub(layout.size() - new_size, Ordering::Relaxed);
            }
        }
        moved
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn live() -> usize {
    LIVE.load(Ordering::Relaxed)
}

/// Starts a peak measurement from the heap's present state.
fn reset_peak() {
    PEAK.store(live(), Ordering::Relaxed);
}

fn peak() -> usize {
    PEAK.load(Ordering::Relaxed)
}

fn mib(bytes: usize) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn main() {
    let root = "nfsu2";
    let globalb = std::fs::read(format!("{root}/GLOBAL/GLOBALB.BUN")).expect("GLOBALB.BUN");
    let wanted: Vec<String> = std::env::args().skip(1).collect();
    let names: Vec<String> = if wanted.is_empty() {
        car_suspension::player_car_names(&globalb)
            .into_iter()
            .map(|(_, name)| name)
            .filter(|name| {
                std::path::Path::new(&format!("{root}/CARS/{name}/GEOMETRY.BIN")).exists()
            })
            .collect()
    } else {
        wanted
    };
    println!(
        "{:<11} {:>9} {:>9} {:>9} {:>9} {:>9} {:>9} {:>9} {:>8} {:>7}",
        "car",
        "geom MiB",
        "tex MiB",
        "read held",
        "build pk",
        "model",
        "rgba MiB",
        "tris",
        "textures",
        "batches"
    );
    let mut worst = (0usize, String::new());
    let mut totals = (0usize, 0usize, 0usize);
    for name in &names {
        let geometry = format!("{root}/CARS/{name}/GEOMETRY.BIN");
        let textures = format!("{root}/CARS/{name}/TEXTURES.BIN");
        let sizes = (
            std::fs::metadata(&geometry).map_or(0, |meta| meta.len() as usize),
            std::fs::metadata(&textures).map_or(0, |meta| meta.len() as usize),
        );
        let base = live();
        reset_peak();
        let mut source = match player_car::CarSource::read(&geometry, &textures, &globalb, name) {
            Ok(source) => source,
            Err(error) => {
                println!("{name:<11} read failed: {error}");
                continue;
            }
        };
        let read_held = live() - base;
        let read_peak = peak() - base;
        source.release_caches();
        reset_peak();
        let built = live();
        let asset = match source.build(&car_body::Fitted::default()) {
            Ok(asset) => asset,
            Err(error) => {
                println!("{name:<11} build failed: {error}");
                continue;
            }
        };
        let build_peak = peak() - base;
        // The model held with the source dropped: what a `PlayerCar` keeps
        // beside its source, and what an opponent keeps none of.
        drop(source);
        let model = live() - base;
        let rgba: usize = asset
            .textures
            .iter()
            .map(|texture| texture.width as usize * texture.height as usize * 4)
            .sum();
        let batches = asset
            .body_model
            .iter()
            .chain(&asset.wheel_model)
            .map(|triangle| triangle.texture)
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        println!(
            "{name:<11} {:>9.2} {:>9.2} {:>9.2} {:>9.2} {:>9.2} {:>9.2} {:>9} {:>8} {:>7}",
            mib(sizes.0),
            mib(sizes.1),
            mib(read_held),
            mib(build_peak.max(read_peak)),
            mib(model),
            mib(rgba),
            asset.body_triangles + asset.wheel_triangles,
            asset.textures.len(),
            batches,
        );
        let _ = built;
        if build_peak.max(read_peak) > worst.0 {
            worst = (build_peak.max(read_peak), name.clone());
        }
        totals.0 += read_held;
        totals.1 += model;
        totals.2 += rgba;
        drop(asset);
    }
    let cars = names.len().max(1);
    println!(
        "\nmean over {cars} cars: the read holds {:.2} MiB, the built model {:.2} MiB, the textures {:.2} MiB of RGBA; \
         the worst peak while one loads is {:.2} MiB ({}).",
        mib(totals.0 / cars),
        mib(totals.1 / cars),
        mib(totals.2 / cars),
        mib(worst.0),
        worst.1
    );
}
