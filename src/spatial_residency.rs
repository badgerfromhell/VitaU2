use crate::track_streamer::{TrackStreamer, TrackStreamerRecord};

use crate::world_topology::{self, TopologyHeader};

#[derive(Clone, Copy, Debug)]
struct Rect {
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
}

impl Rect {
    fn expanded(self, margin: f32) -> Self {
        let margin = margin.max(0.0);

        Self {
            min_x: self.min_x - margin,
            min_y: self.min_y - margin,
            max_x: self.max_x + margin,
            max_y: self.max_y + margin,
        }
    }
}

fn tight_rect(h: &TopologyHeader) -> Rect {
    Rect {
        min_x: h.bounds_min[0],
        min_y: h.bounds_min[1],
        max_x: h.bounds_max[0],
        max_y: h.bounds_max[1],
    }
}

fn intersects(a: Rect, b: Rect) -> bool {
    a.max_x >= b.min_x && b.max_x >= a.min_x && a.max_y >= b.min_y && b.max_y >= a.min_y
}

pub fn tight_overlap_residents<'a>(
    directory: &'a TrackStreamer,
    stream: &[u8],
    target_index: usize,
) -> Result<Vec<&'a TrackStreamerRecord>, String> {
    overlap_residents_with_margin(directory, stream, target_index, 0.0)
}

pub fn overlap_residents_with_margin<'a>(
    directory: &'a TrackStreamer,
    stream: &[u8],
    target_index: usize,
    margin: f32,
) -> Result<Vec<&'a TrackStreamerRecord>, String> {
    let target = directory
        .record(target_index)
        .ok_or_else(|| format!("target record {} missing", target_index))?;

    let target_slice = target.stream_slice(stream)?;

    let target_header = world_topology::parse_topology_header(target_slice)?;

    let target_rect = tight_rect(&target_header).expanded(margin);

    let mut residents = Vec::new();

    // Phase-1 census established records
    // 26..280 as the 255 primary sections.
    for index in 26usize..=280 {
        let record = directory
            .record(index)
            .ok_or_else(|| format!("primary record {} missing", index))?;

        if index == target_index {
            residents.push(record);
            continue;
        }

        let slice = record.stream_slice(stream)?;

        let header = world_topology::parse_topology_header(slice)?;

        if intersects(target_rect, tight_rect(&header)) {
            residents.push(record);
        }
    }

    Ok(residents)
}
