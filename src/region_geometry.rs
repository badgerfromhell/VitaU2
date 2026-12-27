//! The triangles a region contributes to rendering and to physics, and the
//! grids that index them.
//!
//! This is where a decoded scenery mesh becomes something the car can touch,
//! and where the original `0x34134` collision is turned into physics triangles
//! or refused. It lived in `main.rs`, which compiles only for the Vita target
//! and therefore carries no tests, while being the code that decides whether
//! the wheels find ground at all.

use crate::drive_backing;
use crate::surface_height;
use crate::vecmath::{dot, normalize, triangle_normal};
use crate::world_collision;
use std::collections::HashMap;
use std::mem;
use std::ops::Index;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Clone)]
pub struct SourceTri {
    /// The authored hue of an additive material as `0x00RRGGBB`, from the
    /// solid's vertex colours. White for everything else. See
    /// `world_semantics::emissive_hue`.
    pub tint: u32,

    /// This face's share of the night, as `0x00RRGGBB`: the mean of its three
    /// vertex colours, straight out of the solid.
    ///
    /// Underground 2 ships its world lighting baked per vertex. The road
    /// beneath a lamp post carries `RGB 203 168 117`, warm sodium, and the
    /// same road thirty metres away carries `7 8 11`. That is the whole of
    /// Bayview's night and it is a twenty-nine-fold range, at vertex
    /// resolution, already in the file.
    ///
    /// Until v43 the runtime discarded it everywhere except additive
    /// materials, painted ordinary scenery a flat `[96, 100, 108]`, and
    /// recovered a lighting level by sampling the authored `0x00135003` lamp
    /// table at each retained batch's centre. A lamp's pool is thirty units
    /// across and a batch is thirty-two, so the pool was averaged into a
    /// uniform wash over the chunk holding it and the chunk beside it. That is
    /// why lamp posts lit nothing.
    pub light: u32,
    /// The three vertices' own light, `0x00RRGGBB` or `0xAARRGGBB` as the
    /// solid ships them, in the order of `p` (item 60): the world's light
    /// pass interpolates them, as the original's shaders do. `light` is
    /// their mean, for the passes that take one colour a draw.
    pub vertex_light: [u32; 3],
    pub p: [[f32; 3]; 3],
    pub uv: [[f32; 2]; 3],

    // None = our temporary material colour.
    // Some(n) = GPU texture slot.
    pub texture: Option<usize>,

    pub base_color: [u8; 3],

    /// Set only on the player car, and only for faces with no texture.
    ///
    /// The world ships its night baked into the vertex colours; the car has
    /// no baked lighting because it moves, so it is shaded from its material
    /// class instead. `None` means world geometry and the shared `shade`.
    /// See `car_materials::shade_car`.
    pub car_surface: Option<crate::car_materials::SurfaceClass>,

    // True only for materials whose decoded texture alpha is intentional.
    // Most Underground 2 road/building textures contain incidental alpha
    // values that must not make the world translucent.
    pub preserve_alpha: bool,
    pub alpha_mode: u8,

    /// Distant `PAN_*` scenery, drawn before the world through a projection
    /// with a far plane kilometres out and never written to the depth buffer.
    /// It collides with nothing; `body_collision_role` refuses the family.
    pub backdrop: bool,

    pub drive_surface: bool,
    pub drive_surface_priority: u8,
    pub body_collision: bool,
    pub body_one_sided: bool,
    pub body_ledge_departure: bool,
    pub collision_source: u32,
    pub original_collision: bool,
    /// A terrain face that would be a chassis wall but was opened as a
    /// possible streaming cap. `region_cook::close_terrain_steps` decides,
    /// once the ground either side of it is known, whether it stays open.
    pub route_partition: bool,

    /// The breakable prop this face belongs to, as an index into its
    /// record's props, or `None` for the static world. A prop's faces are
    /// batched on their own and collide with nothing static, because the
    /// runtime moves them. See `smokeables`.
    pub prop: Option<u16>,
    /// The animated part this face belongs to, an index into the record's
    /// `anim_parts`, or `None`. Batched on its own like a prop, drawn with
    /// the part's motion, never collided with. See `world_anim`.
    pub anim_part: Option<u16>,
    /// The race barriers' set this face belongs to; 0 for the static world.
    /// Batched on its own and kept only in a run that switches one of its
    /// groups on. See `race_barriers`.
    pub barrier: u16,
    /// The world detail it is drawn at (`world_scene::LOD_BOTH`, N64);
    /// batched apart, a normal mesh's never collided with.
    pub lod: u8,
    /// A panorama's or a far row's section (item 90, N5), whose faces the
    /// runtime draws only while the camera's drivable section lists it
    /// (`drivable_sections`); 0 for everything else.
    pub section: u16,
    /// The preculler's mask its placed instance names (item 155): the
    /// region's section index above bit 20 and the mask's index in that
    /// section's `0x34106` below, or [`NO_PRECULL`]. See [`precull_key`].
    pub precull: u32,
    /// Left out of the car's reflection cube: its placed instance's solid
    /// carries the header's bit (`0x5D6AD0`, `0x488EC0`; item 14). Batched
    /// apart, so a batch is in the cube or not.
    pub cube_hidden: bool,
}

/// A face no preculler mask hides: the car's, a shop's, the sky's, or a
/// placed instance whose mask is missing.
pub const NO_PRECULL: u32 = u32::MAX;

/// The key [`SourceTri::precull`] carries for an instance of section
/// `section` naming mask `mask`, when `masks` (the section's `0x34106`, 128
/// bytes a mask) holds it.
pub fn precull_key(section: usize, mask: i32, masks: &[u8]) -> u32 {
    let Ok(index) = usize::try_from(mask) else {
        return NO_PRECULL;
    };
    if section >= 1 << 11 || index >= 1 << 20 || (index + 1) * 128 > masks.len() {
        return NO_PRECULL;
    }
    ((section as u32) << 20) | index as u32
}

/// The 128 mask bytes a [`precull_key`] names in `sections`' masks.
pub fn precull_mask<'a>(key: u32, section_masks: impl Fn(usize) -> &'a [u8]) -> Option<&'a [u8]> {
    if key == NO_PRECULL {
        return None;
    }
    let (section, index) = ((key >> 20) as usize, (key & 0xF_FFFF) as usize);
    section_masks(section).get(index * 128..(index + 1) * 128)
}

/// Compact CPU-only contact geometry.  The retained renderer already owns a
/// GPU-native copy of visible geometry, so keeping UVs, texture slots and
/// material colours on every physics face wastes several MiB per resident
/// neighbourhood (and twice that while the next neighbourhood is prepared).
#[derive(Clone)]
pub struct PhysicsTri {
    pub p: [[f32; 3]; 3],
    pub drive_surface: bool,
    pub drive_surface_priority: u8,
    pub body_collision: bool,
    pub body_one_sided: bool,
    pub body_ledge_departure: bool,
    pub collision_source: u32,
    pub original_collision: bool,
    pub collision_surface: u16,
    pub collision_flags: u16,
    pub collision_material: u16,
    pub collision_reference_flags: u16,
    /// The race barriers' set it belongs to; 0 for the static world. See
    /// `race_barriers`.
    pub barrier: u16,
}

impl PhysicsTri {
    /// A triangle that is part of nothing.
    ///
    /// What a number stands for once its record has left
    /// (`record_residency::ResidentTriangles`): a wheel-contact history entry
    /// can still name one, and an inert triangle is ignored where a stale one
    /// would be driven on. Degenerate as well as flagged off, so nothing that
    /// skips the flags can find an area in it either.
    pub const fn inert() -> Self {
        Self {
            p: [[0.0; 3]; 3],
            drive_surface: false,
            drive_surface_priority: 0,
            body_collision: false,
            body_one_sided: false,
            body_ledge_departure: false,
            collision_source: 0,
            original_collision: false,
            collision_surface: 0,
            collision_flags: 0,
            collision_material: 0,
            collision_reference_flags: 0,
            barrier: 0,
        }
    }
}

/// Physics triangles by the index the grids hold: one list (a host test's, a
/// probe's), or the resident records' own lists behind one numbering
/// (`record_residency::ResidentTriangles`).
pub trait Triangles: Index<usize, Output = PhysicsTri> + Sync {
    fn get(&self, index: usize) -> Option<&PhysicsTri>;
}

impl Triangles for [PhysicsTri] {
    fn get(&self, index: usize) -> Option<&PhysicsTri> {
        <[PhysicsTri]>::get(self, index)
    }
}

impl Triangles for Vec<PhysicsTri> {
    fn get(&self, index: usize) -> Option<&PhysicsTri> {
        self.as_slice().get(index)
    }
}

impl<const N: usize> Triangles for [PhysicsTri; N] {
    fn get(&self, index: usize) -> Option<&PhysicsTri> {
        self.as_slice().get(index)
    }
}

/// Which of a record's lists a [`RecordIndex`] is asked for: the four the
/// grids below keep, by the same rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    /// [`DriveSurfaceGrid::accepts`].
    Ground,
    /// [`CollisionGrid::accepts`].
    Walls,
    /// [`CollisionGrid::accepts_original`].
    OriginalWalls,
    /// [`SurfaceGrid::accepts`].
    Surface,
}

impl List {
    pub const ALL: [List; 4] = [
        List::Ground,
        List::Walls,
        List::OriginalWalls,
        List::Surface,
    ];
}

