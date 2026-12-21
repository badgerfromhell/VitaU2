//! Does `world_anim` read a region's animated scene the way the research
//! did, and does frame 0 of every part land on its rest matrix?
//!
//! The research scripts (`tools/research-anim-light/`) counted 45
//! placements of 23 trees, 59 nodes (23 roots, 36 parts), 36 banks and 102
//! tracks, 1,673 quaternion keys with norms 0.9972 to 1.0029, and no
//! key-timed track. This reads the same through the runtime's own decoder,
//! then checks each part's pose at frame 0 against its node's rest matrix -
//! which pins the matrix convention, the bone order and the channel lookup
//! at once - and prints every placement with its cycle.
//!
//! **What it found**: frame 0 lands on the rest matrix to within 0.004 for
//! the doors, the trains, the bridge spotlight, the sails and plane 88. It
//! does not for parts whose tracks scale a bone: where bone 1 is scaled
//! (planes 85 and 87, the crane arms and cab) the rest translation is the
//! pose's divided by the scale, and where bone 0 is (planes 86 and 89, the
//! vista spotlights 98 and 99) the rest leaves the scale out; the q-only
//! `Vista_Spotlight_97` has no translation to pose at all. The static copies
//! stand at `rest * placement` with the pose's rotation and scale, so the
//! runtime measures a part's motion from the copy's own transform
//! (`CookedAnimPart::motion`) and never from the rest matrix. The original
//! never draws the copies, so none of it shows there.
//!
//! **L4RB** (group 55): 7 placements of 7 trees, 35 nodes (7 roots, 28
//! parts), 28 banks, 84 tracks, 0 unread, 7 running: six jumbo planes and
//! `ANM_DragTrams_1a_DW_84`'s 22 cars, 101 frames each, whose `_q` and `_t`
//! are node type 0 and `_s` type 2; 2,468 quaternion keys, norms 0.9997 to
//! 1.0002; the cars' frame 0 on their rest matrices (the worst part is a
//! plane's, 0.053).
//!
//! Usage:
//!   worldanim <TRACKS/L4RA.BUN | TRACKS/L4RB.BUN>
//!   WORLDANIM_PARTS=1 worldanim <TRACKS/L4RA.BUN>   every part, and the pose
//!                                                   against the rest where they differ

#![allow(dead_code)]

#[path = "../world_anim.rs"]
mod world_anim;

use std::collections::BTreeMap;

