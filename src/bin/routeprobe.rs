#[path = "../route_network.rs"]
mod route_network;

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = env::args()
        .nth(1)
        .ok_or("Usage: routeprobe <TRACKS/ROUTESL4RA/RoutesFreeRoam.bin>")?;
    let data = fs::read(&path)?;
    let network = route_network::parse_route_network(&data)?;
    let (min, max) = network.bounds().ok_or("route network has no points")?;
    let mut names = BTreeMap::<String, (usize, usize)>::new();
    let mut route_keys = BTreeSet::<(u32, u16)>::new();
    let mut points_outside_header_bounds = 0usize;

    for route in &network.routes {
        let entry = names.entry(route.name.clone()).or_default();
        entry.0 += 1;
        entry.1 += route.points.len();
        route_keys.insert((route.district, route.route_id));

        points_outside_header_bounds += route
            .points
            .iter()
            .filter(|point| {
                point.position[0] < route.bounds_min[0] - 0.01
                    || point.position[1] < route.bounds_min[1] - 0.01
                    || point.position[0] > route.bounds_max[0] + 0.01
                    || point.position[1] > route.bounds_max[1] + 0.01
            })
            .count();
    }

    println!("NFSU2 FREE ROAM ROUTE PROBE");
    println!("===========================");
    println!("File: {path}");
    println!("Route records: {}", network.routes.len());
    println!("Route points:  {}", network.total_points());
    println!("Route keys:    {} district/id pairs", route_keys.len());
    println!(
        "Bounds check:  {} points outside record bounds",
        points_outside_header_bounds
    );
    println!(
        "World bounds:  ({:.2}, {:.2}) to ({:.2}, {:.2})",
        min[0], min[1], max[0], max[1]
    );
    println!();
    println!("NAMED ROUTE GROUPS");
    println!("==================");
    for (name, (routes, points)) in names {
        println!("{name:<20} {routes:>4} records  {points:>5} points");
    }

    Ok(())
}