/// One layer of cells (fine or coarse) of a [`RecordList`]: the rows from
/// `y.0` to `y.1`, each three words from `rows` on in the index's block, its
/// first cell's x, how many cells it has and where their starts are.
#[derive(Clone, Copy, Debug)]
struct Table {
    x: (i32, i32),
    y: (i32, i32),
    rows: u32,
}

/// A table no cell is in.
const NO_CELLS: Table = Table {
    x: (i32::MAX, i32::MIN),
    y: (i32::MAX, i32::MIN),
    rows: 0,
};
const ROW_WORDS: usize = 3;

impl Table {
    /// How many rows it has.
    fn height(&self) -> usize {
        (i64::from(self.y.1) - i64::from(self.y.0) + 1).max(0) as usize
    }
}

/// One list of one record: its cells, the triangles too large for either
/// layer, and how many triangles it holds.
#[derive(Clone, Copy, Debug)]
struct RecordList {
    fine: Table,
    coarse: Table,
    global: (u32, u32),
    triangles: u32,
}

/// Where one record's physics triangles are, by cell: what the grids'
/// `cells`, `coarse_cells` and `global_triangles` say of them, by the
/// triangles' numbers within the record, binned by [`grid_bin`] and listed
/// in their own order.
///
/// Made once when the record is loaded, on the loader's thread, and never
/// changed: a grid over the resident records is a list of these
/// ([`RecordCells`]), so a record coming or going costs neither a copy of
/// its triangles nor a visit to a cell. All of it is one block of words,
/// some 50 KB for a Bayview record, where the grids until 2026-12-26 kept a
/// block of the heap for every cell of every record, twice over.
#[derive(Debug)]
pub struct RecordIndex {
    words: Vec<u32>,
    lists: [RecordList; List::ALL.len()],
    /// What [`original_ground`] said when [`List::Ground`] was filled.
    original_ground: bool,
}

/// A triangle in the making of a [`RecordIndex`]: the lists that take it, as
/// bits by [`List`], its layer (fine 0, coarse 1, the global list 2) and the
/// cells it covers there, which [`FAR_CELLS`] keeps within an `i16`.
struct Binned {
    triangle: u32,
    x: (i16, i16),
    y: (i16, i16),
    lists: u8,
    layer: u8,
}

impl Binned {
    fn new(triangle: u32, lists: u8, bin: GridBin) -> Self {
        let far = |cell: i32| !(-FAR_CELLS..=FAR_CELLS).contains(&cell);
        let (layer, x, y) = match bin {
            GridBin::Fine { x, y } => (0, x, y),
            GridBin::Coarse { x, y } => (1, x, y),
            GridBin::Global => (2, (0, 0), (0, 0)),
        };
        if [x.0, x.1, y.0, y.1].into_iter().any(far) {
            return Self::new(triangle, lists, GridBin::Global);
        }
        Self {
            triangle,
            x: (x.0 as i16, x.1 as i16),
            y: (y.0 as i16, y.1 as i16),
            lists,
            layer,
        }
    }

    /// The numbers of the lists that take it.
    fn lists(&self) -> impl Iterator<Item = usize> {
        let lists = self.lists;
        (0..List::ALL.len()).filter(move |list| lists & 1 << list != 0)
    }

    /// Its layer, fine 0 or coarse 1, and the cells it covers there; `None`
    /// for one in the global list.
    fn cells(&self) -> Option<(usize, (i32, i32), (i32, i32))> {
        let wide = |cells: (i16, i16)| (i32::from(cells.0), i32::from(cells.1));
        (self.layer < 2).then(|| (usize::from(self.layer), wide(self.x), wide(self.y)))
    }
}

/// One layer of one list in the making: how far it reaches, how many
/// entries its cells will hold, and its rows' place among all the layers'.
#[derive(Clone, Copy)]
struct Making {
    table: Table,
    entries: usize,
    first_row: usize,
}

impl RecordIndex {
    /// The index of `triangles`, or the allocation the heap refused.
    ///
    /// A counting sort over all the lists at once, four walks of the
    /// triangles: how far each layer reaches, how far each of its rows, how
    /// many triangles each cell holds, and the triangles into the cells. So
    /// the block is asked for once, at its size.
    pub fn build(triangles: &[PhysicsTri]) -> Result<Self, String> {
        let original_ground = original_ground();
        let mut binned = Vec::<Binned>::new();
        reserve(&mut binned, triangles.len())?;
        let nothing = Making {
            table: NO_CELLS,
            entries: 0,
            first_row: 0,
        };
        let mut layers = [[nothing; 2]; List::ALL.len()];
        let mut held = [0u32; List::ALL.len()];
        let mut global = [0usize; List::ALL.len()];
        for (at, triangle) in triangles.iter().enumerate() {
            let mut lists = 0u8;
            for list in List::ALL {
                let taken = match list {
                    List::Ground => DriveSurfaceGrid::accepts_as(triangle, original_ground),
                    List::Walls => CollisionGrid::accepts(triangle),
                    List::OriginalWalls => CollisionGrid::accepts_original(triangle),
                    List::Surface => SurfaceGrid::accepts(triangle),
                };
                lists |= u8::from(taken) << list as u8;
            }
            if lists == 0 {
                continue;
            }
            let taken = Binned::new(at as u32, lists, grid_bin(&triangle.p));
            for list in taken.lists() {
                held[list] += 1;
                match taken.cells() {
                    Some((layer, x, y)) => {
                        let Making { table, entries, .. } = &mut layers[list][layer];
                        table.x = (table.x.0.min(x.0), table.x.1.max(x.1));
                        table.y = (table.y.0.min(y.0), table.y.1.max(y.1));
                        *entries += (x.1 - x.0 + 1) as usize * (y.1 - y.0 + 1) as usize;
                    }
                    None => global[list] += 1,
                }
            }
            binned.push(taken);
        }

        // Each row's first and last cell.
        let mut count = 0;
        for layer in layers.iter_mut().flatten() {
            layer.first_row = count;
            count += layer.table.height();
        }
        let mut rows = Vec::<(i32, i32)>::new();
        reserve(&mut rows, count)?;
        rows.resize(count, (i32::MAX, i32::MIN));
        for taken in &binned {
            let Some((layer, x, y)) = taken.cells() else {
                continue;
            };
            for list in taken.lists() {
                let Making {
                    table, first_row, ..
                } = &layers[list][layer];
                let from = first_row + (y.0 - table.y.0) as usize;
                for row in &mut rows[from..=from + (y.1 - y.0) as usize] {
                    *row = (row.0.min(x.0), row.1.max(x.1));
                }
            }
        }

        // The whole block: a layer's rows, its cells' starts with the end of
        // the last, its entries; then the list's global triangles.
        let mut size = global.iter().sum::<usize>();
        for layer in layers.iter().flatten().filter(|layer| layer.entries > 0) {
            let rows = &rows[layer.first_row..layer.first_row + layer.table.height()];
            size += rows.len() * ROW_WORDS + layer.entries + 1;
            size += rows.iter().map(|&row| row_cells(row)).sum::<usize>();
        }
        let mut words = Vec::<u32>::new();
        reserve(&mut words, size)?;
        words.resize(size, 0);
        let mut at = 0;
        let lists = std::array::from_fn(|list| {
            for layer in layers[list].iter_mut().filter(|layer| layer.entries > 0) {
                let rows = &rows[layer.first_row..layer.first_row + layer.table.height()];
                layer.table.rows = at as u32;
                let mut start = at + rows.len() * ROW_WORDS;
                for &row in rows {
                    let cells = row_cells(row);
                    let first = if cells == 0 { 0 } else { row.0 };
                    words[at..at + ROW_WORDS].copy_from_slice(&[
                        first as u32,
                        cells as u32,
                        start as u32,
                    ]);
                    at += ROW_WORDS;
                    start += cells;
                }
                at = start + 1 + layer.entries;
            }
            let from = at as u32;
            at += global[list];
            RecordList {
                fine: layers[list][0].table,
                coarse: layers[list][1].table,
                global: (from, at as u32),
                triangles: held[list],
            }
        });
        let mut out = Self {
            words,
            lists,
            original_ground,
        };
        debug_assert_eq!(at, size);

        // Each cell's count, at its start's word; then where it starts. The
        // filling moves each start to its cell's end, which is the next
        // one's start.
        out.over(&binned, |words, cells, _| {
            for count in &mut words[cells] {
                *count += 1;
            }
        });
        for layer in layers.iter().flatten().filter(|layer| layer.entries > 0) {
            let (starts, entries) = out.starts(&layer.table);
            let mut start = entries;
            for count in &mut out.words[starts..entries - 1] {
                start += std::mem::replace(count, start as u32) as usize;
            }
        }
        out.over(&binned, |words, cells, triangle| {
            for cell in cells {
                let to = words[cell];
                words[to as usize] = triangle;
                words[cell] = to + 1;
            }
        });
        for layer in layers.iter().flatten().filter(|layer| layer.entries > 0) {
            let (starts, entries) = out.starts(&layer.table);
            out.words.copy_within(starts..entries - 1, starts + 1);
            out.words[starts] = entries as u32;
        }
        let mut to = out.lists.map(|list| list.global.0 as usize);
        for taken in binned.iter().filter(|taken| taken.cells().is_none()) {
            for list in taken.lists() {
                out.words[to[list]] = taken.triangle;
                to[list] += 1;
            }
        }
        Ok(out)
    }

