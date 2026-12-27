const TOPOLOGY_CHUNK: u32 = 0x8003_4130;

const COLLISION_POLYGONS: u32 = 0x0003_4134;

const COLLISION_REFERENCES: u32 = 0x0003_4136;

const COLLISION_GRID: u32 = 0x0003_4137;

const POLYGON_SIZE: usize = 0x20;

/// How the 24 bytes of vertex data in a 0x34134 polygon are arranged.
///
/// A polygon is 32 bytes: eight of surface/flags/material/unknown and then
/// twelve `i16` at 1/8 of a world unit. Twelve values for four corners in
/// three axes fits two arrangements equally well on size alone, and the
/// original tools are not here to ask, so the choice is settled against the
/// game's own spatial grid by `collisionlayout`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VertexLayout {
    /// X for all four corners, then Y for all four, then Z for all four.
    AxisMajor,
    /// x, y, z for the first corner, then the second, and so on.
    VertexMajor,
}

impl VertexLayout {
    /// Byte offset of one coordinate within the 24-byte vertex block.
    fn offset(self, vertex: usize, axis: usize) -> usize {
        match self {
            Self::AxisMajor => axis * 8 + vertex * 2,
            Self::VertexMajor => vertex * 6 + axis * 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CollisionPolygon {
    /// `+0x00`: the race barrier group (low byte) and the bounds' corner
    /// picks (high byte, `0x5D7F10`).
    pub surface: u16,
    /// `+0x02`: the surface's index into the surface table (low byte, the
    /// wheel's `+0x114`, `car_surface`) and the polygon's flags (high byte).
    pub flags: u16,
    /// `+0x04`: not a material but the heights' base, whole metres, signed
    /// (`0x5D2CC0`); kept under its old name.
    pub material: u16,
    pub unknown: u16,
    pub vertices: [[f32; 3]; 4],
}

impl CollisionPolygon {
    pub fn triangles(&self) -> impl Iterator<Item = [[f32; 3]; 3]> {
        let first = [self.vertices[0], self.vertices[1], self.vertices[2]];

        let second = [self.vertices[0], self.vertices[2], self.vertices[3]];

        [first, second].into_iter().filter(|triangle| {
            triangle[0] != triangle[1] && triangle[0] != triangle[2] && triangle[1] != triangle[2]
        })
    }

    /// Collision records carrying the original 0x0200 bit are the walls
    /// extruded through most or all of the world height (commonly
    /// -4064..4064), which this runtime does not take as they stand.
    ///
    /// *Corrected 2026-09-30*: this said 0x0200 marks route/stream barriers.
    /// The original's rule is the first byte, the polygon's barrier group in
    /// the region's `0x3412F`: the collision and surface queries (`0x5E0D30`,
    /// `0x5E72E0`) take a polygon when that byte is 0 or its group is on,
    /// and only race setup turns groups on (`BARRIERS_<track>`,
    /// `PLAYER_BARRIERS_<track>`, `BARRIERS_CAREER<stage>`;
    /// `tools/research-races/RACES.md` R2, `barriergroups`). In Bayview all
    /// 12,049 grouped polygons carry 0x0200, so this drops every race
    /// barrier; it also drops 27,438 of group 0 the original always takes:
    /// the fences (`original_barriers` stands them again), the kerb lines
    /// `0x1214` and the lamp posts' prisms `0x121A`.
    ///
    /// *Corrected the same day, later*: with the heights decoded as
    /// `0x5D2CC0` decodes them, the "kerb lines" are the original's solid
    /// walls (surface 20, `SOLID_WALL`): 4,156 in group 0 in Bayview, 1 m to
    /// over 8 m tall, standing on the ground, and a free-roam route crosses
    /// only 7 at its own height (a construction barrier, route chords
    /// through a tunnel's wall; `wallprobe`). The ±4,064 m "extrusion" was
    /// the misread too: the fences reach ±127 m of their base.
    /// [`Self::supplies_free_roam_chassis_wall`] takes them.
    pub fn visible_in_free_roam(&self) -> bool {
        self.flags & 0x0200 == 0
    }

    /// The original data's 0x0800 class contains upright collision skirts at
    /// section/route partitions. They remain useful as support geometry, but
    /// using their vertical faces as permanent free-roam chassis walls creates
    /// blockers with no matching rendered surface (confirmed in C34 and R34).
    /// Visible structural geometry supplies the actual building/rail/prop wall
    /// at those locations.
    pub fn supplies_free_roam_body_collision(&self) -> bool {
        self.visible_in_free_roam() && self.flags & 0x0800 == 0
    }

    /// The decoded visual world is the authoritative chassis wall source.
    /// Original topology remains authoritative for tyre/support contact, but
    /// its upright faces also contain invisible section shells and route
    /// boundaries across several flag groups (0x0800 and measured 0x0101).
    /// Keeping the two roles separate removes those blockers without opening
    /// visible buildings, rails, fences, or props.
    ///
    /// *2026-09-30*: except the original's own solid walls, flags `0x1214`
    /// in group 0 (see [`Self::visible_in_free_roam`]), which the original
    /// always stands and which close gaps the drawn world leaves, such as
    /// record 276's stone wall under the freeway (item 106): a terrain face
    /// with ground on one side only, and one of these along it from -1.1 m
    /// to 3.3 m.
    ///
    /// *2026-12-25*: and every other wall of its kind the original always
    /// stands: flags `0x02` without the fence's `0x04`, group 0, whatever
    /// surface it is of. Beside the solid walls those are the posts: the
    /// street lights', the gas pumps' and the traffic lights' prisms
    /// (surface 26, `0x121A`), the park lamps, palms and planters
    /// (`0x1200`), the cement and construction trucks (`0x121C`) and a few
    /// faces of terrain (`0x1201`), 370 posts in Bayview. The drawn world's
    /// walls stood in for 298 of them until those walls were switched off
    /// for every car (2026-12-11), and then no car met one.
    pub fn supplies_free_roam_chassis_wall(&self) -> bool {
        self.flags & 0x0600 == 0x0200 && self.surface & 0xFF == 0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CollisionReference {
    pub polygon_index: u16,
    pub flags: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CollisionGridCell {
    pub reference_start: u16,
    pub reference_count: u16,
}

#[derive(Debug)]
pub struct WorldCollision {
    pub polygons: Vec<CollisionPolygon>,
    pub references: Vec<CollisionReference>,
    pub grid: Vec<CollisionGridCell>,
}

fn u16le(data: &[u8], offset: usize) -> Result<u16, String> {
    let bytes = data
        .get(offset..offset + 2)
        .ok_or_else(|| format!("u16 outside collision data @ 0x{offset:X}"))?;

    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn u32le(data: &[u8], offset: usize) -> Result<u32, String> {
    let bytes = data
        .get(offset..offset + 4)
        .ok_or_else(|| format!("u32 outside collision data @ 0x{offset:X}"))?;

    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn find_chunk(
    data: &[u8],
    start: usize,
    end: usize,
    wanted: u32,
) -> Result<(usize, usize), String> {
    let mut position = start;

    while position + 8 <= end {
        let id = u32le(data, position)?;
        let size = u32le(data, position + 4)? as usize;
        let payload = position + 8;
        let next = payload
            .checked_add(size)
            .ok_or("collision chunk overflow")?;

        if next > end || next > data.len() {
            return Err(format!(
                "collision chunk 0x{id:08X} @ 0x{position:X} overruns its parent"
            ));
        }

        if id == wanted {
            return Ok((payload, size));
        }

        position = next;
    }

    Err(format!("collision chunk 0x{wanted:08X} not found"))
}

pub fn parse_world_collision(section: &[u8]) -> Result<WorldCollision, String> {
    parse_world_collision_with_layout(section, VertexLayout::AxisMajor)
}

/// As [`parse_world_collision`], but with the vertex arrangement chosen by the
/// caller. Only `collisionlayout` passes anything but the default.
pub fn parse_world_collision_with_layout(
    section: &[u8],
    layout: VertexLayout,
) -> Result<WorldCollision, String> {
    let (topology, topology_size) = find_chunk(section, 0, section.len(), TOPOLOGY_CHUNK)?;

    let topology_end = topology + topology_size;

    let (polygon_data, polygon_size) =
        find_chunk(section, topology, topology_end, COLLISION_POLYGONS)?;

    if polygon_size % POLYGON_SIZE != 0 {
        return Err(format!(
            "34134 size 0x{polygon_size:X} is not divisible by 0x{POLYGON_SIZE:X}"
        ));
    }

    let mut polygons = Vec::with_capacity(polygon_size / POLYGON_SIZE);

    for offset in (polygon_data..polygon_data + polygon_size).step_by(POLYGON_SIZE) {
        let mut vertices = [[0.0; 3]; 4];

        // `0x5D2CC0`: x and y at 1/8 m; the height is the polygon's `+0x04`
        // word in whole metres plus the vertex's height word at 1/256 m.
        // *Corrected 2026-09-30*: the heights were read as the word at 1/8 m
        // with the `+0x04` word ignored, which put the polygons metres off the
        // drawn ground and read as "not a ground model"; decoded as the
        // executable does, they lie on it to the centimetre (`surfaceprobe`).
        let base = f32::from(u16le(section, offset + 4)? as i16);
        for vertex in 0..4 {
            for axis in 0..3 {
                let coordinate = u16le(section, offset + 8 + layout.offset(vertex, axis))? as i16;

                vertices[vertex][axis] = if axis == 2 {
                    base + f32::from(coordinate) / 256.0
                } else {
                    f32::from(coordinate) / 8.0
                };
            }
        }

        polygons.push(CollisionPolygon {
            surface: u16le(section, offset)?,
            flags: u16le(section, offset + 2)?,
            material: u16le(section, offset + 4)?,
            unknown: u16le(section, offset + 6)?,
            vertices,
        });
    }

    let (reference_data, reference_size) =
        find_chunk(section, topology, topology_end, COLLISION_REFERENCES)?;

    if reference_size % 4 != 0 {
        return Err(format!(
            "34136 size 0x{reference_size:X} is not divisible by four"
        ));
    }

    let mut references = Vec::with_capacity(reference_size / 4);

    for offset in (reference_data..reference_data + reference_size).step_by(4) {
        let value = u32le(section, offset)?;
        let reference = CollisionReference {
            polygon_index: value as u16,
            flags: (value >> 16) as u16,
        };

        if reference.polygon_index as usize >= polygons.len() {
            return Err(format!(
                "34136 polygon {} outside {} polygons",
                reference.polygon_index,
                polygons.len(),
            ));
        }

        references.push(reference);
    }

    let (grid_data, grid_size) = find_chunk(section, topology, topology_end, COLLISION_GRID)?;

    if grid_size % 4 != 0 {
        return Err(format!(
            "34137 size 0x{grid_size:X} is not divisible by four"
        ));
    }

    let mut grid = Vec::with_capacity(grid_size / 4);

    for offset in (grid_data..grid_data + grid_size).step_by(4) {
        let cell = CollisionGridCell {
            reference_start: u16le(section, offset)?,
            reference_count: u16le(section, offset + 2)?,
        };

        if cell.reference_start as usize + cell.reference_count as usize > references.len() {
            return Err(format!(
                "34137 range {}+{} outside {} references",
                cell.reference_start,
                cell.reference_count,
                references.len(),
            ));
        }

        grid.push(cell);
    }

    Ok(WorldCollision {
        polygons,
        references,
        grid,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triangulates_quads_and_triangles() {
        let quad = CollisionPolygon {
            surface: 0,
            flags: 0,
            material: 0,
            unknown: 0,
            vertices: [
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
        };

        assert_eq!(quad.triangles().count(), 2);

        let triangle = CollisionPolygon {
            vertices: [
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            ..quad
        };

        assert_eq!(triangle.triangles().count(), 1);
    }

    #[test]
    fn free_roam_rejects_event_and_route_barrier_polygons() {
        let mut polygon = CollisionPolygon {
            surface: 0,
            flags: 0x1214,
            material: 0x11,
            unknown: 0xffff,
            vertices: [[0.0; 3]; 4],
        };
        assert!(!polygon.visible_in_free_roam());
        polygon.flags = 0x1614;
        assert!(!polygon.visible_in_free_roam());
        polygon.flags = 0x1001;
        assert!(polygon.visible_in_free_roam());
    }

    /// The walls taken as they stand: the solid walls and the posts of every
    /// surface, not the fences (`original_barriers` lays those), a race's
    /// barriers, the partitions' skirts or the ground.
    #[test]
    fn the_solid_walls_and_the_posts_are_chassis_walls() {
        let polygon = |surface: u16, flags: u16| CollisionPolygon {
            surface,
            flags,
            material: 0,
            unknown: 0,
            vertices: [[0.0; 3]; 4],
        };
        for flags in [0x1214, 0x121A, 0x1200, 0x121C, 0x1201, 0x1211, 0x1217] {
            assert!(
                polygon(0x2100, flags).supplies_free_roam_chassis_wall(),
                "{flags:#06x}"
            );
        }
        for (surface, flags) in [
            (0, 0x1614),
            (0, 0x161A),
            (7, 0x1214),
            (0, 0x0801),
            (0, 0x1001),
        ] {
            assert!(
                !polygon(surface, flags).supplies_free_roam_chassis_wall(),
                "{surface} {flags:#06x}"
            );
        }
    }

    #[test]
    fn free_roam_body_rejects_partition_skirts_but_keeps_support_available() {
        let mut polygon = CollisionPolygon {
            surface: 0,
            flags: 0x0801,
            material: 0,
            unknown: 0,
            vertices: [[0.0; 3]; 4],
        };
        assert!(polygon.visible_in_free_roam());
        assert!(!polygon.supplies_free_roam_body_collision());
        polygon.flags = 0x1801;
        assert!(polygon.visible_in_free_roam());
        assert!(!polygon.supplies_free_roam_body_collision());
        polygon.flags = 0x1001;
        assert!(polygon.supplies_free_roam_body_collision());
        assert!(!polygon.supplies_free_roam_chassis_wall());
    }

    /// The two arrangements read the same 24 bytes and differ only in where
    /// each coordinate lives, which is why size alone cannot choose between
    /// them. `collisionlayout` settles it against the game's own 0x34137
    /// grid: axis-major puts every one of 228,061 references inside the cell
    /// that names it, across all 255 records, and vertex-major does not.
    #[test]
    fn axis_major_reads_four_of_one_axis_before_the_next() {
        let layout = VertexLayout::AxisMajor;
        assert_eq!(layout.offset(0, 0), 0);
        assert_eq!(layout.offset(3, 0), 6);
        assert_eq!(layout.offset(0, 1), 8);
        assert_eq!(layout.offset(0, 2), 16);
        assert_eq!(layout.offset(3, 2), 22);
    }

    #[test]
    fn vertex_major_reads_three_axes_before_the_next_corner() {
        let layout = VertexLayout::VertexMajor;
        assert_eq!(layout.offset(0, 0), 0);
        assert_eq!(layout.offset(0, 2), 4);
        assert_eq!(layout.offset(1, 0), 6);
        assert_eq!(layout.offset(3, 2), 22);
    }

    #[test]
    fn both_layouts_stay_inside_the_twenty_four_byte_vertex_block() {
        for layout in [VertexLayout::AxisMajor, VertexLayout::VertexMajor] {
            let mut seen = [false; 24];
            for vertex in 0..4 {
                for axis in 0..3 {
                    let at = layout.offset(vertex, axis);
                    assert!(
                        at + 2 <= 24,
                        "{layout:?} {vertex} {axis} runs past the block"
                    );
                    assert!(!seen[at], "{layout:?} reads 0x{at:X} twice");
                    seen[at] = true;
                    seen[at + 1] = true;
                }
            }
            assert!(
                seen.iter().all(|byte| *byte),
                "{layout:?} leaves bytes unread"
            );
        }
    }
}
