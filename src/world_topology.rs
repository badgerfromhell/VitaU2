const TOPOLOGY_CHUNK: u32 = 0x8003_4130;

const TOPOLOGY_HEADER: u32 = 0x0003_4131;

pub const GRID_CELL_SIZE: f32 = 32.0;

#[derive(Clone, Copy, Debug)]
pub struct TopologyHeader {
    pub section_number: u32,

    // Provisional interpretation, strongly supported by
    // the observed 32-unit spatial grid.
    pub grid_width_cells: u16,
    pub grid_height_cells: u16,

    pub grid_origin: [f32; 2],

    pub bounds_min: [f32; 4],
    pub bounds_max: [f32; 4],
}

impl TopologyHeader {
    pub fn grid_max(&self) -> [f32; 2] {
        [
            self.grid_origin[0] + self.grid_width_cells as f32 * GRID_CELL_SIZE,
            self.grid_origin[1] + self.grid_height_cells as f32 * GRID_CELL_SIZE,
        ]
    }

    pub fn bounds_inside_grid(&self, epsilon: f32) -> bool {
        let max = self.grid_max();

        self.bounds_min[0] >= self.grid_origin[0] - epsilon
            && self.bounds_min[1] >= self.grid_origin[1] - epsilon
            && self.bounds_max[0] <= max[0] + epsilon
            && self.bounds_max[1] <= max[1] + epsilon
    }
}

fn u16le(data: &[u8], offset: usize) -> Result<u16, String> {
    let b = data
        .get(offset..offset + 2)
        .ok_or_else(|| format!("u16 outside data @ 0x{offset:X}"))?;

    Ok(u16::from_le_bytes([b[0], b[1]]))
}

fn u32le(data: &[u8], offset: usize) -> Result<u32, String> {
    let b = data
        .get(offset..offset + 4)
        .ok_or_else(|| format!("u32 outside data @ 0x{offset:X}"))?;

    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn f32le(data: &[u8], offset: usize) -> Result<f32, String> {
    Ok(f32::from_bits(u32le(data, offset)?))
}

fn find_top_level_chunk(data: &[u8], wanted: u32) -> Result<(usize, usize), String> {
    let mut p = 0usize;

    while p + 8 <= data.len() {
        let id = u32le(data, p)?;

        let size = u32le(data, p + 4)? as usize;

        let payload = p + 8;

        let end = payload
            .checked_add(size)
            .ok_or_else(|| "chunk overflow".to_string())?;

        if end > data.len() {
            return Err(format!("chunk 0x{id:08X} @ 0x{p:X} overruns section"));
        }

        if id == wanted {
            return Ok((payload, size));
        }

        p = end;
    }

    Err(format!("chunk 0x{wanted:08X} not found"))
}

fn find_child_chunk(
    data: &[u8],
    parent_payload: usize,
    parent_size: usize,
    wanted: u32,
) -> Result<(usize, usize), String> {
    let mut p = parent_payload;

    let parent_end = parent_payload
        .checked_add(parent_size)
        .ok_or_else(|| "parent overflow".to_string())?;

    while p + 8 <= parent_end {
        let id = u32le(data, p)?;

        let size = u32le(data, p + 4)? as usize;

        let payload = p + 8;

        let end = payload
            .checked_add(size)
            .ok_or_else(|| "child overflow".to_string())?;

        if end > parent_end {
            return Err(format!("child 0x{id:08X} @ 0x{p:X} overruns topology"));
        }

        if id == wanted {
            return Ok((payload, size));
        }

        p = end;
    }

    Err(format!("child 0x{wanted:08X} not found"))
}

pub fn parse_topology_header(section: &[u8]) -> Result<TopologyHeader, String> {
    let (topology_payload, topology_size) = find_top_level_chunk(section, TOPOLOGY_CHUNK)?;

    let (p, size) = find_child_chunk(section, topology_payload, topology_size, TOPOLOGY_HEADER)?;

    if size < 0x30 {
        return Err(format!("34131 is only 0x{size:X} bytes"));
    }

    Ok(TopologyHeader {
        section_number: u32le(section, p + 0x00)?,

        grid_width_cells: u16le(section, p + 0x04)?,

        grid_height_cells: u16le(section, p + 0x06)?,

        grid_origin: [f32le(section, p + 0x08)?, f32le(section, p + 0x0C)?],

        bounds_min: [
            f32le(section, p + 0x10)?,
            f32le(section, p + 0x14)?,
            f32le(section, p + 0x18)?,
            f32le(section, p + 0x1C)?,
        ],

        bounds_max: [
            f32le(section, p + 0x20)?,
            f32le(section, p + 0x24)?,
            f32le(section, p + 0x28)?,
            f32le(section, p + 0x2C)?,
        ],
    })
}

const SCENERY_CONTAINER: u32 = 0x8003_4100;

const SCENERY_HEADER: u32 = 0x0003_4101;

/// The scenes a stream record's scenery containers install, in the order
/// the record holds them: each `0x80034100` container's `0x34101` header
/// carries its scene's number at `+0x0C` (the word `world::inspect_section`
/// reads). The record's own directory number is not one of them: Region F's
/// `A21` (record number 121) installs scenes 121 and 101, its `B22` (222)
/// only 202, and a camera section's list (`0x34153`) names scenes, not
/// records. Empty for a record with no scenery.
pub fn scenery_scenes(section: &[u8]) -> Vec<i32> {
    let mut scenes = Vec::new();
    let mut p = 0usize;
    while p + 8 <= section.len() {
        let (Ok(id), Ok(size)) = (u32le(section, p), u32le(section, p + 4)) else {
            break;
        };
        let payload = p + 8;
        let Some(end) = payload
            .checked_add(size as usize)
            .filter(|&end| end <= section.len())
        else {
            break;
        };
        if id == SCENERY_CONTAINER {
            if let Ok((header, header_size)) =
                find_child_chunk(section, payload, size as usize, SCENERY_HEADER)
            {
                if let Some(scene) = header_size
                    .checked_sub(0x10)
                    .and_then(|_| u32le(section, header + 0x0C).ok())
                {
                    scenes.push(scene as i32);
                }
            }
        }
        p = end;
    }
    scenes
}