    /// Calls `visit` with the block, the words of the starts of a run of
    /// cells, and the triangle that covers them, for every triangle and
    /// every row of every layer that holds it, in the triangles' order.
    fn over(
        &mut self,
        binned: &[Binned],
        mut visit: impl FnMut(&mut [u32], std::ops::Range<usize>, u32),
    ) {
        for taken in binned {
            let Some((layer, x, y)) = taken.cells() else {
                continue;
            };
            for list in taken.lists() {
                let table = match layer {
                    0 => &self.lists[list].fine,
                    _ => &self.lists[list].coarse,
                };
                let mut row = table.rows as usize + (y.0 - table.y.0) as usize * ROW_WORDS;
                for _ in y.0..=y.1 {
                    let first =
                        self.words[row + 2] as usize + (x.0 - self.words[row] as i32) as usize;
                    let cells = first..first + (x.1 - x.0) as usize + 1;
                    visit(&mut self.words, cells, taken.triangle);
                    row += ROW_WORDS;
                }
            }
        }
    }

    /// Where a table that holds cells keeps their starts, and its entries:
    /// after its rows, and after the word that ends the last cell.
    fn starts(&self, table: &Table) -> (usize, usize) {
        let last = table.rows as usize + (table.height() - 1) * ROW_WORDS;
        (
            table.rows as usize + table.height() * ROW_WORDS,
            self.words[last + 2] as usize + self.words[last + 1] as usize + 1,
        )
    }

    /// Whether [`List::Ground`] was filled as [`original_ground`] now says.
    pub fn is_current(&self) -> bool {
        self.original_ground == original_ground()
    }

    /// How many of the record's triangles `list` holds.
    pub fn count(&self, list: List) -> usize {
        self.lists[list as usize].triangles as usize
    }

    /// The bytes it holds.
    pub fn bytes(&self) -> usize {
        self.words.capacity() * mem::size_of::<u32>()
    }

    /// The entries of `table`'s cells from `x.0` to `x.1` in the row `y`.
    fn row(&self, table: &Table, x: (i32, i32), y: i32) -> &[u32] {
        let x = (x.0.max(table.x.0), x.1.min(table.x.1));
        if y < table.y.0 || y > table.y.1 || x.0 > x.1 {
            return &[];
        }
        let row = table.rows as usize + (y - table.y.0) as usize * ROW_WORDS;
        let (first, count) = (self.words[row] as i32, self.words[row + 1] as i32);
        let starts = self.words[row + 2] as usize;
        let from = (x.0 - first).max(0);
        let to = (x.1 - first).min(count - 1);
        if from > to {
            return &[];
        }
        let from = self.words[starts + from as usize] as usize;
        let to = self.words[starts + to as usize + 1] as usize;
        &self.words[from..to]
    }
}

/// How far from the origin, in cells, a [`RecordIndex`]'s rows may run: 49
/// km of fine cells, where the game's regions keep within five. A triangle
/// past it, or with no place at all (a point that is not a number), is in
/// the global list, which every query walks: one bad vertex may not ask for
/// rows out to it. No shipped record has one.
const FAR_CELLS: i32 = 4_096;

/// How many cells a row holds from its first to its last.
fn row_cells(row: (i32, i32)) -> usize {
    if row.1 < row.0 {
        0
    } else {
        (row.1 - row.0) as usize + 1
    }
}

/// Room for `more` in `held`, or the refusal as an allocation failure
/// (`stream_errors`).
fn reserve<T>(held: &mut Vec<T>, more: usize) -> Result<(), String> {
    held.try_reserve_exact(more).map_err(|error| {
        format!(
            "physics index reserve failed count={more} bytes={} error={error}",
            more.saturating_mul(mem::size_of::<T>()),
        )
    })
}

/// One resident record's part of a grid.
#[derive(Clone, Debug)]
struct RecordPart {
    /// The number of its first triangle in the world's.
    base: usize,
    list: RecordList,
    index: Arc<RecordIndex>,
}

/// One list over the resident records: a grid of the merged world
/// (`record_residency::MergedPhysics`), a record's part of it beside the
/// next's.
#[derive(Clone, Debug, Default)]
pub struct RecordCells {
    parts: Vec<RecordPart>,
}

impl RecordCells {
    pub fn clear(&mut self) {
        self.parts.clear();
    }

    /// `index`'s `list` as the triangles numbered from `base` on; a record
    /// with none in the list is left out.
    pub fn push(&mut self, base: usize, index: &Arc<RecordIndex>, list: List) {
        if index.count(list) > 0 {
            self.parts.push(RecordPart {
                base,
                list: index.lists[list as usize],
                index: Arc::clone(index),
            });
        }
    }

    /// How many triangles the list holds over every record.
    pub fn count(&self) -> usize {
        self.parts
            .iter()
            .map(|part| part.list.triangles as usize)
            .sum()
    }

    /// [`extend_over`] these records' cells.
    fn extend_over(&self, low: [f32; 2], high: [f32; 2], out: &mut Vec<usize>) {
        if self.parts.is_empty() {
            return;
        }
        let (fine_low, fine_high) = (fine_cell(low), fine_cell(high));
        let (coarse_low, coarse_high) = (coarse_cell(low), coarse_cell(high));
        for part in &self.parts {
            for (table, low, high) in [
                (&part.list.fine, fine_low, fine_high),
                (&part.list.coarse, coarse_low, coarse_high),
            ] {
                if low.0 > table.x.1 || high.0 < table.x.0 {
                    continue;
                }
                for y in low.1.max(table.y.0)..=high.1.min(table.y.1) {
                    let held = part.index.row(table, (low.0, high.0), y);
                    out.extend(held.iter().map(|&at| part.base + at as usize));
                }
            }
            out.extend(part.global());
        }
    }

    /// The triangles in one cell of a layer, a record after another.
    pub fn in_cell(&self, cell: (i32, i32), coarse: bool) -> impl Iterator<Item = usize> + '_ {
        self.parts.iter().flat_map(move |part| {
            let table = if coarse {
                &part.list.coarse
            } else {
                &part.list.fine
            };
            part.index
                .row(table, (cell.0, cell.0), cell.1)
                .iter()
                .map(move |&at| part.base + at as usize)
        })
    }

    /// The triangles too large for either layer.
    pub fn global(&self) -> impl Iterator<Item = usize> + '_ {
        self.parts.iter().flat_map(RecordPart::global)
    }

    /// How many entries the cells and the global list hold (the probes'
    /// measure, as [`CellLists::entries`]).
    #[allow(dead_code)]
    pub fn entries(&self) -> usize {
        let everywhere = (i32::MIN, i32::MAX);
        self.parts
            .iter()
            .map(|part| {
                [&part.list.fine, &part.list.coarse]
                    .into_iter()
                    .flat_map(|table| {
                        (table.y.0..=table.y.1)
                            .map(move |y| part.index.row(table, everywhere, y).len())
                    })
                    .sum::<usize>()
                    + (part.list.global.1 - part.list.global.0) as usize
            })
            .sum()
    }
}

impl RecordPart {
    fn global(&self) -> impl Iterator<Item = usize> + '_ {
        let (from, to) = self.list.global;
        self.index.words[from as usize..to as usize]
            .iter()
            .map(|&at| self.base + at as usize)
    }
}

/// Every triangle a list holds at `point`: its fine cell's, its coarse
/// cell's and the global ones, the lists filled a triangle at a time before
/// the resident records' in each.
fn listed_at<'a>(
    cells: &'a HashMap<(i32, i32), Vec<usize>>,
    coarse_cells: &'a HashMap<(i32, i32), Vec<usize>>,
    global: &'a [usize],
    records: &'a RecordCells,
    point: [f32; 2],
) -> impl Iterator<Item = usize> + 'a {
    let (fine, coarse) = (fine_cell(point), coarse_cell(point));
    let held = |cells: &'a HashMap<(i32, i32), Vec<usize>>, cell: (i32, i32)| {
        cells
            .get(&cell)
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .iter()
            .copied()
    };
    held(cells, fine)
        .chain(records.in_cell(fine, false))
        .chain(held(coarse_cells, coarse))
        .chain(records.in_cell(coarse, true))
        .chain(global.iter().copied())
        .chain(records.global())
}

/// Neither grid stores a cell size. Both bin with [`fine_cell`] and
/// [`coarse_cell`], and a query must look a point up with the same two
/// functions; see [`fine_cell`] for why that is not left to a field.
#[derive(Debug, Default)]
pub struct CollisionGrid {
    pub cells: HashMap<(i32, i32), Vec<usize>>,
    pub coarse_cells: HashMap<(i32, i32), Vec<usize>>,
    pub global_triangles: Vec<usize>,
    pub triangle_count: usize,
    /// The original's polygons among them (`original_collision`), binned
    /// again on their own: what a car that meets no drawn wall gathers
    /// (`drawn_walls`, Drawn walls No one), so its query never walks the
    /// drawn walls only to drop them. At the dyno's anchor the chassis box
    /// holds 3,717 of the grid's triangles, 16 of them the original's
    /// (`dynochassis`). The lists above are unchanged and still hold these
    /// too, for Everyone and Racers only and every other reader.
    pub original: CellLists,
    /// The resident records' walls, for the merged world's grid; the lists
    /// above are then empty.
    pub records: RecordCells,
}

/// One index of triangles by cell: the fine cells', the coarse cells' and
/// the global list, binned by [`grid_bin`] as every grid here bins.
#[derive(Debug, Default)]
pub struct CellLists {
    pub cells: HashMap<(i32, i32), Vec<usize>>,
    pub coarse_cells: HashMap<(i32, i32), Vec<usize>>,
    pub global_triangles: Vec<usize>,
    /// The resident records' ([`CollisionGrid::records`]).
    pub records: RecordCells,
}

