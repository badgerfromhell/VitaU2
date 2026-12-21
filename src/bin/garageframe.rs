//! Where each garage view puts its part in the frame (item 65): the part's
//! box out of the car's own geometry, turned on the turntable to the view's
//! angle, stood at the set's origin (where the runtime stood it until
//! 2026-09-28) or on `DISC01` (`0x7F45AC`, `garage_camera::CAR_SPOT`: the
//! original's), and projected through the view's eye, look-at and field of
//! view at the Vita's 960 by 544. Prints the part's centre and extent in
//! the frame, -1 to 1 edge to edge: at the origin most parts' centres lie
//! past an edge (the 240SX's hood 2.35 half-heights down, its engine 4.67),
//! on the disc every one inside.
//!
//! Usage: garageframe <CARS/<CAR>/GEOMETRY.BIN> <CAR>

#![allow(dead_code)]

#[path = "../garage_views.rs"]
mod garage_views;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(path), Some(car)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: garageframe <CARS/<CAR>/GEOMETRY.BIN> <CAR>");
        std::process::exit(2);
    };
    let bytes = std::fs::read(path).expect("the geometry");
    let parts = gizmo_nfs::parse_geometry(&bytes).expect("the car's solids");
    let find = |suffix: &str| -> Option<([f32; 3], [f32; 3])> {
        let name = format!("{car}_{suffix}");
        let part = parts
            .iter()
            .find(|part| part.name.eq_ignore_ascii_case(&name))?;
        Some((part.bbox_min, part.bbox_max))
    };
    // The model's origin over the disc: the wheels' radius less their ride
    // height, as the runtime stands a car (the 240SX's 0.314 and 0.080).
    let lift = 0.234;
    let wheel = ([1.08, -0.82 - 0.1, -0.23], [1.70, -0.82 + 0.1, 0.39]);
    let rows: Vec<(u32, &str, Option<([f32; 3], [f32; 3])>)> = vec![
        (1, "front bumper", find("KIT00_FRONT_BUMPER_A")),
        (2, "rear bumper", find("KIT00_REAR_BUMPER_A")),
        (11, "skirt", find("KIT00_SKIRT_A")),
        (
            12,
            "spoiler",
            Some(([-1.96, -0.58, 0.70], [-1.71, 0.58, 0.77])),
        ),
        (6, "wide body", find("KIT00_BODY_A")),
        (9, "hood", find("KIT00_HOOD_A")),
        (7, "roof", find("KIT00_ROOF_A")),
        (29, "front wheel", Some(wheel)),
        (13, "engine", find("KIT00_ENGINE_A")),
        (15, "brakelight", find("KIT00_BRAKELIGHT_A")),
        (34, "trunk audio", find("KIT00_TRUNK_AUDIO_A")),
        (27, "front brake", Some(wheel)),
        (55, "left door", find("KIT00_DOOR_LEFT_A")),
        (56, "right door", find("KIT00_DOOR_RIGHT_A")),
        (0, "default: body", find("KIT00_BODY_A")),
    ];
    for (slot, label, part) in rows {
        let Some((low, high)) = part else {
            println!("{slot:>3} {label:<14} no part");
            continue;
        };
        let view = garage_views::lookup(0, false, slot, None).unwrap_or(garage_views::DEFAULT[0]);
        let mut line = format!("{slot:>3} {label:<14}");
        for (place, spot) in [("origin", [0.0, 0.0]), ("disc", [0.0, 5.4])] {
            let frame = frame_of(&view, spot, lift, low, high);
            line += &format!(
                "  {place}: centre ({:+.2}, {:+.2}) x {:+.2}..{:+.2} y {:+.2}..{:+.2}",
                frame.0[0], frame.0[1], frame.1[0], frame.2[0], frame.1[1], frame.2[1]
            );
        }
        println!("{line}");
    }
}

/// The part's centre, and its box's lowest and highest corner, on screen.
fn frame_of(
    view: &garage_views::View,
    spot: [f32; 2],
    lift: f32,
    low: [f32; 3],
    high: [f32; 3],
) -> ([f32; 2], [f32; 2], [f32; 2]) {
    let (sin, cos) = view.turntable.to_radians().sin_cos();
    let place = |p: [f32; 3]| {
        [
            spot[0] + cos * p[0] - sin * p[1],
            spot[1] + sin * p[0] + cos * p[1],
            0.16 + lift + p[2],
        ]
    };
    let forward = normalise(sub(view.look, view.eye));
    let right = normalise(cross(forward, [0.0, 0.0, 1.0]));
    let up = cross(right, forward);
    let width = (view.fov * 78.67 / 71.52).to_radians();
    let half_x = (width * 0.5).tan();
    let half_y = half_x * 544.0 / 960.0;
    let project = |p: [f32; 3]| {
        let d = sub(p, view.eye);
        let depth = dot(d, forward).max(0.01);
        [dot(d, right) / depth / half_x, dot(d, up) / depth / half_y]
    };
    let centre = project(place(std::array::from_fn(|axis| {
        0.5 * (low[axis] + high[axis])
    })));
    let mut min = [f32::MAX; 2];
    let mut max = [f32::MIN; 2];
    for corner in 0..8 {
        let p = [
            if corner & 1 == 0 { low[0] } else { high[0] },
            if corner & 2 == 0 { low[1] } else { high[1] },
            if corner & 4 == 0 { low[2] } else { high[2] },
        ];
        let s = project(place(p));
        for axis in 0..2 {
            min[axis] = min[axis].min(s[axis]);
            max[axis] = max[axis].max(s[axis]);
        }
    }
    (centre, min, max)
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalise(a: [f32; 3]) -> [f32; 3] {
    let length = dot(a, a).sqrt().max(1e-6);
    [a[0] / length, a[1] / length, a[2] / length]
}
