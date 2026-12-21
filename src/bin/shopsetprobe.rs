//! Where a shop set's solids stand (item 65): each solid's name, its box and
//! its transform, out of `FRONTEND/PLATFORMS/<name>.BIN`, to tell where the
//! original's car stands against the camera's views (`garage_views`).
//!
//! Usage: shopsetprobe <FRONTEND/PLATFORMS/PartsShop01.BIN>

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: shopsetprobe <FRONTEND/PLATFORMS/<name>.BIN>");
        std::process::exit(2);
    };
    let bytes = std::fs::read(&path).expect("the set");
    let parts = gizmo_nfs::parse_geometry(&bytes).expect("the set's solids");
    for part in &parts {
        let centroid = gizmo_nfs::placement::part_centroid(part);
        let apply = gizmo_nfs::placement::should_place(&part.transform, &centroid);
        let mut low = [f32::MAX; 3];
        let mut high = [f32::MIN; 3];
        for &point in &part.positions {
            let placed = gizmo_nfs::placement::place_point(&part.transform, point, apply);
            for axis in 0..3 {
                low[axis] = low[axis].min(placed[axis]);
                high[axis] = high[axis].max(placed[axis]);
            }
        }
        println!(
            "{:<24} placed {:?} to {:?} (box {:?} to {:?}) placed={apply} transform {:?}",
            part.name,
            low.map(|v| (v * 100.0).round() / 100.0),
            high.map(|v| (v * 100.0).round() / 100.0),
            part.bbox_min.map(|v| (v * 100.0).round() / 100.0),
            part.bbox_max.map(|v| (v * 100.0).round() / 100.0),
            part.transform,
        );
    }
}