/// `index` into the lists of the cells `bin` occupies.
fn place(
    bin: GridBin,
    index: usize,
    cells: &mut HashMap<(i32, i32), Vec<usize>>,
    coarse_cells: &mut HashMap<(i32, i32), Vec<usize>>,
    global: &mut Vec<usize>,
) {
    match bin {
        GridBin::Global => global.push(index),
        bin @ GridBin::Fine { .. } => {
            bin.for_each_cell(|cell| cells.entry(cell).or_default().push(index))
        }
        bin @ GridBin::Coarse { .. } => {
            bin.for_each_cell(|cell| coarse_cells.entry(cell).or_default().push(index))
        }
    }
}

/// Every index held by the fine and coarse cells the box from `low` to
/// `high` touches, and the global list, appended to `out` unsorted, an
/// index binned in several of those cells once for each.
pub fn extend_over(
    cells: &HashMap<(i32, i32), Vec<usize>>,
    coarse_cells: &HashMap<(i32, i32), Vec<usize>>,
    global: &[usize],
    low: [f32; 2],
    high: [f32; 2],
    out: &mut Vec<usize>,
) {
    let (x0, y0) = fine_cell(low);
    let (x1, y1) = fine_cell(high);
    for y in y0..=y1 {
        for x in x0..=x1 {
            if let Some(held) = cells.get(&(x, y)) {
                out.extend(held.iter().copied());
            }
        }
    }
    let (x0, y0) = coarse_cell(low);
    let (x1, y1) = coarse_cell(high);
    for y in y0..=y1 {
        for x in x0..=x1 {
            if let Some(held) = coarse_cells.get(&(x, y)) {
                out.extend(held.iter().copied());
            }
        }
    }
    out.extend(global.iter().copied());
}

impl CellLists {
    /// [`extend_over`] these lists.
    pub fn extend_over(&self, low: [f32; 2], high: [f32; 2], out: &mut Vec<usize>) {
        extend_over(
            &self.cells,
            &self.coarse_cells,
            &self.global_triangles,
            low,
            high,
            out,
        );
        self.records.extend_over(low, high, out);
    }

    /// How many entries the lists hold, a triangle once per cell it is in
    /// (the probes' measure of what an index costs).
    #[allow(dead_code)]
    pub fn entries(&self) -> usize {
        self.cells.values().map(Vec::len).sum::<usize>()
            + self.coarse_cells.values().map(Vec::len).sum::<usize>()
            + self.global_triangles.len()
    }

    pub fn clear(&mut self) {
        self.cells.clear();
        self.coarse_cells.clear();
        self.global_triangles.clear();
        self.records.clear();
    }
}

#[derive(Debug, Default)]
pub struct DriveSurfaceGrid {
    pub cells: HashMap<(i32, i32), Vec<usize>>,
    pub coarse_cells: HashMap<(i32, i32), Vec<usize>>,
    pub global_triangles: Vec<usize>,
    pub triangle_count: usize,
    /// The resident records' ground, for the merged world's grid; the lists
    /// above are then empty.
    pub records: RecordCells,
}

/// How far an original collision polygon may sit from the rendered road and
/// still be considered the same surface.
pub const ORIGINAL_COLLISION_BACKING_TOLERANCE: f32 = 1.0;

/// Whether original `0x34134` collision may act as a drivable surface.
///
/// Off, and this is the switch to put it back rather than a deletion, because
/// the reasoning is worth being able to re-test.
///
/// The chunk is not a ground model. Pairing every flat (`|up| >= 0.985`)
/// polygon with the lowest rendered drive surface beneath it, 0.4% of them in
/// G37 and 3.0% in J25 sit within 0.25 m of it; against rendered geometry of
/// any other kind the rates are the same. The difference is scattered rather
/// than offset - p10 to p90 spans 40 m inside one record - so it is not a
/// missing height scale or a per-record vertical origin, and no flag bit or
/// material value isolates a road-shaped subset. 83.5% of the chunk is not
/// flat at all, and two flag classes covering 25.7% and 14.1% of it are 100%
/// upright. It reads as a coarse query and containment world authored beside
/// the art, not the surface the car rolls on.
///
/// What it cost while it was on: of the triangles the backing rule accepted,
/// 495 of 807 in G37 and 604 of 953 in J25 were slope rather than ground, and
/// the residual sat a median 13.16 m above the road in G37 - which is why
/// landing on one launched the car.
///
/// The polygons are still built and still carry `original_collision`, so the
/// developer view can draw them. With no drive surface and no chassis wall
/// they are indexed in neither physics grid, so they cost memory and nothing
/// else.
///
/// *Corrected 2026-09-30*: the chunk **is** the ground model. Its heights
/// were read as the vertex's word at 1/8 m, where `0x5D2CC0` takes the
/// polygon's `+0x04` word in whole metres plus the vertex's word at 1/256 m
/// (`world_collision`); so decoded, the polygons lie on the drawn ground to
/// the centimetre (`surfaceprobe`: the dirt at (-1351.7, -1394.2) 13.53
/// against 13.529, G37's ramp, the shortcut's floor over its road, the
/// freeway over record 276). The wheels stay on the drawn world here; the
/// wheel's surface (`car_surface`) and the solid walls (item 106) come from
/// the chunk. Putting the wheels on it would be a task of its own.
pub const ORIGINAL_COLLISION_DRIVE_SURFACE: bool = false;

/// The original's solid walls' source in the run log's contacts,
/// `ORIGINAL_WALL/1214` (item 106).
pub const ORIGINAL_WALL_SOURCE: u32 = 0x4f52_5741;

/// Both grids bin a triangle the same way, and both are now built one record
/// at a time as well as all at once, so the rule lives in one place.
const GRID_CELL_SIZE: f32 = 12.0;
const GRID_COARSE_CELL_SIZE: f32 = 96.0;
const GRID_MAX_CELLS_PER_TRIANGLE: i32 = 96;
const GRID_MAX_COARSE_CELLS_PER_TRIANGLE: i32 = 256;

/// The fine cell holding `point`: what every query of either grid looks up.
///
/// This used to be `point / grid.cell_size` at each query, with the size a
/// field on the grid, while `insert` binned with the constant. A grid made
/// by `Default` - which is what v50's spare physics buffer started as -
/// carried a size of zero, so every query divided by zero, landed in a cell
/// near `i32::MAX` and found nothing, while the triangles sat correctly
/// binned where no query looked. Every other merge in run 0035 swapped such a
/// world in until that buffer first compacted, and the car fell through the
/// map. There is one size now and nothing to disagree with it.
pub fn fine_cell(point: [f32; 2]) -> (i32, i32) {
    cell_of(point, GRID_CELL_SIZE)
}

/// The coarse cell holding `point`. See [`fine_cell`].
pub fn coarse_cell(point: [f32; 2]) -> (i32, i32) {
    cell_of(point, GRID_COARSE_CELL_SIZE)
}

fn cell_of(point: [f32; 2], size: f32) -> (i32, i32) {
    (floor(point[0] / size), floor(point[1] / size))
}

/// `value.floor() as i32` without the call: the Vita's float unit has no
/// rounding instruction, and every query and every triangle binned asks two
/// to eight of these.
fn floor(value: f32) -> i32 {
    let whole = value as i32;
    whole.saturating_sub(i32::from(value < whole as f32))
}

/// Where a triangle belongs in a grid.
///
/// A triangle covering more than `GRID_MAX_CELLS_PER_TRIANGLE` fine cells goes
/// in the coarse layer instead, and one covering too much of that goes in the
/// global list, which every query walks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridBin {
    Fine { x: (i32, i32), y: (i32, i32) },
    Coarse { x: (i32, i32), y: (i32, i32) },
    Global,
}

impl GridBin {
    /// Calls `visit` for every cell this bin occupies. `Global` visits none.
    pub fn for_each_cell(self, mut visit: impl FnMut((i32, i32))) {
        let (x, y) = match self {
            GridBin::Fine { x, y } | GridBin::Coarse { x, y } => (x, y),
            GridBin::Global => return,
        };
        for cell_y in y.0..=y.1 {
            for cell_x in x.0..=x.1 {
                visit((cell_x, cell_y));
            }
        }
    }
}

/// Which cells a triangle occupies, by the rule both grids share.
pub fn grid_bin(points: &[[f32; 3]; 3]) -> GridBin {
    let span = |axis: usize| {
        (
            points
                .iter()
                .map(|point| point[axis])
                .fold(f32::INFINITY, f32::min),
            points
                .iter()
                .map(|point| point[axis])
                .fold(f32::NEG_INFINITY, f32::max),
        )
    };
    let (min_x, max_x) = span(0);
    let (min_y, max_y) = span(1);
    let cells = |size: f32| {
        let low = cell_of([min_x, min_y], size);
        let high = cell_of([max_x, max_y], size);
        ((low.0, high.0), (low.1, high.1))
    };
    let (fine_x, fine_y) = cells(GRID_CELL_SIZE);
    let fine_count = (fine_x.1 - fine_x.0 + 1).saturating_mul(fine_y.1 - fine_y.0 + 1);
    if fine_count <= GRID_MAX_CELLS_PER_TRIANGLE {
        return GridBin::Fine {
            x: fine_x,
            y: fine_y,
        };
    }
    let (coarse_x, coarse_y) = cells(GRID_COARSE_CELL_SIZE);
    let coarse_count = (coarse_x.1 - coarse_x.0 + 1).saturating_mul(coarse_y.1 - coarse_y.0 + 1);
    if coarse_count <= GRID_MAX_COARSE_CELLS_PER_TRIANGLE {
        GridBin::Coarse {
            x: coarse_x,
            y: coarse_y,
        }
    } else {
        GridBin::Global
    }
}