fn main() -> Result<(), String> {
    let path = std::env::args()
        .nth(1)
        .ok_or("usage: worldanim <TRACKS/L4RA.BUN>")?;
    let bytes = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
    let scene = world_anim::Scene::parse(&bytes)?;
    let roots = scene.nodes.iter().filter(|node| node.is_root()).count();
    println!(
        "{} placements, {} trees, {} nodes ({} roots, {} parts), {} banks, {} tracks, {} key-timed",
        scene.placements.len(),
        scene.trees.len(),
        scene.nodes.len(),
        roots,
        scene.nodes.len() - roots,
        scene.banks,
        scene.tracks.len(),
        scene.timed_tracks
    );
    println!(
        "{} running, {} unread{}",
        scene.placements.iter().filter(|p| p.runs()).count(),
        scene.unread,
        scene
            .first_unread
            .as_ref()
            .map(|first| format!(", the first {first}"))
            .unwrap_or_default()
    );

    // Quaternion keys and their norms, for every delta-quaternion track.
    let (mut keys, mut low, mut high) = (0usize, f32::MAX, f32::MIN);
    for track in scene.tracks.values() {
        let mut by_bone = BTreeMap::<usize, Vec<&world_anim::Series>>::new();
        for (index, series) in &track.components {
            if matches!(index % 12, 4..=7) {
                by_bone.entry(index / 12).or_default().push(series);
            }
        }
        for components in by_bone.values() {
            if components.len() != 4 {
                continue;
            }
            let lengths = components
                .iter()
                .map(|series| match series {
                    world_anim::Series::Keys(keys) => keys.len(),
                    world_anim::Series::Constant(_) => 1,
                })
                .max()
                .unwrap_or(0);
            for key in 0..lengths {
                let value = |series: &world_anim::Series| match series {
                    world_anim::Series::Keys(keys) => keys[key.min(keys.len() - 1)],
                    world_anim::Series::Constant(value) => *value,
                };
                let norm = components
                    .iter()
                    .map(|series| value(series).powi(2))
                    .sum::<f32>()
                    .sqrt();
                keys += 1;
                low = low.min(norm);
                high = high.max(norm);
            }
        }
    }
    println!("{keys} quaternion keys, norms {low:.4} to {high:.4}");

    // Frame 0 against the rest matrix, part by part.
    let mut worst = (0.0f32, String::new());
    let mut missing = 0usize;
    for (index, node) in scene.nodes.iter().enumerate() {
        if node.is_root() {
            continue;
        }
        let tracks = scene.node_tracks(index);
        let wanted = node.channels.count_ones() as usize;
        if tracks.len() != wanted {
            missing += 1;
            println!(
                "  node {:08x}: {} of its {} channels' tracks found",
                node.hash,
                tracks.len(),
                wanted
            );
        }
        let pose = scene.part_local(index, 0.0);
        let error = pose
            .iter()
            .flatten()
            .zip(node.rest.iter().flatten())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        if std::env::var("WORLDANIM_PARTS").is_ok() {
            let name = ["_t", "_q", "_s"]
                .iter()
                .find_map(|suffix| {
                    scene
                        .track_names
                        .get(&world_anim::hash_continue(node.anim, suffix))
                })
                .cloned()
                .unwrap_or_default();
            println!("  part {name:<56} error {error:10.4}");
            if error > 0.01 {
                println!("     rest  {:?}", node.rest);
                println!("     pose0 {:?}", pose);
                let components = scene
                    .node_tracks(index)
                    .iter()
                    .flat_map(|track| track.components.iter().map(|(i, _)| *i))
                    .collect::<Vec<_>>();
                println!("     writes {components:?}");
            }
        }
        if error > worst.0 {
            let name = ["_t", "_q", "_s"]
                .iter()
                .find_map(|suffix| {
                    scene
                        .track_names
                        .get(&world_anim::hash_continue(node.anim, suffix))
                })
                .cloned()
                .unwrap_or_else(|| format!("{:08x}", node.anim));
            worst = (error, name);
        }
    }
    println!(
        "frame 0 against the rest matrix: worst {:.5} ({}); {missing} parts short of a track",
        worst.0, worst.1
    );

    println!("placements:");
    for (index, placement) in scene.placements.iter().enumerate() {
        let parts = scene.parts(index);
        let frames = scene.tree_frames(placement.tree);
        let group = parts
            .first()
            .and_then(|&node| {
                ["_t", "_q", "_s"].iter().find_map(|suffix| {
                    scene
                        .track_names
                        .get(&world_anim::hash_continue(scene.nodes[node].anim, suffix))
                })
            })
            .map(|name| name.split("_X").next().unwrap_or(name).to_string())
            .unwrap_or_default();
        let speed = placement.speed();
        let at = placement.matrix[3];
        println!(
            "  {:>2} {:<28} parts {} frames {:>3} speed {:.2} cycle {:>6.1} s delays {:.0}/{:.0} s {} at ({:.1}, {:.1}, {:.1})",
            index,
            group,
            parts.len(),
            frames,
            speed,
            frames as f32 / (world_anim::FRAMES_PER_SECOND * speed),
            placement.start_delay / speed,
            placement.cycle_delay / speed,
            if placement.runs() { "runs" } else { "door" },
            at[0],
            at[1],
            at[2]
        );
    }
    Ok(())
}
