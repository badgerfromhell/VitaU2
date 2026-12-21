//! Where the bumper and hood views sit on a car, and what of the hood they
//! frame (item 103: the hood view sat too far forward, the hood barely
//! seen; is it placed where the windshield stops, or nearer the bonnet's
//! end towards the bumper?).
//!
//! Prints the car's POVs 2 and 4 out of its record (`car_camera::Views`,
//! the car's model frame: x forward, y left, z up), the model's parts that
//! bound the view (the hood, the windscreen, the body, the front bumper),
//! and for each view where the hood's rear and front edges lie ahead of the
//! eye and below it, and at what vertical field of view the frame's bottom
//! edge first shows each.
//!
//! Usage: hoodview <GLOBALB.BUN> <CARS/<CAR>/GEOMETRY.BIN> <CAR>

#![allow(dead_code)]

#[path = "../car_camera.rs"]
mod car_camera;
#[path = "../car_suspension.rs"]
mod car_suspension;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(globalb), Some(geometry), Some(car)) = (args.get(1), args.get(2), args.get(3)) else {
        eprintln!("usage: hoodview <GLOBALB.BUN> <CARS/<CAR>/GEOMETRY.BIN> <CAR>");
        std::process::exit(2);
    };
    let globalb = std::fs::read(globalb).expect("GLOBALB");
    let views = car_camera::Views::find(&globalb, car).expect("the car's views");
    let bytes = std::fs::read(geometry).expect("the geometry");
    let parts = gizmo_nfs::parse_geometry(&bytes).expect("the car's solids");
    let mut shown = Vec::new();
    for part in &parts {
        let name = part.name.to_ascii_uppercase();
        if [
            "HOOD",
            "WINDOW",
            "WINDSHIELD",
            "BODY",
            "FRONT_BUMPER",
            "ROOF",
            "INTERIOR",
        ]
        .iter()
        .any(|needle| name.contains(needle))
            && !name.ends_with("_B")
            && !name.ends_with("_C")
            && !name.ends_with("_D")
        {
            println!(
                "{:<40} x {:>6.3} .. {:>6.3}  y {:>6.3} .. {:>6.3}  z {:>6.3} .. {:>6.3}",
                part.name,
                part.bbox_min[0],
                part.bbox_max[0],
                part.bbox_min[1],
                part.bbox_max[1],
                part.bbox_min[2],
                part.bbox_max[2]
            );
            shown.push((name, part.bbox_min, part.bbox_max));
        }
    }
    let hood = shown
        .iter()
        .find(|(name, _, _)| name.contains("KIT00_HOOD") || name.ends_with("_HOOD_A"))
        .or_else(|| shown.iter().find(|(name, _, _)| name.contains("HOOD")));
    for pov in [car_camera::BUMPER, car_camera::HOOD] {
        let Some(view) = views.view(pov) else {
            continue;
        };
        println!(
            "POV {pov}: fore {:.3} height {:.3} lateral {:.3} pitch {:.2} degrees down",
            view.fore,
            view.height,
            view.lateral,
            view.pitch.to_degrees()
        );
        if let Some((name, low, high)) = hood {
            // The hood's top at its rear and front edges, straight ahead.
            for (edge, x) in [("rear", low[0]), ("front", high[0])] {
                let ahead = x - view.fore;
                let below = view.height - high[2];
                let angle = (below.atan2(ahead)).to_degrees() - view.pitch.to_degrees();
                println!(
                    "  {name} {edge} edge: {ahead:.2} m ahead, {below:.2} m below the eye: \
                     {angle:.1} degrees under the view's axis, so framed from {:.1} degrees \
                     of vertical field",
                    2.0 * angle
                );
            }
        }
    }
    // The runtime's 64.4 degrees; the original's 71.52 held as 78.67 across,
    // at 960 by 544 49.8 high (FOLLOWUP.md 2.3).
    println!("fields of view: the runtime 64.4 degrees high, the original 49.8 at 960 x 544");
}