impl CollisionGrid {
    /// Whether a triangle belongs in this grid at all.
    pub fn accepts(triangle: &PhysicsTri) -> bool {
        triangle.body_collision
    }

    /// Every triangle whose footprint can reach the box from `low` to
    /// `high`, sorted and without repeats, into `out`.
    ///
    /// A triangle is binned into every cell its footprint touches, so the
    /// cells the box touches hold every triangle that overlaps it, and
    /// nothing wider is needed. Until v53 the chassis test took one more
    /// cell all round as well, 12 m of fine cells and 96 m of coarse ones
    /// on every side of a body 4 m long, which is most of run 0039's 626
    /// candidates a sample and of its 9.9 ms (item 48).
    pub fn gather(&self, low: [f32; 2], high: [f32; 2], out: &mut Vec<usize>) {
        out.clear();
        self.extend_walls(low, high, true, out);
        out.sort_unstable();
        out.dedup();
    }

    /// [`Self::gather`] over the original's polygons alone
    /// ([`Self::original`]): the same list as the whole grid's with the
    /// drawn walls taken out after (`drawn_walls::keep_original`), without
    /// walking them.
    pub fn gather_original(&self, low: [f32; 2], high: [f32; 2], out: &mut Vec<usize>) {
        out.clear();
        self.extend_walls(low, high, false, out);
        out.sort_unstable();
        out.dedup();
    }

    /// [`Self::gather`] for a car that meets the drawn walls,
    /// [`Self::gather_original`] for one that does not (`drawn_walls`).
    pub fn gather_walls(
        &self,
        low: [f32; 2],
        high: [f32; 2],
        drawn_walls: bool,
        out: &mut Vec<usize>,
    ) {
        if drawn_walls {
            self.gather(low, high, out);
        } else {
            self.gather_original(low, high, out);
        }
    }

    /// The cells' indices under the box appended to `out` unsorted
    /// ([`extend_over`]): every wall's with `drawn_walls`, the original's
    /// alone without.
    pub fn extend_walls(
        &self,
        low: [f32; 2],
        high: [f32; 2],
        drawn_walls: bool,
        out: &mut Vec<usize>,
    ) {
        if drawn_walls {
            extend_over(
                &self.cells,
                &self.coarse_cells,
                &self.global_triangles,
                low,
                high,
                out,
            );
            self.records.extend_over(low, high, out);
        } else {
            self.original.extend_over(low, high, out);
        }
    }

    /// Whether a triangle belongs in [`Self::original`] as well.
    pub fn accepts_original(triangle: &PhysicsTri) -> bool {
        Self::accepts(triangle) && triangle.original_collision
    }

    /// Empty, for a rebuild over other triangles.
    pub fn clear(&mut self) {
        self.cells.clear();
        self.coarse_cells.clear();
        self.global_triangles.clear();
        self.triangle_count = 0;
        self.original.clear();
        self.records.clear();
    }

    /// Adds one triangle's index, already known to be accepted.
    pub fn insert(&mut self, index: usize, triangle: &PhysicsTri) {
        if !Self::accepts(triangle) {
            return;
        }
        let bin = grid_bin(&triangle.p);
        place(
            bin,
            index,
            &mut self.cells,
            &mut self.coarse_cells,
            &mut self.global_triangles,
        );
        if triangle.original_collision {
            place(
                bin,
                index,
                &mut self.original.cells,
                &mut self.original.coarse_cells,
                &mut self.original.global_triangles,
            );
        }
        self.triangle_count += 1;
    }
}

/// The triangles the chassis contact may meet in the ground-plane box
/// (`0x5E7100`'s list): the original's ground and its unflagged upright
/// faces out of the surface grid and the walls out of the collision grid,
/// sorted and without repeats, into `out`. With `drawn_walls` off, the collision grid's original polygons
/// alone ([`CollisionGrid::original`]): every triangle the surface grid
/// holds is the original's, so this is the whole list with the drawn
/// walls taken out after (`drawn_walls::keep_original`, what the callers
/// did until v87), without walking them.
pub fn gather_contact(
    collision: &CollisionGrid,
    surface: &SurfaceGrid,
    low: [f32; 2],
    high: [f32; 2],
    drawn_walls: bool,
    out: &mut Vec<usize>,
) {
    out.clear();
    collision.extend_walls(low, high, drawn_walls, out);
    extend_over(
        &surface.cells,
        &surface.coarse_cells,
        &surface.global_triangles,
        low,
        high,
        out,
    );
    surface.records.extend_over(low, high, out);
    out.sort_unstable();
    out.dedup();
}

/// Route A (item 132, ours): the wheels on the original's collision
/// polygons, as `0x59D250` queries them through `0x5E72E0`, not the drawn
/// world by its names. The runtime sets it at boot and rebuilds the drive
/// grid (`MergedPhysics::rebuild_drive_grid`); off, as every host build and
/// test starts, the grid holds the drawn world's drive surfaces.
static ORIGINAL_GROUND: AtomicBool = AtomicBool::new(false);

pub fn original_ground() -> bool {
    ORIGINAL_GROUND.load(Ordering::Relaxed)
}

pub fn set_original_ground(on: bool) {
    ORIGINAL_GROUND.store(on, Ordering::Relaxed);
}

/// `0x5E72E0` passes over a polygon whose flags' high byte has `0x02` or
/// `0x08` (`+3 & 0x0A`): the extruded walls and barriers (`0x0200`, which the
/// cook leaves out but for the solid walls and the posts) and the upright
/// skirts at the partitions (`0x0800`).
pub const ORIGINAL_NOT_GROUND: u16 = 0x0A00;

/// The steepest original polygon a wheel stands on (ours: `0x5E72E0` tests
/// no normal, but its plane's height over an upright face lies far outside
/// its window; the surface grid's 0.3, 72 degrees).
pub const ORIGINAL_GROUND_MIN_UP: f32 = 0.3;

/// Whether a triangle is the original's ground: one of its collision
/// polygons, not a wall or a skirt, not upright.
pub fn is_original_ground(triangle: &PhysicsTri) -> bool {
    triangle.original_collision
        && triangle.collision_flags & ORIGINAL_NOT_GROUND == 0
        && normalize(triangle_normal(&triangle.p))[2].abs() >= ORIGINAL_GROUND_MIN_UP
}

/// Whether a triangle is one of the original's upright faces it does not
/// flag as a wall: the pillars under the freeway's deck, the dividers, a
/// dock's edge, a kerb's riser. No wheel stands on one; a car's body meets
/// it, as it meets every polygon of the original's (`0x5E0D30` lists them
/// all, `0x5AE930` gates by reach alone and tests no slope).
///
/// The `0x0800` class (the decks' undersides and ends) is the original's too
/// and is left out: its uprights stand in the planes of flagged walls, which
/// stop the car already.
pub fn is_original_face(triangle: &PhysicsTri) -> bool {
    triangle.original_collision
        && !triangle.body_collision
        && triangle.collision_flags & ORIGINAL_NOT_GROUND == 0
        && !is_original_ground(triangle)
}

impl DriveSurfaceGrid {
    /// The triangles of one fine cell alone.
    #[allow(dead_code)] // The Vita's wheels: the cells beside the one they are in.
    pub fn in_fine_cell(&self, cell: (i32, i32)) -> impl Iterator<Item = usize> + '_ {
        self.cells
            .get(&cell)
            .into_iter()
            .flatten()
            .copied()
            .chain(self.records.in_cell(cell, false))
    }

    /// The drawn world's drive surfaces, or with [`original_ground`] the
    /// original's ground.
    pub fn accepts(triangle: &PhysicsTri) -> bool {
        Self::accepts_as(triangle, original_ground())
    }

    /// [`Self::accepts`] with [`original_ground`] saying `original`.
    fn accepts_as(triangle: &PhysicsTri, original: bool) -> bool {
        if original {
            is_original_ground(triangle)
        } else {
            triangle.drive_surface
        }
    }

    /// Every triangle of the grid at `point`: what every query of a height
    /// under a point walks, the fine cell's first, then the coarse cell's
    /// and the global ones, each once.
    pub fn at(&self, point: [f32; 2]) -> impl Iterator<Item = usize> + '_ {
        listed_at(
            &self.cells,
            &self.coarse_cells,
            &self.global_triangles,
            &self.records,
            point,
        )
    }

    /// [`Self::at`]'s triangles alone in `out`, sorted and without repeats.
    pub fn gather_at(&self, point: [f32; 2], out: &mut Vec<usize>) {
        out.clear();
        self.extend_over(point, point, out);
        out.sort_unstable();
        out.dedup();
    }

    /// [`extend_over`] this grid.
    pub fn extend_over(&self, low: [f32; 2], high: [f32; 2], out: &mut Vec<usize>) {
        extend_over(
            &self.cells,
            &self.coarse_cells,
            &self.global_triangles,
            low,
            high,
            out,
        );
        self.records.extend_over(low, high, out);
    }

    /// Adds one triangle's index.
    pub fn insert(&mut self, index: usize, triangle: &PhysicsTri) {
        if !Self::accepts(triangle) {
            return;
        }
        self.insert_accepted(index, triangle);
    }

    /// [`Self::insert`] without [`Self::accepts`]: for a grid of a ground
    /// chosen by the caller, as [`build_original_ground_grid`].
    fn insert_accepted(&mut self, index: usize, triangle: &PhysicsTri) {
        match grid_bin(&triangle.p) {
            GridBin::Global => self.global_triangles.push(index),
            bin @ GridBin::Fine { .. } => {
                bin.for_each_cell(|cell| self.cells.entry(cell).or_default().push(index))
            }
            bin @ GridBin::Coarse { .. } => {
                bin.for_each_cell(|cell| self.coarse_cells.entry(cell).or_default().push(index))
            }
        }
        self.triangle_count += 1;
    }

    /// The highest drive surface at `position` no higher than `ceiling`: the
    /// ground a loose prop lands on. See `props`.
    pub fn top_at(
        &self,
        triangles: &(impl Triangles + ?Sized),
        position: [f32; 2],
        ceiling: f32,
    ) -> Option<f32> {
        self.at(position)
            .filter_map(|index| triangles.get(index))
            .filter_map(|triangle| surface_height::triangle_height_at_xy(&triangle.p, position))
            .filter(|&height| height <= ceiling)
            .max_by(f32::total_cmp)
    }
}

