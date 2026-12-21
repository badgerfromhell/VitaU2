use std::env;
use std::fs;

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() < 3 || args.len() > 4 {
        eprintln!(
            "Usage:\n  cargo run --release --bin carprobe -- <TEXTURES.BIN> <GlobalB.lzc> [CAR]"
        );
        std::process::exit(1);
    }

    let textures_path = &args[1];
    let globalb_path = &args[2];

    let car_name = args.get(3).map(String::as_str).unwrap_or("240SX");

    println!("NFSU2 CAR PROBE");
    println!("===============");
    println!();

    println!("Car: {}", car_name);
    println!("Textures: {}", textures_path);
    println!("GlobalB: {}", globalb_path);
    println!();

    // ---------------------------------------------------------
    // LOCAL CAR TEXTURES
    // ---------------------------------------------------------

    let texture_bytes = fs::read(textures_path).expect("Could not read TEXTURES.BIN");

    let entries = gizmo_nfs::Tpk::directory(&texture_bytes).expect("Could not parse TEXTURES.BIN");

    println!("RELEVANT LOCAL TEXTURES");
    println!("=======================");
    println!();

    let mut found = 0usize;

    for entry in &entries {
        let Ok(texture) = gizmo_nfs::Tpk::decode_one(&texture_bytes, entry) else {
            continue;
        };

        let upper = texture.name.to_ascii_uppercase();

        let interesting = upper.contains("DOORLINE")
            || upper.contains("BADGING")
            || upper.contains("HEADLIGHT")
            || upper.contains("BRAKELIGHT")
            || upper.contains("INTERIOR")
            || upper.contains("MISC")
            || upper.contains("TIRE");

        if !interesting {
            continue;
        }

        found += 1;

        println!("{}", texture.name);

        println!("  hash:   0x{:08X}", texture.hash.0);

        println!("  size:   {}x{}", texture.width, texture.height);

        println!("  format: {:?}", texture.source_format);

        println!("  mask:   {}", texture.is_mask());

        println!("  opaque: {} permille", texture.opaque_permille());

        println!();
    }

    println!("Relevant textures: {}", found);

    println!();

    // ---------------------------------------------------------
    // GLOBAL CAR RECORD
    // ---------------------------------------------------------

    let bundle = gizmo_nfs::globalb::install::find(std::path::Path::new(globalb_path))
        .expect("Could not locate GlobalB bundle");

    let globalb =
        gizmo_nfs::globalb::install::read(&bundle).expect("Could not read/decompress GlobalB.lzc");

    let car = gizmo_nfs::globalb::find_car(&globalb, car_name)
        .unwrap_or_else(|| panic!("Could not find car '{}' in GlobalB", car_name));

    println!("GLOBALB CAR RECORD");
    println!("==================");
    println!();

    println!("Name: {}", car.name);
    println!("Manufacturer: {}", car.manufacturer);

    println!("Mass: {:.1} kg", car.mass_kg);

    println!(
        "Body L/W/H: {:.3} / {:.3} / {:.3} m",
        car.handling.body_m[0], car.handling.body_m[1], car.handling.body_m[2]
    );

    println!("Drive to rear: {:.3}", car.handling.rear_drive);

    println!("Steering ratio: {:.3}", car.handling.steer_ratio);

    println!();

    println!("Engine:");
    println!("  idle:     {:.0} rpm", car.handling.engine.idle_rpm);

    println!("  red line: {:.0} rpm", car.handling.engine.red_line_rpm);

    println!("  limiter:  {:.0} rpm", car.handling.engine.limiter_rpm);

    println!();

    println!("Stock gearbox:");

    let gearbox = &car.handling.gearbox[0];

    println!("  gears: {}", gearbox.count);

    println!("  final drive: {:.3}", gearbox.final_drive);

    println!("  reverse: {:.3}", gearbox.reverse);

    for (n, ratio) in gearbox.gears().iter().enumerate() {
        println!("  gear {}: {:.3}", n + 1, ratio);
    }

    println!();
    println!("WHEELS");
    println!("======");
    println!();

    let labels = ["front-left", "front-right", "rear-right", "rear-left"];

    for i in 0..4 {
        let w = car.wheels[i];

        println!("{}", labels[i]);

        println!("  fore/aft:   {:+.4} m", w.fore_aft);

        println!("  lateral:    {:+.4} m", w.lateral);

        println!("  height:     {:+.4} m", w.ride_height);

        println!("  radius:     {:.4} m", w.radius);

        println!("  tyre width: {:.4} m", car.handling.tyre_width_m[i]);

        println!();
    }

    println!("TORQUE CURVE");
    println!("============");
    println!();

    for (rpm, torque) in car.handling.torque_curve() {
        println!("{:7.0} rpm  {:7.2} Nm", rpm, torque);
    }
}