/// How far from a wheel's contact the original polygon it reads its surface
/// off may lie, metres (ours: decoded right, the two agree to centimetres).
pub const SURFACE_REACH: f32 = 0.75;
/// The steepest polygon a wheel reads its surface off (ours, as
/// [`ORIGINAL_GROUND_MIN_UP`]).
pub const SURFACE_MIN_UP: f32 = 0.3;

/// The original collision's ground and unflagged upright faces, binned as the
/// drive grid bins: what a wheel reads its surface off (`car_surface`,
/// `0x5E72E0`) and, with the walls, what a car's body meets
/// ([`gather_contact`]).
#[derive(Clone, Debug, Default)]
pub struct SurfaceGrid {
    pub cells: HashMap<(i32, i32), Vec<usize>>,
    pub coarse_cells: HashMap<(i32, i32), Vec<usize>>,
    pub global_triangles: Vec<usize>,
    /// The resident records', for the merged world's grid; the lists above
    /// are then empty.
    pub records: RecordCells,
}

impl SurfaceGrid {
    /// Every polygon of the original's but the walls and the upright ones of
    /// the `0x0800` class ([`is_original_face`]).
    pub fn accepts(triangle: &PhysicsTri) -> bool {
        triangle.original_collision
            && !triangle.body_collision
            && (triangle.collision_flags & ORIGINAL_NOT_GROUND == 0
                || normalize(triangle_normal(&triangle.p))[2].abs() >= SURFACE_MIN_UP)
    }

    pub fn insert(&mut self, index: usize, triangle: &PhysicsTri) {
        if !Self::accepts(triangle) {
            return;
        }
        match grid_bin(&triangle.p) {
            GridBin::Global => self.global_triangles.push(index),
            bin @ GridBin::Fine { .. } => {
                bin.for_each_cell(|cell| self.cells.entry(cell).or_default().push(index))
            }
            bin @ GridBin::Coarse { .. } => {
                bin.for_each_cell(|cell| self.coarse_cells.entry(cell).or_default().push(index))
            }
        }
    }

    /// The flags word of the original polygon under `position` whose height
    /// there is nearest `height`, within [`SURFACE_REACH`]; none without one.
    /// Its low byte is the surface (`car_surface::of_flags`). An upright face
    /// is no wheel's surface.
    pub fn flags_at(
        &self,
        triangles: &(impl Triangles + ?Sized),
        position: [f32; 2],
        height: f32,
    ) -> Option<u16> {
        listed_at(
            &self.cells,
            &self.coarse_cells,
            &self.global_triangles,
            &self.records,
            position,
        )
        .filter_map(|index| triangles.get(index))
        .filter_map(|triangle| {
            let at = surface_height::triangle_height_at_xy(&triangle.p, position)?;
            let off = (at - height).abs();
            let lies = || normalize(triangle_normal(&triangle.p))[2].abs() >= SURFACE_MIN_UP;
            (off <= SURFACE_REACH && lies()).then_some((off, triangle.collision_flags))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, flags)| flags)
    }
}

/// Builds the collision grid over every triangle at once.
///
/// For the host's tests and probes: the runtime's grid is the resident
/// records' own ([`RecordIndex`]), which the tests hold against this.
pub fn build_collision_grid(triangles: &[PhysicsTri]) -> CollisionGrid {
    let mut grid = CollisionGrid::default();
    for (index, triangle) in triangles.iter().enumerate() {
        grid.insert(index, triangle);
    }
    grid
}

/// The original collision a cook takes: every polygon but the extruded
/// walls, each with its race barrier bits by its group, the polygon's first
/// byte (`polygon_bits`, `race_barriers`); a polygon whose group no run
/// switches on is left out, as the original leaves it off.
pub fn append_original_collision_triangles(
    bytes: &[u8],
    triangles: &mut Vec<PhysicsTri>,
    backing: &drive_backing::RenderedDriveBacking,
    polygon_bits: &dyn Fn(u8) -> Option<u16>,
) -> Result<usize, String> {
    let collision = world_collision::parse_world_collision(bytes)?;
    // The polygons the free roam takes, and the original's solid walls
    // beside them (item 106).
    let taken = |polygon: &world_collision::CollisionPolygon| {
        if polygon.visible_in_free_roam() || polygon.supplies_free_roam_chassis_wall() {
            polygon_bits((polygon.surface & 0xFF) as u8)
        } else {
            None
        }
    };
    let additional = collision
        .polygons
        .iter()
        .filter(|polygon| taken(polygon).is_some())
        .try_fold(0usize, |count, polygon| {
            count.checked_add(polygon.triangles().count())
        })
        .ok_or_else(|| "physics triangle count overflow".to_string())?;
    triangles.try_reserve_exact(additional).map_err(|error| {
        format!(
            "physics memory reserve failed additional={} total={} bytes={} error={}",
            additional,
            triangles.len().saturating_add(additional),
            triangles
                .len()
                .saturating_add(additional)
                .saturating_mul(mem::size_of::<PhysicsTri>()),
            error,
        )
    })?;
    let mut reference_flags = Vec::<u16>::new();
    reference_flags
        .try_reserve_exact(collision.polygons.len())
        .map_err(|error| {
            format!(
                "physics reference memory reserve failed count={} bytes={} error={}",
                collision.polygons.len(),
                collision
                    .polygons
                    .len()
                    .saturating_mul(mem::size_of::<u16>()),
                error,
            )
        })?;
    reference_flags.resize(collision.polygons.len(), 0);
    for reference in &collision.references {
        reference_flags[reference.polygon_index as usize] |= reference.flags;
    }
    let before = triangles.len();
    for (polygon_index, polygon) in collision.polygons.iter().enumerate() {
        let Some(barrier) = taken(polygon) else {
            continue;
        };
        for points in polygon.triangles() {
            let normal = triangle_normal(&points);
            let normal_length = dot(normal, normal).sqrt();
            if normal_length <= 0.0001 {
                continue;
            }
            let up = normal[2].abs() / normal_length;
            let vertical_span = points
                .iter()
                .map(|point| point[2])
                .fold((f32::INFINITY, f32::NEG_INFINITY), |span, z| {
                    (span.0.min(z), span.1.max(z))
                });
            // The 0x34134 collision is the whole vertical stack at an XY,
            // not a ground plane, and none of it is rendered. Without this
            // test every overpass and upper deck became invisible drivable
            // road: measured at 39% of sampled points across G37/G38/M32/
            // M36/P34, median 8.41 m above the visible road, up to 29.64 m.
            let centroid = [
                (points[0][0] + points[1][0] + points[2][0]) / 3.0,
                (points[0][1] + points[1][1] + points[2][1]) / 3.0,
                (points[0][2] + points[1][2] + points[2][2]) / 3.0,
            ];
            let drive_surface = ORIGINAL_COLLISION_DRIVE_SURFACE
                && up >= surface_height::DRIVE_SURFACE_MIN_UP
                && backing.allows_drive_surface(centroid, ORIGINAL_COLLISION_BACKING_TOLERANCE);
            triangles.push(PhysicsTri {
                p: points,
                drive_surface,
                // A fallback beneath gaps in the visible mesh, which is what
                // these polygons were introduced for, not the preferred
                // surface. Visible road is 3 and pavement is 2.
                drive_surface_priority: if drive_surface { 1 } else { 0 },
                // Visible structure supplements the original mesh. Only
                // genuinely upright original faces are walls; the previous
                // 0.72 threshold overlapped drive support from 0.28 upward,
                // turning ordinary ramps and terrain slopes into barriers.
                body_collision: polygon.supplies_free_roam_chassis_wall()
                    && up < 0.12
                    && vertical_span.1 - vertical_span.0 > 0.18,
                body_one_sided: false,
                // A solid wall holds whichever way the car comes, as the
                // fences do.
                body_ledge_departure: !polygon.supplies_free_roam_chassis_wall(),
                collision_source: if polygon.supplies_free_roam_chassis_wall() {
                    ORIGINAL_WALL_SOURCE
                } else {
                    0x4f52_4947
                },
                original_collision: true,
                collision_surface: polygon.surface,
                collision_flags: polygon.flags,
                collision_material: polygon.material,
                collision_reference_flags: reference_flags[polygon_index],
                barrier,
            });
        }
    }
    Ok(triangles.len() - before)
}

pub fn build_physics_triangles(
    render_triangles: &[SourceTri],
    primary_records: &[Vec<u8>],
    supplemental_records: &[&[u8]],
    polygon_bits: &dyn Fn(u8) -> Option<u16>,
) -> Result<(Vec<PhysicsTri>, usize), String> {
    let mut triangles = Vec::<PhysicsTri>::new();
    let visual_count = render_triangles
        .iter()
        .filter(|triangle| triangle.drive_surface || triangle.body_collision)
        .count();
    triangles.try_reserve_exact(visual_count).map_err(|error| {
        format!(
            "physics memory reserve failed count={} bytes={} error={}",
            visual_count,
            visual_count.saturating_mul(mem::size_of::<PhysicsTri>()),
            error,
        )
    })?;
    // Built from the rendered drive surfaces before any original collision is
    // appended, so it describes only what the player can actually see.
    let backing = drive_backing::RenderedDriveBacking::build(
        render_triangles
            .iter()
            .filter(|triangle| triangle.drive_surface)
            .map(|triangle| triangle.p),
    );
    let mut original_count = 0usize;
    for bytes in primary_records {
        original_count +=
            append_original_collision_triangles(bytes, &mut triangles, &backing, polygon_bits)?;
    }
    // Scenery-only supplemental records normally have no topology container.
    // Include original collision when present, but absence is valid here.
    for bytes in supplemental_records {
        if let Ok(count) =
            append_original_collision_triangles(bytes, &mut triangles, &backing, polygon_bits)
        {
            original_count += count;
        }
    }
    triangles.try_reserve_exact(visual_count).map_err(|error| {
        format!(
            "physics memory reserve failed additional={} total={} bytes={} error={}",
            visual_count,
            triangles.len().saturating_add(visual_count),
            triangles
                .len()
                .saturating_add(visual_count)
                .saturating_mul(mem::size_of::<PhysicsTri>()),
            error,
        )
    })?;
    triangles.extend(
        render_triangles
            .iter()
            .filter(|triangle| triangle.drive_surface || triangle.body_collision)
            .map(|triangle| PhysicsTri {
                p: triangle.p,
                drive_surface: triangle.drive_surface,
                drive_surface_priority: triangle.drive_surface_priority,
                body_collision: triangle.body_collision,
                body_one_sided: triangle.body_one_sided,
                body_ledge_departure: triangle.body_ledge_departure,
                collision_source: triangle.collision_source,
                original_collision: triangle.original_collision,
                collision_surface: 0,
                collision_flags: 0,
                collision_material: 0,
                collision_reference_flags: 0,
                barrier: triangle.barrier,
            }),
    );
    Ok((triangles, original_count))
}

/// Builds the drive-surface grid over every triangle at once. See
/// [`build_collision_grid`] for why this is a loop over `insert`.
pub fn build_drive_surface_grid(triangles: &[PhysicsTri]) -> DriveSurfaceGrid {
    let mut grid = DriveSurfaceGrid::default();
    for (index, triangle) in triangles.iter().enumerate() {
        grid.insert(index, triangle);
    }
    grid
}

/// The drive grid over the original's ground ([`is_original_ground`])
/// whatever [`original_ground`] says: for host tests and harnesses, which
/// run with the switch off, to stand a car on the ground the runtime uses.
pub fn build_original_ground_grid(triangles: &[PhysicsTri]) -> DriveSurfaceGrid {
    let mut grid = DriveSurfaceGrid::default();
    for (index, triangle) in triangles.iter().enumerate() {
        if is_original_ground(triangle) {
            grid.insert_accepted(index, triangle);
        }
    }
    grid
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(z: f32, drive: bool, body: bool) -> PhysicsTri {
        PhysicsTri {
            p: [[0.0, 0.0, z], [4.0, 0.0, z], [0.0, 4.0, z]],
            drive_surface: drive,
            drive_surface_priority: if drive { 3 } else { 0 },
            body_collision: body,
            body_one_sided: false,
            body_ledge_departure: false,
            collision_source: 0,
            original_collision: false,
            collision_surface: 0,
            collision_flags: 0,
            collision_material: 0,
            collision_reference_flags: 0,
            barrier: 0,
        }
    }

    /// The cells' own floor is the library's, over cell edges, halves,
    /// what no `i32` holds and what is no number.
    #[test]
    fn the_cells_floor_is_the_librarys() {
        let mut state = 99u32;
        for k in 0..400_000 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            for value in [
                f32::from_bits(state),
                k as f32 * 0.25 - 50_000.0,
                (state >> 8) as f32 / 1_024.0 - 8_192.0,
            ] {
                assert_eq!(floor(value), value.floor() as i32, "{value}");
            }
        }
    }

    /// A vertex far out or no number at all costs a record's index nothing,
    /// and its triangle is still asked about; one with no triangles, or none
    /// a list takes, is an index of nothing.
    #[test]
    fn a_stray_vertex_does_not_stretch_a_records_index() {
        let triangle = |p: [[f32; 3]; 3]| PhysicsTri {
            p,
            body_collision: true,
            ..PhysicsTri::inert()
        };
        let near = triangle([[1.0, 1.0, 0.0], [5.0, 1.0, 0.0], [1.0, 5.0, 0.0]]);
        let plain = RecordIndex::build(std::slice::from_ref(&near))
            .unwrap()
            .bytes();
        for far in [1.0e6, -3.0e8, f32::MAX, f32::INFINITY, f32::NAN] {
            let stray = triangle([[far, far, 0.0]; 3]);
            let index = Arc::new(RecordIndex::build(&[near.clone(), stray]).unwrap());
            assert!(index.bytes() <= plain + 16, "{} for {far}", index.bytes());
            let mut grid = CollisionGrid::default();
            grid.records.push(1_000, &index, List::Walls);
            let mut out = Vec::new();
            grid.gather([2.0, 2.0], [3.0, 3.0], &mut out);
            assert_eq!(out, [1_000, 1_001], "{far}");
        }
        for none in [&[][..], &[PhysicsTri::inert()]] {
            let index = Arc::new(RecordIndex::build(none).unwrap());
            for list in List::ALL {
                assert_eq!(index.count(list), 0);
                let mut cells = RecordCells::default();
                cells.push(0, &index, list);
                assert_eq!(cells.entries(), 0);
            }
        }
    }

    /// The original's unflagged upright is the car's body's and no wheel's:
    /// in the contact's list, not ground, and never the surface read where
    /// it stands. An upright of the `0x0800` class is in neither.
    #[test]
    fn an_upright_face_is_the_bodys_and_no_wheels() {
        let upright = |flags: u16| PhysicsTri {
            p: [[0.0, 1.0, 0.0], [4.0, 1.0, 0.0], [0.0, 1.1, 2.0]],
            original_collision: true,
            collision_flags: flags,
            ..PhysicsTri::inert()
        };
        let triangles = vec![upright(0x4101), upright(0x0801), upright(0x0008)];
        assert_eq!(
            triangles.iter().map(is_original_face).collect::<Vec<_>>(),
            [true, false, true]
        );
        assert!(!triangles.iter().any(is_original_ground));
        let mut grid = SurfaceGrid::default();
        for (index, triangle) in triangles.iter().enumerate() {
            grid.insert(index, triangle);
        }
        let mut contact = Vec::new();
        let walls = CollisionGrid::default();
        gather_contact(&walls, &grid, [0.0; 2], [2.0; 2], false, &mut contact);
        assert_eq!(contact, [0, 2]);
        assert_eq!(grid.flags_at(&triangles, [1.0, 1.02], 0.4), None);
    }

    /// A wheel reads the surface of the original polygon under it at its
    /// own height: the dirt at the road's height, not the deck over it, and
    /// nothing from a drawn triangle, a wall or a polygon out of reach.
    #[test]
    fn a_wheel_reads_the_original_ground_under_it() {
        let original = |z: f32, flags: u16| PhysicsTri {
            original_collision: true,
            collision_flags: flags,
            ..flat(z, false, false)
        };
        let triangles = vec![
            flat(1.02, true, false),
            original(1.0, 0x0008),
            original(6.0, 0x1001),
            PhysicsTri {
                body_collision: true,
                ..original(1.0, 0x1214)
            },
        ];
        let mut grid = SurfaceGrid::default();
        for (index, triangle) in triangles.iter().enumerate() {
            grid.insert(index, triangle);
        }
        assert_eq!(grid.flags_at(&triangles, [1.0, 1.0], 1.02), Some(0x0008));
        assert_eq!(grid.flags_at(&triangles, [1.0, 1.0], 6.1), Some(0x1001));
        assert_eq!(grid.flags_at(&triangles, [1.0, 1.0], 3.5), None);
        assert_eq!(grid.flags_at(&triangles, [9.0, 9.0], 1.0), None);
    }

    fn wall(from: [f32; 2], to: [f32; 2]) -> PhysicsTri {
        PhysicsTri {
            p: [
                [from[0], from[1], 0.0],
                [to[0], to[1], 0.0],
                [to[0], to[1], 3.0],
            ],
            ..flat(0.0, false, true)
        }
    }

    /// The gather finds a wall whose footprint reaches the box and nothing
    /// that does not, across a cell border, in the coarse layer and in the
    /// global list, and each only once.
    #[test]
    fn the_gather_takes_what_reaches_the_box_and_no_more() {
        let triangles = vec![
            // Straddles the fine border at x = 12.
            wall([11.0, 1.0], [13.0, 1.0]),
            // In the cell beyond: only the old one-cell margin took it.
            wall([26.0, 1.0], [28.0, 1.0]),
            // Over more than 96 fine cells: coarse.
            wall([-80.0, -80.0], [90.0, 90.0]),
            // Over more than 256 coarse cells: global.
            wall([-1_000.0, -1_000.0], [1_000.0, 1_000.0]),
        ];
        let grid = build_collision_grid(&triangles);
        assert!(grid.coarse_cells.values().any(|held| held.contains(&2)));
        assert_eq!(grid.global_triangles, vec![3]);
        let mut found = Vec::new();
        grid.gather([9.0, -1.0], [11.5, 2.0], &mut found);
        assert_eq!(found, vec![0, 2, 3]);
        grid.gather([12.5, -1.0], [14.0, 2.0], &mut found);
        assert_eq!(found, vec![0, 2, 3]);
        grid.gather([25.5, 0.0], [27.0, 2.0], &mut found);
        assert_eq!(found, vec![1, 2, 3]);
    }

    /// A loose prop lands on the highest drive surface under it that is not
    /// above it: a deck over a road holds it, the road beneath does not, and
    /// a wall or a roof over its head is not ground.
    #[test]
    fn the_ground_under_a_prop_is_the_highest_drive_surface_below_it() {
        let triangles = vec![
            flat(0.0, true, false),
            flat(5.0, true, false),
            flat(2.0, false, true),
        ];
        let grid = build_drive_surface_grid(&triangles);
        assert_eq!(grid.top_at(&triangles, [1.0, 1.0], 6.0), Some(5.0));
        assert_eq!(grid.top_at(&triangles, [1.0, 1.0], 4.9), Some(0.0));
        assert_eq!(grid.top_at(&triangles, [1.0, 1.0], -0.1), None);
        assert_eq!(grid.top_at(&triangles, [9.0, 9.0], 6.0), None);
    }

    /// The two-build bug this pins down.
    ///
    /// A backdrop record is scenery and nothing else. The panorama collides
    /// with nothing, so it carries no `0x80034130` topology container, and
    /// every one of the 112 records above index 280 in Bayview is like that
    /// while all 255 driving records carry one.
    ///
    /// `build_physics_triangles` is strict about its primary records, because
    /// a driving record with no collision is a parse failure worth stopping
    /// for, and deliberately tolerant about its supplemental ones. v42 put the
    /// backdrop records on the strict side: every region prefetch failed with
    /// `collision chunk 0x80034130 not found`, 41 times in run 0026, and when
    /// v43 moved the same admission into the initial load the runtime stopped
    /// booting.
    ///
    /// Neither build could fail on the host, because nothing asserted which
    /// side a collisionless record belongs on. This does.
    #[test]
    fn a_record_without_collision_is_fatal_as_primary_and_fine_as_supplemental() {
        // Any buffer with no topology chunk in it. The panorama records are
        // scenery containers, which is a different chunk entirely.
        let scenery_only = vec![0u8; 64];

        let as_primary = build_physics_triangles(&[], &[scenery_only.clone()], &[], &|_| Some(0));
        assert!(
            as_primary.is_err(),
            "a primary record with no collision has to be an error: that is a parse failure"
        );

        let as_supplemental =
            build_physics_triangles(&[], &[], &[scenery_only.as_slice()], &|_| Some(0))
                .expect("a supplemental record with no collision is ordinary and must be accepted");
        assert_eq!(
            as_supplemental.1, 0,
            "it contributes no original collision, which is the point of it"
        );
    }

    /// The v34 decision, which had no regression test: original collision is
    /// not a drive surface. It is not a ground model - only 0.4% of its flat
    /// polygons in G37 sit within 0.25 m of the rendered road - and while it
    /// was on, 495 of 807 accepted triangles there were slope rather than
    /// ground, sitting a median 13.16 m above the road.
    #[test]
    fn original_collision_is_not_a_drive_surface() {
        assert!(
            !ORIGINAL_COLLISION_DRIVE_SURFACE,
            "turning this back on needs a hardware run, not a rebuild"
        );
    }

    #[test]
    fn the_drive_grid_indexes_only_drive_surfaces() {
        let triangles = vec![flat(1.0, true, false), flat(2.0, false, true)];
        let grid = build_drive_surface_grid(&triangles);
        let indexed: usize =
            grid.cells.values().map(|cell| cell.len()).sum::<usize>() + grid.global_triangles.len();
        assert!(indexed >= 1, "the drive surface must be indexed somewhere");
    }

    #[test]
    fn the_collision_grid_indexes_only_body_collision() {
        let triangles = vec![flat(1.0, true, false), flat(2.0, false, true)];
        let grid = build_collision_grid(&triangles);
        let indexed: usize =
            grid.cells.values().map(|cell| cell.len()).sum::<usize>() + grid.global_triangles.len();
        assert!(indexed >= 1, "the body face must be indexed somewhere");
    }

    #[test]
    fn a_triangle_spanning_several_cells_is_reachable_from_each_of_them() {
        let mut wide = flat(1.0, true, false);
        wide.p = [[0.0, 0.0, 1.0], [40.0, 0.0, 1.0], [0.0, 40.0, 1.0]];
        let grid = build_drive_surface_grid(&[wide]);
        let touched = grid.cells.len() + grid.global_triangles.len();
        assert!(touched > 1, "a 40 m triangle must not live in one cell");
    }

    /// The collision grid's gather as it was before its original lists
    /// (v87), word for word: every fine, coarse and global entry under the
    /// box, sorted, without repeats.
    fn gather_as_before(grid: &CollisionGrid, low: [f32; 2], high: [f32; 2]) -> Vec<usize> {
        let mut out = Vec::new();
        let (x0, y0) = fine_cell(low);
        let (x1, y1) = fine_cell(high);
        for y in y0..=y1 {
            for x in x0..=x1 {
                if let Some(held) = grid.cells.get(&(x, y)) {
                    out.extend(held.iter().copied());
                }
            }
        }
        let (x0, y0) = coarse_cell(low);
        let (x1, y1) = coarse_cell(high);
        for y in y0..=y1 {
            for x in x0..=x1 {
                if let Some(held) = grid.coarse_cells.get(&(x, y)) {
                    out.extend(held.iter().copied());
                }
            }
        }
        out.extend(grid.global_triangles.iter().copied());
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The original's lists (`CollisionGrid::original`) answer every box as
    /// the whole grid with the drawn walls taken out after did
    /// (`drawn_walls::keep_original`), over fine, coarse and global
    /// triangles; the whole grid's own answer is what it was; the contact's
    /// gather (`gather_contact`) with the drawn walls is the old list and
    /// without them the old list filtered.
    #[test]
    fn the_original_lists_answer_as_the_filtered_grid() {
        let mut triangles = Vec::new();
        for k in 0..4_000u32 {
            let x = ((k * 37) % 300) as f32 - 150.0;
            let y = ((k * 53) % 300) as f32 - 150.0;
            // Mostly small faces, some across many fine cells (coarse) and
            // a few across a whole region (global).
            let size = match k % 97 {
                0 => 2_000.0,
                1..=6 => 140.0,
                _ => 3.0 + (k % 5) as f32,
            };
            let mut triangle = flat(0.0, false, true);
            triangle.p = [[x, y, 0.0], [x + size, y, 0.0], [x, y + size, 2.0]];
            match k % 4 {
                // The original's walls and the drawn walls.
                0 | 1 => triangle.original_collision = true,
                2 => {}
                // The original's ground: in the surface grid, not this one.
                _ => {
                    triangle.original_collision = true;
                    triangle.body_collision = false;
                    triangle.p[2][2] = 0.0;
                }
            }
            triangles.push(triangle);
        }
        let mut grid = CollisionGrid::default();
        let mut surface = SurfaceGrid::default();
        for (index, triangle) in triangles.iter().enumerate() {
            grid.insert(index, triangle);
            surface.insert(index, triangle);
        }
        assert!(grid.original.global_triangles.len() > 2);
        assert!(!grid.original.coarse_cells.is_empty());
        let keep = |list: &[usize]| -> Vec<usize> {
            list.iter()
                .copied()
                .filter(|&index| triangles[index].original_collision)
                .collect()
        };
        let mut out = Vec::new();
        let mut contact = Vec::new();
        let mut walked = (0usize, 0usize);
        for k in 0..400u32 {
            let x = ((k * 29) % 340) as f32 - 170.0;
            let y = ((k * 31) % 340) as f32 - 170.0;
            let half = [1.0, 4.0, 9.0, 30.0][k as usize % 4];
            let (low, high) = ([x - half, y - half], [x + half, y + half]);
            let before = gather_as_before(&grid, low, high);
            grid.gather(low, high, &mut out);
            assert_eq!(out, before, "the whole grid's gather at {low:?}");
            grid.gather_original(low, high, &mut out);
            assert_eq!(out, keep(&before), "the original's at {low:?}");
            walked.0 += before.len();
            walked.1 += out.len();
            // The contact's: the walls and the surface grid's ground.
            let mut old = before.clone();
            extend_over(
                &surface.cells,
                &surface.coarse_cells,
                &surface.global_triangles,
                low,
                high,
                &mut old,
            );
            old.sort_unstable();
            old.dedup();
            gather_contact(&grid, &surface, low, high, true, &mut contact);
            assert_eq!(contact, old, "the contact's with the drawn walls");
            gather_contact(&grid, &surface, low, high, false, &mut contact);
            assert_eq!(contact, keep(&old), "the contact's without them");
        }
        assert!(walked.1 < walked.0, "{walked:?}");
        grid.clear();
        assert_eq!(grid.original.entries(), 0);
        assert_eq!(grid.triangle_count, 0);
    }
}
