use crate::car_materials;
use crate::car_materials::SurfaceClass;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::sync::Arc;

use gizmo_nfs::{CarTypeInfo, Grp, NfsMeshPart, NfsTexture};

/// A worker's load let go part way, a file of its own.
#[path = "load_hold.rs"]
pub mod load_hold;

#[derive(Clone)]
pub struct CarTriangle {
    pub p: [[f32; 3]; 3],
    pub uv: [[f32; 2]; 3],
    pub texture: Option<usize>,
    pub base_color: [u8; 3],
    /// What the game calls this surface, from the material table rather than
    /// from the part name. See `car_materials::SurfaceClass`.
    pub surface: SurfaceClass,
    /// The stored vertex normals, turned with the part: the original lights
    /// each vertex from its own (`car_light`, item 40).
    pub n: [[f32; 3]; 3],
    /// The run's material shader, an index into [`PlayerCarAsset::shaders`].
    pub shader: u16,
    /// The run's texture hash, out of the solid's `0x00134012` list, whether
    /// or not the car's own pack holds it: some live in `GLOBALB.BUN`
    /// (item 52). 0 for a part with no runs.
    pub texture_hash: u32,
    /// Whether the run binds the environment map (its flag `0x100`,
    /// `car_markers::RUN_ENVMAP`), which takes `IDI_CAR_FX`'s environment
    /// term (item 14).
    pub envmap: bool,
}

pub struct PlayerCarAsset {
    pub name: String,
    /// The whole car, its wheels placed: for the PC's viewer and probes,
    /// which ask for it ([`CarSource::set_whole`]); empty otherwise. The
    /// runtime draws the models below, and this is as large as all of them.
    pub triangles: Vec<CarTriangle>,
    /// Body geometry retained separately for runtimes that can instance wheels.
    pub body_model: Vec<CarTriangle>,
    /// The head-lamp lenses, a subset of `body_model`, for the additive pass.
    pub headlight_model: Vec<CarTriangle>,
    /// The brake/tail-light lenses, likewise.
    pub brakelight_model: Vec<CarTriangle>,
    /// One wheel centred at the origin in the source model's coordinate frame.
    pub wheel_model: Vec<CarTriangle>,
    /// The brake disc and caliper assembly, centred the same way.
    ///
    /// Drawn at each wheel but **not** rolled with it: the part is a whole
    /// assembly, and a caliper that spun with the disc would be worse than
    /// no caliper. The disc's own rotation is invisible on a round face.
    /// The front wheels'.
    pub brake_model: Vec<CarTriangle>,
    /// The rear wheels' own, `<CAR>_KIT00_REAR_BRAKE_A`, placed the same
    /// way; the rear wheels take the front's when a car has none.
    pub rear_brake_model: Vec<CarTriangle>,
    /// A fitted spinner's disc (`car_rims`), in the wheel's frame, turned on
    /// its own; empty otherwise.
    pub spinner_model: Vec<CarTriangle>,
    /// The decals (`car_decals`): each zone's layout solid, only the runs
    /// whose position holds a decal, bound to its texture; blended over the
    /// body at the texture's alpha (its blend byte 1), after the glass.
    pub decal_model: Vec<CarTriangle>,
    /// The decals whose layout rides an opening (`car_openings::Table`, the
    /// layouts' slots 52 to 58 as the solids'), out of `decal_model`: the
    /// hood's, the trunk's, the left door's and the right's, drawn with
    /// their opening's motion; empty on a racer's car.
    pub opening_decal_models: [Vec<CarTriangle>; 4],
    /// The fitted hood's faces, out of `body_model`, which the paint
    /// screen's engine opens (`car_hood`): its solids and their undersides.
    pub hood_model: Vec<CarTriangle>,
    /// How the hood opens, out of the car's `PARTS_ANIMATIONS.bin`.
    pub hood_open: Option<crate::car_hood::HoodOpen>,
    /// A fitted split hood's (DOORS_HOODS.md): its two halves' banks,
    /// row 0 then row 1, and whether they run at COPPERHEAD's rates; the
    /// hood model is row 0 (with the underside), [`Self::hood_half_model`]
    /// row 1.
    pub hood_split: Option<HoodSplit>,
    pub hood_half_model: Vec<CarTriangle>,
    /// The trunk's and the two doors' faces, out of `body_model`, which a
    /// magazine shoot opens (`car_openings`): the solids the openings'
    /// table puts on each; empty on a racer's car, whose stay in the body.
    pub opening_models: [Vec<CarTriangle>; 3],
    /// How each opens (REG), in the same order: trunk, left door, right.
    pub opening_opens: [Option<crate::car_hood::HoodOpen>; 3],
    /// The doors' other styles (`car_openings::bank`), left then right, by
    /// style 0 to 6: REG, SCISSOR, SUICIDE, WIDE1 to WIDE4.
    pub door_styles: [Vec<Option<crate::car_hood::HoodOpen>>; 2],
    /// The engine an open hood shows (`car_hood`): the engine's slot 13
    /// part at the performance parts' level (`0x639xxx`), which the stock
    /// selection leaves out with the rest of `group_of`'s hidden parts;
    /// drawn only while the hood is not shut.
    pub engine_model: Vec<CarTriangle>,
    /// The trunk's audio (`car_trunk_audio`, the player's car's): the
    /// layout's two solids and each offered position's component at its
    /// marker, [0] with the positions' empty meshes (on the road), [1] with
    /// the fitted components (the front end and a shoot's camera).
    pub audio_models: [Vec<CarTriangle>; 2],
    pub wheel_source_radius: f32,
    /// How far each wheel's model is stretched across, on top of its scale:
    /// a rim to the record's tyre width (`0x61FE10`), 1 for the car's own.
    pub wheel_lateral_stretch: [f32; 4],
    /// The fitted rim's part hash; `None` for the car's own wheel.
    pub rim: Option<u32>,
    /// What of the fitted rim's files did not read, for the run log.
    pub rim_error: Option<String>,
    /// Decoded stock body bounds in the same +X forward, +Y left, +Z up
    /// coordinate frame used by handling and wheel placement.
    pub body_bounds_min: [f32; 3],
    pub body_bounds_max: [f32; 3],
    /// Each Body shop slot's fitted part as drawn, its box in the same
    /// frame, for the shops' camera to centre on (`garage_camera`); `None`
    /// where nothing of the slot is drawn.
    pub slot_boxes: [Option<([f32; 3], [f32; 3])>; crate::car_body::SLOT_COUNT],
    /// The windshield's middle in the same frame (`decal_view`).
    pub windshield: Option<[f32; 3]>,
    /// Shared with the source that decoded them ([`CarSource`]).
    pub textures: Vec<Arc<NfsTexture>>,
    /// Each of `textures`' pack blend byte (`+0x56`, `0x5BCC30`) by its
    /// hash, where its pack was read: a lamp's glass sheet is added
    /// (`car_materials::texture_alpha_in_pack`).
    pub blends: HashMap<u32, u8>,
    /// The `GLOBALB.BUN` textures the models asked for before
    /// [`Self::bind_global_textures`] answered.
    pub global_textures: BTreeSet<u32>,
    /// Which of `textures` is the car's in-game shadow, `<CAR>_SHADOWIG`,
    /// the name the original builds in `0x638190`. See `car_shadow`.
    pub shadow_slot: Option<usize>,
    /// Which is the underglow's light on the ground, `<CAR>_NEON`, beside the
    /// shadow in `0x638190` and drawn on its grid (item 136, `car_neon`).
    pub neon_slot: Option<usize>,
    pub selected_parts: usize,
    pub body_triangles: usize,
    pub wheel_triangles: usize,
    pub textured_triangles: usize,
    /// Lens triangles whose `_GLASS_OFF` turned out to be a flat tint sheet
    /// and which therefore wear the lamp art instead.
    ///
    /// Reported so a runlog can say the fallback fired. The 240SX's tail light
    /// is 44 triangles across `BRAKELIGHT_A` plus 30 on `_B`, and before this
    /// they all drew as flat black.
    pub lens_art_fallbacks: usize,
    pub handling: CarTypeInfo,
    /// The shaders [`CarTriangle::shader`] indexes, with the executable's
    /// redirects applied: see [`MaterialLookup::shader_index`].
    pub shaders: Vec<car_materials::CarShader>,
    /// The fitted parts' lamp markers, one per name, which the car's flares
    /// are built on (`0x6204D0`, `world_flares::car_lamp`).
    pub lamp_markers: Vec<LampMarker>,
    /// The Body shop's options for this car, and what is fitted (item 18).
    pub body_catalogue: crate::car_body::Catalogue,
    pub body: crate::car_body::Fitted,
    /// Where the nitrous's flame and purge sit.
    pub effect_seats: EffectSeats,
    /// A racer's B, C and D (item 160, [`CarSource::set_levels`]); empty
    /// for the player's car.
    pub levels: Vec<LevelModels>,
}

/// Where the car's nitrous effects sit, in its own frame
/// (`tools/research-run46-51/SHOPS2.md` 2.3, `0x638190`, `0x634800`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EffectSeats {
    /// The boost's flame: every exhaust marker on the drawn parts, where
    /// the tips sit (`car_markers::exhaust_seats`).
    pub exhausts: Vec<[f32; 3]>,
    /// The purge's hood nozzles, `NOS_PURGE_LEFT` and `NOS_PURGE_RIGHT` on
    /// the base; the right one is flagged to mirror.
    pub purge_hood: [Option<[f32; 3]>; 2],
    /// The purge's wheel nozzles, the front wheels' centres plus their radius
    /// along x, left then right; the left one is flagged to mirror.
    pub purge_wheel: [Option<[f32; 3]>; 2],
    /// The underglow's tubes (`0x634800`): `FRONT_NEON_<i>_START` to
    /// `_END`, `SIDE_NEON_...` and `REAR_NEON_...`, i 0 to 2, on the fitted
    /// front bumper, skirts and rear bumper (or the wide body), once each.
    pub neon: Vec<[[f32; 3]; 2]>,
    /// The engine neon's tubes (`0x6358E7`, N22): the complete
    /// `ENGINE_NEON_START_i` to `END_i` pairs, i 0 to 4, on the fitted
    /// engine's solid (car slot 13), which only the level 3 engine's
    /// models carry; in the car's frame, not the hood's.
    pub engine_neon: Vec<[[f32; 3]; 2]>,
    /// The trunk neon's (`0x6358E7`, N22): the complete
    /// `MARKER_TRUNK_NEON_START_i` to `END_i` pairs, i 0 to 3, on the
    /// fitted CUSTOM layout's solid, in the car's frame.
    pub trunk_neon: Vec<[[f32; 3]; 2]>,
    /// The damage's parts' markers on the drawn parts (item 192,
    /// `car_damage::PARTS`, `0x610E00`), in the geometry's order: the part's
    /// index and the marker's frame, where its break bursts (`0x615CC0`).
    pub damage: Vec<(usize, crate::car_markers::Matrix)>,
}

/// What a texture out of `GLOBALB.BUN` does for the faces that ask for it
/// (item 52).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlobalTexture {
    /// It carries an image: the faces are drawn with it, from this slot.
    Bound(usize),
    /// It is one colour: the faces take the colour and keep their
    /// per-vertex light.
    Flat([u8; 3]),
}

impl PlayerCarAsset {
    /// The texture hashes the drawn models' untextured faces ask for, which
    /// the car's own pack does not hold.
    pub fn wanted_global_textures(&self) -> BTreeSet<u32> {
        self.body_model
            .iter()
            .chain(&self.hood_model)
            .chain(&self.hood_half_model)
            .chain(self.audio_models.iter().flatten())
            .chain(self.opening_models.iter().flatten())
            .chain(&self.engine_model)
            .chain(&self.wheel_model)
            .chain(&self.brake_model)
            .chain(&self.rear_brake_model)
            .chain(&self.spinner_model)
            .chain(
                self.levels
                    .iter()
                    .flat_map(|level| level.models().into_iter().flatten()),
            )
            .filter(|triangle| triangle.texture.is_none() && triangle.texture_hash != 0)
            .map(|triangle| triangle.texture_hash)
            .collect()
    }

    /// Hands the drawn models' untextured faces what `found` holds for
    /// their texture hash.
    pub fn bind_global_textures(&mut self, found: &BTreeMap<u32, GlobalTexture>) {
        self.global_textures = self.wanted_global_textures();
        let levels = self
            .levels
            .iter_mut()
            .flat_map(|level| level.models_mut().into_iter());
        let [trunk, left, right] = &mut self.opening_models;
        let [audio_empty, audio_fitted] = &mut self.audio_models;
        for model in [
            &mut self.body_model,
            &mut self.hood_model,
            &mut self.hood_half_model,
            trunk,
            left,
            right,
            &mut self.engine_model,
            audio_empty,
            audio_fitted,
            &mut self.wheel_model,
            &mut self.brake_model,
            &mut self.rear_brake_model,
            &mut self.spinner_model,
        ]
        .into_iter()
        .chain(levels)
        {
            for triangle in model
                .iter_mut()
                .filter(|triangle| triangle.texture.is_none())
            {
                match found.get(&triangle.texture_hash) {
                    Some(GlobalTexture::Bound(slot)) => triangle.texture = Some(*slot),
                    Some(GlobalTexture::Flat(colour)) => triangle.base_color = *colour,
                    None => {}
                }
            }
        }
    }

    /// Lets go of what nobody reads once the car is on the GPU: its models
    /// and its textures' texels, 2 to 5 MB. The lamps' lenses stay, which
    /// the additive pass draws from here each frame, and each texture's
    /// name, hash and size.
    pub fn let_go_uploaded(&mut self) {
        self.triangles = Vec::new();
        for model in [
            &mut self.body_model,
            &mut self.wheel_model,
            &mut self.brake_model,
            &mut self.rear_brake_model,
            &mut self.spinner_model,
            &mut self.decal_model,
            &mut self.hood_model,
            &mut self.hood_half_model,
            &mut self.engine_model,
        ]
        .into_iter()
        .chain(&mut self.opening_decal_models)
        .chain(&mut self.opening_models)
        .chain(&mut self.audio_models)
        {
            *model = Vec::new();
        }
        self.levels = Vec::new();
        for texture in &mut self.textures {
            let mut bare = NfsTexture::default();
            bare.name = texture.name.clone();
            bare.hash = texture.hash;
            bare.width = texture.width;
            bare.height = texture.height;
            *texture = Arc::new(bare);
        }
    }
}

/// A lamp marker: its name hash, its seat in car space, and the way its
/// frame's third row points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LampMarker {
    pub hash: u32,
    pub position: [f32; 3],
    pub direction: [f32; 3],
}

/// The six lamp marker names `0x6204D0` makes flares of.
const LAMP_MARKERS: [&str; 6] = [
    "LEFT_HEADLIGHT",
    "RIGHT_HEADLIGHT",
    "CENTRE_HEADLIGHT",
    "LEFT_BRAKELIGHT",
    "RIGHT_BRAKELIGHT",
    "CENTRE_BRAKELIGHT",
];

/// GlobalB stores the lateral value at the outside wheel plane. The decoded
/// tyre width therefore has to move the render/contact centre half a tyre
/// inward; treating the value as the centre made all four tyres protrude.
pub fn wheel_contact_lateral(lateral: f32, tyre_width: f32) -> f32 {
    lateral.signum() * (lateral.abs() - tyre_width.abs() * 0.5).max(0.0)
}

/// The stock wheel is authored with its decorated/hub face toward source -Y.
/// Keep that source orientation on the car's -Y side and mirror it for +Y.
/// Mirroring the local axle coordinate (rather than rotating the whole wheel)
/// leaves the tyre tread, steering axis, and rolling axis in car space.
pub fn wheel_mesh_lateral_scale(lateral: f32) -> f32 {
    if lateral > 0.0 {
        -1.0
    } else {
        1.0
    }
}

/// The doorline the skin takes (`0x612B70`): `_DOORLINE_WIDEBODY` with a
/// wide body fitted, `_DOORLINE_KIT` with a front or rear bumper or a skirt
/// above stock (the original tests car slots 1, 2 and 11 by their part's
/// level), `_DOORLINE` otherwise.
pub fn doorline_suffix(
    catalogue: &crate::car_body::Catalogue,
    body: &crate::car_body::Fitted,
) -> &'static str {
    use crate::car_body::BodySlot;
    let level = |slot: BodySlot| {
        catalogue
            .options(slot)
            .get(body.choice[slot.index()])
            .map_or(0, |option| option.level)
    };
    if level(BodySlot::Widebody) > 0 {
        "_DOORLINE_WIDEBODY"
    } else if [BodySlot::FrontBumper, BodySlot::RearBumper, BodySlot::Skirt]
        .into_iter()
        .any(|slot| level(slot) > 0)
    {
        "_DOORLINE_KIT"
    } else {
        "_DOORLINE"
    }
}

/// The seat of a car's own spoiler or roof scoop: the base's `SPOILER` or
/// `ROOF_SCOOP` marker, by its whole frame, as the shared ones are seated
/// (`BODYSHOP_NOS.md` A.3). All fifteen of the player cars' stock spoilers
/// are modelled about it, fourteen carrying the marker's frame as their own
/// matrix and the Mustang GT's none (run 0057, mark 5).
///
/// Every other solid of the car stands as its file has it. The original's
/// draw takes a solid with the matrix it is given (`0x5C5930`), the car's for
/// each slot (`0x617440`), and reads no matrix out of the solid: what a
/// header carries (`0x134011`, `+0x70`) is the modeller's pose. Read as a
/// placement where the part's middle was near the car's (`should_place`,
/// until 2026-12-26), it turned twelve skirts and the IS300's MANTIS onto
/// their sides, seven skirts and the Supra's ARMAGEDDON and APOCALYPSE too,
/// shrunk, and drew the 240SX's `KIT17` skirt 7 cm long (`partsweep`).
fn own_seat<'a>(
    name: &str,
    markers: &'a [crate::car_markers::Marker],
) -> Option<&'a crate::car_markers::Marker> {
    let seat = if name.contains("SPOILER") {
        crate::car_markers::name::SPOILER
    } else if name.contains("ROOF_SCOOP") {
        crate::car_markers::name::ROOF_SCOOP
    } else {
        return None;
    };
    crate::car_markers::on_base(markers, seat)
}

/// Where to seat the stock exhaust when the geometry does not say, which no
/// shipped player car needs: this is the **fallback** behind
/// [`car_markers::exhaust_seats`].
///
/// The real source is the `LEFT_EXHAUST` marker on the car's stock rear
/// bumper, in the `0x0013401A` chunk that the file notes had down as
/// "transform matrices". The 240SX's puts the pipe at `[-1.935, 0.473,
/// 0.096]`. This function is what stood in for it while three places were
/// searched and came back empty, and it is kept for a car whose bumper
/// carries no marker, which is only the traffic:
///
/// - **The part's own transform is orientation only.** Every car's is: SUPRA,
///   RX8, MUSTANGGT and 350Z all carry a pure rotation with zero translation,
///   and the 240SX's is the identity. The pipe is modelled at the origin
///   with its tip at x = 0 and its body along +x.
/// - **`PartRole::MountPoint` exists and this car has none**, because the
///   markers are not solids; they are a table inside the bumper's solid.
/// - **The car record has no attachment point**, and neither does the parts
///   database `0x80034602`; `car_parts_db` pins the latter.
///
/// The side is not a guess either way. The source data labels itself:
/// `DOOR_LEFT_A`, `HEADLIGHT_LEFT_` and `LEFT_SIDE_MIRRO` all sit at **+y**
/// and their right-hand twins at **-y**, so +y is the car's left, and the
/// marker agrees. This used to read `-body[1] * 0.34`, seating the pipe on
/// the right, with a comment calling that the passenger side.
fn stock_exhaust_offset(car_name: &str, part: &NfsMeshPart, body: [f32; 3]) -> [f32; 3] {
    if !car_name.eq_ignore_ascii_case("240SX") {
        return [0.0; 3];
    }

    // The exhaust vertices are authored at the origin with the pipe already
    // pointing forward, so this seats the tip at the rear bumper. Its source Z
    // is centred on zero, so it goes to the bumper outlet rather than below the
    // body floor.
    let center_y = (part.bbox_min[1] + part.bbox_max[1]) * 0.5;
    let center_z = (part.bbox_min[2] + part.bbox_max[2]) * 0.5;
    [
        -body[0] * 0.46 - part.bbox_min[0],
        EXHAUST_LEFT_OF_CENTRE * body[1] - center_y,
        0.12 - center_z,
    ]
}

/// How far off the centreline the tailpipe sits, as a fraction of body width,
/// and on which side. Positive is the car's left, which is where the retail
/// 240SX exits. Authored; see [`stock_exhaust_offset`].
const EXHAUST_LEFT_OF_CENTRE: f32 = 0.34;

impl PlayerCarAsset {
    pub fn load(
        geometry_path: &str,
        textures_path: &str,
        globalb_path: &str,
        car_name: &str,
    ) -> Result<Self, String> {
        let globalb_raw =
            fs::read(globalb_path).map_err(|e| format!("GlobalB read failed: {}", e))?;

        let globalb = gizmo_nfs::compression::decompress(&globalb_raw)
            .map_err(|e| format!("GlobalB decompress failed: {}", e))?;

        Self::load_with_globalb(geometry_path, textures_path, &globalb, car_name)
    }

    /// [`Self::load`] with `GLOBALB` already read and decompressed, as the
    /// runtime holds it: 5 MiB off the card and its decompression, which
    /// every car switch in run 0043 paid again inside its 1.9 to 2.6 s.
    pub fn load_with_globalb(
        geometry_path: &str,
        textures_path: &str,
        globalb: &[u8],
        car_name: &str,
    ) -> Result<Self, String> {
        Self::load_with_body(
            geometry_path,
            textures_path,
            globalb,
            car_name,
            &crate::car_body::Fitted::default(),
        )
    }

    /// [`Self::load_with_globalb`] with the Body shop's parts `body` fitted.
    pub fn load_with_body(
        geometry_path: &str,
        textures_path: &str,
        globalb: &[u8],
        car_name: &str,
        body: &crate::car_body::Fitted,
    ) -> Result<Self, String> {
        Self::load_choosing(geometry_path, textures_path, globalb, car_name, &|_| *body)
    }

    /// [`Self::load_with_body`] with the parts chosen once the car's
    /// catalogue is built: a save names them by the database's hash, which
    /// only the catalogue turns into a choice (`savegame`).
    pub fn load_choosing(
        geometry_path: &str,
        textures_path: &str,
        globalb: &[u8],
        car_name: &str,
        choose: &dyn Fn(&crate::car_body::Catalogue) -> crate::car_body::Fitted,
    ) -> Result<Self, String> {
        let mut source = CarSource::read(geometry_path, textures_path, globalb, car_name)?;
        source.set_whole();
        let body = choose(&source.catalogue);
        source.build(&body)
    }
}

/// A car's own files, read and parsed once, from which [`CarSource::build`]
/// makes its model for any choice of body parts without the card. Every
/// Body shop pick read the car's 7.7 MB again and parsed it, 1.5 to 2.6 s
/// in runs 0047 to 0051; a preview is a build.
pub struct CarSource {
    pub name: String,
    /// Whether its builds carry [`PlayerCarAsset::triangles`].
    whole: bool,
    parts: Vec<NfsMeshPart>,
    /// Each part's full-name hash, out of its solid's header (`car_body`).
    hashes: Vec<u32>,
    /// `select_stock_car`'s picks, by index into `parts`.
    stock: Vec<usize>,
    markers: Vec<crate::car_markers::Marker>,
    texture_bytes: Vec<u8>,
    directory: Vec<gizmo_nfs::TpkEntry>,
    /// The textures decoded so far.
    decoded: BTreeMap<gizmo_nfs::AssetHash, Arc<NfsTexture>>,
    /// Their packs' blend bytes ([`pack_blend`]), read with them.
    blends: HashMap<u32, u8>,
    materials: MaterialLookup,
    /// The paint the car's record names (`car_paint::stock`), which a car
    /// with no paint chosen wears.
    stock_paint: Option<crate::car_paint::Paint>,
    handling: CarTypeInfo,
    /// Each wheel's lateral on the record's own track (`+0x1C` of its
    /// entry) and on its wide track (`+0x20`), which a wide body puts it on
    /// ([`CarSource::wear_track`]).
    own_track: [f32; 4],
    wide_track: Option<[f32; 4]>,
    /// The Body shop's options for this car.
    pub catalogue: crate::car_body::Catalogue,
    /// `CARS/`, where the shared parts' folders are.
    cars_dir: Option<std::path::PathBuf>,
    /// The shared parts' folders read so far: their parts and full-name
    /// hashes.
    shared: std::collections::HashMap<String, (Vec<NfsMeshPart>, Vec<u32>)>,
    /// The parts database, for the rims (`car_rims`).
    parts_db: Option<crate::car_parts_db::PartsDatabase>,
    /// The car's tyre class (`+0xDC`), which picks its rims, and whether it
    /// takes the SUVs' brands (`+0x88A`).
    pub rim_class: u8,
    pub suv: bool,
    /// Its collision hulls (`car_hull`): `<CAR>_CV` and any a body part
    /// names.
    pub hulls: Vec<crate::car_hull::Hull>,
    /// The fitted rim; `None` for the car's own wheel.
    rim: Option<crate::car_rims::Rim>,
    /// The last rim brand's bundle, whole: a brand's styles are browsed one
    /// after another.
    rim_bundle: Option<crate::car_rims::Bundle>,
    /// How the hood opens (`car_hood`), when the car ships its part
    /// animations.
    hood_open: Option<crate::car_hood::HoodOpen>,
    /// The car's `PARTS_ANIMATIONS.bin`, for a split hood's banks.
    animations: Option<std::sync::Arc<Vec<u8>>>,
    /// The player's car's openings (`car_openings`, [`CarSource::set_openings`]):
    /// the table, each solid's slot and row, the car type and how the trunk
    /// and the doors open. `None` on a racer's.
    openings: Option<Openings>,
    /// The engine's and the front brake's looks by the fitted performance
    /// parts (`car_upgrades::Shop::looks`): the engine's level 0, 2 or 3,
    /// the brake's 0 to 3.
    looks: (u8, u8),
    /// The trunk audio fitted (car slots 34 to 46, [`CarSource::set_trunk_audio`]).
    trunk_audio: Option<TrunkAudioFit>,
    /// `CARS/WHEELS/TEXTURES.BIN` and its directory, read with the first rim.
    wheel_pack: Option<crate::car_rims::WheelPack>,
    /// The vinyls (`car_vinyls`): the catalogue, the car's base model's
    /// name its textures are named by, its folder, its pack (opened with the
    /// first vinyl), the textures decoded for the layers now fitted, the
    /// layers, the base paint the skin starts from, and the skin composed
    /// from them (`None` with no vinyl: the paint draws as it always has).
    vinyl_catalogue: crate::car_vinyls::Catalogue,
    base_model: String,
    car_dir: Option<std::path::PathBuf>,
    vinyl_pack: Option<crate::car_vinyls::PackFile>,
    vinyl_textures: std::collections::HashMap<u32, crate::car_vinyls::Texture>,
    vinyl_layers: Vec<(u32, [Option<u32>; 3])>,
    base_paint: [u8; 4],
    skin: Option<Arc<NfsTexture>>,
    skin_serial: u32,
    skin_dirty: bool,
    /// The skin's doorline layer (`0x612B70`), the suffix the fitted body
    /// picks, and its texture and mask out of the car's own pack.
    doorline: Option<&'static str>,
    doorline_textures: Option<(
        &'static str,
        crate::car_vinyls::Texture,
        crate::car_vinyls::Texture,
    )>,
    /// The component paints (`car_paint::Area`, by its index; the base's
    /// stays empty): each its colour with GLOSS and its material.
    component_paints: [Option<([u8; 4], u32)>; 9],
    /// The decals (`car_decals`): the car's layouts, the catalogue, each
    /// zone's fitted layout (`None` its first) and each position's decal,
    /// and `CARS/TEXTURES.BIN` with its directory, read with the first.
    decal_layouts: crate::car_decals::Layouts,
    decal_catalogue: crate::car_decals::Catalogue,
    zone_layouts: [Option<u32>; crate::car_decals::ZONES],
    decals: [Option<u32>; crate::car_decals::ZONES * crate::car_decals::POSITIONS],
    decal_pack: Option<(Vec<u8>, Vec<gizmo_nfs::TpkEntry>)>,
    /// The decal textures decoded into `decoded`, dropped when no longer
    /// fitted: a shop's list previews a hundred of them. The rims' and
    /// their masks' the same.
    decal_decoded: BTreeSet<u32>,
    /// A racer's rows by level (`car_lod::Families`, `0x634800`), which
    /// [`CarSource::set_levels`] builds and [`CarSource::build`] then makes
    /// its B, C and D from ([`PlayerCarAsset::levels`]); `None` for the
    /// player's car, which stays at A.
    families: Option<crate::car_lod::Families>,
    /// The body kit's and the trunk's carbon fibre conversions (car slots
    /// 93 and 96, `car_carbon`), [`CarSource::set_carbon`].
    carbon_kit: bool,
    carbon_trunk: bool,
}

/// One of a racer's levels of detail below A (item 160, `car_lod`): what the
/// original draws of the car at B, C or D, in the A models' frames, so the
/// same placements draw it.
///
/// - The body: each chosen A solid's row at the level by `0x634800`'s table
///   and `0x623080`'s gate (`car_lod::Families::level_pairs`), the
///   specialty pass's roof, spoiler and mirrors to C (`0x625A76`), the
///   shared pieces' rows the same way, and the hood shut on it (a racer's
///   never opens); each of the car's own solids where the file has it, a
///   spoiler at its marker ([`own_seat`]). The exhaust pass's
///   tips at B, the chosen A exhaust at every seat (`0x6244D5`,
///   `car_lod::exhaust_drawn`), none at C or D.
/// - The wheel and its spinner: the wheel pass's (`0x627515`) at the
///   wheel's level, `car_lod::wheel_level` (B and C), none at D, where the
///   pass does not run (`car_lod::WHEELS_UP_TO`).
/// - The brakes: at B alone, their rows at the race's brake level
///   (`car_lod::RACE_BRAKE_LEVEL`, `0x62E03C`), which a racer's A takes
///   too.
/// - The decals: each fitted zone's layout row at the level.
#[derive(Clone, Default)]
pub struct LevelModels {
    pub body_model: Vec<CarTriangle>,
    pub wheel_model: Vec<CarTriangle>,
    pub spinner_model: Vec<CarTriangle>,
    pub brake_model: Vec<CarTriangle>,
    pub rear_brake_model: Vec<CarTriangle>,
    pub decal_model: Vec<CarTriangle>,
    /// The car's own solids its body is made of and the chosen A solid each
    /// stands for, by index into the car's parts.
    pub solids: Vec<(usize, usize)>,
    /// The exhaust tips' triangles in `body_model`.
    pub exhaust_triangles: usize,
}

/// The middle of a car's windshield in its own frame: the glass that looks
/// ahead and up, each face as it is large.
fn windshield_middle(faces: &[CarTriangle]) -> Option<[f32; 3]> {
    let mut sum = [0.0f32; 3];
    let mut whole = 0.0f32;
    for face in faces {
        if face.surface != SurfaceClass::Glass || !face.n.iter().all(|n| n[0] > 0.25 && n[2] > 0.25)
        {
            continue;
        }
        let edge = |k: usize| -> [f32; 3] {
            std::array::from_fn(|axis| face.p[k][axis] - face.p[0][axis])
        };
        let (a, b) = (edge(1), edge(2));
        let area = [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
        .iter()
        .map(|v| v * v)
        .sum::<f32>()
        .sqrt();
        for (axis, sum) in sum.iter_mut().enumerate() {
            *sum += area * face.p.iter().map(|p| p[axis]).sum::<f32>() / 3.0;
        }
        whole += area;
    }
    (whole > 0.0).then(|| sum.map(|v| v / whole))
}

impl LevelModels {
    /// Its models, body first, for the passes that visit every face.
    pub fn models_mut(&mut self) -> [&mut Vec<CarTriangle>; 6] {
        [
            &mut self.body_model,
            &mut self.wheel_model,
            &mut self.spinner_model,
            &mut self.brake_model,
            &mut self.rear_brake_model,
            &mut self.decal_model,
        ]
    }

    pub fn models(&self) -> [&Vec<CarTriangle>; 6] {
        [
            &self.body_model,
            &self.wheel_model,
            &self.spinner_model,
            &self.brake_model,
            &self.rear_brake_model,
            &self.decal_model,
        ]
    }
}

/// One level's solids of the car's own geometry, planned before the
/// textures are gathered ([`CarSource::build`]).
struct LevelPlan {
    level: usize,
    /// Each drawn solid and the chosen A solid it stands for.
    body: Vec<(usize, usize)>,
    /// Its own wheel at the wheel's level, with no rim fitted.
    wheel: Option<usize>,
    /// Its own front and rear brakes at the race's brake level.
    brakes: [Option<usize>; 2],
}

/// A component's index in [`CarSource::component_paints`].
fn area_index(area: crate::car_paint::Area) -> usize {
    crate::car_paint::Area::ALL
        .iter()
        .position(|&each| each == area)
        .unwrap_or(0)
}

/// Each wheel's lateral at `+0x20` of its 0x30-byte entry from `+0x120` of
/// the record at `record`: the record's second, wider track (the Skyline's
/// front 0.963 m against 0.878 at `+0x1C`, 5 to 12 cm wider on the cars a
/// wide body fits). `None` when any wheel's is not on its own track's side
/// or narrower: the SUVs' (which take no wide body) and the traffic's 0.5.
pub fn wide_track(globalb: &[u8], record: usize) -> Option<[f32; 4]> {
    let float = |at: usize| {
        globalb
            .get(at..at + 4)
            .map(|bytes| f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    };
    let mut track = [0.0f32; 4];
    for (index, lateral) in track.iter_mut().enumerate() {
        let entry = record + 0x120 + 0x30 * index;
        let (own, wide) = (float(entry + 0x1C)?, float(entry + 0x20)?);
        if !wide.is_finite() || wide.signum() != own.signum() || wide.abs() < own.abs() {
            return None;
        }
        *lateral = wide;
    }
    Some(track)
}

/// [`CarSource::wear_track`], on the tracks given.
fn put_on_track(
    handling: &mut CarTypeInfo,
    body: &crate::car_body::Fitted,
    own: [f32; 4],
    wide: Option<[f32; 4]>,
) {
    let fitted = body.choice[crate::car_body::BodySlot::Widebody.index()] != 0;
    let track = match (fitted, wide) {
        (true, Some(track)) => track,
        _ => own,
    };
    for (wheel, lateral) in handling.wheels.iter_mut().zip(track) {
        wheel.lateral = lateral;
    }
}

/// The blend byte of `DUMMY_WHEEL1..6` and `DUMMY_SPINNER1..6` in
/// `CARS/TEXTURES.BIN`, the templates a rim and its spinner are painted into
/// and drawn as (`0x612EE0`).
const RIM_TEMPLATE_BLEND: u8 = 0;

/// A fitted rim's solids, parsed.
struct RimParts {
    wheel: NfsMeshPart,
    markers: Vec<crate::car_markers::Marker>,
    spinner: Option<NfsMeshPart>,
}

/// A rim's solids out of `CARS/WHEELS/GEOMETRY_<BRAND>.BIN` (its table kept
/// in `bundle` for the next rim of the brand), and the wheels' texture
/// pack's directory read the first time. What did not read, otherwise.
fn load_rim(
    cars_dir: Option<&std::path::Path>,
    rim: &crate::car_rims::Rim,
    bundle: &mut Option<crate::car_rims::Bundle>,
    pack: &mut Option<crate::car_rims::WheelPack>,
    materials: &MaterialLookup,
) -> Result<RimParts, String> {
    let wheels = cars_dir.ok_or("no CARS folder")?.join("WHEELS");
    if bundle.as_ref().map(|bundle| bundle.brand) != Some(rim.brand) {
        *bundle = None;
        *bundle = Some(
            crate::car_rims::Bundle::open(&wheels, rim.brand)
                .map_err(|error| format!("{}'s bundle: {error}", rim.brand))?,
        );
    }
    let bundle = bundle.as_ref().ok_or("no bundle")?;
    let wheel = bundle
        .best_lod(&rim.model)
        .ok_or_else(|| "its model is not in the bundle".to_string())?;
    let (wheel, alone) = rim_solid(bundle, wheel, materials)?;
    let markers = crate::car_markers::parse_markers(&alone);
    drop(alone);
    let spinner = match bundle.best_lod(&rim.spinner) {
        Some(hash) => Some(rim_solid(bundle, hash, materials)?.0),
        None => None,
    };
    if pack.is_none() {
        *pack = Some(
            crate::car_rims::WheelPack::open(&wheels)
                .map_err(|error| format!("the wheels' textures: {error}"))?,
        );
    }
    Ok(RimParts {
        wheel,
        markers,
        spinner,
    })
}

/// One of a brand's solids parsed, its runs' flags noted, and its bytes.
fn rim_solid(
    bundle: &crate::car_rims::Bundle,
    hash: u32,
    materials: &MaterialLookup,
) -> Result<(NfsMeshPart, Vec<u8>), String> {
    let failed = |error: String| format!("solid {hash:08X}: {error}");
    let alone = bundle
        .solid(hash)
        .map_err(|error| failed(error.to_string()))?;
    materials.add_run_flags(&alone);
    let part = gizmo_nfs::parse_geometry(&alone)
        .map_err(|error| failed(error.to_string()))?
        .into_iter()
        .next()
        .ok_or_else(|| failed("empty".to_string()))?;
    Ok((part, alone))
}

/// A file a car can do without: `None` where it does not read. One the heap
/// refuses is an error, since it says nothing of the file: the build ends,
/// and the next, with the room, reads it (item 193). Taken for a file that
/// is not there, its folder was kept as an empty one, and the car went
/// without its spoiler until the shop was left.
fn read_if_there(path: &std::path::Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::OutOfMemory => {
            Err(format!("{} read failed: {error}", path.display()))
        }
        Err(_) => Ok(None),
    }
}

/// The shared parts of `CARS/<folder>`, parsed, with their names' hashes:
/// read the first time one is asked for and kept in `folders`, empty where
/// the folder does not read.
fn shared_folder<'a>(
    folders: &'a mut HashMap<String, (Vec<NfsMeshPart>, Vec<u32>)>,
    folder: &str,
    cars_dir: Option<&std::path::Path>,
    materials: &MaterialLookup,
) -> Result<&'a (Vec<NfsMeshPart>, Vec<u32>), String> {
    if !folders.contains_key(folder) {
        let (mut parts, mut headers) = (Vec::new(), Vec::new());
        let read = cars_dir.map(|dir| {
            read_geometry(&dir.join(folder).join("GEOMETRY.BIN"), |piece| {
                parts.extend(gizmo_nfs::parse_geometry(piece).map_err(std::io::Error::other)?);
                materials.add_run_flags(piece);
                headers.extend(crate::car_markers::solid_headers(piece));
                Ok(())
            })
        });
        let read = match read {
            Some(Ok(())) => {
                let names: Vec<&str> = parts.iter().map(|part| part.name.as_str()).collect();
                let hashes = crate::car_body::part_hashes(&names, &headers);
                (parts, hashes)
            }
            Some(Err(error)) if error.kind() == std::io::ErrorKind::OutOfMemory => {
                return Err(format!("{folder} read failed: {error}"));
            }
            // A racer's let go is no word on the folder either.
            Some(Err(_)) => {
                load_hold::check()?;
                Default::default()
            }
            None => Default::default(),
        };
        folders.insert(folder.to_string(), read);
    }
    Ok(&folders[folder])
}

/// The block the cars' geometry is read through, a piece of the file at a
/// time (`geometry_pieces`), kept for the session.
///
/// Each car read wanted a fresh block of up to 8.5 MB (the Civic's) from
/// the heap for its whole file, and run 0058 refused eleven car switches in
/// a row on that read ("geometry read failed: out of memory") with 23 MB
/// free in five thousand pieces. A block of 9 MiB was kept for them from
/// then until the pieces: a megabyte serves every car, and the shared
/// parts' folders besides.
static GEOMETRY_BLOCK: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());

/// `path`'s pieces through [`GEOMETRY_BLOCK`], each given to `take`; a
/// racer's let go between two of them.
fn read_geometry(
    path: &std::path::Path,
    mut take: impl FnMut(&[u8]) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let mut block = GEOMETRY_BLOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    crate::geometry_pieces::for_each(path, &mut block, |piece| {
        load_hold::check().map_err(std::io::Error::other)?;
        take(piece)
    })
}

/// The trunk audio a car has fitted: the layout's part and each position's
/// component (none: its NO COMPONENTS), by hash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrunkAudioFit {
    pub layout: u32,
    pub components: [Option<u32>; 12],
}

/// A split hood's halves (`car_openings::half_style`).
#[derive(Clone, Debug, PartialEq)]
pub struct HoodSplit {
    pub opens: [crate::car_hood::HoodOpen; 2],
    pub copperhead: bool,
}

/// The player's car's openings' lookup (`car_openings`).
struct Openings {
    table: crate::car_openings::Table,
    families: crate::car_lod::Families,
    car_type: usize,
    opens: [Option<crate::car_hood::HoodOpen>; 3],
    door_styles: [Vec<Option<crate::car_hood::HoodOpen>>; 2],
}

/// The openings the trunk and doors are, in their models' order.
/// The hood's car slot (`car_lod`'s rows).
const HOOD_CAR_SLOT: usize = 9;

const OPENING_PARTS: [crate::car_openings::Part; 3] = [
    crate::car_openings::Part::Trunk,
    crate::car_openings::Part::LeftDoor,
    crate::car_openings::Part::RightDoor,
];

impl CarSource {
    /// Makes the trunk and the doors open apart from the body, the player's
    /// car's (a magazine shoot's, `car_openings`): each solid's slot and
    /// row from the parts database's rows (`car_lod::Families`), the
    /// openings' table (`0x34608`) and the car's type, and each part's REG
    /// animation. Whether any part opens.
    pub fn set_openings(&mut self, globalb: &[u8]) -> bool {
        let owners = crate::car_parts_db::OwnerTable::parse(globalb);
        let held: std::collections::HashSet<u32> = self
            .hashes
            .iter()
            .copied()
            .filter(|hash| *hash != 0)
            .collect();
        let animations = self
            .car_dir
            .as_ref()
            .and_then(|dir| fs::read(dir.join("PARTS_ANIMATIONS.bin")).ok());
        let table = crate::car_openings::Table::parse(globalb);
        let families = self
            .parts_db
            .as_ref()
            .zip(owners.as_ref())
            .map(|(db, owners)| {
                crate::car_lod::Families::build(
                    db,
                    owners,
                    crate::car_parts_db::bstring_hash(&self.name),
                    &held,
                )
            });
        self.openings = match (table, families, animations) {
            (Some(table), Some(families), Some(bytes)) => {
                let opens =
                    OPENING_PARTS.map(|part| crate::car_openings::open(&bytes, &self.name, part));
                let door_styles = [OPENING_PARTS[1], OPENING_PARTS[2]].map(|part| {
                    (0..7)
                        .map(|style| {
                            crate::car_openings::open_style(&bytes, &self.name, part, style)
                        })
                        .collect()
                });
                opens.iter().any(Option::is_some).then(|| Openings {
                    table,
                    families,
                    car_type: crate::car_suspension::car_index(globalb, &self.name)
                        .unwrap_or_default() as usize,
                    opens,
                    door_styles,
                })
            }
            _ => None,
        };
        self.openings.is_some()
    }

    /// Which of the trunk and doors (0 to 2) a solid rides, if it opens.
    /// The opening a solid rides by the openings' table, `Part::ALL`'s
    /// order (hood, trunk, left door, right door); the player's car's only.
    fn rides(&self, hash: u32) -> Option<usize> {
        let openings = self.openings.as_ref()?;
        let (family, _) = openings.families.find(hash)?;
        let part = openings.table.opening(
            usize::from(family.slot),
            usize::from(family.row),
            openings.car_type,
        )?;
        crate::car_openings::Part::ALL
            .iter()
            .position(|&p| p == part)
    }

    fn opening_of(&self, hash: u32) -> Option<usize> {
        let openings = self.openings.as_ref()?;
        let (family, _) = openings.families.find(hash)?;
        let part = openings.table.opening(
            usize::from(family.slot),
            usize::from(family.row),
            openings.car_type,
        )?;
        let index = OPENING_PARTS.iter().position(|&p| p == part)?;
        openings.opens[index].as_ref().map(|_| index)
    }

    /// The hull a fitted body part names in place of the stock one
    /// (`0x61C320`): the wide body's `CV` attribute (`0x60FEF0`), when one
    /// of a level above stock is fitted (I: which of the vehicle's two part
    /// pointers the wide body is, and the bytes `+0x83D` and `+0x83E` that
    /// gate them, are not read; the wide body is the part that ships its
    /// own `_W0k_CV` hull). `None` keeps the stock hull.
    pub fn hull_override(&self, body: &crate::car_body::Fitted) -> Option<u32> {
        let slot = crate::car_body::BodySlot::Widebody;
        let choice = body.choice[slot.index()];
        if choice == 0 {
            return None;
        }
        let option = self.catalogue.options(slot).get(choice)?;
        if option.level == 0 {
            return None;
        }
        let db = self.parts_db.as_ref()?;
        let part = db.find(option.hash)?;
        db.attribute(part, crate::car_parts_db::bstring_hash("CV"))
    }

    /// The car's geometry and textures off the card, parsed, with its
    /// record, materials and Body shop catalogue out of `globalb`.
    pub fn read(
        geometry_path: &str,
        textures_path: &str,
        globalb: &[u8],
        car_name: &str,
    ) -> Result<Self, String> {
        let texture_bytes = fs::read(textures_path)
            .map_err(|e| format!("{} texture read failed: {}", car_name, e))?;
        load_hold::check()?;

        // The material table lives in the same bundle as the car record, so
        // the car is painted from the file the runtime already reads.
        let car_index = crate::car_suspension::car_index(globalb, car_name).unwrap_or_default();
        let mut materials = MaterialLookup::new(Some(globalb), car_index);
        // The paint the record names, in place of the preset table's name and
        // its authored swatch (SHOPS2.md 6.1).
        let parts_db = crate::car_parts_db::PartsDatabase::parse(globalb);
        let stock_paint = parts_db
            .as_ref()
            .and_then(|db| crate::car_paint::stock(db, globalb, car_name));
        if let Some(paint) = &stock_paint {
            materials.set_paint(paint);
        }

        let handling = gizmo_nfs::globalb::find_car(globalb, car_name)
            .ok_or_else(|| format!("{} missing from GlobalB", car_name))?;

        // Its geometry's parts, headers, markers and hulls, and its runs'
        // flags, each piece's after the last's, as the file has them.
        let mut parts = Vec::new();
        let mut headers = Vec::new();
        let mut markers = Vec::new();
        let mut hulls = Vec::new();
        read_geometry(std::path::Path::new(geometry_path), |piece| {
            parts.extend(gizmo_nfs::parse_geometry(piece).map_err(std::io::Error::other)?);
            materials.add_run_flags(piece);
            headers.extend(crate::car_markers::solid_headers(piece));
            markers.extend(crate::car_markers::parse_markers(piece));
            hulls.extend(crate::car_hull::read_hulls(piece));
            Ok(())
        })
        .map_err(|e| format!("{} geometry read failed: {}", car_name, e))?;
        load_hold::check()?;

        // The Body shop's options out of the parts database: every body
        // slot is rebuilt by full-name hash, which the clipped names cannot
        // do (`car_body`).
        let names: Vec<&str> = parts.iter().map(|part| part.name.as_str()).collect();
        let hashes = crate::car_body::part_hashes(&names, &headers);
        // And each solid under its whole name: what the build tells by name
        // was lost on the four cars of nine letters and more, whose split
        // hoods stayed whole, undersides and one door's card were not there,
        // styled lamps had no glow and trunk held its speakers' box shut.
        for (part, &hash) in parts.iter_mut().zip(&hashes) {
            part.hash = gizmo_nfs::AssetHash(hash);
            if let Some(name) = crate::car_markers::full_name(&part.name, hash) {
                part.name = name;
            }
        }
        let solids: std::collections::HashSet<u32> =
            headers.iter().map(|header| header.hash).collect();
        let owners = crate::car_parts_db::OwnerTable::parse(globalb);
        let catalogue = parts_db
            .as_ref()
            .map(|db| crate::car_body::Catalogue::build(db, owners.as_ref(), car_name, &solids))
            .unwrap_or_default();
        let record = crate::car_suspension::find_record(globalb, car_name);
        let own_track = std::array::from_fn(|index| {
            handling
                .wheels
                .get(index)
                .map_or(0.0, |wheel| wheel.lateral)
        });
        let wide_track = record.and_then(|at| wide_track(globalb, at));
        let rim_class = record
            .and_then(|at| globalb.get(at + 0xDC).copied())
            .unwrap_or(0);
        let suv = record
            .and_then(|at| globalb.get(at + 0x88A).copied())
            .is_some_and(|flag| flag != 0);
        let vinyl_catalogue = parts_db
            .as_ref()
            .map(crate::car_vinyls::Catalogue::parse)
            .unwrap_or_default();
        let decal_layouts = parts_db
            .as_ref()
            .map(|db| crate::car_decals::Layouts::parse(db, car_name))
            .unwrap_or_default();
        let decal_catalogue = parts_db
            .as_ref()
            .map(crate::car_decals::Catalogue::parse)
            .unwrap_or_default();
        let base_model = crate::car_vinyls::base_model(globalb, car_name)
            .unwrap_or_else(|| car_name.to_string());
        let base_paint = stock_paint.as_ref().map_or([0, 0, 0, 128], |paint| {
            [paint.rgb[0], paint.rgb[1], paint.rgb[2], paint.gloss]
        });
        let stock: Vec<usize> = gizmo_nfs::select_stock_car(&parts)
            .iter()
            .filter(|part| !is_decal_layout(&part.name))
            .filter_map(|part| parts.iter().position(|p| std::ptr::eq(p, *part)))
            .collect();
        // The markers' solids by their whole names too.
        for marker in &mut markers {
            let hash = marker.solid_hash;
            if let Some(name) = crate::car_markers::full_name(&marker.solid, hash) {
                marker.solid = name;
            }
        }
        let directory = gizmo_nfs::Tpk::directory(&texture_bytes)
            .map_err(|e| format!("{} TPK directory failed: {}", car_name, e))?;
        let cars_dir = std::path::Path::new(geometry_path)
            .parent()
            .and_then(|car| car.parent())
            .map(std::path::Path::to_path_buf);
        let animations = std::path::Path::new(geometry_path)
            .parent()
            .and_then(|dir| fs::read(dir.join("PARTS_ANIMATIONS.bin")).ok())
            .map(std::sync::Arc::new);
        let hood_open = animations
            .as_deref()
            .and_then(|bytes| crate::car_hood::HoodOpen::parse(bytes, car_name));
        Ok(Self {
            name: car_name.to_string(),
            whole: false,
            parts,
            hashes,
            stock,
            hulls,
            markers,
            texture_bytes,
            directory,
            decoded: BTreeMap::new(),
            blends: HashMap::new(),
            materials,
            stock_paint,
            handling,
            own_track,
            wide_track,
            catalogue,
            cars_dir,
            shared: std::collections::HashMap::new(),
            parts_db,
            rim_class,
            suv,
            rim: None,
            rim_bundle: None,
            hood_open,
            animations,
            openings: None,
            looks: (0, 0),
            trunk_audio: None,
            wheel_pack: None,
            vinyl_catalogue,
            base_model,
            car_dir: std::path::Path::new(geometry_path)
                .parent()
                .map(std::path::Path::to_path_buf),
            vinyl_pack: None,
            vinyl_textures: std::collections::HashMap::new(),
            vinyl_layers: Vec::new(),
            base_paint,
            skin: None,
            skin_serial: 0,
            skin_dirty: false,
            doorline: None,
            doorline_textures: None,
            component_paints: [None; 9],
            decal_layouts,
            decal_catalogue,
            zone_layouts: [None; crate::car_decals::ZONES],
            decals: [None; crate::car_decals::ZONES * crate::car_decals::POSITIONS],
            decal_pack: None,
            decal_decoded: BTreeSet::new(),
            families: None,
            carbon_kit: false,
            carbon_trunk: false,
        })
    }

    /// Has the builds carry the whole car in one model besides
    /// ([`PlayerCarAsset::triangles`]).
    pub fn set_whole(&mut self) {
        self.whole = true;
    }

    /// Makes the car a racer's, whose builds carry its B, C and D
    /// ([`PlayerCarAsset::levels`]): its rows by level (`car_lod::Families`)
    /// over every part its owners own (`globalb`'s owner table, `0x34607`),
    /// kept for the solids its geometry holds. Whether the rows were found.
    pub fn set_levels(&mut self, globalb: &[u8]) -> bool {
        let owners = crate::car_parts_db::OwnerTable::parse(globalb);
        let held: std::collections::HashSet<u32> = self
            .hashes
            .iter()
            .copied()
            .filter(|hash| *hash != 0)
            .collect();
        self.families = self
            .parts_db
            .as_ref()
            .zip(owners.as_ref())
            .map(|(db, owners)| {
                crate::car_lod::Families::build(
                    db,
                    owners,
                    crate::car_parts_db::bstring_hash(&self.name),
                    &held,
                )
            });
        self.families.is_some()
    }

    /// Wears the body kit's and the trunk's carbon fibre conversions (car
    /// slots 93 and 96, `car_carbon::conversions`); whether that changed
    /// the car.
    pub fn set_carbon(&mut self, kit: bool, trunk: bool) -> bool {
        let changed = (self.carbon_kit, self.carbon_trunk) != (kit, trunk);
        self.carbon_kit = kit;
        self.carbon_trunk = trunk;
        changed
    }

    /// Wears the engine and the front brake the performance parts put on
    /// (`car_upgrades::Shop::looks`); whether that changed the car.
    /// Fits the trunk audio (the player's car's); whether that changed it.
    pub fn set_trunk_audio(&mut self, fit: Option<TrunkAudioFit>) -> bool {
        let changed = self.trunk_audio != fit;
        self.trunk_audio = fit;
        changed
    }

    pub fn looks(&self) -> (u8, u8) {
        self.looks
    }

    pub fn set_looks(&mut self, engine: u8, brake: u8) -> bool {
        let changed = self.looks != (engine, brake);
        self.looks = (engine, brake);
        changed
    }

    /// Paints a component (`car_paint::Area`): its colour, gloss and
    /// material, or `None` unpainted. The next build wears it: a swatch's
    /// area through the skin, the rims and spinners through their painted
    /// textures, and each its material on the part (`Area::material_keys`).
    pub fn set_component_paint(
        &mut self,
        area: crate::car_paint::Area,
        paint: Option<&crate::car_paint::Paint>,
    ) {
        if area == crate::car_paint::Area::Base {
            return;
        }
        let value = paint.map(|paint| {
            (
                [paint.rgb[0], paint.rgb[1], paint.rgb[2], paint.gloss],
                paint.material,
            )
        });
        let slot = &mut self.component_paints[area_index(area)];
        if *slot != value {
            *slot = value;
            if area.swatch().is_some() {
                self.skin_dirty = true;
            }
        }
    }

    /// A component's paint: its colour with GLOSS, and its material.
    pub fn component_paint(&self, area: crate::car_paint::Area) -> Option<([u8; 4], u32)> {
        self.component_paints[area_index(area)]
    }

    /// Fits the decals (`car_decals`): each zone's layout part, `None` its
    /// first, and each position's decal part, by hash. The next build
    /// wears them.
    pub fn set_decals(
        &mut self,
        layouts: [Option<u32>; crate::car_decals::ZONES],
        decals: [Option<u32>; crate::car_decals::ZONES * crate::car_decals::POSITIONS],
    ) {
        self.zone_layouts = layouts;
        self.decals = decals;
    }

    /// The car's decal layouts and the decals.
    pub fn decal_layouts(&self) -> &crate::car_decals::Layouts {
        &self.decal_layouts
    }

    pub fn decal_catalogue(&self) -> &crate::car_decals::Catalogue {
        &self.decal_catalogue
    }

    /// The vinyl catalogue, and the car's base model's name its textures
    /// are named by.
    pub fn vinyls(&self) -> (&crate::car_vinyls::Catalogue, &str) {
        (&self.vinyl_catalogue, &self.base_model)
    }

    /// Whether the car's pack holds a vinyl's texture and mask (`0x61D620`:
    /// 893 to 895 of the 899 on each car).
    pub fn has_vinyl(&mut self, vinyl: &crate::car_vinyls::Vinyl) -> bool {
        if self.vinyl_pack.is_none() {
            self.vinyl_pack = self
                .car_dir
                .as_deref()
                .and_then(|dir| crate::car_vinyls::PackFile::open(&dir.join("VINYLS.BIN")));
        }
        self.vinyl_pack.as_ref().is_some_and(|pack| {
            pack.entry(vinyl.texture_hash(&self.base_model)).is_some()
                && pack.entry(vinyl.mask_hash(&self.base_model)).is_some()
        })
    }

    /// Fits the vinyl layers, bottom first, each a vinyl part's hash and its
    /// three colour parts' (`None` an empty slot); the next build composes
    /// the skin from them.
    pub fn set_vinyls(&mut self, layers: &[(u32, [Option<u32>; 3])]) {
        if self.vinyl_layers != layers {
            self.vinyl_layers = layers.to_vec();
            self.skin_dirty = true;
        }
    }

    /// The skin (`car_vinyls::compose`), from the base paint and the layers:
    /// a layer repeating a lower one's part skipped, one whose texture or
    /// mask the pack lacks dropped (`0x61D790`), and the doorline last, the
    /// recipe's layer 5. With no layer, no skin.
    ///
    /// The doorline is `<base model>` and the body's suffix
    /// ([`doorline_suffix`]), with its `_MASK`, both in the car's own
    /// `TEXTURES.BIN`, a layer without `REMAP` (`NUMCOLOURS` 16). It is not
    /// only the door gaps: the 240SX's holds its door cards and handles, the
    /// black window trim, the side markers, the badges and the mirror
    /// glass, all of which drew in the paint until 2026-09-28, when
    /// `VINYLS.md` 3.1 was found wrong that no pack ships it.
    fn compose_skin(&mut self) {
        use crate::car_vinyls::{Layer, Texture};
        self.load_doorline();
        let mut seen = Vec::<u32>::new();
        let mut picked = Vec::new();
        for &(hash, colours) in &self.vinyl_layers {
            if seen.contains(&hash) {
                continue;
            }
            seen.push(hash);
            let Some(vinyl) = self.vinyl_catalogue.find(hash).cloned() else {
                continue;
            };
            let colour = |slot: Option<u32>| {
                slot.and_then(|hash| self.vinyl_catalogue.colour(hash))
                    .map(|colour| colour.rgbg)
            };
            let colours = [colour(colours[0]), colour(colours[1]), colour(colours[2])];
            picked.push((vinyl, colours));
        }
        // The component swatches (`0x61D790`): each area's paint, the base
        // where it has none (the audio's always: no screen of the original
        // has a row for its slot 72, `0x53BD50`).
        let mut components = [None; 7];
        for area in crate::car_paint::Area::ALL {
            if let (Some(which), Some((colour, _))) = (area.swatch(), self.component_paint(area)) {
                components[which] = Some(colour);
            }
        }
        let painted = components.iter().any(Option::is_some);
        let doorline = self.doorline_textures.is_some();
        if picked.is_empty() && !painted && !doorline {
            self.skin = None;
            self.vinyl_textures.clear();
            return;
        }
        if self.vinyl_pack.is_none() && !picked.is_empty() {
            self.vinyl_pack = self
                .car_dir
                .as_deref()
                .and_then(|dir| crate::car_vinyls::PackFile::open(&dir.join("VINYLS.BIN")));
        }
        let wanted: Vec<u32> = picked
            .iter()
            .flat_map(|(vinyl, _)| {
                [
                    vinyl.texture_hash(&self.base_model),
                    vinyl.mask_hash(&self.base_model),
                ]
            })
            .collect();
        // Only the fitted layers' textures are kept, a megabyte each.
        self.vinyl_textures.retain(|hash, _| wanted.contains(hash));
        for &hash in &wanted {
            // Let go: `build` ends once this returns.
            if load_hold::check().is_err() {
                return;
            }
            if !self.vinyl_textures.contains_key(&hash) {
                if let Some(texture) = self.vinyl_pack.as_mut().and_then(|pack| pack.texture(hash))
                {
                    self.vinyl_textures.insert(hash, texture);
                }
            }
        }
        let textures: &std::collections::HashMap<u32, Texture> = &self.vinyl_textures;
        let mut layers: Vec<Layer> = picked
            .iter()
            .filter_map(|(vinyl, colours)| {
                Some(Layer {
                    vinyl: textures.get(&vinyl.texture_hash(&self.base_model))?,
                    mask: textures.get(&vinyl.mask_hash(&self.base_model))?,
                    remap: vinyl.remap.then_some(*colours),
                })
            })
            .collect();
        if let Some((_, texture, mask)) = self.doorline_textures.as_ref() {
            layers.push(Layer {
                vinyl: texture,
                mask,
                remap: None,
            });
        }
        if layers.is_empty() && !painted {
            self.skin = None;
            return;
        }
        let skin = crate::car_vinyls::compose(self.base_paint, &components, &layers);
        self.skin_serial = self.skin_serial.wrapping_add(1);
        // The texture's name changes with each compose, which is what has
        // the GPU's copy made again (`CarTextureCache`).
        let mut texture = NfsTexture::default();
        texture.name = format!("{}_SKIN#{}", self.name, self.skin_serial);
        texture.hash = gizmo_nfs::AssetHash(car_materials::SKIN_MAIN);
        texture.width = crate::car_vinyls::SKIN_SIZE as u32;
        texture.height = crate::car_vinyls::SKIN_SIZE as u32;
        texture.rgba = crate::car_vinyls::rgba_bytes(&skin);
        self.skin = Some(Arc::new(texture));
    }

    /// The doorline's texture and mask for the suffix the body picked, read
    /// out of the car's own pack the first time that suffix is asked for;
    /// `None` when the pack lacks either or they are not the skin's size.
    fn load_doorline(&mut self) {
        let Some(suffix) = self.doorline else {
            self.doorline_textures = None;
            return;
        };
        if self
            .doorline_textures
            .as_ref()
            .is_some_and(|(loaded, _, _)| *loaded == suffix)
        {
            return;
        }
        let name = format!("{}{suffix}", self.base_model);
        let texture_hash = car_materials::bstring_hash(&name);
        let mask_hash = car_materials::bstring_hash(&format!("{name}_MASK"));
        let read = |hash: u32| -> Option<crate::car_vinyls::Texture> {
            let entry = self.directory.iter().find(|entry| entry.hash.0 == hash)?;
            let texture = gizmo_nfs::Tpk::decode_one(&self.texture_bytes, entry).ok()?;
            let size = crate::car_vinyls::SKIN_SIZE;
            ((texture.width as usize, texture.height as usize) == (size, size)).then(|| {
                crate::car_vinyls::Texture {
                    width: size,
                    height: size,
                    texels: crate::car_vinyls::texels_of(&texture.rgba),
                }
            })
        };
        self.doorline_textures = read(texture_hash)
            .zip(read(mask_hash))
            .map(|(texture, mask)| (suffix, texture, mask));
    }

    /// The composed skin: every car's, with its doorline, and a vinyl's.
    pub fn skin(&self) -> Option<&NfsTexture> {
        self.skin.as_deref()
    }

    /// Fits a rim by its part hash, or with `None` the car's own wheel; the
    /// next [`Self::build`] wears it. A hash that is no rim fits nothing.
    pub fn set_rim(&mut self, hash: Option<u32>) {
        self.rim = hash.and_then(|hash| crate::car_rims::find(self.parts_db.as_ref()?, hash));
    }

    /// The fitted rim.
    pub fn rim(&self) -> Option<&crate::car_rims::Rim> {
        self.rim.as_ref()
    }

    /// A brand's styles in the car's sizes (`car_rims::styles`).
    pub fn rim_styles(&self, brand: &str) -> Vec<crate::car_rims::Style> {
        self.parts_db
            .as_ref()
            .map(|db| crate::car_rims::styles(db, brand, self.rim_class))
            .unwrap_or_default()
    }

    /// Paints the car: a chosen paint, or with `None` the record's own. The
    /// next [`Self::build`] wears it.
    pub fn set_paint(&mut self, paint: Option<&crate::car_paint::Paint>) {
        if let Some(paint) = paint.or(self.stock_paint.as_ref()) {
            self.materials.set_paint(paint);
            let base = [paint.rgb[0], paint.rgb[1], paint.rgb[2], paint.gloss];
            if base != self.base_paint {
                self.base_paint = base;
                self.skin_dirty = true;
            }
        }
    }

    /// The paint the record names.
    pub fn stock_paint(&self) -> Option<&crate::car_paint::Paint> {
        self.stock_paint.as_ref()
    }

    /// Tints the windows (`MaterialLookup::set_window_tint`); the next
    /// [`Self::build`] wears it.
    pub fn set_window_tint(&mut self, material: Option<u32>) {
        self.materials.set_window_tint(material);
    }

    /// Puts `handling`'s wheels on the track `body` stands on: the record's
    /// wide track under a wide body, its own otherwise. Ours:
    /// v1.2 stores the wide track beside the other (`0x61FE10`) and its car
    /// draw reads only the first (`0x617584`), so a wide body moves no wheel
    /// in the original. The physics takes the same track, so the stance and
    /// the handling widen with the body.
    pub fn wear_track(&self, handling: &mut CarTypeInfo, body: &crate::car_body::Fitted) {
        put_on_track(handling, body, self.own_track, self.wide_track);
    }

    /// Lets go of the files the shop pages' previews read and keep: the
    /// rims' brand table, the wheels' directory, the decals' pack, the vinyl
    /// pack and the shared parts' folders, parsed; and of the layers the skin
    /// is composed from, two megabytes for the doorline and two a vinyl. Each
    /// is read again the next time a build wants it. Between visits they held
    /// 10 MB and more of the heap that nothing read (run 0058). Returns the
    /// files' and the layers' bytes let go and the folders.
    pub fn release_caches(&mut self) -> (usize, usize) {
        let mut bytes = 0;
        if let Some(bundle) = self.rim_bundle.take() {
            bytes += bundle.kept_bytes();
        }
        if let Some(pack) = self.wheel_pack.take() {
            bytes += pack.kept_bytes();
        }
        if let Some((pack, _)) = self.decal_pack.take() {
            bytes += pack.len();
        }
        self.vinyl_pack = None;
        let layers = std::mem::take(&mut self.vinyl_textures);
        let doorline = self.doorline_textures.take();
        bytes += layers
            .values()
            .chain(
                doorline
                    .iter()
                    .flat_map(|(_, texture, mask)| [texture, mask]),
            )
            .map(|texture| std::mem::size_of_val(texture.texels.as_slice()))
            .sum::<usize>();
        let folders = self.shared.len();
        self.shared.clear();
        self.shared.shrink_to_fit();
        (bytes, folders)
    }

    /// The car's model with `body` fitted: the parts it selects, the shared
    /// parts out of their folders (read the first time one is asked for),
    /// and the textures they name; for a racer ([`CarSource::set_levels`])
    /// its B, C and D besides ([`PlayerCarAsset::levels`]).
    pub fn build(&mut self, body: &crate::car_body::Fitted) -> Result<PlayerCarAsset, String> {
        // The skin, composed when its layers, its paint or its doorline
        // changed.
        let doorline = doorline_suffix(&self.catalogue, body);
        if self.doorline != Some(doorline) {
            self.doorline = Some(doorline);
            self.skin_dirty = true;
        }
        // Owed until it is whole: an allocation refused in it (item 193)
        // ends the build here, and the next one composes it again.
        if self.skin_dirty {
            self.compose_skin();
            load_hold::check()?;
            self.skin_dirty = false;
            // A racer is built once: the layers its skin is made of, two
            // megabytes for the doorline and two a vinyl, go before its
            // parts and textures come, and not after them.
            if self.families.is_some() {
                self.vinyl_textures = Default::default();
                self.doorline_textures = None;
            }
        }
        // The painted components' materials on their parts (`0x6162E0`,
        // `0x620AE0`): each area's keys at its paint's material; the mirrors'
        // at the base paint's when unpainted, as `CARSKIN` stands for it.
        let redirect = |area: crate::car_paint::Area, fallback: Option<u32>| -> Vec<(u32, u32)> {
            self.component_paint(area)
                .map(|(_, material)| material)
                .or(fallback)
                .map(|to| area.material_keys().iter().map(|&key| (key, to)).collect())
                .unwrap_or_default()
        };
        use crate::car_paint::Area;
        // Carbon fibre (item 212, `car_carbon`): the kit's, the trunk's, a
        // wide body's and the hood's states, and each of the car's solids'
        // car slot by its row (`0x634800` binds a table per slot).
        let carbon_state = crate::car_carbon::State {
            kit: self.carbon_kit,
            trunk: self.carbon_trunk,
            wide: self.catalogue.wide_body_on(body),
            hood: self
                .catalogue
                .options(crate::car_body::BodySlot::Hood)
                .get(body.choice[crate::car_body::BodySlot::Hood.index()])
                .is_some_and(|option| option.carbon),
        };
        let carbon_slots: HashMap<u32, u8> = match self
            .openings
            .as_ref()
            .map(|openings| &openings.families)
            .or(self.families.as_ref())
        {
            Some(families) if carbon_state != crate::car_carbon::State::default() => self
                .hashes
                .iter()
                .filter_map(|&hash| Some((hash, families.find(hash)?.0.slot)))
                .collect(),
            _ => HashMap::new(),
        };
        let kit_redirect = |mut redirect: Vec<(u32, u32)>| {
            if carbon_state.kit {
                redirect.push((crate::car_carbon::SILL, crate::car_carbon::CARBONFIBER));
            }
            redirect
        };
        let spoiler_redirect = kit_redirect(redirect(Area::Spoiler, None));
        let roof_redirect = kit_redirect(redirect(Area::Roof, None));
        let mirror_redirect = kit_redirect(redirect(Area::Mirror, Some(car_materials::CARSKIN)));
        let exhaust_redirect = redirect(Area::Exhaust, None);
        let rim_redirect = redirect(Area::Rim, None);
        let brake_redirect = redirect(Area::Brake, None);
        // The decals (`car_decals`, `0x61FF40`): per zone with one, its
        // layout's solid in the car's geometry and each position's texture.
        // A wide body's doors and quarters take that kit's layouts.
        let wide = self.catalogue.widebody_number(body);
        // Each zone's layout solid, its positions' textures, and the
        // layout's rows by level, for a racer's levels.
        let mut decal_plan =
            Vec::<(usize, [Option<u32>; crate::car_decals::POSITIONS], [u32; 4])>::new();
        for zone in 0..crate::car_decals::ZONES {
            let fitted = &self.decals
                [zone * crate::car_decals::POSITIONS..(zone + 1) * crate::car_decals::POSITIONS];
            if fitted.iter().all(Option::is_none) {
                continue;
            }
            let Some(layout) = self
                .decal_layouts
                .drawn(zone, self.zone_layouts[zone], wide)
            else {
                continue;
            };
            let Some(part) = layout
                .lods
                .iter()
                .filter(|hash| **hash != 0)
                .find_map(|hash| self.hashes.iter().position(|known| known == hash))
            else {
                continue;
            };
            let mut textures = [None; crate::car_decals::POSITIONS];
            for (position, decal) in fitted.iter().enumerate() {
                textures[position] = decal
                    .and_then(|hash| self.decal_catalogue.find(hash))
                    .and_then(|decal| decal.texture(layout.shape));
            }
            decal_plan.push((part, textures, layout.lods));
        }
        // The trunk audio's `AUDIO_SKIN` is in the same pack.
        let audio_wanted = self.trunk_audio.is_some() && self.openings.is_some();
        if (!decal_plan.is_empty() || audio_wanted) && self.decal_pack.is_none() {
            let bytes = match self.cars_dir.as_deref() {
                Some(dir) => read_if_there(&dir.join("TEXTURES.BIN"))?,
                None => None,
            };
            self.decal_pack = bytes.and_then(|bytes| {
                let directory = gizmo_nfs::Tpk::directory(&bytes).ok()?;
                Some((bytes, directory))
            });
        }
        // The fitted lamps' `TEXTURE_NAME`s, which every lamp placeholder on
        // the car continues (`0x4951F0`; item 134).
        let lamp_option = |slot: crate::car_body::BodySlot| {
            self.catalogue
                .options(slot)
                .get(body.choice[slot.index()])
                .or_else(|| self.catalogue.options(slot).first())
        };
        let (head, brake) = (
            lamp_option(crate::car_body::BodySlot::Headlights),
            lamp_option(crate::car_body::BodySlot::Taillights),
        );
        let lamp_bases = car_materials::LampBases {
            head: head.and_then(|option| option.texture_name),
            brake: brake.and_then(|option| option.texture_name),
            stock: [
                head.is_none_or(|option| option.level == 0),
                brake.is_none_or(|option| option.level == 0),
            ],
        };
        self.materials.set_lamps(lamp_bases, &self.name);
        let car_name = self.name.clone();
        let car_name = car_name.as_str();
        let all_parts = &self.parts;
        let materials = &self.materials;
        let mut worn = self.handling.clone();
        put_on_track(&mut worn, body, self.own_track, self.wide_track);
        let handling = &worn;
        let markers = &self.markers;
        let skip = |index: usize| gizmo_nfs::group_of(&all_parts[index].name) == Grp::Skip;
        let chosen =
            crate::car_body::select(&self.stock, &self.hashes, &skip, &self.catalogue, body);
        let selected: Vec<&NfsMeshPart> = chosen.iter().map(|&index| &all_parts[index]).collect();
        // What an open hood shows (`car_hood`), which `group_of` hides: the
        // engine's slot 13 part at the performance parts' level (`0x639xxx`:
        // level 2's first model row is the car's `STYLE01_ENGINE`, level 3's
        // `STYLE02_ENGINE`, below them `KIT00_ENGINE`), its second row, the
        // bay about it (`_ENGINE_UNLIT`), drawn with it (`0x630640`: both
        // rows), and the stock hood's underside under a hood that is not
        // split. The Tiburon's stock engine is its bay alone.
        let find_part = |name: String| {
            all_parts
                .iter()
                .find(|part| part.name.eq_ignore_ascii_case(&name))
        };
        let engine_parts = ["ENGINE_A", "ENGINE_UNLIT_A"].map(|solid| {
            self.hood_open.as_ref().and_then(|_| {
                find_part(match self.looks.0 {
                    2 => format!("{car_name}_STYLE01_{solid}"),
                    3 => format!("{car_name}_STYLE02_{solid}"),
                    _ => format!("{car_name}_KIT00_{solid}"),
                })
            })
        });
        let hood_option = self
            .catalogue
            .options(crate::car_body::BodySlot::Hood)
            .get(body.choice[crate::car_body::BodySlot::Hood.index()]);
        let split_hood = hood_option
            .and_then(|option| option.solid.as_deref())
            .is_some_and(|solid| solid.contains("_LEFT") || solid.contains("_RIGHT"));
        // A split hood's halves (`0x61F820`, `0x434460`): row 0 and row 1,
        // each its half's bank, where the car's file has both.
        let hood_split = hood_option
            .and_then(|option| option.split.as_ref())
            .filter(|_| self.hood_open.is_some())
            .and_then(|split| {
                let bytes = self.animations.as_deref()?;
                let style = crate::car_openings::hood_style(true, split.vertsplit);
                let half = |row: usize| {
                    crate::car_openings::open_style(
                        bytes,
                        car_name,
                        crate::car_openings::Part::Hood,
                        crate::car_openings::half_style(
                            crate::car_openings::Part::Hood,
                            style,
                            row,
                        ),
                    )
                };
                Some(HoodSplit {
                    opens: [half(0)?, half(1)?],
                    copperhead: split.copperhead,
                })
            });
        // The underside: the stock one under a whole hood, a split hood's
        // own (`HOODUNDER`, `0x61BCD0`) under it, a row a half: the slot
        // draws both rows (`0x6233C9`), each at its half's bank.
        let hood_under_parts: [Option<&NfsMeshPart>; 2] =
            match self.hood_open.as_ref() {
                Some(_) if split_hood => hood_option
                    .and_then(|option| option.split.as_ref())
                    .map_or([None, None], |split| {
                        split
                            .under_solids
                            .clone()
                            .map(|name| name.and_then(find_part))
                    }),
                Some(_) => [find_part(format!("{car_name}_KIT00_HOOD_UNDER_A")), None],
                None => [None, None],
            };
        let trunk_under_part = self
            .openings
            .as_ref()
            .and_then(|_| find_part(format!("{car_name}_KIT00_TRUNK_UNDER_A")));
        let selected_hashes: Vec<u32> = chosen
            .iter()
            .map(|&index| self.hashes.get(index).copied().unwrap_or(0))
            .collect();

        if selected.is_empty() {
            return Err(format!("{} stock selection is empty", car_name));
        }

        // A racer's B, C and D (item 160, `car_lod`): each chosen solid's row
        // at the level, the main loop's and the specialty pass's gates
        // applied; the wheel, the brakes and the exhaust are their own
        // passes', taken below. A wide body above level 0 keeps its doors
        // from D (`0x622F63`).
        let wide_fitted = self
            .catalogue
            .options(crate::car_body::BodySlot::Widebody)
            .get(body.choice[crate::car_body::BodySlot::Widebody.index()])
            .is_some_and(|option| option.level > 0);
        let own_wheel = chosen
            .iter()
            .copied()
            .find(|&index| gizmo_nfs::group_of(&all_parts[index].name) == Grp::Wheel);
        let own_brakes = ["FRONT_BRAK", "REAR_BRAK"].map(|key| {
            chosen
                .iter()
                .copied()
                .find(|&index| all_parts[index].name.to_ascii_uppercase().contains(key))
        });
        let level_plans: Vec<LevelPlan> = match self.families.as_ref() {
            Some(families) => {
                let names: Vec<&str> = all_parts.iter().map(|part| part.name.as_str()).collect();
                let hashes = &self.hashes;
                // A solid no row names keeps its A (ours, as `car_lod`'s
                // name route keeps a clipped name).
                let entry = |index: usize, level: usize| match families.find(hashes[index]) {
                    Some(_) => families.entry(index, hashes, level),
                    None => Some(index),
                };
                // A carbon hood's row names `_CF_B` and `_CF_C`, which no
                // geometry holds: its B and C are its A (item 212,
                // `Families::carbon_entry`).
                let carbon_hood = |index: usize, level: usize| {
                    let hood = carbon_state.hood
                        && families
                            .find(hashes[index])
                            .is_some_and(|(family, _)| usize::from(family.slot) == HOOD_CAR_SLOT);
                    hood.then(|| families.carbon_entry(index, hashes, level))
                        .flatten()
                };
                (1..crate::car_lod::LEVELS)
                    .map(|level| {
                        let (pairs, _) =
                            families.level_pairs(&chosen, hashes, &names, level, wide_fitted);
                        let body = pairs
                            .into_iter()
                            .map(|(a, solid)| (a, carbon_hood(a, level).unwrap_or(solid)))
                            .filter(|&(a, _)| {
                                let name = &all_parts[a].name;
                                !matches!(
                                    gizmo_nfs::group_of(name),
                                    Grp::Skip | Grp::Wheel | Grp::Exhaust
                                ) && !is_wheel_attachment(name)
                            })
                            .collect();
                        let wheel = own_wheel
                            .filter(|_| crate::car_lod::wheels_drawn(level))
                            .and_then(|wheel| entry(wheel, crate::car_lod::wheel_level(level)));
                        let brakes = own_brakes.map(|brake| {
                            brake
                                .filter(|_| level <= crate::car_lod::BRAKES_UP_TO)
                                .and_then(|brake| entry(brake, crate::car_lod::RACE_BRAKE_LEVEL))
                        });
                        LevelPlan {
                            level,
                            body,
                            wheel,
                            brakes,
                        }
                    })
                    .collect()
            }
            None => Vec::new(),
        };
        let levels_wanted = !level_plans.is_empty();

        // The shared parts `body` fits (spoilers, roof scoops, mirrors,
        // exhaust tips): each fitted option's pieces out of its folder under
        // `CARS/`, at the highest level of detail the folder holds. A folder
        // that does not read leaves the slot bare; the stock part is off
        // already (`car_body::select`).
        let cars_dir = self.cars_dir.as_deref();
        let mut shared_pieces = Vec::<(crate::car_body::BodySlot, usize, NfsMeshPart)>::new();
        let mut shared_level_pieces: [Vec<(crate::car_body::BodySlot, usize, NfsMeshPart)>; 3] =
            Default::default();
        let shared_folders = &mut self.shared;
        let shared_flags = &self.materials;
        for slot in crate::car_body::BodySlot::ALL {
            let Some(option) = self.catalogue.options(slot).get(body.choice[slot.index()]) else {
                continue;
            };
            let Some(folder) = option.folder.as_deref() else {
                continue;
            };
            let (parts, hashes) = shared_folder(shared_folders, folder, cars_dir, shared_flags)?;
            for (piece, lods) in option.pieces.iter().enumerate() {
                let found = lods
                    .iter()
                    .filter(|hash| **hash != 0)
                    .find_map(|hash| hashes.iter().position(|known| known == hash));
                if let Some(at) = found {
                    shared_pieces.push((slot, piece, parts[at].clone()));
                }
                // A racer's levels: the specialty pass's pieces by the
                // piece's row to C (`0x625A76`), the exhaust pass's tip at
                // its A at B (`0x6244D5`); the slots are 7, 12, 32 and 16.
                for level in (1..crate::car_lod::LEVELS).filter(|_| levels_wanted) {
                    use crate::car_body::BodySlot;
                    let at = match slot {
                        BodySlot::ExhaustTip => {
                            found.filter(|_| crate::car_lod::exhaust_drawn(level))
                        }
                        BodySlot::Spoiler | BodySlot::RoofScoop | BodySlot::SideMirrors
                            if level < crate::car_lod::D =>
                        {
                            crate::car_lod::table_entries(*lods, |hash| hashes.contains(&hash))
                                [level]
                                .and_then(|hash| hashes.iter().position(|known| *known == hash))
                        }
                        _ => None,
                    };
                    if let Some(at) = at {
                        shared_level_pieces[level - 1].push((slot, piece, parts[at].clone()));
                    }
                }
            }
        }

        // The front brake the performance parts put on (`0x639xxx`): its
        // slot 27 part at level 1 to 3, owner `BRAKES`, the shared folder's
        // `BRAKE_STYLE01..03`, whose calliper is skinned at the brake's
        // swatch (VINYLS.md 4.4) and so takes the calliper paint.
        let (fitted_brake, fitted_level_brake): (Option<NfsMeshPart>, Option<NfsMeshPart>) =
            match self.looks.1 {
                level @ 1..=3 => {
                    let (parts, _) =
                        shared_folder(shared_folders, "BRAKES", cars_dir, shared_flags)?;
                    let find = |letter: u8| {
                        let name = format!("BRAKE_STYLE{level:02}_{}", char::from(letter));
                        parts
                            .iter()
                            .find(|part| part.name.eq_ignore_ascii_case(&name))
                            .cloned()
                    };
                    let fitted = find(b'A');
                    // A racer's at the race's brake level, B, the A where the
                    // folder holds none (`0x634A8A`).
                    let level = levels_wanted
                        .then(|| find(b'A' + crate::car_lod::RACE_BRAKE_LEVEL as u8))
                        .flatten()
                        .or_else(|| fitted.clone().filter(|_| levels_wanted));
                    (fitted, level)
                }
                _ => (None, None),
            };

        // The fitted rim's wheel and spinner (`car_rims`); one that does not
        // read leaves the car's own wheel, and `rim_error` says why.
        let mut rim_error = None::<String>;
        let rim_parts = self.rim.as_ref().and_then(|rim| {
            load_rim(
                self.cars_dir.as_deref(),
                rim,
                &mut self.rim_bundle,
                &mut self.wheel_pack,
                &self.materials,
            )
            .map_err(|error| rim_error = Some(error))
            .ok()
        });
        // A racer's rims at the wheel's levels, B and C (`0x627640`): each of
        // slot 29's rows by the table (`car_lod::table_entries`) out of the
        // brand's bundle, the wheel and its spinner.
        let rim_levels: [Option<(NfsMeshPart, Option<NfsMeshPart>)>; 2] = match (
            self.rim.as_ref(),
            rim_parts.as_ref(),
            self.rim_bundle.as_ref(),
        ) {
            (Some(rim), Some(_), Some(bundle)) if levels_wanted => {
                let materials = &self.materials;
                std::array::from_fn(|index| {
                    let level = index + 1;
                    let solid = |lods: &[u32; 4]| {
                        let hash =
                            crate::car_lod::table_entries(*lods, |hash| bundle.holds(hash))[level]?;
                        Some(rim_solid(bundle, hash, materials).ok()?.0)
                    };
                    Some((solid(&rim.model)?, solid(&rim.spinner)))
                })
            }
            _ => [None, None],
        };

        // The exhaust tips' seats (item 147): every exhaust marker on the
        // drawn parts (`0x638190`), the fitted rear bumper's or, under a wide
        // body, the kit's, and the exhaust slot's models drawn at each through
        // its frame (`0x620AE0`): a bumper with two seats shows two pipes.
        // The authored fallback stands in only where the drawn parts carry
        // none, which no shipped player car's do (ours).
        let exhaust_seats =
            crate::car_markers::exhaust_seats(markers, |solid| selected_hashes.contains(&solid));

        // The lamps' markers on the fitted parts, every one: the car keeps a
        // list a name (`0x638190`, `0x639849`), and the Navigator's COLIX
        // headlamps and the 106's MASKED tail lamps call both their sides the
        // left, or the right.
        let lamp_hashes = LAMP_MARKERS.map(car_materials::bstring_hash);
        let mut lamp_markers = Vec::<LampMarker>::new();
        for marker in markers {
            if !lamp_hashes.contains(&marker.hash)
                || lamp_markers
                    .iter()
                    .any(|known| known.hash == marker.hash && known.position == marker.position())
                || !selected.iter().any(|part| part.name == marker.solid)
            {
                continue;
            }
            lamp_markers.push(LampMarker {
                hash: marker.hash,
                position: marker.position(),
                direction: marker.exit_direction(),
            });
        }

        // The trunk's audio (TRUNK_AUDIO.md B, C, `0x6350CC..0x635719`):
        // a layout above STOCK, its `_A` and `_UNLIT_A` solids, and at each
        // position it offers, at its marker's whole matrix, the fitted
        // component (group 1, `_PAINT_A`, on TUNED and CUSTOM) and the size's
        // empty mesh; out of `CARS/AUDIO`. Tagged 0 both, 1 empty, 2 fitted.
        let mut audio_pieces = Vec::<(NfsMeshPart, Option<crate::car_markers::Matrix>, u8)>::new();
        let mut trunk_neon = Vec::<[[f32; 3]; 2]>::new();
        if let (Some(fit), Some(db), Some(openings)) = (
            self.trunk_audio.as_ref(),
            self.parts_db.as_ref(),
            self.openings.as_ref(),
        ) {
            if let Some(layout) = db.find(fit.layout).filter(|part| part.level() > 0) {
                let level = layout.level();
                let solid = db.lod_name(layout, car_name, false, 0);
                for name in [solid.clone(), db.lod_name(layout, car_name, true, 0)]
                    .into_iter()
                    .flatten()
                {
                    if let Some(part) = find_part(name) {
                        audio_pieces.push((part.clone(), None, 0));
                    }
                }
                let (audio_parts, audio_hashes) =
                    shared_folder(shared_folders, "AUDIO", cars_dir, shared_flags)?;
                let piece = |name: &str| {
                    let hash = crate::car_parts_db::bstring_hash(name);
                    audio_hashes
                        .iter()
                        .position(|known| *known == hash)
                        .map(|at| audio_parts[at].clone())
                        .or_else(|| {
                            audio_parts
                                .iter()
                                .find(|part| part.name.eq_ignore_ascii_case(name))
                                .cloned()
                        })
                };
                let group = crate::car_trunk_audio::component_group(level);
                let solid_hash = solid.as_deref().map(crate::car_parts_db::bstring_hash);
                if level == crate::car_trunk_audio::CUSTOM {
                    let end = |name: String| {
                        let hash = crate::car_markers::marker_hash(&name);
                        markers
                            .iter()
                            .find(|marker| {
                                Some(marker.solid_hash) == solid_hash && marker.hash == hash
                            })
                            .map(crate::car_markers::Marker::position)
                    };
                    trunk_neon = (0..4)
                        .filter_map(|index| {
                            Some([
                                end(format!("MARKER_TRUNK_NEON_START_{index}"))?,
                                end(format!("MARKER_TRUNK_NEON_END_{index}"))?,
                            ])
                        })
                        .collect();
                }
                for position in crate::car_trunk_audio::positions(openings.car_type, level) {
                    let hash =
                        crate::car_markers::marker_hash(crate::car_trunk_audio::MARKERS[position]);
                    let Some(marker) = markers.iter().find(|marker| {
                        Some(marker.solid_hash) == solid_hash && marker.hash == hash
                    }) else {
                        continue;
                    };
                    let empty = crate::car_trunk_audio::empty_mesh(position, group);
                    if let Some(part) = piece(empty) {
                        audio_pieces.push((part, Some(marker.matrix), 1));
                    }
                    let fitted = fit.components[position]
                        .and_then(|hash| db.find(hash))
                        .and_then(|part| db.lod_name(part, "AUDIO", group == 1, 0));
                    if let Some(part) = fitted.as_deref().and_then(piece) {
                        audio_pieces.push((part, Some(marker.matrix), 2));
                    } else if let Some(part) = piece(empty) {
                        audio_pieces.push((part, Some(marker.matrix), 2));
                    }
                }
            }
        }
        let mut referenced = selected
            .iter()
            .copied()
            .chain(shared_pieces.iter().map(|(_, _, part)| part))
            .chain(audio_pieces.iter().map(|(part, _, _)| part))
            .chain(fitted_brake.iter())
            .chain(engine_parts.into_iter().flatten())
            .chain(hood_under_parts.into_iter().flatten())
            .chain(trunk_under_part)
            .chain(rim_parts.iter().map(|parts| &parts.wheel))
            .chain(rim_parts.iter().filter_map(|parts| parts.spinner.as_ref()))
            .flat_map(|part| part.materials.iter().map(|material| material.hash))
            .collect::<BTreeSet<_>>();
        // And a racer's levels' solids, their lamps' named textures with them.
        let level_body: Vec<&NfsMeshPart> = level_plans
            .iter()
            .flat_map(|plan| plan.body.iter().map(|&(_, solid)| &all_parts[solid]))
            .collect();
        let level_parts = level_body
            .iter()
            .copied()
            .chain(
                level_plans
                    .iter()
                    .flat_map(|plan| {
                        plan.wheel
                            .filter(|_| rim_parts.is_none())
                            .into_iter()
                            .chain(plan.brakes.into_iter().flatten())
                    })
                    .map(|index| &all_parts[index]),
            )
            .chain(
                shared_level_pieces
                    .iter()
                    .flatten()
                    .map(|(_, _, part)| part),
            )
            .chain(fitted_level_brake.iter())
            .chain(
                rim_levels
                    .iter()
                    .flatten()
                    .flat_map(|(wheel, spinner)| std::iter::once(wheel).chain(spinner)),
            );
        referenced.extend(
            level_parts.flat_map(|part| part.materials.iter().map(|material| material.hash)),
        );
        for part in &level_body {
            for surface in [SurfaceClass::Lamp, SurfaceClass::LampReflector] {
                if let Some(name) = car_materials::lamp_texture_name(&part.name, surface) {
                    referenced.insert(gizmo_nfs::AssetHash(car_materials::bstring_hash(&name)));
                }
            }
        }

        // The lamp clusters reference their textures by name rather than by
        // any hash the geometry carries, so admit those too or the decode
        // loop below skips them and the rear panel stays blank. Both the lens
        // and the shell are asked for; a part that has neither simply finds
        // nothing in the pack.
        for part in &selected {
            for surface in [SurfaceClass::Lamp, SurfaceClass::LampReflector] {
                if let Some(name) = car_materials::lamp_texture_name(&part.name, surface) {
                    referenced.insert(gizmo_nfs::AssetHash(car_materials::bstring_hash(&name)));
                }
            }
        }
        // The lamp placeholders' textures, from the fitted lamps' bases, and
        // the centre brake light's, the car's own (item 134).
        for slot_name in [
            "HEADLIGHT_LEFT",
            "HEADLIGHT_GLASS_LEFT",
            "BRAKELIGHT_LEFT",
            "BRAKELIGHT_GLASS_LEFT",
            "BRAKELIGHT_CENTRE",
        ] {
            if let Some(lamp) = materials.lamp_texture(car_materials::bstring_hash(slot_name)) {
                referenced.insert(gizmo_nfs::AssetHash(lamp.hash));
            }
        }

        // The shadow is asked for by a name no part carries either, and the
        // neon's light on the ground beside it (item 136).
        let shadow_hash =
            gizmo_nfs::AssetHash(car_materials::bstring_hash(&format!("{car_name}_SHADOWIG")));
        referenced.insert(shadow_hash);
        let neon_hash =
            gizmo_nfs::AssetHash(car_materials::bstring_hash(&format!("{car_name}_NEON")));
        referenced.insert(neon_hash);
        // And the decals' textures by their `NAME` and shape.
        for (_, textures, _) in &decal_plan {
            referenced.extend(
                textures
                    .iter()
                    .flatten()
                    .map(|&hash| gizmo_nfs::AssetHash(hash)),
            );
        }

        // The skin stands in for the main paint's name (and, below, the
        // other five).
        let skin_key = gizmo_nfs::AssetHash(car_materials::SKIN_MAIN);
        match self.skin.as_ref() {
            Some(skin) => {
                self.decoded.insert(skin_key, skin.clone());
                referenced.insert(skin_key);
            }
            None => {
                self.decoded.remove(&skin_key);
            }
        }

        // Each texture is decoded once for the car's life: a preview asks
        // for a part's again and again.
        for entry in &self.directory {
            if referenced.contains(&entry.hash) && !self.decoded.contains_key(&entry.hash) {
                load_hold::check()?;
                if let Ok(texture) = gizmo_nfs::Tpk::decode_one(&self.texture_bytes, entry) {
                    // The blend first: decoded, a texture is not looked at
                    // again, and either place may be refused (item 193).
                    if let Some(blend) = pack_blend(&self.texture_bytes, entry) {
                        self.blends.insert(entry.hash.0, blend);
                    }
                    self.decoded.insert(entry.hash, Arc::new(texture));
                }
            }
        }
        // A rim's textures are in the wheels' own pack, and the masks its
        // paint goes through (`0x6343A0`, `0x61E040`), which are not drawn.
        let paint_masks: Vec<(u32, u32, Area)> = match (self.rim.as_ref(), rim_parts.as_ref()) {
            (Some(rim), Some(_)) => {
                let mut jobs = vec![(
                    rim.wheel_texture(),
                    crate::car_rims::continue_hash(rim.texture_name, "_WHEEL_INNER_MASK"),
                    Area::Rim,
                )];
                if let Some(spinner) = rim.spinner_texture {
                    jobs.push((
                        spinner,
                        crate::car_rims::continue_hash(spinner, "_MASK"),
                        Area::Spinner,
                    ));
                }
                jobs
            }
            _ => Vec::new(),
        };
        if let Some(pack) = self.wheel_pack.as_ref().filter(|_| rim_parts.is_some()) {
            for entry in &pack.directory {
                let wanted = referenced.contains(&entry.hash)
                    || paint_masks.iter().any(|(_, mask, _)| *mask == entry.hash.0);
                if wanted && !self.decoded.contains_key(&entry.hash) {
                    load_hold::check()?;
                    let decoded = pack
                        .read(entry)
                        .map_err(|error| error.to_string())
                        .and_then(|(bytes, alone)| {
                            let texture = gizmo_nfs::Tpk::decode_one(&bytes, &alone)
                                .map_err(|error| error.to_string())?;
                            Ok((texture, pack_blend(&bytes, &alone)))
                        });
                    match decoded {
                        Ok((texture, blend)) => {
                            if let Some(blend) = blend {
                                self.blends.insert(entry.hash.0, blend);
                            }
                            self.decal_decoded.insert(entry.hash.0);
                            self.decoded.insert(entry.hash, Arc::new(texture));
                        }
                        Err(error) => {
                            rim_error = Some(format!("texture {:08X}: {error}", entry.hash.0));
                        }
                    }
                }
            }
        }
        // The decals' textures are in `CARS/TEXTURES.BIN`; those no longer
        // fitted go.
        if let Some((bytes, directory)) = self
            .decal_pack
            .as_ref()
            .filter(|_| !decal_plan.is_empty() || !audio_pieces.is_empty())
        {
            for entry in directory {
                if referenced.contains(&entry.hash) && !self.decoded.contains_key(&entry.hash) {
                    load_hold::check()?;
                    if let Ok(texture) = gizmo_nfs::Tpk::decode_one(bytes, entry) {
                        if let Some(blend) = pack_blend(bytes, entry) {
                            self.blends.insert(entry.hash.0, blend);
                        }
                        self.decal_decoded.insert(entry.hash.0);
                        self.decoded.insert(entry.hash, Arc::new(texture));
                    }
                }
            }
        }
        let stale: Vec<u32> = self
            .decal_decoded
            .iter()
            .copied()
            .filter(|hash| {
                !referenced.contains(&gizmo_nfs::AssetHash(*hash))
                    && !paint_masks.iter().any(|(_, mask, _)| mask == hash)
            })
            .collect();
        for hash in stale {
            self.decoded.remove(&gizmo_nfs::AssetHash(hash));
            self.decal_decoded.remove(&hash);
        }
        let mut textures = referenced
            .iter()
            .filter_map(|hash| self.decoded.get(hash).cloned())
            .collect::<Vec<Arc<NfsTexture>>>();

        textures.sort_by_key(|texture| texture.hash);

        // The rim and its spinner painted through their masks (`0x612EE0`),
        // white when unpainted, as the car's `DUMMY_WHEEL` and
        // `DUMMY_SPINNER` always are; left as they are when the sizes differ.
        // The name carries the colour, for the texture cache. What is drawn
        // is then the template, whose pack bytes are the ones that count:
        // alpha test on and blend 0, so a rim writes its depth. Seven rims'
        // own `_WHEEL` is blend 1 (the ROTA SLIPSTREAM's, the ADVAN RG's):
        // drawn by it, with no depth, the black face behind their spokes
        // went over them, and the rim stood open (the 2026-12-25 picture).
        for (texture_hash, mask_hash, area) in &paint_masks {
            let Some(at) = textures
                .iter()
                .position(|texture| texture.hash.0 == *texture_hash)
            else {
                continue;
            };
            let Some(mask) = self.decoded.get(&gizmo_nfs::AssetHash(*mask_hash)) else {
                continue;
            };
            let source = &textures[at];
            if (source.width, source.height) != (mask.width, mask.height) {
                continue;
            }
            let colour = self
                .component_paint(*area)
                .map_or(0xFFFF_FFFF, |(rgba, _)| crate::car_vinyls::texel_of(rgba));
            if let Some(painted) = crate::car_vinyls::paint_through_mask(
                &crate::car_vinyls::texels_of(&source.rgba),
                &crate::car_vinyls::texels_of(&mask.rgba),
                colour,
            ) {
                let mut texture = NfsTexture::default();
                texture.name = format!("{}#{colour:08X}", source.name);
                texture.hash = source.hash;
                texture.width = source.width;
                texture.height = source.height;
                texture.source_format = source.source_format;
                texture.rgba = crate::car_vinyls::rgba_bytes(&painted);
                textures[at] = Arc::new(texture);
                self.blends.insert(*texture_hash, RIM_TEMPLATE_BLEND);
            }
        }

        let mut texture_slots = textures
            .iter()
            .enumerate()
            .map(|(slot, texture)| (texture.hash, slot))
            .collect::<BTreeMap<_, _>>();
        // The skin in place of all six of its names (`0x638190`).
        if let Some(&slot) = texture_slots.get(&skin_key) {
            for hash in car_materials::skin_hashes(car_name) {
                texture_slots
                    .entry(gizmo_nfs::AssetHash(hash))
                    .or_insert(slot);
            }
        }

        // Which of those slots hold one flat colour rather than a picture. A
        // lamp lens asks for `_GLASS_OFF` first and falls through to the lamp
        // art when that turns out to be a tint sheet; see
        // `car_materials::carries_an_image` for the measurement.
        let flat_textures = textures
            .iter()
            .enumerate()
            .filter(|(_, texture)| !car_materials::carries_an_image(&texture.rgba))
            .map(|(slot, _)| slot)
            .collect::<BTreeSet<_>>();

        // The body's faces, in one block of about their size: grown by
        // doubling they asked the heap for 1.9 MB in a piece, and the parts
        // that open go out of it below rather than the rest into another.
        let faces = |part: &NfsMeshPart| match part.materials.as_slice() {
            [] => part.indices.len() / 3,
            runs => runs.iter().map(|run| run.index_count / 3).sum(),
        };
        let tips = exhaust_seats.len().max(1);
        let expected = selected
            .iter()
            .map(|part| match gizmo_nfs::group_of(&part.name) {
                Grp::Skip | Grp::Wheel => 0,
                Grp::Exhaust => faces(part) * tips,
                _ if is_wheel_attachment(&part.name) => 0,
                _ => faces(part),
            })
            .chain(shared_pieces.iter().map(|(slot, _, part)| match slot {
                crate::car_body::BodySlot::ExhaustTip => faces(part) * tips,
                _ => faces(part),
            }))
            .sum();
        let mut triangles = Vec::<CarTriangle>::with_capacity(expected);
        // The lamp lenses, kept as their own lists so they can be drawn a
        // second time through the additive pass. The original car geometry
        // already separates them — the 240SX carries HEADLIGHT_LEFT/RIGHT and
        // BRAKELIGHT parts that `group_of` classifies — so nothing here has to
        // guess which surfaces emit. They stay in `body_model` as well: the
        // lens renders normally and the additive pass brightens it.
        let mut headlight_model = Vec::<CarTriangle>::new();
        let mut brakelight_model = Vec::<CarTriangle>::new();

        let mut body_triangles = 0usize;
        let mut wheel_triangles = 0usize;
        // Each drawn part's box, by its full name's hash, and each shared
        // piece's by its slot, which the slots' boxes are made of.
        let mut part_boxes = Vec::<(u32, ([f32; 3], [f32; 3]))>::new();
        let mut shared_boxes = Vec::<(crate::car_body::BodySlot, ([f32; 3], [f32; 3]))>::new();
        // The hood's faces, which open apart from the body (`car_hood`).
        let mut hood_ranges = Vec::<std::ops::Range<usize>>::new();
        // A split hood's row 1, its `_HOOD_RIGHT_` solid.
        let mut hood_half_ranges = Vec::<std::ops::Range<usize>>::new();
        // The trunk's and the doors' (`car_openings`), the player's car's.
        let mut opening_ranges: [Vec<std::ops::Range<usize>>; 3] = Default::default();

        // One of the car's own solids into `triangles`, where the original
        // draws it ([`own_seat`]): an exhaust at every seat, a spoiler at its
        // marker, the rest as the file has them, whichever level it is: a
        // racer's B, C and D stand in the car's frame as its A does. `hash`
        // is the chosen A's.
        let append_body_part = |triangles: &mut Vec<CarTriangle>,
                                part: &NfsMeshPart,
                                hash: u32|
         -> Result<(), String> {
            // Its slot's carbon table and materials (`car_carbon`), by the
            // A solid it stands for.
            let (remap, carbon_redirect) = match carbon_slots.get(&hash) {
                Some(&slot) => (
                    crate::car_carbon::texture_remap(crate::car_carbon::table(slot, carbon_state)),
                    crate::car_carbon::material_redirect(slot, carbon_state),
                ),
                None => (&[][..], Vec::new()),
            };
            if gizmo_nfs::group_of(&part.name) == Grp::Exhaust {
                append_exhaust_tips(
                    triangles,
                    &exhaust_seats,
                    stock_exhaust_offset(car_name, part, handling.handling.body_m),
                    |triangles, transform| {
                        append_part(
                            triangles,
                            part,
                            &texture_slots,
                            &flat_textures,
                            materials,
                            &[],
                            transform,
                        )
                    },
                )
            } else if let Some(marker) = own_seat(&part.name, markers) {
                append_part_remapped(
                    triangles,
                    part,
                    &texture_slots,
                    materials,
                    &carbon_redirect,
                    remap,
                    |point| crate::car_markers::place(marker, point),
                )
            } else {
                append_part_remapped(
                    triangles,
                    part,
                    &texture_slots,
                    materials,
                    &carbon_redirect,
                    remap,
                    |point| point,
                )
            }
        };

        for (part, &hash) in selected.iter().zip(&selected_hashes) {
            let group = gizmo_nfs::group_of(&part.name);

            if group == Grp::Skip || group == Grp::Wheel || is_wheel_attachment(&part.name) {
                continue;
            }

            let before = triangles.len();

            append_body_part(&mut triangles, part, hash)?;

            body_triangles += triangles.len() - before;
            if let Some(bounds) = triangle_bounds(&triangles[before..]) {
                part_boxes.push((hash, bounds));
            }
            if is_hood(&part.name) {
                if part.name.to_ascii_uppercase().contains("_HOOD_RIGHT") {
                    hood_half_ranges.push(before..triangles.len());
                } else {
                    hood_ranges.push(before..triangles.len());
                }
            } else if let Some(index) = self.opening_of(hash) {
                opening_ranges[index].push(before..triangles.len());
            }

            // Only the lens emits, not the whole fixture.
            //
            // These two lists feed the additive pass, and taking the whole
            // `Grp::Headlight` part put the shell, its mouldings and the
            // chrome ring through it as well: reported after v48 as the
            // headlamp glowing as one solid unit rather than the lens
            // lighting up inside it. The material table already separates
            // them - `SurfaceClass::Lamp` is the lens, `LampReflector`,
            // `Plain` and `Chrome` are the housing - and that is the same
            // split `lamp_texture_name` binds `_GLASS_OFF` against `_OFF` on.
            let emits = |triangle: &CarTriangle| triangle.surface == SurfaceClass::Lamp;
            match group {
                Grp::Headlight => {
                    headlight_model.extend(triangles[before..].iter().filter(|t| emits(t)).cloned())
                }
                Grp::Brakelight => brakelight_model
                    .extend(triangles[before..].iter().filter(|t| emits(t)).cloned()),
                _ => {}
            }
        }

        // The shared pieces, seated where the original seats them
        // (`BODYSHOP_NOS.md` A.3): a spoiler at the base's `SPOILER` marker and
        // a roof scoop at `ROOF_SCOOP`, each by the marker's whole frame; each
        // side's mirror at `MIRROR_BODY_LEFT`/`_RIGHT` by position, since each
        // side ships its own solid modelled for it; an exhaust tip at the rear
        // bumper's exhaust seat, as the stock pipe.
        // A shared piece into `triangles` at its seat; a racer's levels take
        // the same (no seat, no piece: as the stock part is off already).
        let append_shared = |triangles: &mut Vec<CarTriangle>,
                             slot: &crate::car_body::BodySlot,
                             piece: &usize,
                             part: &NfsMeshPart|
         -> Result<(), String> {
            use crate::car_body::BodySlot;
            use crate::car_markers::name;
            match slot {
                BodySlot::Spoiler | BodySlot::RoofScoop => {
                    let seat = if *slot == BodySlot::Spoiler {
                        name::SPOILER
                    } else {
                        name::ROOF_SCOOP
                    };
                    let Some(marker) = crate::car_markers::on_base(markers, seat) else {
                        return Ok(());
                    };
                    append_part(
                        triangles,
                        part,
                        &texture_slots,
                        &flat_textures,
                        materials,
                        if *slot == BodySlot::Spoiler {
                            &spoiler_redirect
                        } else {
                            &roof_redirect
                        },
                        |point| crate::car_markers::place(marker, point),
                    )?;
                }
                BodySlot::SideMirrors => {
                    let seat = if *piece == 0 {
                        name::MIRROR_BODY_LEFT
                    } else {
                        name::MIRROR_BODY_RIGHT
                    };
                    let Some(marker) = crate::car_markers::on_base(markers, seat) else {
                        return Ok(());
                    };
                    let at = marker.position();
                    append_part(
                        triangles,
                        part,
                        &texture_slots,
                        &flat_textures,
                        materials,
                        &mirror_redirect,
                        |point| [point[0] + at[0], point[1] + at[1], point[2] + at[2]],
                    )?;
                }
                BodySlot::ExhaustTip => {
                    append_exhaust_tips(
                        triangles,
                        &exhaust_seats,
                        stock_exhaust_offset(car_name, part, handling.handling.body_m),
                        |triangles, transform| {
                            append_part(
                                triangles,
                                part,
                                &texture_slots,
                                &flat_textures,
                                materials,
                                &exhaust_redirect,
                                transform,
                            )
                        },
                    )?;
                }
                _ => {}
            }
            Ok(())
        };
        for (slot, piece, part) in &shared_pieces {
            let before = triangles.len();
            append_shared(&mut triangles, slot, piece, part)?;
            body_triangles += triangles.len() - before;
            if let Some(bounds) = triangle_bounds(&triangles[before..]) {
                shared_boxes.push((*slot, bounds));
            }
        }

        // Each slot's box: its fitted option's pieces as drawn, the stock
        // option's where none is chosen, and its shared pieces.
        let mut slot_boxes = [None::<([f32; 3], [f32; 3])>; crate::car_body::SLOT_COUNT];
        let mut grow = |slot: crate::car_body::BodySlot, (low, high): ([f32; 3], [f32; 3])| {
            let entry = &mut slot_boxes[slot.index()];
            *entry = Some(match *entry {
                Some((was_low, was_high)) => (
                    std::array::from_fn(|axis| was_low[axis].min(low[axis])),
                    std::array::from_fn(|axis| was_high[axis].max(high[axis])),
                ),
                None => (low, high),
            });
        };
        for slot in crate::car_body::BodySlot::ALL {
            let options = self.catalogue.options(slot);
            let Some(option) = options
                .get(body.choice[slot.index()])
                .or_else(|| options.first())
            else {
                continue;
            };
            for (hash, bounds) in &part_boxes {
                if *hash != 0
                    && option
                        .pieces
                        .iter()
                        .any(|lods| lods.iter().any(|lod| lod == hash))
                {
                    grow(slot, *bounds);
                }
            }
        }
        for (slot, bounds) in &shared_boxes {
            grow(*slot, *bounds);
        }

        // The hood's faces go apart, to open on the paint screen's engine.
        let mut opening_models: [Vec<CarTriangle>; 3] = Default::default();
        let mut hood_half_model = Vec::<CarTriangle>::new();
        let mut hood_model = Vec::<CarTriangle>::new();
        let mut whole = if self.whole {
            triangles.clone()
        } else {
            Vec::new()
        };
        let mut textured_triangles = textured(&triangles);
        let hood_splits = self.hood_open.is_some();
        let mut index = 0;
        triangles.retain(|triangle| {
            let within = |ranges: &[std::ops::Range<usize>]| {
                ranges.iter().any(|range| range.contains(&index))
            };
            let apart = if hood_splits && within(&hood_ranges) {
                Some(&mut hood_model)
            } else if hood_splits && within(&hood_half_ranges) {
                Some(if hood_split.is_some() {
                    &mut hood_half_model
                } else {
                    &mut hood_model
                })
            } else {
                opening_ranges
                    .iter()
                    .position(|ranges| within(ranges))
                    .map(|k| &mut opening_models[k])
            };
            index += 1;
            match apart {
                Some(model) => {
                    model.push(triangle.clone());
                    false
                }
                None => true,
            }
        });
        let mut body_model = triangles;
        // The trunk's underside turns with it (slot 26, `0x6232EE`), as the
        // hood's does (ours: drawn shut too, under the lid).
        if let Some(part) = trunk_under_part.filter(|_| !opening_models[0].is_empty()) {
            append_part(
                &mut opening_models[0],
                part,
                &texture_slots,
                &flat_textures,
                materials,
                &[],
                |point| point,
            )?;
        }
        // The hood's underside turns with it; the engine stands, drawn only
        // while the hood is open (`car_hood`).
        for (row, part) in hood_under_parts.into_iter().enumerate() {
            let Some(part) = part else { continue };
            append_part(
                if row == 1 && hood_split.is_some() {
                    &mut hood_half_model
                } else {
                    &mut hood_model
                },
                part,
                &texture_slots,
                &flat_textures,
                materials,
                &[],
                |point| point,
            )?;
        }
        let mut audio_models: [Vec<CarTriangle>; 2] = Default::default();
        // The nitrous bottles' gauge glass names `WINDOW_FRONT`, which the
        // car's table, theirs too (`0x635719`), fills with `WINDOW`.
        let gauge = [(
            crate::car_damage::WINDOW_FACE_HASHES[0],
            car_materials::bstring_hash(car_materials::WINDOW_TEXTURE),
        )];
        for (part, marker, which) in &audio_pieces {
            for (k, model) in audio_models.iter_mut().enumerate() {
                if *which != 0 && usize::from(*which) != k + 1 {
                    continue;
                }
                append_part_remapped(
                    model,
                    part,
                    &texture_slots,
                    materials,
                    &[],
                    &gauge,
                    // A component's own vertices at its marker (`0x6309CD`:
                    // the marker's matrix times the car's), not where the
                    // audio file lays it; the layout where the car's does.
                    |point| match marker {
                        Some(marker) => crate::car_trunk_audio::place(marker, point),
                        None => point,
                    },
                )?;
            }
        }
        for model in &mut audio_models {
            sort_by_texture(model);
        }
        let mut engine_model = Vec::<CarTriangle>::new();
        for part in engine_parts.into_iter().flatten() {
            append_part(
                &mut engine_model,
                part,
                &texture_slots,
                &flat_textures,
                materials,
                &[],
                |point| point,
            )?;
        }
        // The decals: each planned zone's runs whose position holds a decal,
        // in the layout solid's own place.
        let mut decal_model = Vec::<CarTriangle>::new();
        // One zone's layout solid's decal runs into `model`; a racer's levels
        // take their layout's row at the level the same way.
        let append_decals = |model: &mut Vec<CarTriangle>,
                             part: &NfsMeshPart,
                             decal_textures: &[Option<u32>; crate::car_decals::POSITIONS]|
         -> Result<(), String> {
            let group = gizmo_nfs::group_of(&part.name);
            for (run_index, material) in part.materials.iter().enumerate() {
                let Some(position) = (0..crate::car_decals::POSITIONS)
                    .find(|&n| crate::car_decals::dummy(n) == material.hash.0)
                else {
                    continue;
                };
                let Some(slot) = decal_textures[position]
                    .and_then(|hash| texture_slots.get(&gizmo_nfs::AssetHash(hash)).copied())
                else {
                    continue;
                };
                let end = material.index_offset.saturating_add(material.index_count);
                let Some(run) = part.indices.get(material.index_offset..end) else {
                    continue;
                };
                let (surface, colour) = materials.describe(material.shader.0, group);
                append_run(
                    model,
                    part,
                    run,
                    Some(slot),
                    colour,
                    surface,
                    materials.shader_index(material.shader.0),
                    material.hash.0,
                    materials.envmap(part, run_index),
                    &|point| point,
                )?;
            }
            Ok(())
        };
        // A layout on an opening rides it (`0x623458`), when that opening
        // is apart from the body.
        let mut opening_decal_models: [Vec<CarTriangle>; 4] = Default::default();
        for (index, decal_textures, _) in &decal_plan {
            let part = &all_parts[*index];
            let apart = |k: usize| match k {
                0 => !hood_model.is_empty(),
                _ => !opening_models[k - 1].is_empty(),
            };
            let model = match self.rides(self.hashes[*index]).filter(|&k| apart(k)) {
                Some(k) => &mut opening_decal_models[k],
                None => &mut decal_model,
            };
            append_decals(model, part, decal_textures)?;
        }
        for model in &mut opening_decal_models {
            sort_by_texture(model);
        }
        let mut wheel_model = Vec::<CarTriangle>::new();
        let mut spinner_model = Vec::<CarTriangle>::new();
        // The brake assembly, which `is_wheel_attachment` keeps out of the
        // body so it does not sit at the car's origin. It was skipped
        // entirely until now; run 0033's report was that nothing is visible
        // through the spokes, and the spokes are already gaps.
        //
        // The brake is modelled about its own origin, and the wheel carries
        // where that origin goes: its `MARKER_BRAKE`, (0, 0.093, 0) on the
        // 240SX's stock wheel, 9 cm in from the spoke face at y = 0
        // (`BODYSHOP_NOS.md` A.3; every stock wheel has one, 0.077 to 0.097
        // in). Drawn about the wheel's origin instead, as from 2026-09-26,
        // the disc and the caliper stood outside the rim (run 0044, mark 1).
        // A wheel without the marker takes [`brake_seat`], the brake's outer
        // extent just inside the spoke face.
        //
        // A fitted rim's model stands for the car's own wheel, and its own
        // `MARKER_BRAKE` seats the brake.
        let wheel_part = rim_parts.as_ref().map(|parts| &parts.wheel).or_else(|| {
            selected
                .iter()
                .copied()
                .find(|part| gizmo_nfs::group_of(&part.name) == Grp::Wheel)
        });
        let wheel_markers: &[crate::car_markers::Marker] = match rim_parts.as_ref() {
            Some(parts) => &parts.markers,
            None => markers,
        };
        let tyre_width = |index: usize| {
            handling
                .handling
                .tyre_width_m
                .get(index)
                .copied()
                .unwrap_or(0.205)
        };
        let source_radius = wheel_part.map_or(1.0, |wheel| {
            ((wheel.bbox_max[0] - wheel.bbox_min[0]) * 0.5)
                .max((wheel.bbox_max[2] - wheel.bbox_min[2]) * 0.5)
                .max(0.001)
        });
        // A rim is modelled 0.184 m across, a stock wheel's width
        // (`0x8026C4`), and drawn at the record's tyre width (`0x61FE10`):
        // across it takes that on top of the scale to the wheel's radius.
        let wheel_lateral_stretch: [f32; 4] =
            std::array::from_fn(
                |index| match (rim_parts.as_ref(), handling.wheels.get(index)) {
                    (Some(_), Some(spec)) if spec.radius > 0.0 => {
                        (tyre_width(index) / crate::car_rims::MODEL_WIDTH)
                            / (spec.radius / source_radius)
                    }
                    _ => 1.0,
                },
            );
        let wheel_centre = wheel_part.map(|wheel| {
            [
                (wheel.bbox_min[0] + wheel.bbox_max[0]) * 0.5,
                (wheel.bbox_min[1] + wheel.bbox_max[1]) * 0.5,
                (wheel.bbox_min[2] + wheel.bbox_max[2]) * 0.5,
            ]
        });
        let mut brake_model = Vec::<CarTriangle>::new();
        let mut rear_brake_model = Vec::<CarTriangle>::new();
        // Each axle's brake placement, which a racer's levels' brakes take.
        let mut brake_centres = [None::<[f32; 3]>; 2];
        // A fitted brake (the ride's slot 27 at a nonzero level) is drawn at
        // all four wheels; at level 0 the rear keeps the stock rear brake
        // (N17, N36's `brake` rule). A racer's, drawn only in a race, are
        // its rows at the race's brake level at A as at B (`0x62E03C`: game
        // state 6, `car_lod::RACE_BRAKE_LEVEL`); the player's car keeps A's.
        let race_brakes: [Option<&NfsMeshPart>; 2] = match level_plans.first() {
            Some(plan) => [0, 1].map(|axle| {
                fitted_level_brake
                    .as_ref()
                    .or(plan.brakes[axle].map(|index| &all_parts[index]))
            }),
            None => [None, None],
        };
        for (axle, (brake, model)) in [
            (
                race_brakes[0]
                    .or(fitted_brake.as_ref())
                    .or(front_brake(&selected)),
                &mut brake_model,
            ),
            (
                race_brakes[1]
                    .or(fitted_brake.as_ref())
                    .or(rear_brake(&selected)),
                &mut rear_brake_model,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let Some(brake) = brake else {
                continue;
            };
            let mut centre = wheel_centre.unwrap_or([
                (brake.bbox_min[0] + brake.bbox_max[0]) * 0.5,
                (brake.bbox_min[1] + brake.bbox_max[1]) * 0.5,
                (brake.bbox_min[2] + brake.bbox_max[2]) * 0.5,
            ]);
            if let Some(wheel) = wheel_part {
                let mut origin = brake_origin(wheel_markers, wheel, brake);
                // Across a stretched rim the seat moves with its face.
                if let Some(middle) = wheel_centre {
                    origin[1] =
                        middle[1] + (origin[1] - middle[1]) * wheel_lateral_stretch[axle * 2];
                }
                for axis in 0..3 {
                    centre[axis] -= origin[axis];
                }
            }
            brake_centres[axle] = Some(centre);
            append_part(
                model,
                brake,
                &texture_slots,
                &flat_textures,
                materials,
                &brake_redirect,
                |point| {
                    [
                        point[0] - centre[0],
                        point[1] - centre[1],
                        point[2] - centre[2],
                    ]
                },
            )?;
        }
        let mut wheel_source_radius = 1.0f32;

        if let Some(wheel) = wheel_part {
            let center = [
                (wheel.bbox_min[0] + wheel.bbox_max[0]) * 0.5,
                (wheel.bbox_min[1] + wheel.bbox_max[1]) * 0.5,
                (wheel.bbox_min[2] + wheel.bbox_max[2]) * 0.5,
            ];

            wheel_source_radius = source_radius;

            // A spinner turns about the rim's axle, in the rim's own frame.
            if let Some(spinner) = rim_parts.as_ref().and_then(|parts| parts.spinner.as_ref()) {
                append_part(
                    &mut spinner_model,
                    spinner,
                    &texture_slots,
                    &flat_textures,
                    materials,
                    &[],
                    |point| {
                        [
                            point[0] - center[0],
                            point[1] - center[1],
                            point[2] - center[2],
                        ]
                    },
                )?;
            }

            append_part(
                &mut wheel_model,
                wheel,
                &texture_slots,
                &flat_textures,
                materials,
                if rim_parts.is_some() {
                    &rim_redirect
                } else {
                    &[]
                },
                |point| {
                    [
                        point[0] - center[0],
                        point[1] - center[1],
                        point[2] - center[2],
                    ]
                },
            )?;

            // The four wheels placed are that one's faces each.
            wheel_triangles = wheel_model.len() * handling.wheels.len();
            textured_triangles += textured(&wheel_model) * handling.wheels.len();
            let placed = handling.wheels.iter().enumerate();
            for (wheel_index, wheel_spec) in placed.filter(|_| self.whole) {
                let scale = wheel_spec.radius / source_radius;
                let lateral = wheel_contact_lateral(wheel_spec.lateral, tyre_width(wheel_index));
                let side = wheel_mesh_lateral_scale(lateral)
                    * wheel_lateral_stretch
                        .get(wheel_index)
                        .copied()
                        .unwrap_or(1.0);

                append_part(
                    &mut whole,
                    wheel,
                    &texture_slots,
                    &flat_textures,
                    materials,
                    if rim_parts.is_some() {
                        &rim_redirect
                    } else {
                        &[]
                    },
                    |point| {
                        [
                            wheel_spec.fore_aft + (point[0] - center[0]) * scale,
                            lateral + (point[1] - center[1]) * scale * side,
                            wheel_spec.ride_height + (point[2] - center[2]) * scale,
                        ]
                    },
                )?;
            }
        }

        // A racer's B, C and D (item 160, [`LevelModels`]), in the A models'
        // frames so the same placements draw them: each level's solids where
        // the file has them, the exhaust pass's tips at B from the chosen A
        // exhaust, and the wheel, spinner and brakes about A's centres.
        let mut levels = Vec::with_capacity(level_plans.len());
        for plan in &level_plans {
            use crate::car_body::BodySlot;
            let mut level = LevelModels::default();
            for &(a, solid) in &plan.body {
                append_body_part(
                    &mut level.body_model,
                    &all_parts[solid],
                    self.hashes.get(a).copied().unwrap_or(0),
                )?;
                level.solids.push((solid, a));
            }
            let pieces = &shared_level_pieces[plan.level - 1];
            // The exhaust pass (`0x6244D5..0x624C95`): at B the exhaust rows'
            // A entries (`+0x19A8`, `+0x19B8`) at every seat, the car's own
            // and a fitted tip alike; nothing at C or D.
            let before = level.body_model.len();
            if crate::car_lod::exhaust_drawn(plan.level) {
                for part in selected
                    .iter()
                    .filter(|part| gizmo_nfs::group_of(&part.name) == Grp::Exhaust)
                {
                    append_body_part(&mut level.body_model, part, 0)?;
                }
                for (slot, piece, part) in pieces
                    .iter()
                    .filter(|(slot, _, _)| *slot == BodySlot::ExhaustTip)
                {
                    append_shared(&mut level.body_model, slot, piece, part)?;
                }
            }
            level.exhaust_triangles = level.body_model.len() - before;
            for (slot, piece, part) in pieces
                .iter()
                .filter(|(slot, _, _)| *slot != BodySlot::ExhaustTip)
            {
                append_shared(&mut level.body_model, slot, piece, part)?;
            }
            // Each fitted zone's layout row at the level (slots 52 to 62, drawn
            // at every level).
            for (_, decal_textures, lods) in &decal_plan {
                let entry =
                    crate::car_lod::table_entries(*lods, |hash| self.hashes.contains(&hash))
                        [plan.level];
                let Some(part) =
                    entry.and_then(|hash| self.hashes.iter().position(|known| *known == hash))
                else {
                    continue;
                };
                append_decals(&mut level.decal_model, &all_parts[part], decal_textures)?;
            }
            // The wheel pass to C (`0x627515`): the rim's rows, or the car's
            // own wheel's, at the wheel's level, about A's wheel's centre. A
            // rim's level that does not read keeps its A (ours).
            if let (Some(center), true) = (wheel_centre, crate::car_lod::wheels_drawn(plan.level)) {
                let at = crate::car_lod::wheel_level(plan.level);
                let (wheel, spinner) = match (rim_parts.as_ref(), rim_levels.get(at - 1)) {
                    (Some(_), Some(Some((wheel, spinner)))) => (Some(wheel), spinner.as_ref()),
                    (Some(parts), _) => (Some(&parts.wheel), parts.spinner.as_ref()),
                    (None, _) => (plan.wheel.map(|index| &all_parts[index]), None),
                };
                let around = |point: [f32; 3]| {
                    [
                        point[0] - center[0],
                        point[1] - center[1],
                        point[2] - center[2],
                    ]
                };
                if let Some(wheel) = wheel {
                    append_part(
                        &mut level.wheel_model,
                        wheel,
                        &texture_slots,
                        &flat_textures,
                        materials,
                        if rim_parts.is_some() {
                            &rim_redirect
                        } else {
                            &[]
                        },
                        around,
                    )?;
                }
                if let Some(spinner) = spinner {
                    append_part(
                        &mut level.spinner_model,
                        spinner,
                        &texture_slots,
                        &flat_textures,
                        materials,
                        &[],
                        around,
                    )?;
                }
            }
            // The brakes at B (`0x62DF66`), their rows at the race's brake
            // level, each axle's at A's placement.
            if plan.level <= crate::car_lod::BRAKES_UP_TO {
                for (axle, model) in [&mut level.brake_model, &mut level.rear_brake_model]
                    .into_iter()
                    .enumerate()
                {
                    let brake = fitted_level_brake
                        .as_ref()
                        .or(plan.brakes[axle].map(|index| &all_parts[index]));
                    let (Some(centre), Some(brake)) = (brake_centres[axle], brake) else {
                        continue;
                    };
                    append_part(
                        model,
                        brake,
                        &texture_slots,
                        &flat_textures,
                        materials,
                        &brake_redirect,
                        |point| {
                            [
                                point[0] - centre[0],
                                point[1] - centre[1],
                                point[2] - centre[2],
                            ]
                        },
                    )?;
                }
            }
            for model in level.models_mut() {
                sort_by_texture(model);
            }
            levels.push(level);
        }

        if body_triangles + wheel_triangles == 0 {
            return Err(format!("{} produced no render triangles", car_name));
        }

        sort_by_texture(&mut whole);
        sort_by_texture(&mut body_model);
        sort_by_texture(&mut wheel_model);
        sort_by_texture(&mut spinner_model);
        sort_by_texture(&mut decal_model);
        sort_by_texture(&mut hood_model);
        sort_by_texture(&mut hood_half_model);
        for model in &mut opening_models {
            sort_by_texture(model);
        }
        sort_by_texture(&mut engine_model);
        sort_by_texture(&mut brake_model);
        sort_by_texture(&mut rear_brake_model);
        sort_by_texture(&mut headlight_model);
        sort_by_texture(&mut brakelight_model);

        // How many lens triangles took the fallback, measured the same way
        // `append_part` decides it. Counted separately rather than threaded
        // through the append path, which five call sites share.
        let mut lens_art_fallbacks = 0usize;
        for part in &selected {
            let group = gizmo_nfs::group_of(&part.name);
            for material in &part.materials {
                let (surface, _) = materials.describe(material.shader.0, group);
                if !matches!(surface, SurfaceClass::Lamp | SurfaceClass::Glass)
                    || texture_slots.contains_key(&material.hash)
                {
                    continue;
                }
                let Some(glass) = car_materials::lamp_texture_name(&part.name, surface) else {
                    continue;
                };
                let glass_slot = texture_slots
                    .get(&gizmo_nfs::AssetHash(car_materials::bstring_hash(&glass)))
                    .copied();
                let Some(glass_slot) = glass_slot else {
                    continue;
                };
                if !flat_textures.contains(&glass_slot) {
                    continue;
                }
                let art = car_materials::lamp_texture_name(&part.name, SurfaceClass::Plain);
                let has_art = art.is_some_and(|art| {
                    texture_slots
                        .contains_key(&gizmo_nfs::AssetHash(car_materials::bstring_hash(&art)))
                });
                if has_art {
                    lens_art_fallbacks += material.index_count / 3;
                }
            }
        }
        // The body's bounds with its hood, apart or not.
        let (body_bounds_min, body_bounds_max) = triangle_bounds(
            body_model
                .iter()
                .chain(&hood_model)
                .chain(&hood_half_model)
                .chain(audio_models.iter().flatten())
                .chain(opening_models.iter().flatten()),
        )
        .ok_or_else(|| format!("{} body selection is empty", car_name))?;

        // The nitrous's seats: the flame at every tip's seat; the purge at the
        // base's two nozzles and ahead of each front wheel.
        let exhausts: Vec<[f32; 3]> = exhaust_seats
            .iter()
            .map(crate::car_markers::ExhaustSeat::translation)
            .collect();
        let nozzle =
            |name: &str| crate::car_markers::on_base(markers, name).map(|marker| marker.position());
        // The wheel's centre plane, as the wheels are placed: the record's
        // lateral is the outer face.
        let front_wheel = |index: usize| {
            handling.wheels.get(index).map(|wheel| {
                let tyre_width = handling
                    .handling
                    .tyre_width_m
                    .get(index)
                    .copied()
                    .unwrap_or(0.205);
                [
                    wheel.fore_aft + wheel.radius,
                    wheel_contact_lateral(wheel.lateral, tyre_width),
                    wheel.ride_height,
                ]
            })
        };
        // A fitted wide body seats them all on its own markers (`0x634800`,
        // SHOPS2.md 5): the bumpers and skirts it covers carry theirs inside
        // its shell, where the tubes were drawn and could not be seen (item
        // 113, run 0084 mark 4).
        let wide_body = selected.iter().any(|part| part.name.contains("_KITW"));
        let mut neon = Vec::<[[f32; 3]; 2]>::new();
        for place in ["FRONT", "SIDE", "REAR"] {
            for index in 0..3 {
                let end = |which: &str| {
                    let hash =
                        crate::car_markers::marker_hash(&format!("{place}_NEON_{index}_{which}"));
                    markers
                        .iter()
                        .find(|marker| {
                            marker.hash == hash
                                && (!wide_body || marker.solid.contains("_KITW"))
                                && selected.iter().any(|part| part.name == marker.solid)
                        })
                        .map(crate::car_markers::Marker::position)
                };
                if let (Some(start), Some(stop)) = (end("START"), end("END")) {
                    if !neon.contains(&[start, stop]) {
                        neon.push([start, stop]);
                    }
                }
            }
        }
        let engine_solid = match self.looks.0 {
            2 => format!("{car_name}_STYLE01_ENGINE_A"),
            3 => format!("{car_name}_STYLE02_ENGINE_A"),
            _ => format!("{car_name}_KIT00_ENGINE_A"),
        };
        let engine_neon = (0..5)
            .map_while(|index| {
                let end = |which: &str| {
                    let hash =
                        crate::car_markers::marker_hash(&format!("ENGINE_NEON_{which}_{index}"));
                    markers
                        .iter()
                        .find(|marker| {
                            marker.hash == hash && marker.solid.eq_ignore_ascii_case(&engine_solid)
                        })
                        .map(crate::car_markers::Marker::position)
                };
                Some((end("START"), end("END")))
            })
            .filter_map(|pair| match pair {
                (Some(start), Some(stop)) => Some([start, stop]),
                _ => None,
            })
            .collect();
        let damage = markers
            .iter()
            .filter(|marker| selected.iter().any(|part| part.name == marker.solid))
            .filter_map(|marker| {
                crate::car_damage::PARTS
                    .iter()
                    .position(|part| part.hash == marker.hash)
                    .map(|index| (index, marker.matrix))
            })
            .collect();
        let effect_seats = EffectSeats {
            exhausts,
            neon,
            engine_neon,
            trunk_neon,
            damage,
            purge_hood: [
                nozzle(crate::car_markers::name::NOS_PURGE_LEFT),
                nozzle(crate::car_markers::name::NOS_PURGE_RIGHT),
            ],
            purge_wheel: [front_wheel(0), front_wheel(1)],
        };

        let windshield = windshield_middle(&body_model);
        Ok(PlayerCarAsset {
            body_catalogue: self.catalogue.clone(),
            body: *body,
            name: car_name.to_string(),
            triangles: whole,
            body_model,
            headlight_model,
            brakelight_model,
            wheel_model,
            brake_model,
            rear_brake_model,
            spinner_model,
            decal_model,
            opening_decal_models,
            hood_open: self.hood_open.clone().filter(|_| !hood_model.is_empty()),
            hood_split: hood_split.filter(|_| !hood_half_model.is_empty()),
            hood_half_model,
            hood_model,
            opening_opens: std::array::from_fn(|k| {
                self.openings
                    .as_ref()
                    .and_then(|openings| openings.opens[k].clone())
                    .filter(|_| !opening_models[k].is_empty())
            }),
            door_styles: std::array::from_fn(|door| {
                self.openings
                    .as_ref()
                    .filter(|_| !opening_models[door + 1].is_empty())
                    .map(|openings| openings.door_styles[door].clone())
                    .unwrap_or_default()
            }),
            opening_models,
            engine_model,
            audio_models,
            wheel_source_radius,
            wheel_lateral_stretch,
            rim: rim_parts
                .as_ref()
                .and(self.rim.as_ref())
                .map(|rim| rim.hash),
            rim_error,
            body_bounds_min,
            body_bounds_max,
            slot_boxes,
            windshield,
            shadow_slot: texture_slots.get(&shadow_hash).copied(),
            neon_slot: texture_slots.get(&neon_hash).copied(),
            blends: textures
                .iter()
                .filter_map(|texture| {
                    let blend = *self.blends.get(&texture.hash.0)?;
                    Some((texture.hash.0, blend))
                })
                .collect(),
            global_textures: BTreeSet::new(),
            textures,
            selected_parts: selected.len(),
            body_triangles,
            wheel_triangles,
            textured_triangles,
            lens_art_fallbacks,
            handling: handling.clone(),
            shaders: materials.shaders().to_vec(),
            lamp_markers,
            effect_seats,
            levels,
        })
    }
}

/// Whether a solid of the car's is a decal zone's layout (`<CAR>_DECAL_...`,
/// the windscreen's `DECAL_FRONT_WINDOW_WIDE` among them): the decals' own,
/// drawn only with a decal fitted and bound to it (`car_decals`). The stock
/// selection took the windows' two, whose texture is the slot's placeholder
/// `DUMMY_DECAL1` (`0x910E6654`), so every car wore two white bands with no
/// decal on it (item 112).
fn is_decal_layout(name: &str) -> bool {
    name.to_ascii_uppercase().contains("_DECAL_")
}

/// Whether a solid of the car's is its hood or the hood's underside (the
/// 240SX's `KIT00_HOOD_A`, `KIT00_HOOD_UNDER_A`, `STYLE01_HOOD_A`), not a
/// decal's layout on it.
fn is_hood(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    name.contains("_HOOD") && !name.contains("DECAL")
}

/// `model` in its faces' textures' order, those of one texture as they
/// were: a stable sort's answer without the second copy of the model a
/// stable sort takes (0.9 MB for a body's, in one piece).
fn sort_by_texture(model: &mut [CarTriangle]) {
    model.sort_by_cached_key(|triangle| triangle.texture);
}

/// How many of `model`'s faces have a texture.
fn textured(model: &[CarTriangle]) -> usize {
    model
        .iter()
        .filter(|triangle| triangle.texture.is_some())
        .count()
}

fn triangle_bounds<'a>(
    triangles: impl IntoIterator<Item = &'a CarTriangle>,
) -> Option<([f32; 3], [f32; 3])> {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for point in triangles.into_iter().flat_map(|triangle| triangle.p) {
        for axis in 0..3 {
            min[axis] = min[axis].min(point[axis]);
            max[axis] = max[axis].max(point[axis]);
        }
    }
    min[0].is_finite().then_some((min, max))
}

/// One exhaust tip drawn at every seat through the seat's frame
/// (`0x620AE0`, `0x6245B5` to `0x624C95`), its triangles wound back where
/// the frame reflects; with no seat, once at the authored `fallback` offset
/// (ours, see [`stock_exhaust_offset`]). `append` draws the tip through a
/// transform.
fn append_exhaust_tips<A>(
    triangles: &mut Vec<CarTriangle>,
    seats: &[crate::car_markers::ExhaustSeat],
    fallback: [f32; 3],
    append: A,
) -> Result<(), String>
where
    A: Fn(&mut Vec<CarTriangle>, &dyn Fn([f32; 3]) -> [f32; 3]) -> Result<(), String>,
{
    if seats.is_empty() {
        return append(triangles, &|point| {
            [
                point[0] + fallback[0],
                point[1] + fallback[1],
                point[2] + fallback[2],
            ]
        });
    }
    for seat in seats {
        let before = triangles.len();
        append(triangles, &|point| seat.place(point))?;
        // A reflection turns every triangle inside out; wind them back.
        if seat.mirrored {
            for triangle in &mut triangles[before..] {
                triangle.p.swap(1, 2);
                triangle.uv.swap(1, 2);
                triangle.n.swap(1, 2);
            }
        }
    }
    Ok(())
}

/// A part's runs as triangles; `redirect` points material keys at other
/// materials for this part alone (`0x48D860`, the painted components).
fn append_part<F>(
    triangles: &mut Vec<CarTriangle>,
    part: &NfsMeshPart,
    texture_slots: &BTreeMap<gizmo_nfs::AssetHash, usize>,
    // The flat tint sheets, which item 15's lens art read; unread since the
    // glass keeps its own sheet (2026-12-01).
    _flat_textures: &BTreeSet<usize>,
    materials: &MaterialLookup,
    redirect: &[(u32, u32)],
    transform: F,
) -> Result<(), String>
where
    F: Fn([f32; 3]) -> [f32; 3],
{
    append_part_remapped(
        triangles,
        part,
        texture_slots,
        materials,
        redirect,
        &[],
        transform,
    )
}

/// [`append_part`] with the solid's replacement table's own keys: a run
/// whose texture `remap` names binds the key it names instead, its
/// triangles carrying that hash (`car_carbon::texture_remap`: the skin's
/// `SKIN_MAIN` and sill to `CARBONFIBRE`, which no pack of the car holds,
/// so the global binding).
fn append_part_remapped<F>(
    triangles: &mut Vec<CarTriangle>,
    part: &NfsMeshPart,
    texture_slots: &BTreeMap<gizmo_nfs::AssetHash, usize>,
    materials: &MaterialLookup,
    redirect: &[(u32, u32)],
    remap: &[(u32, u32)],
    transform: F,
) -> Result<(), String>
where
    F: Fn([f32; 3]) -> [f32; 3],
{
    let group = gizmo_nfs::group_of(&part.name);

    if part.materials.is_empty() {
        append_run(
            triangles,
            part,
            &part.indices,
            None,
            fallback_color(SurfaceClass::Plain, group),
            SurfaceClass::Plain,
            MISSING_SHADER,
            0,
            false,
            &transform,
        )?;

        return Ok(());
    }

    for (run_index, material) in part.materials.iter().enumerate() {
        let end = material.index_offset.saturating_add(material.index_count);

        let run = part
            .indices
            .get(material.index_offset..end)
            .ok_or_else(|| format!("{} material range is invalid", part.name))?;

        // The material table keys on 0x00134013, the `shader` field, not on
        // 0x00134012. Of the 23 texture hashes that resolve nowhere, only two
        // are materials, so `hash` really is a texture reference and really
        // is mostly absent; `shader` is what names the surface.
        let (surface, colour) = materials.describe(material.shader.0, group);

        // A lamp's runs sit on placeholder slots (`BRAKELIGHT_LEFT`,
        // `HEADLIGHT_GLASS_RIGHT`, ...), which the original's replacement
        // table fills with the fitted lamp's own textures by the slot, not
        // the material (`car_materials::lamp_placeholder_hash`, item 134):
        // the Corolla's and the Eclipse's tail lamps drew white for a
        // `_GLASS_OFF` their packs do not ship, where the original draws the
        // lamp art `_OFF`. A run whose texture is in no pack is not drawn at
        // all (`0x5C5A9E`: bound to the empty `DEFAULTALPHA`, skipped).
        let placeholder = if texture_slots.contains_key(&material.hash) {
            None
        } else {
            materials.lamp_texture(material.hash.0)
        };
        let by_hash = |hash: u32| texture_slots.get(&gizmo_nfs::AssetHash(hash)).copied();
        if let Some(lamp) = placeholder {
            let Some(found) = by_hash(lamp.hash) else {
                continue;
            };
            // The glass slots always take the fitted lamp's `_GLASS_OFF`, an
            // added sheet over the housing (`0x631E20`, `0x638190`; no stock
            // exception): item 15's lens art drew the stock lamps as opaque
            // blobs once the housings were lit (`tools/research-lamps`).
            let texture = Some(found);
            let shader_hash = redirect
                .iter()
                .find(|(from, _)| *from == material.shader.0)
                .map_or(material.shader.0, |(_, to)| *to);
            let shader = materials.shader_index(shader_hash);
            append_run(
                triangles,
                part,
                run,
                texture,
                colour,
                surface,
                shader,
                material.hash.0,
                materials.envmap(part, run_index),
                &transform,
            )?;
            continue;
        }
        // A run off the placeholders takes its own slot or the global
        // binding (`0x4907A0`, `0x4901D0`): `CARBONFIBRE`'s is `GLOBALB.BUN`'s,
        // not a lamp's `_OFF`, which the port gave it until 2026-12-01.
        // The solid's table first (`car_carbon`).
        let texture_hash = remap
            .iter()
            .find(|(from, _)| *from == material.hash.0)
            .map_or(material.hash.0, |(_, to)| *to);
        let texture = texture_slots
            .get(&gizmo_nfs::AssetHash(texture_hash))
            .copied();

        let shader_hash = redirect
            .iter()
            .find(|(from, _)| *from == material.shader.0)
            .map_or(material.shader.0, |(_, to)| *to);
        let shader = materials.shader_index(shader_hash);
        append_run(
            triangles,
            part,
            run,
            texture,
            colour,
            surface,
            shader,
            texture_hash,
            materials.envmap(part, run_index),
            &transform,
        )?;
    }

    Ok(())
}

/// A texture's blend byte (`+0x56`) out of its record in the pack
/// (`0x5BCC30`'s pass): the record's name hash sits `0x88` past the
/// decompressed blob's end less `header_from_end`, and the byte `0x32`
/// past that (`cartexalpha`). `None` when the blob does not read or the
/// record is another texture's.
pub fn pack_blend(pack: &[u8], entry: &gizmo_nfs::TpkEntry) -> Option<u8> {
    const HEADER_INTO: usize = 0x64 + 0x24;
    let start = entry.abs_offset as usize;
    let blob = pack.get(start..start.checked_add(entry.size as usize)?)?;
    let pool = gizmo_nfs::compression::decompress(blob).ok()?;
    let at = (entry.out_size as usize).checked_sub(entry.header_from_end as usize)? + HEADER_INTO;
    let hash = u32::from_le_bytes(pool.get(at..at + 4)?.try_into().ok()?);
    (hash == entry.hash.0).then_some(*pool.get(at + 0x32)?)
}

fn append_run<F>(
    triangles: &mut Vec<CarTriangle>,
    part: &NfsMeshPart,
    run: &[u32],
    texture: Option<usize>,
    base_color: [u8; 3],
    surface: SurfaceClass,
    shader: u16,
    texture_hash: u32,
    envmap: bool,
    transform: &F,
) -> Result<(), String>
where
    F: Fn([f32; 3]) -> [f32; 3],
{
    if run.len() % 3 != 0 {
        return Err(format!("{} index run is not triangles", part.name));
    }

    // A normal turns with the part's linear part, which every placement
    // here keeps orthogonal up to a scale: a rotation, a uniform scale, a
    // reflection across the car's centre line.
    let origin = transform([0.0; 3]);
    let turn = |index: usize| -> Option<[f32; 3]> {
        let stored = part.normals.get(index).copied()?;
        let moved = transform(stored);
        normalise([
            moved[0] - origin[0],
            moved[1] - origin[1],
            moved[2] - origin[2],
        ])
    };

    for indices in run.chunks_exact(3) {
        let a = indices[0] as usize;
        let b = indices[1] as usize;
        let c = indices[2] as usize;

        if a >= part.positions.len() || b >= part.positions.len() || c >= part.positions.len() {
            return Err(format!("{} index is out of range", part.name));
        }

        let uv = |index: usize| part.uvs.get(index).copied().unwrap_or([0.0, 0.0]);
        let p = [
            transform(part.positions[a]),
            transform(part.positions[b]),
            transform(part.positions[c]),
        ];
        // A part that stores no normal takes its face's.
        let face = normalise(face_normal(p)).unwrap_or([0.0, 0.0, 1.0]);

        triangles.push(CarTriangle {
            surface,
            p,
            uv: [uv(a), uv(b), uv(c)],
            texture,
            base_color,
            n: [
                turn(a).unwrap_or(face),
                turn(b).unwrap_or(face),
                turn(c).unwrap_or(face),
            ],
            shader,
            texture_hash,
            envmap,
        });
    }

    Ok(())
}

fn face_normal(p: [[f32; 3]; 3]) -> [f32; 3] {
    let ab = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
    let ac = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
    [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ]
}

fn normalise(v: [f32; 3]) -> Option<[f32; 3]> {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (length > 1e-6 && length.is_finite()).then(|| [v[0] / length, v[1] / length, v[2] / length])
}

fn is_wheel_attachment(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();

    // `BRAK`, not `BRAKE`: a stored name holds 27 characters, and
    // `IMPREZAWRX_KIT00_FRONT_BRAK` is what is left of that car's brake.
    upper.contains("WHEE")
        || upper.contains("TIRE")
        || upper.contains("RIM")
        || upper.contains("FRONT_BRAK")
        || upper.contains("REAR_BRAK")
}

/// How far inboard of the wheel's outer face its spoke face ends: the
/// deepest point of the faces that look out of the wheel (normal along -y)
/// in its outer half. The 240SX's spokes are flat, 0.02 m deep; a dished rim
/// is deeper.
pub fn spoke_face_depth(wheel: &NfsMeshPart) -> f32 {
    let middle = (wheel.bbox_min[1] + wheel.bbox_max[1]) * 0.5;
    let mut deepest = wheel.bbox_min[1];
    for triangle in wheel.indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|k| {
            wheel
                .positions
                .get(triangle[k] as usize)
                .copied()
                .unwrap_or([0.0; 3])
        });
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let normal = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        let centroid = (a[1] + b[1] + c[1]) / 3.0;
        if length > 0.0 && normal[1] < -0.7 * length && centroid < middle {
            deepest = deepest.max(a[1]).max(b[1]).max(c[1]);
        }
    }
    deepest - wheel.bbox_min[1]
}

/// How far the brake moves inboard from the origin it shares with the wheel,
/// metres along the wheel's axle: its outer extent to 5 mm inside the spoke
/// face. The fallback for a wheel with no `MARKER_BRAKE` (inferred).
pub fn brake_seat(wheel: &NfsMeshPart, brake: &NfsMeshPart) -> f32 {
    wheel.bbox_min[1] + spoke_face_depth(wheel) + 0.005 - brake.bbox_min[1]
}

/// Where the brake's origin goes in the wheel's own frame: the wheel's
/// `MARKER_BRAKE`, the original's seat, or [`brake_seat`] along the axle.
pub fn brake_origin(
    markers: &[crate::car_markers::Marker],
    wheel: &NfsMeshPart,
    brake: &NfsMeshPart,
) -> [f32; 3] {
    crate::car_markers::find(markers, &wheel.name, crate::car_markers::name::MARKER_BRAKE)
        .map(|marker| marker.position())
        .unwrap_or([0.0, brake_seat(wheel, brake), 0.0])
}

/// The stock front brake's top LOD, `<CAR>_KIT00_FRONT_BRAKE_A`, drawn at
/// all four wheels.
///
/// The file stores only the first 27 characters of a part's name, so on a
/// car whose name is long the `_A` is gone (`MUSTANGGT_KIT00_FRONT_BRAKE`,
/// `ESCALADE_KIT00_FRONT_BRAKE_`, `IMPREZAWRX_KIT00_FRONT_BRAK`), and the
/// test for it found nothing: five cars drove without brakes in run 0043,
/// the Impreza WRX, Mustang GT, Escalade, Navigator and Lancer Evo 8. The
/// part's hash would name it whole, but the parser leaves it 0. The stock
/// selection keeps one LOD per component, the one with the most triangles,
/// which is `_A` wherever the name still says so; so any selected front
/// brake is the one.
fn front_brake<'a>(selected: &[&'a NfsMeshPart]) -> Option<&'a NfsMeshPart> {
    selected
        .iter()
        .copied()
        .find(|part| part.name.to_ascii_uppercase().contains("FRONT_BRAK"))
}

/// The stock rear brake's top LOD, `<CAR>_KIT00_REAR_BRAKE_A`, found the
/// same way as [`front_brake`].
fn rear_brake<'a>(selected: &[&'a NfsMeshPart]) -> Option<&'a NfsMeshPart> {
    selected
        .iter()
        .copied()
        .find(|part| part.name.to_ascii_uppercase().contains("REAR_BRAK"))
}

/// A car whose stock paint the table does not name. Neutral on purpose: it
/// reads as bodywork without claiming a colour. No shipping car reaches it -
/// `stock_paint_for_car` answers for all 57 - and if one ever does, the fix
/// is to decode its swatch, not to tune this.
const UNNAMED_PAINT: [u8; 3] = [140, 142, 148];

/// [`MaterialLookup::shaders`]' first slot, `car_materials::MISSING_SHADER`.
pub const MISSING_SHADER: u16 = 0;

/// What a surface falls back to when the material table gives nothing usable.
///
/// Chosen by what the **material** is, and only then by what part it sits in.
/// It used to be chosen by the part alone, which had two consequences. A
/// `CHROME` run inside `240SX_BASE_A` came out painted body colour, because
/// the part is `Grp::Paint`; and `Grp::Paint`'s own entry was an invented
/// `[46, 104, 190]` blue, so every `PLAINNOTHING` run in the shell - the
/// interior and the wheel arches, 376 triangles on a stock 240SX - was blue
/// on a silver car.
///
/// `PLAINNOTHING` is the game's own name for a surface with no shader, and
/// dark grey is what it should be. Nothing invents a blue any more: body
/// paint comes from the car's decoded swatch, and a car with no swatch gets
/// [`UNNAMED_PAINT`].
///
/// The part group still decides two things the material cannot. A lamp
/// material does not say whether it is at the front or the back of the car,
/// and `PLAINNOTHING` does not say whether it is a tailpipe, a wheel or an
/// interior panel.
fn fallback_color(class: SurfaceClass, group: Grp) -> [u8; 3] {
    match class {
        SurfaceClass::Paint => UNNAMED_PAINT,
        SurfaceClass::Chrome => [190, 194, 200],
        SurfaceClass::Glass => [24, 38, 54],
        SurfaceClass::Tyre => [42, 44, 48],
        SurfaceClass::Lamp | SurfaceClass::LampReflector => match group {
            Grp::Brakelight => [180, 24, 20],
            _ => [235, 220, 150],
        },
        SurfaceClass::Plain => match group {
            Grp::Exhaust => [58, 58, 62],
            Grp::Wheel => [42, 44, 48],
            _ => [62, 64, 70],
        },
    }
}

/// The game's material table, ready to answer what a surface is.
///
/// Replaces a hand-written `match` of five shader hashes to five invented
/// colours, which is how the 240SX came to be painted `[46, 104, 190]` blue
/// when the record says it leaves the showroom silver.
pub struct MaterialLookup {
    by_hash: BTreeMap<u32, car_materials::CarMaterial>,
    /// Every material's shader, [`MISSING_SHADER`] first.
    shaders: Vec<car_materials::CarShader>,
    shader_slots: BTreeMap<u32, u16>,
    /// The stock paint's slot, which `CARSKIN` is pointed at.
    paint_shader: u16,
    /// What a material the table lacks draws with: `DEFAULT`'s slot
    /// (`0x48E070`), [`MISSING_SHADER`] with no table.
    default_shader: u16,
    /// The car's stock paint, if the table names one.
    paint: Option<[u8; 3]>,
    /// What the stock paint is called, for the log.
    paint_name: Option<String>,
    /// The window tint's shader, in place of `WINDSHIELD`'s (`0x638190`
    /// binds the car's window material to the fitted tint's).
    window_shader: Option<u16>,
    /// Each solid's run flags by its name and run count, out of every
    /// geometry the car reads (item 14, `car_markers::run_flags`): `gizmo_nfs`
    /// does not keep them, nor the solid's hash, so the name and the count
    /// of runs find the part again.
    /// Filled as each file is read, so it takes a shared borrow.
    /// By the solid's hash, or its clipped name's for a solid read alone.
    run_flags: std::cell::RefCell<std::collections::HashMap<(u32, usize), Vec<u32>>>,
    /// The fitted lamps' bases and the car's name, which the lamp
    /// placeholders' textures are built from (`car_materials::LampBases`),
    /// set for each build.
    lamps: (car_materials::LampBases, String),
}

/// The windows' material, `WINDSHIELD` (`car_materials`).
pub const WINDSHIELD: u32 = 0x471A_1DCA;

impl MaterialLookup {
    /// Reads the table out of the uncompressed bundle. An empty lookup is
    /// valid and falls back to the part-group colours, so a missing bundle
    /// costs appearance and not a crash.
    pub fn new(globalb: Option<&[u8]>, car_index: u32) -> Self {
        let Some(globalb) = globalb else {
            return Self {
                by_hash: BTreeMap::new(),
                shaders: vec![car_materials::MISSING_SHADER],
                shader_slots: BTreeMap::new(),
                paint_shader: MISSING_SHADER,
                default_shader: MISSING_SHADER,
                paint: None,
                paint_name: None,
                window_shader: None,
                run_flags: Default::default(),
                lamps: Default::default(),
            };
        };
        let table = car_materials::parse_material_table(globalb);
        let by_hash: BTreeMap<u32, car_materials::CarMaterial> = table
            .into_iter()
            .map(|material| (material.hash, material))
            .collect();
        let stock = car_materials::stock_paint_for_car(globalb, car_index);
        let material = stock
            .as_ref()
            .and_then(|paint| by_hash.get(&paint.material));
        let paint = material.and_then(|material| car_materials::paint_colour(&material.name));
        let paint_name = material.map(|material| material.name.clone());
        let mut shaders = vec![car_materials::MISSING_SHADER];
        let mut shader_slots = BTreeMap::new();
        for (hash, material) in &by_hash {
            shader_slots.insert(*hash, shaders.len() as u16);
            shaders.push(material.shader());
        }
        let default_shader = shader_slots
            .get(&car_materials::DEFAULT_MATERIAL)
            .copied()
            .unwrap_or(MISSING_SHADER);
        let paint_shader = material
            .and_then(|material| shader_slots.get(&material.hash).copied())
            .unwrap_or(default_shader);
        Self {
            by_hash,
            shaders,
            shader_slots,
            paint_shader,
            default_shader,
            paint,
            paint_name,
            window_shader: None,
            run_flags: Default::default(),
            lamps: Default::default(),
        }
    }

    /// The fitted lamps' bases for the next build, and the car's name.
    pub fn set_lamps(&mut self, bases: car_materials::LampBases, car: &str) {
        self.lamps = (bases, car.to_string());
    }

    /// What a run on a lamp placeholder binds (`car_materials::
    /// lamp_placeholder_hash`).
    pub fn lamp_texture(&self, slot_hash: u32) -> Option<car_materials::LampTexture> {
        car_materials::lamp_placeholder_hash(slot_hash, &self.lamps.0, &self.lamps.1)
    }

    /// The run flags of every solid in `geometry` (item 14).
    pub fn add_run_flags(&self, geometry: &[u8]) {
        let mut known = self.run_flags.borrow_mut();
        for (header, flags) in crate::car_markers::run_flags(geometry) {
            let clipped = crate::car_parts_db::bstring_hash(&header.name);
            if clipped != header.hash {
                known.insert((clipped, flags.len()), flags.clone());
            }
            known.insert((header.hash, flags.len()), flags);
        }
    }

    /// Whether run `run` of `part` binds the environment map; not when its
    /// flags were not read.
    pub fn envmap(&self, part: &NfsMeshPart, run: usize) -> bool {
        let hash = match part.hash.0 {
            0 => crate::car_parts_db::bstring_hash(&part.name),
            hash => hash,
        };
        self.run_flags
            .borrow()
            .get(&(hash, part.materials.len()))
            .and_then(|flags| flags.get(run))
            .is_some_and(|flags| flags & crate::car_markers::RUN_ENVMAP != 0)
    }

    /// The shader a run with this material hash is drawn with, as an index
    /// into [`Self::shaders`]. The car renderer `0x6162E0` points `CARSKIN`
    /// and `A7366AE6` at the car's paint material (`0x48D860`); a hash the
    /// table does not hold draws as `DEFAULT` (`0x48E070`, `0x493BB0`).
    pub fn shader_index(&self, hash: u32) -> u16 {
        match hash {
            car_materials::CARSKIN
            | car_materials::CARSKIN_ALSO
            | car_materials::AUDIO_PAINT_KEY => self.paint_shader,
            WINDSHIELD if self.window_shader.is_some() => {
                self.window_shader.unwrap_or(MISSING_SHADER)
            }
            _ => self
                .shader_slots
                .get(&hash)
                .copied()
                .unwrap_or(self.default_shader),
        }
    }

    pub fn shaders(&self) -> &[car_materials::CarShader] {
        &self.shaders
    }

    /// What the car is painted, and what the game calls it.
    pub fn stock_paint(&self) -> (Option<[u8; 3]>, Option<&str>) {
        (self.paint, self.paint_name.as_deref())
    }

    /// Tints the windows with a tint part's material (`car_specialties`),
    /// or with `None` their own `WINDSHIELD`.
    pub fn set_window_tint(&mut self, material: Option<u32>) {
        self.window_shader = material
            .filter(|&material| material != WINDSHIELD)
            .and_then(|material| self.shader_slots.get(&material).copied());
    }

    /// Paints the car with a paint part (`car_paint`): its colour on the
    /// body's faces and its material's lanes on `CARSKIN`, as `0x6162E0`
    /// points `CARSKIN` at the fitted paint's material.
    pub fn set_paint(&mut self, paint: &crate::car_paint::Paint) {
        self.paint = Some(paint.rgb);
        self.paint_name = Some(paint.name.clone());
        if let Some(&slot) = self.shader_slots.get(&paint.material) {
            self.paint_shader = slot;
        }
    }

    /// How many materials resolved, for the probe and the log.
    pub fn len(&self) -> usize {
        self.by_hash.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_hash.is_empty()
    }

    /// The surface class and colour for a material hash.
    ///
    /// `group` is the part the run sits in, and is consulted only to pick a
    /// fallback for a class that does not carry enough on its own; see
    /// [`fallback_color`].
    pub fn describe(&self, hash: u32, group: Grp) -> (SurfaceClass, [u8; 3]) {
        let Some(material) = self.by_hash.get(&hash) else {
            // Seven of the materials a stock car binds are not in the table,
            // including the body paint, which lives in the executable. The
            // census names what they are; see `car_materials::untabled_class`.
            let class = car_materials::untabled_class(hash).unwrap_or(SurfaceClass::Plain);
            let colour = match class {
                SurfaceClass::Paint => self.paint.unwrap_or(UNNAMED_PAINT),
                _ => fallback_color(class, group),
            };
            return (class, colour);
        };
        let class = material.class();
        let colour = match class {
            // Body paint takes the car's own colour. Its own lanes sit near
            // 1.0 because they modulate a base this table does not carry.
            SurfaceClass::Paint => self
                .paint
                .or_else(|| car_materials::paint_colour(&material.name))
                .unwrap_or(UNNAMED_PAINT),
            // Everything else really does carry a diffuse multiplier, but a
            // black one means "take the environment", not "draw black", and
            // there is no environment map bound yet.
            _ => {
                let diffuse = material.diffuse();
                if diffuse == [0, 0, 0] {
                    fallback_color(class, group)
                } else {
                    diffuse
                }
            }
        };
        (class, colour)
    }
}

pub fn place_in_world(point: [f32; 3], position: [f32; 3], heading: f32) -> [f32; 3] {
    let forward_x = heading.cos();
    let forward_y = heading.sin();
    let left_x = -forward_y;
    let left_y = forward_x;

    [
        position[0] + point[0] * forward_x + point[1] * left_x,
        position[1] + point[0] * forward_y + point[1] * left_y,
        position[2] + point[2] + 0.04,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Item 165, N17 (`n17_draw_spec.json`, `n17_arch_spec.json`): the
    /// straight dark edges behind and before the front wheels are the
    /// original's own closing faces, `MIATA_SKIN1` runs on `PLAINNOTHING`
    /// in the stock body, STINGRAY's bumper and BLAST's skirt. The skin
    /// stands in for their texture, drawn opaque (`DUMMY_SKIN` 0x55/0x56 =
    /// 2/0: no alpha test, no blend), and `PLAINNOTHING`'s lanes are all
    /// zero, so `IDI_CAR_FX` draws them black under any light, paint or eye.
    /// A material the table lacks draws as `DEFAULT` (`0x48E070`,
    /// `0x493BB0`): the styled lamps' housings (`HEADLIGHT`, `F7FC7674`) and
    /// `CARBONFIBRE`, which the zeroed record drew black (run 0290's Body
    /// Shop screenshots; `tools/research-lamps`). LUNAR's housing faces all
    /// take it, and its glass keeps its added `_GLASS_OFF`.
    #[test]
    fn a_material_the_table_lacks_draws_as_default() {
        use crate::car_body::{BodySlot, Fitted};
        let Ok(raw) = fs::read("../nfsu2/GLOBAL/GlobalB.lzc") else {
            return;
        };
        let Ok(globalb) = gizmo_nfs::compression::decompress(&raw) else {
            return;
        };
        let geometry = "../nfsu2/CARS/MIATA/GEOMETRY.BIN";
        let textures = "../nfsu2/CARS/MIATA/TEXTURES.BIN";
        if !std::path::Path::new(geometry).exists() {
            return;
        }
        let index = crate::car_suspension::car_index(&globalb, "MIATA").unwrap_or_default();
        let lookup = MaterialLookup::new(Some(&globalb), index);
        let default = lookup.shader_index(car_materials::DEFAULT_MATERIAL);
        assert_ne!(default, MISSING_SHADER, "DEFAULT is in the table");
        for hash in [0x9C64_5529, 0xF7FC_7674, 0x721A_FF7C] {
            assert_eq!(lookup.shader_index(hash), default, "{hash:08X}");
        }
        let shader = lookup.shaders()[usize::from(default)];
        assert_eq!(shader.diffuse_min, [1.0; 4]);
        assert_eq!(shader.specular_min, [1.0; 3]);
        let choose = |catalogue: &crate::car_body::Catalogue| {
            let mut fitted = Fitted::default();
            fitted.choice[BodySlot::Headlights.index()] = catalogue
                .options(BodySlot::Headlights)
                .iter()
                .position(|option| option.label == "LUNAR")
                .expect("LUNAR is offered");
            fitted
        };
        let car = PlayerCarAsset::load_choosing(geometry, textures, &globalb, "MIATA", &choose)
            .expect("the Miata builds");
        let housing: Vec<&CarTriangle> = car
            .body_model
            .iter()
            .chain(&car.triangles)
            .filter(|t| matches!(t.texture_hash, 0xA7E6_EA53 | 0xA532_FC46 | 0x721A_FF7C))
            .collect();
        assert!(!housing.is_empty(), "LUNAR's housing faces");
        assert!(
            housing.iter().all(|t| t.shader != MISSING_SHADER),
            "no housing face on the zeroed record"
        );
    }

    #[test]
    fn the_arches_closing_faces_are_black_and_opaque_as_the_original() {
        use crate::car_body::{BodySlot, Fitted};
        let Ok(raw) = fs::read("../nfsu2/GLOBAL/GlobalB.lzc") else {
            return;
        };
        let Ok(globalb) = gizmo_nfs::compression::decompress(&raw) else {
            return;
        };
        let geometry = "../nfsu2/CARS/MIATA/GEOMETRY.BIN";
        let textures = "../nfsu2/CARS/MIATA/TEXTURES.BIN";
        if !std::path::Path::new(geometry).exists() {
            return;
        }
        let skin = car_materials::skin_texture_hash("MIATA");
        assert_eq!(skin, 0x9B50_E870, "MIATA_SKIN1");
        assert!(car_materials::skin_hashes("MIATA").contains(&skin));
        // `PLAINNOTHING`'s slot; the skin also stands in on painted runs.
        let index = crate::car_suspension::car_index(&globalb, "MIATA").unwrap_or_default();
        let plain = MaterialLookup::new(Some(&globalb), index).shader_index(0x010C_B64A);
        assert_ne!(plain, MISSING_SHADER, "PLAINNOTHING is in the table");
        let mut light = crate::car_light::Harmonic::default();
        light.add_light([0.3, 0.4, 0.866], [1.0, 1.0, 1.0, 1.0]);
        let mut counts = Vec::new();
        for kit in [None, Some(("STINGRAY", "BLAST"))] {
            let choose = |catalogue: &crate::car_body::Catalogue| {
                let mut fitted = Fitted::default();
                if let Some((front, skirt)) = kit {
                    for (slot, label) in [(BodySlot::FrontBumper, front), (BodySlot::Skirt, skirt)]
                    {
                        fitted.choice[slot.index()] = catalogue
                            .options(slot)
                            .iter()
                            .position(|option| option.label == label)
                            .unwrap_or_else(|| panic!("{label} is offered"));
                    }
                }
                fitted
            };
            let car = PlayerCarAsset::load_choosing(geometry, textures, &globalb, "MIATA", &choose)
                .expect("the Miata builds");
            let caps: Vec<&CarTriangle> = car
                .triangles
                .iter()
                .filter(|t| t.texture_hash == skin && t.shader == plain)
                .collect();
            assert!(
                !caps.is_empty(),
                "{kit:?}: no MIATA_SKIN1 PLAINNOTHING faces"
            );
            for t in &caps {
                let shader = car.shaders[usize::from(t.shader)];
                assert_eq!(shader.diffuse_min[..3], [0.0; 3], "{kit:?}");
                assert_eq!(shader.diffuse_range[..3], [0.0; 3], "{kit:?}");
                assert_eq!(shader.specular_min, [0.0; 3], "{kit:?}");
                assert_eq!(shader.specular_range, [0.0; 3], "{kit:?}");
                let surface = crate::car_light::Surface {
                    shader,
                    base: [1.0; 3],
                    texture_alpha: car_materials::PAINT_GLOSS,
                    translucent: false,
                    alpha_per_texel: true,
                    envmap: t.envmap,
                };
                for eye in [[0.0, 0.0, 1.0], [0.7, 0.0, 0.714], [-0.6, 0.8, 0.0]] {
                    let (rgb, alpha) = crate::car_light::shade(
                        &light,
                        &surface,
                        t.n[0],
                        eye,
                        crate::car_light::LightMode::Full,
                    );
                    assert_eq!(rgb, [0.0; 3], "{kit:?}");
                    assert_eq!(alpha, 1.0, "{kit:?}: opaque");
                }
            }
            counts.push(caps.len());
        }
        // The kit's bumper and skirt bring caps of their own.
        assert_ne!(counts[0], counts[1], "{counts:?}");
    }

    /// Item 14's question: does a run's `0x100` say more than its material's
    /// environment lanes? Every player car's runs, counted by the two.
    #[test]
    #[ignore]
    fn envmap_flag_census() {
        let Ok(globalb) = fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let mut tally = std::collections::BTreeMap::<(bool, bool), usize>::new();
        let mut odd = std::collections::BTreeMap::<(bool, String), usize>::new();
        for entry in fs::read_dir("../nfsu2/CARS").unwrap().flatten() {
            let path = entry.path().join("GEOMETRY.BIN");
            let Ok(bytes) = fs::read(&path) else { continue };
            let car = entry.file_name().to_string_lossy().into_owned();
            let index = crate::car_suspension::car_index(&globalb, &car).unwrap_or_default();
            let lookup = MaterialLookup::new(Some(&globalb), index);
            let Ok(parts) = gizmo_nfs::parse_geometry(&bytes) else {
                continue;
            };
            let listed = crate::car_markers::run_flags(&bytes);
            if listed.len() != parts.len() {
                println!(
                    "{car}: {} flag lists for {} parts",
                    listed.len(),
                    parts.len()
                );
                continue;
            }
            for (part, (_, runs)) in parts.iter().zip(&listed) {
                let _ = &part.name;
                for (run, material) in part.materials.iter().enumerate() {
                    let Some(&flag) = runs.get(run) else { continue };
                    let shader =
                        lookup.shaders[usize::from(lookup.shader_index(material.shader.0))];
                    let lanes = shader
                        .envmap_min
                        .iter()
                        .chain(shader.envmap_range.iter())
                        .any(|v| *v != 0.0);
                    let bound = flag & crate::car_markers::RUN_ENVMAP != 0;
                    *tally.entry((bound, lanes)).or_default() += 1;
                    if bound != lanes {
                        *odd.entry((bound, format!("{:08X}", material.shader.0)))
                            .or_default() += 1;
                    }
                }
            }
        }
        println!("(flag 0x100, lanes non-zero) -> runs: {tally:?}");
        let mut odd: Vec<_> = odd.into_iter().collect();
        odd.sort_by(|a, b| b.1.cmp(&a.1));
        println!("disagreeing, by shader: {:?}", &odd[..odd.len().min(30)]);
    }

    /// Two cars' geometry read through the one block: the second read asks
    /// the heap for nothing, which is the request run 0058's car switches
    /// failed on, and the block is a piece's, not a file's.
    #[test]
    fn one_block_reads_every_car() {
        const FIRST: &str = "../nfsu2/CARS/CIVIC/GEOMETRY.BIN";
        const SECOND: &str = "../nfsu2/CARS/240SX/GEOMETRY.BIN";
        if !std::path::Path::new(FIRST).exists() || !std::path::Path::new(SECOND).exists() {
            return;
        }
        let block = |path: &str| {
            let mut blocks = BTreeSet::new();
            read_geometry(std::path::Path::new(path), |piece| {
                blocks.insert(piece.as_ptr() as usize);
                Ok(())
            })
            .expect("the car reads");
            assert_eq!(blocks.len(), 1, "one block, every piece of it");
            blocks
        };
        assert_eq!(block(FIRST), block(SECOND));
        let held = GEOMETRY_BLOCK.lock().unwrap().capacity();
        assert!(held < 2 * crate::geometry_pieces::PIECE, "{held}");
    }

    /// The runtime's build, without the whole car in one model: its counts
    /// are the faces that model has, and once on the GPU it lets go of all
    /// but the lamps' lenses, its textures' names and the global textures it
    /// asked for.
    #[test]
    fn a_lean_build_counts_the_whole_cars_faces() {
        let (Ok(globalb), true) = (
            fs::read("../nfsu2/GLOBAL/GLOBALB.BUN"),
            std::path::Path::new("../nfsu2/CARS/240SX/GEOMETRY.BIN").exists(),
        ) else {
            return;
        };
        let mut source = CarSource::read(
            "../nfsu2/CARS/240SX/GEOMETRY.BIN",
            "../nfsu2/CARS/240SX/TEXTURES.BIN",
            &globalb,
            "240SX",
        )
        .expect("the source");
        source.set_openings(&globalb);
        let body = crate::car_body::Fitted::default();
        let mut lean = source.build(&body).expect("the runtime's");
        source.set_whole();
        let whole = source.build(&body).expect("the viewer's");
        assert!(lean.triangles.is_empty());
        assert_eq!(
            whole.triangles.len(),
            lean.body_triangles + lean.wheel_triangles
        );
        assert_eq!(textured(&whole.triangles), lean.textured_triangles);
        assert_eq!(lean.body_model.len(), whole.body_model.len());
        assert!(lean
            .textures
            .iter()
            .zip(&whole.textures)
            .all(|(lean, whole)| Arc::ptr_eq(lean, whole)));

        lean.bind_global_textures(&BTreeMap::new());
        assert_eq!(lean.global_textures, whole.wanted_global_textures());
        let lamps = (lean.headlight_model.len(), lean.brakelight_model.len());
        assert!(lamps.0 > 0 && lamps.1 > 0);
        lean.let_go_uploaded();
        assert_eq!(
            (lean.headlight_model.len(), lean.brakelight_model.len()),
            lamps
        );
        assert!(lean.body_model.is_empty() && lean.wheel_model.is_empty());
        assert_eq!(lean.textures.len(), whole.textures.len());
        for (bare, texture) in lean.textures.iter().zip(&whole.textures) {
            assert_eq!((bare.hash, &bare.name), (texture.hash, &texture.name));
            assert!(bare.rgba.is_empty() && !texture.rgba.is_empty());
        }
    }

    /// The colour of a surface follows the material, not the part it is in.
    ///
    /// A `CHROME` run inside `240SX_BASE_A` used to come back painted body
    /// colour, because the fallback was picked from the part's group and the
    /// part is `Grp::Paint`.
    #[test]
    fn a_chrome_run_inside_a_body_part_is_chrome() {
        assert_eq!(
            fallback_color(SurfaceClass::Chrome, Grp::Paint),
            fallback_color(SurfaceClass::Chrome, Grp::Chrome),
        );
        assert_eq!(
            fallback_color(SurfaceClass::Plain, Grp::Paint),
            fallback_color(SurfaceClass::Plain, Grp::Trim),
        );
    }

    /// The part group still answers the two questions a material cannot: which
    /// end of the car a lamp is at, and whether a shaderless surface is a
    /// tailpipe, a wheel or an interior panel.
    #[test]
    fn the_part_group_still_separates_the_lamps_and_the_plain_surfaces() {
        assert_ne!(
            fallback_color(SurfaceClass::Lamp, Grp::Brakelight),
            fallback_color(SurfaceClass::Lamp, Grp::Headlight),
        );
        assert_ne!(
            fallback_color(SurfaceClass::Plain, Grp::Exhaust),
            fallback_color(SurfaceClass::Plain, Grp::Paint),
        );
    }

    /// Nothing on a silver car is blue.
    ///
    /// Every material run a stock 240SX binds, resolved the way the runtime
    /// resolves it. `PLAINNOTHING` is the game's own name for a surface with
    /// no shader and it is most of `240SX_BASE_A` - the interior and the
    /// wheel arches - so when `Grp::Paint`'s fallback was an invented
    /// `[46, 104, 190]`, 376 triangles of a silver car came out blue.
    #[test]
    fn the_stock_car_carries_no_invented_blue() {
        const OLD_BLUE: [u8; 3] = [46, 104, 190];

        let Ok(raw) = fs::read("../nfsu2/GLOBAL/GlobalB.lzc") else {
            return;
        };
        let Ok(bundle) = gizmo_nfs::compression::decompress(&raw) else {
            return;
        };
        let Ok(geometry) = fs::read("../nfsu2/CARS/240SX/GEOMETRY.BIN") else {
            return;
        };
        let Ok(parts) = gizmo_nfs::parse_geometry(&geometry) else {
            return;
        };

        let index = crate::car_suspension::car_index(&bundle, "240SX").unwrap_or_default();
        let lookup = MaterialLookup::new(Some(&bundle), index);
        let (paint, name) = lookup.stock_paint();
        assert_eq!(name, Some("METPAINTSILVER"), "the 240SX leaves silver");
        let paint = paint.expect("a named swatch");

        let mut runs = 0;
        for part in gizmo_nfs::select_stock_car(&parts) {
            let group = gizmo_nfs::group_of(&part.name);
            for material in &part.materials {
                let (class, colour) = lookup.describe(material.shader.0, group);
                runs += 1;
                assert_ne!(colour, OLD_BLUE, "{} {class:?}", part.name);
                // Only body paint may be the body's colour.
                if colour == paint {
                    assert_eq!(class, SurfaceClass::Paint, "{}", part.name);
                }
            }
        }
        assert!(runs > 50, "only {runs} material runs walked");

        // The two runs inside the body shell that used to come out blue.
        let shell = gizmo_nfs::group_of("240SX_BASE_A");
        assert_eq!(shell, Grp::Paint);
        let (chrome, chrome_rgb) = lookup.describe(0x5494_9AFD, shell);
        assert_eq!(chrome, SurfaceClass::Chrome);
        assert_eq!(chrome_rgb, fallback_color(SurfaceClass::Chrome, shell));
        let (plain, plain_rgb) = lookup.describe(0x010C_B64A, shell);
        assert_eq!(plain, SurfaceClass::Plain, "PLAINNOTHING");
        assert_eq!(plain_rgb, fallback_color(SurfaceClass::Plain, shell));
    }

    /// Every car finds its front brake's top LOD however much of the name
    /// the file kept, and nothing of it is left in the body.
    #[test]
    fn long_named_cars_find_their_brakes() {
        for car in [
            "IMPREZAWRX",
            "MUSTANGGT",
            "ESCALADE",
            "NAVIGATOR",
            "LANCEREVO8",
            "240SX",
        ] {
            let Ok(bytes) = fs::read(format!("../nfsu2/CARS/{car}/GEOMETRY.BIN")) else {
                return;
            };
            let all = gizmo_nfs::parse_geometry(&bytes).expect("geometry parses");
            let selected = gizmo_nfs::select_stock_car(&all);
            let brake =
                front_brake(&selected).unwrap_or_else(|| panic!("{car} has no front brake"));
            let rear = rear_brake(&selected).unwrap_or_else(|| panic!("{car} has no rear brake"));
            assert!(is_wheel_attachment(&rear.name), "{car}: {}", rear.name);
            // The top LOD: no front brake part in the file has more.
            let most = all
                .iter()
                .filter(|part| part.name.contains("FRONT_BRAK"))
                .map(|part| part.triangle_count())
                .max();
            assert_eq!(Some(brake.triangle_count()), most, "{car}");
            assert!(is_wheel_attachment(&brake.name), "{car}: {}", brake.name);
        }
    }

    /// The shadow the original draws under the car is the car's own
    /// `<CAR>_SHADOWIG`, which no part names, so the load has to ask for it.
    #[test]
    fn the_stock_car_finds_its_shadow() {
        let Ok(car) = PlayerCarAsset::load(
            "../nfsu2/CARS/240SX/GEOMETRY.BIN",
            "../nfsu2/CARS/240SX/TEXTURES.BIN",
            "../nfsu2/GLOBAL/GlobalB.lzc",
            "240SX",
        ) else {
            return;
        };
        let slot = car
            .shadow_slot
            .expect("240SX_SHADOWIG is in the car's pack");
        let texture = &car.textures[slot];
        assert_eq!(texture.name, "240SX_SHADOWIG");
        assert_eq!((texture.width, texture.height), (128, 64));
        // Every player car ships its neon's light beside it (item 136).
        let neon = &car.textures[car.neon_slot.expect("240SX_NEON is in the car's pack")];
        assert_eq!(neon.name, "240SX_NEON");
        assert_eq!((neon.width, neon.height), (128, 64));
    }

    /// The damage's parts (item 192, N74): the stock 240SX carries a marker
    /// for each of the six windows and the lamps, each inside the body's
    /// box, and its glass faces name the windows the renderer maps to
    /// `WINDOW` and its damage ladder (`0x638190`'s slots).
    #[test]
    fn the_stock_car_marks_its_damage() {
        let Ok(car) = PlayerCarAsset::load(
            "../nfsu2/CARS/240SX/GEOMETRY.BIN",
            "../nfsu2/CARS/240SX/TEXTURES.BIN",
            "../nfsu2/GLOBAL/GlobalB.lzc",
            "240SX",
        ) else {
            return;
        };
        let parts = car
            .effect_seats
            .damage
            .iter()
            .map(|&(part, _)| part)
            .collect::<BTreeSet<_>>();
        for part in 4..14 {
            assert!(
                parts.contains(&part),
                "{} {parts:?}",
                crate::car_damage::PARTS[part].marker
            );
        }
        for &(_, frame) in &car.effect_seats.damage {
            for axis in 0..2 {
                assert!(
                    frame[3][axis] > car.body_bounds_min[axis] - 0.2
                        && frame[3][axis] < car.body_bounds_max[axis] + 0.2,
                    "{frame:?}"
                );
            }
        }
        let windows = car
            .body_model
            .iter()
            .filter(|triangle| triangle.surface == SurfaceClass::Glass)
            .filter_map(|triangle| crate::car_damage::window_of_face(triangle.texture_hash))
            .collect::<BTreeSet<_>>();
        // Its rear glass draws `REAR_DEFROSTER` (the renderer's slot
        // `+0x768`, which `0x615280` leaves alone): no `WINDOW_REAR` face.
        assert_eq!(
            windows,
            [0, 2, 3, 4, 5].into_iter().collect::<BTreeSet<_>>(),
            "{windows:?}"
        );
        // The front window's marker takes the cells round the windscreen.
        let damage = crate::car_damage::Damage::new(
            [car.body_bounds_min[0], car.body_bounds_min[1]],
            [car.body_bounds_max[0], car.body_bounds_max[1]],
            car.effect_seats.damage.iter().map(|&(part, frame)| {
                (
                    crate::car_damage::PARTS[part].hash,
                    [frame[3][0], frame[3][1]],
                )
            }),
        );
        let front = damage.part_cell(8).expect("FRONT_WINDOW");
        let rear = damage.part_cell(9).expect("REAR_WINDOW");
        assert_ne!(front, rear);
    }

    /// The hood stands apart from the body to open (`car_hood`): its faces
    /// and its underside's, where the hinge is, and none left in the body.
    #[test]
    fn the_hood_stands_apart_to_open() {
        let Ok(car) = PlayerCarAsset::load(
            "../nfsu2/CARS/240SX/GEOMETRY.BIN",
            "../nfsu2/CARS/240SX/TEXTURES.BIN",
            "../nfsu2/GLOBAL/GlobalB.lzc",
            "240SX",
        ) else {
            return;
        };
        let open = car.hood_open.as_ref().expect("the 240SX's hood opens");
        assert!(
            car.hood_model.len() > 50,
            "{} hood faces",
            car.hood_model.len()
        );
        let (low, high) = triangle_bounds(&car.hood_model).expect("a hood");
        assert!(
            (low[0] - open.pivot[0]).abs() < 0.05,
            "{low:?} against {:?}",
            open.pivot
        );
        assert!(high[0] > 2.0 && high[2] < 0.75, "{high:?}");
        // The body keeps its bounds, the hood among them.
        assert!(car.body_bounds_max[0] >= high[0] - 1e-4);
    }

    /// The player's car's openings (`car_openings`): the 240SX's trunk and
    /// both doors come out of the body by the openings' table, each with
    /// its REG animation, the trunk's underside added, and nothing else
    /// lost; a racer's build keeps them in its body.
    #[test]
    fn the_trunk_and_doors_come_out_of_the_body() {
        let Ok(globalb_raw) = fs::read("../nfsu2/GLOBAL/GlobalB.lzc") else {
            return;
        };
        let globalb = gizmo_nfs::compression::decompress(&globalb_raw).unwrap();
        let read = || {
            CarSource::read(
                "../nfsu2/CARS/240SX/GEOMETRY.BIN",
                "../nfsu2/CARS/240SX/TEXTURES.BIN",
                &globalb,
                "240SX",
            )
            .unwrap()
        };
        let whole = read().build(&crate::car_body::Fitted::default()).unwrap();
        assert!(whole.opening_models.iter().all(Vec::is_empty));
        let mut source = read();
        assert!(source.set_openings(&globalb));
        let split = source.build(&crate::car_body::Fitted::default()).unwrap();
        // Every door style the 240SX's file holds: REG, SCISSOR, SUICIDE and
        // WIDE1 to WIDE4, each side.
        for door in &split.door_styles {
            assert_eq!(door.len(), 7);
            assert!(door.iter().all(Option::is_some));
        }
        for k in 0..3 {
            assert!(
                split.opening_models[k].len() > 20,
                "{k}: {}",
                split.opening_models[k].len()
            );
            assert!(split.opening_opens[k].is_some());
        }
        let moved: usize = split.opening_models.iter().map(Vec::len).sum();
        assert!(split.body_model.len() + moved >= whole.body_model.len());
        assert!(split.body_model.len() < whole.body_model.len());
        // The left door on +y, the right on -y, the trunk at the rear.
        let mean = |model: &[CarTriangle], axis: usize| {
            model.iter().flat_map(|t| t.p).map(|p| p[axis]).sum::<f32>() / (3 * model.len()) as f32
        };
        assert!(mean(&split.opening_models[1], 1) > 0.5);
        assert!(mean(&split.opening_models[2], 1) < -0.5);
        assert!(mean(&split.opening_models[0], 0) < -1.0);
    }

    /// TRUNK_AUDIO.md B, C: the 240SX's CUSTOM layout with a sub at
    /// position 0 and a large amp at 4: both models carry the layout; the
    /// fitted one the components, at their markers in the trunk; the empty
    /// meshes on the road's.
    #[test]
    fn the_trunk_audio_builds_at_its_markers() {
        let Ok(globalb_raw) = fs::read("../nfsu2/GLOBAL/GlobalB.lzc") else {
            return;
        };
        let globalb = gizmo_nfs::compression::decompress(&globalb_raw).unwrap();
        let db = crate::car_parts_db::PartsDatabase::parse(&globalb).unwrap();
        let mut source = CarSource::read(
            "../nfsu2/CARS/240SX/GEOMETRY.BIN",
            "../nfsu2/CARS/240SX/TEXTURES.BIN",
            &globalb,
            "240SX",
        )
        .unwrap();
        assert!(source.set_openings(&globalb));
        let car = crate::car_parts_db::bstring_hash("240SX");
        let custom = db
            .in_slot(60)
            .find(|part| db.owner_hash(part) == Some(car) && part.level() == 3)
            .expect("CUSTOM LAYOUT");
        let named = |slot: u8, name: &str| {
            db.in_slot(slot)
                .find(|part| db.name(part) == name)
                .unwrap_or_else(|| panic!("{name}"))
                .hash
        };
        let mut components = [None; 12];
        components[0] = Some(named(61, "KICKER SUB - 8 INCH"));
        components[4] = Some(named(63, "JL AUDIO AMP - 1000 WATTS"));
        let stock = source.build(&crate::car_body::Fitted::default()).unwrap();
        assert!(stock.audio_models.iter().all(Vec::is_empty));
        assert!(source.set_trunk_audio(Some(TrunkAudioFit {
            layout: custom.hash,
            components,
        })));
        let car_build = source.build(&crate::car_body::Fitted::default()).unwrap();
        let [empty, fitted] = &car_build.audio_models;
        // The CUSTOM layout's three trunk neon tubes (INNER_NEON.md B.7).
        let tubes = &car_build.effect_seats.trunk_neon;
        assert_eq!(tubes.len(), 3);
        assert!((0..3).all(|k| (tubes[0][0][k] - [-1.120, 0.462, 0.736][k]).abs() < 0.01));
        assert!(!empty.is_empty() && !fitted.is_empty());
        assert_ne!(
            empty.len(),
            fitted.len(),
            "the fitted parts are not the empty meshes"
        );
        // Everything sits in the trunk, behind the rear axle.
        for triangle in fitted {
            for point in triangle.p {
                assert!(point[0] < -0.5 && point[0] > -2.4, "{point:?}");
            }
        }
        let untextured = fitted
            .iter()
            .filter(|triangle| triangle.texture.is_none() && triangle.texture_hash != 0)
            .count();
        assert_eq!(untextured, 0, "AUDIO_SKIN from CARS/TEXTURES.BIN");
        // A bottle's gauge glass takes the car's window texture. (The
        // STANDARD layout's: the others take a component's painted row.)
        let standard = db
            .in_slot(60)
            .find(|part| db.owner_hash(part) == Some(car) && part.level() == 1)
            .expect("STANDARD LAYOUT");
        components[0] = Some(named(61, "NOS - 5 LB BOTTLE"));
        assert!(source.set_trunk_audio(Some(TrunkAudioFit {
            layout: standard.hash,
            components,
        })));
        let bottle = source.build(&crate::car_body::Fitted::default()).unwrap();
        let bound = |hash: u32| {
            bottle.audio_models[1]
                .iter()
                .filter(|triangle| triangle.texture_hash == hash)
                .count()
        };
        assert_eq!(
            bound(car_materials::bstring_hash(car_materials::WINDOW_TEXTURE)),
            2
        );
        assert_eq!(bound(crate::car_damage::WINDOW_FACE_HASHES[0]), 0);
    }

    /// Item 212 (`tools/research-carbon/REPORT.md` 4): the Miata's stock
    /// kit converted binds 843 more triangles to `CARBONFIBRE` (the bumpers
    /// 342 and 435, the skirt's sill 66), the trunk 74, the BEAST carbon
    /// hood 248, all with the `CARBONFIBER` material; `MIATA_SKIN1` stays.
    #[test]
    fn the_carbon_tables_bind_the_miatas_runs() {
        let Ok(globalb_raw) = fs::read("../nfsu2/GLOBAL/GlobalB.lzc") else {
            return;
        };
        let globalb = gizmo_nfs::compression::decompress(&globalb_raw).unwrap();
        let mut source = CarSource::read(
            "../nfsu2/CARS/MIATA/GEOMETRY.BIN",
            "../nfsu2/CARS/MIATA/TEXTURES.BIN",
            &globalb,
            "MIATA",
        )
        .unwrap();
        source.set_whole();
        assert!(source.set_openings(&globalb));
        let skin = car_materials::skin_texture_hash("MIATA");
        let census = |car: &PlayerCarAsset| {
            let carbon: Vec<&CarTriangle> = car
                .triangles
                .iter()
                .filter(|t| t.texture_hash == crate::car_carbon::CARBONFIBRE)
                .collect();
            let skinned = car
                .triangles
                .iter()
                .filter(|t| t.texture_hash == skin)
                .count();
            (
                carbon.len(),
                skinned,
                carbon.iter().map(|t| t.shader).collect::<Vec<_>>(),
            )
        };
        let stock = crate::car_body::Fitted::default();
        let (base, skinned, _) = census(&source.build(&stock).unwrap());
        assert!(source.set_carbon(true, false));
        let (kit, kit_skinned, shaders) = census(&source.build(&stock).unwrap());
        assert_eq!(kit - base, 843);
        assert_eq!(kit_skinned, skinned);
        let carbonfiber = source
            .build(&stock)
            .unwrap()
            .shaders
            .iter()
            .position(|shader| (shader.diffuse_min[0] - 0.58).abs() < 0.005)
            .expect("CARBONFIBER");
        assert!(
            shaders
                .iter()
                .filter(|&&s| usize::from(s) == carbonfiber)
                .count()
                >= 843
        );
        assert!(source.set_carbon(false, true));
        let (trunk, _, _) = census(&source.build(&stock).unwrap());
        assert_eq!(trunk - base, 74);
        source.set_carbon(false, false);
        let hood = source
            .catalogue
            .options(crate::car_body::BodySlot::Hood)
            .iter()
            .position(|option| option.carbon && option.label.starts_with("BEAST"))
            .expect("BEAST carbon");
        let mut fitted = crate::car_body::Fitted::default();
        fitted.choice[crate::car_body::BodySlot::Hood.index()] = hood;
        let (carbon_hood, _, _) = census(&source.build(&fitted).unwrap());
        assert_eq!(carbon_hood - base, 248);
    }

    /// DOORS_HOODS.md A and B: the 240SX's split hoods are COPPERHEAD,
    /// COBRA, VELOCITY, GATO and TRAP, VELOCITY front and back, COPPERHEAD
    /// at its own rates, each with its own underside; one fitted builds as
    /// two halves, each shut at frame 0.
    #[test]
    fn a_split_hood_builds_as_two_halves() {
        let Ok(globalb_raw) = fs::read("../nfsu2/GLOBAL/GlobalB.lzc") else {
            return;
        };
        let globalb = gizmo_nfs::compression::decompress(&globalb_raw).unwrap();
        let mut source = CarSource::read(
            "../nfsu2/CARS/240SX/GEOMETRY.BIN",
            "../nfsu2/CARS/240SX/TEXTURES.BIN",
            &globalb,
            "240SX",
        )
        .unwrap();
        let hoods = source
            .catalogue
            .options(crate::car_body::BodySlot::Hood)
            .to_vec();
        let split: Vec<&str> = hoods
            .iter()
            .filter(|option| option.split.is_some() && !option.carbon)
            .map(|option| option.label.as_str())
            .collect();
        assert_eq!(split, ["COPPERHEAD", "COBRA", "VELOCITY", "GATO", "TRAP"]);
        // Their carbon fibre twins split too (`0x539960` lists both).
        assert_eq!(
            hoods
                .iter()
                .filter(|option| option.split.is_some() && option.carbon)
                .count(),
            5
        );
        let find = |label: &str| {
            hoods
                .iter()
                .position(|option| option.label == label)
                .unwrap()
        };
        let velocity = hoods[find("VELOCITY")].split.clone().unwrap();
        assert!(velocity.vertsplit && !velocity.copperhead);
        let copperhead = hoods[find("COPPERHEAD")].split.clone().unwrap();
        assert!(copperhead.copperhead && !copperhead.vertsplit);
        assert!(
            copperhead.under_solids.iter().all(Option::is_some),
            "its own underside, a solid a half"
        );
        let stock = source.build(&crate::car_body::Fitted::default()).unwrap();
        assert!(stock.hood_split.is_none() && stock.hood_half_model.is_empty());
        let (body, _) = crate::car_body::Fitted::default().fit(
            &source.catalogue,
            crate::car_body::BodySlot::Hood,
            find("COPPERHEAD"),
        );
        let fitted = source.build(&body).unwrap();
        let halves = fitted.hood_split.as_ref().expect("two halves");
        assert!(!fitted.hood_model.is_empty() && !fitted.hood_half_model.is_empty());
        assert!(halves.copperhead);
        for open in &halves.opens {
            let p = [1.8, 0.2, 0.6];
            let shut = crate::world_anim::transform(&open.motion(0.0), p);
            assert!((0..3).all(|k| (shut[k] - p[k]).abs() < 1e-3), "{shut:?}");
        }
    }

    /// The performance parts' looks (`car_upgrades::Shop::looks`): with a
    /// brake level the front brake is the shared `BRAKE_STYLE`, whose
    /// calliper binds the skin at the brake's swatch, so its paint shows;
    /// with the engine's level 3 the body carries `STYLE02_ENGINE` in
    /// place of `KIT00_ENGINE`.
    #[test]
    fn the_performance_parts_put_on_their_looks() {
        let Ok(globalb_raw) = fs::read("../nfsu2/GLOBAL/GlobalB.lzc") else {
            return;
        };
        let globalb = gizmo_nfs::compression::decompress(&globalb_raw).unwrap();
        let mut source = CarSource::read(
            "../nfsu2/CARS/240SX/GEOMETRY.BIN",
            "../nfsu2/CARS/240SX/TEXTURES.BIN",
            &globalb,
            "240SX",
        )
        .unwrap();
        let skin = car_materials::skin_hashes("240SX");
        let stock = source.build(&crate::car_body::Fitted::default()).unwrap();
        let skinned = |model: &[CarTriangle]| {
            model
                .iter()
                .filter(|triangle| skin.contains(&triangle.texture_hash))
                .count()
        };
        assert_eq!(skinned(&stock.brake_model), 0);
        assert!(source.set_looks(3, 3));
        assert!(!source.set_looks(3, 3));
        let fitted = source.build(&crate::car_body::Fitted::default()).unwrap();
        assert!(
            skinned(&fitted.brake_model) > 0,
            "the calliper takes the skin"
        );
        // N36's brake rule: the stock rear brake at level 0, the fitted
        // brake at all four wheels at a nonzero level.
        assert_ne!(stock.rear_brake_model.len(), stock.brake_model.len());
        assert_eq!(fitted.rear_brake_model.len(), fitted.brake_model.len());
        assert!(skinned(&fitted.rear_brake_model) > 0);
        assert!(
            !stock.engine_model.is_empty(),
            "the stock engine under the hood"
        );
        assert_ne!(
            stock.engine_model.len(),
            fitted.engine_model.len(),
            "the Extreme engine's own"
        );
        assert!(stock.hood_model.len() > 60, "the hood and its underside");
        // The engine neon's tubes (INNER_NEON.md B.7): four on the level 3
        // engine, none on the stock one.
        assert!(stock.effect_seats.engine_neon.is_empty());
        let tubes = &fitted.effect_seats.engine_neon;
        assert_eq!(tubes.len(), 4);
        let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 0.01);
        assert!(near(tubes[0][0], [1.835, -0.350, 0.412]), "{:?}", tubes[0]);
        assert!(near(tubes[0][1], [1.464, -0.349, 0.427]), "{:?}", tubes[0]);
    }

    /// The body panels bind the car's own skin, `240SX_SKIN1`, which the
    /// light masks the paint's specular by (`car_materials::PAINT_GLOSS`):
    /// the hash the runtime asks for has to be the one the faces carry.
    #[test]
    fn the_stock_car_binds_its_skin() {
        let Ok(car) = PlayerCarAsset::load(
            "../nfsu2/CARS/240SX/GEOMETRY.BIN",
            "../nfsu2/CARS/240SX/TEXTURES.BIN",
            "../nfsu2/GLOBAL/GlobalB.lzc",
            "240SX",
        ) else {
            return;
        };
        let skin = car_materials::skin_texture_hash(&car.name);
        assert_eq!(skin, 0x77A2_0245);
        let skinned = car
            .body_model
            .iter()
            .filter(|triangle| triangle.texture_hash == skin)
            .count();
        assert!(skinned > 100, "{skinned} body faces bind the skin");
    }

    /// The lamp glow is driven entirely by this classification — no runtime
    /// name matching, no hand-authored list of which surfaces emit. If these
    /// part names stop landing in the lamp groups the car goes dark, so the
    /// real 240SX part names are pinned here.
    #[test]
    fn the_stock_car_lamp_parts_classify_as_lamps() {
        assert_eq!(
            gizmo_nfs::group_of("240SX_KIT00_HEADLIGHT_LEFT_"),
            Grp::Headlight
        );
        assert_eq!(
            gizmo_nfs::group_of("240SX_KIT00_HEADLIGHT_RIGHT"),
            Grp::Headlight
        );
        assert_eq!(
            gizmo_nfs::group_of("240SX_KIT00_BRAKELIGHT_A"),
            Grp::Brakelight
        );
        // And ordinary panels must not, or the whole car glows.
        assert_eq!(gizmo_nfs::group_of("240SX_KIT00_BODY_A"), Grp::Paint);
        assert_eq!(gizmo_nfs::group_of("240SX_KIT00_REAR_BUMPER_A"), Grp::Paint);
    }

    #[test]
    fn car_space_axes_follow_heading() {
        let p = place_in_world([2.0, 1.0, 0.5], [10.0, 20.0, 3.0], 0.0);

        assert_eq!(p, [12.0, 21.0, 3.54]);
    }

    #[test]
    fn globalb_wheel_planes_become_tyres_centres() {
        assert!((wheel_contact_lateral(0.82094, 0.205) - 0.71844).abs() < 0.000_01);
        assert!((wheel_contact_lateral(-0.80067, 0.205) + 0.69817).abs() < 0.000_01);
    }

    #[test]
    fn stock_wheel_hub_faces_outward_on_both_sides() {
        assert_eq!(wheel_mesh_lateral_scale(-0.7), 1.0);
        assert_eq!(wheel_mesh_lateral_scale(0.7), -1.0);
    }

    /// The stock pipe is seated by the bumper's marker, not by hand: the
    /// marker and the authored fallback agree on the side and on being
    /// behind the axle, and the marker is what ships.
    #[test]
    fn the_tailpipe_is_seated_by_the_bumper_marker() {
        let Ok(bytes) = std::fs::read("../nfsu2/CARS/240SX/GEOMETRY.BIN") else {
            return;
        };
        let markers = crate::car_markers::parse_markers(&bytes);
        let bumper = crate::car_markers::marker_hash("240SX_KIT00_REAR_BUMPER_A");
        let seats = crate::car_markers::exhaust_seats(&markers, |solid| solid == bumper);
        assert_eq!(seats.len(), 1, "{seats:?}");
        assert!(!seats[0].mirrored);
        let seat = seats[0].translation();
        let mut part = NfsMeshPart::default();
        part.bbox_min = [-0.005, -0.140, -0.040];
        part.bbox_max = [0.526, 0.134, 0.041];
        let authored = stock_exhaust_offset("240SX", &part, [4.52, 1.87, 1.29]);
        // Same side, same end of the car, within the width of a bumper.
        assert!(seat[1] > 0.0 && authored[1] > 0.0);
        assert!(seat[0] < -1.049 && authored[0] < -1.049);
        assert!(
            (seat[0] - authored[0]).abs() < 0.3,
            "{seat:?} vs {authored:?}"
        );
        assert!(
            (seat[1] - authored[1]).abs() < 0.3,
            "{seat:?} vs {authored:?}"
        );
    }

    /// The fallback still comes out on the car's left.
    ///
    /// Which way that is is not a matter of opinion: the geometry labels its
    /// own sides, and `DOOR_LEFT_A`, `HEADLIGHT_LEFT_` and `LEFT_SIDE_MIRRO`
    /// all sit at **+y** with their right-hand twins at -y. This shipped
    /// seating the pipe at `-body[1] * 0.34`, on the right, and it was
    /// reported from the hardware as being on the wrong side.
    #[test]
    fn the_tailpipe_comes_out_on_the_left() {
        let mut part = NfsMeshPart::default();
        // The stock pipe as the file ships it: modelled at the origin,
        // pointing forward, centred laterally.
        part.bbox_min = [-0.005, -0.140, -0.040];
        part.bbox_max = [0.526, 0.134, 0.041];
        let body = [4.52, 1.87, 1.29];

        let offset = stock_exhaust_offset("240SX", &part, body);
        assert!(
            offset[1] > 0.0,
            "the tailpipe is seated at y={}, which is the car's right",
            offset[1]
        );
        // And behind the rear axle, which is at x = -1.049.
        assert!(
            offset[0] < -1.049,
            "the tailpipe is seated at x={}, in front of the rear axle",
            offset[0]
        );
        // Another car gets nothing, because nothing is known about it.
        assert_eq!(stock_exhaust_offset("SUPRA", &part, body), [0.0; 3]);
    }
}

#[cfg(test)]
mod brake_report {
    use super::{brake_origin, front_brake, rear_brake, spoke_face_depth};
    use gizmo_nfs::Grp;

    fn car(name: &str) -> Option<(Vec<gizmo_nfs::NfsMeshPart>, Vec<crate::car_markers::Marker>)> {
        let geometry = std::fs::read(format!("../nfsu2/CARS/{name}/GEOMETRY.BIN")).ok()?;
        Some((
            gizmo_nfs::parse_geometry(&geometry).expect("geometry"),
            crate::car_markers::parse_markers(&geometry),
        ))
    }

    /// Every stock brake sits inside its wheel once seated at the wheel's
    /// `MARKER_BRAKE`: its outer extent in from the wheel's face and the disc
    /// inside the barrel, where run 0044 saw the 240SX's outside the rim.
    #[test]
    fn the_brakes_sit_behind_the_spokes() {
        for name in [
            "240SX",
            "MIATA",
            "MUSTANGGT",
            "SKYLINE",
            "RX7",
            "IMPREZAWRX",
            "CIVIC",
        ] {
            let Some((parts, markers)) = car(name) else {
                continue;
            };
            let selected = gizmo_nfs::select_stock_car(&parts);
            let wheel = selected
                .iter()
                .copied()
                .find(|part| gizmo_nfs::group_of(&part.name) == Grp::Wheel)
                .expect("a wheel");
            let depth = spoke_face_depth(wheel);
            assert!(
                depth > 0.0 && depth < 0.12,
                "{name}: spoke face {depth} m deep"
            );
            for brake in [front_brake(&selected), rear_brake(&selected)]
                .into_iter()
                .flatten()
            {
                let origin = brake_origin(&markers, wheel, brake);
                assert!(
                    (0.07..0.1).contains(&origin[1]),
                    "{name}: the wheel's MARKER_BRAKE at {origin:?}"
                );
                let outer = brake.bbox_min[1] + origin[1];
                let inner = brake.bbox_max[1] + origin[1];
                // The original's seat puts the caliper inside the wheel; on
                // the RX-7 it stands a little proud of the deepest face the
                // spoke measure finds, which is why the measure is only the
                // fallback.
                assert!(
                    outer > wheel.bbox_min[1] + 0.02,
                    "{name} {}: outer face {outer} not inside the wheel",
                    brake.name
                );
                assert!(
                    inner < wheel.bbox_max[1],
                    "{name} {}: inner face {inner} past the wheel's lip {}",
                    brake.name,
                    wheel.bbox_max[1]
                );
            }
        }
    }
}

#[cfg(test)]
mod shared_part_tests {
    use super::PlayerCarAsset;
    use crate::car_body::{BodySlot, Fitted};

    const GEOMETRY: &str = "../nfsu2/CARS/240SX/GEOMETRY.BIN";
    const TEXTURES: &str = "../nfsu2/CARS/240SX/TEXTURES.BIN";
    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    /// A shared spoiler, roof scoop, pair of mirrors and exhaust tip fitted
    /// to the 240SX land at the car's own markers: faces appear about the
    /// roof scoop's seat, where the stock car has none, and about each
    /// mirror's.
    #[test]
    fn shared_parts_sit_at_their_markers() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let stock = PlayerCarAsset::load_with_globalb(GEOMETRY, TEXTURES, &globalb, "240SX")
            .expect("stock 240SX");
        let mut body = Fitted::default();
        for slot in [
            BodySlot::Spoiler,
            BodySlot::RoofScoop,
            BodySlot::SideMirrors,
            BodySlot::ExhaustTip,
        ] {
            let options = stock.body_catalogue.options(slot);
            assert!(options.len() > 5, "{slot:?} offers {}", options.len());
            assert_eq!(options[0].level, 0, "{slot:?} opens on stock");
            let pick = options
                .iter()
                .position(|option| option.folder.is_some() && !option.pieces.is_empty())
                .unwrap_or_else(|| panic!("{slot:?} has no shared part"));
            body.choice[slot.index()] = pick;
        }
        let fitted = PlayerCarAsset::load_with_body(GEOMETRY, TEXTURES, &globalb, "240SX", &body)
            .expect("fitted 240SX");
        let geometry = std::fs::read(GEOMETRY).unwrap();
        let markers = crate::car_markers::parse_markers(&geometry);
        let near = |car: &PlayerCarAsset, seat: &str| {
            let at = crate::car_markers::on_base(&markers, seat)
                .expect("marker")
                .position();
            car.body_model
                .iter()
                .filter(|triangle| {
                    let centre: [f32; 3] = std::array::from_fn(|axis| {
                        (triangle.p[0][axis] + triangle.p[1][axis] + triangle.p[2][axis]) / 3.0
                    });
                    (0..3)
                        .map(|axis| (centre[axis] - at[axis]).powi(2))
                        .sum::<f32>()
                        < 0.35 * 0.35
                        && centre[2] > at[2] - 0.02
                })
                .count()
        };
        use crate::car_markers::name;
        let roof = (
            near(&stock, name::ROOF_SCOOP),
            near(&fitted, name::ROOF_SCOOP),
        );
        assert!(roof.1 > roof.0 + 40, "roof scoop faces {roof:?}");
        for seat in [
            name::MIRROR_BODY_LEFT,
            name::MIRROR_BODY_RIGHT,
            name::SPOILER,
        ] {
            assert!(near(&fitted, seat) > 20, "{seat}: {}", near(&fitted, seat));
        }
    }

    /// The four cars whose roof panel holds both its rows draw the roof
    /// with its sunroof and not the full roof beneath it, as the car's draw
    /// takes a slot's primary model first (`0x617440`).
    #[test]
    fn a_sunroof_car_draws_one_roof() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        for car in ["240SX", "CIVIC", "RSX", "G35"] {
            let geometry = format!("../nfsu2/CARS/{car}/GEOMETRY.BIN");
            let textures = format!("../nfsu2/CARS/{car}/TEXTURES.BIN");
            let source =
                super::CarSource::read(&geometry, &textures, &globalb, car).expect("the source");
            assert!(source.catalogue.roof.is_some(), "{car} has one roof row");
            let skip = |_: usize| false;
            let selected = crate::car_body::select(
                &source.stock,
                &source.hashes,
                &skip,
                &source.catalogue,
                &Fitted::default(),
            );
            let names: Vec<&str> = selected
                .iter()
                .map(|&index| source.parts[index].name.as_str())
                .collect();
            assert!(
                names.iter().any(|name| name.contains("_KIT00_ROOF_")),
                "{car}: {names:?}"
            );
            assert!(
                !names.iter().any(|name| name.contains("_FULLROOF_")),
                "{car}: {names:?}"
            );
        }
    }

    /// Every stock car stands in its nearest level: no solid of it is a B, C
    /// or D whose A its geometry holds. The 106 drew its roof's B.
    #[test]
    fn a_stock_car_draws_its_as() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let mut drawn = 0;
        for car in crate::car_body::UG1_CARS
            .iter()
            .chain(&crate::car_body::UG2_CARS)
            .chain(&crate::car_body::SUV_CARS)
        {
            let geometry = format!("../nfsu2/CARS/{car}/GEOMETRY.BIN");
            let textures = format!("../nfsu2/CARS/{car}/TEXTURES.BIN");
            let Ok(source) = super::CarSource::read(&geometry, &textures, &globalb, car) else {
                continue;
            };
            let selected = crate::car_body::select(
                &source.stock,
                &source.hashes,
                &|_| false,
                &source.catalogue,
                &Fitted::default(),
            );
            let names: std::collections::HashSet<&str> =
                source.parts.iter().map(|part| part.name.as_str()).collect();
            for &index in &selected {
                let name = source.parts[index].name.as_str();
                let lower = ["_B", "_C", "_D"]
                    .iter()
                    .find_map(|level| name.strip_suffix(level));
                assert!(
                    !lower.is_some_and(|base| names.contains(format!("{base}_A").as_str())),
                    "{name}"
                );
                drawn += 1;
            }
        }
        assert!(drawn == 0 || drawn > 29 * 10, "{drawn}");
    }

    /// The Mustang GT's own spoiler, modelled at the origin, sits at its
    /// base's `SPOILER` marker over the rear deck (run 0057, mark 5: it was
    /// under the car). Its faces are the ones a shared spoiler takes away.
    #[test]
    fn an_origin_spoiler_takes_its_marker() {
        let geometry = "../nfsu2/CARS/MUSTANGGT/GEOMETRY.BIN";
        let textures = "../nfsu2/CARS/MUSTANGGT/TEXTURES.BIN";
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let stock = PlayerCarAsset::load_with_globalb(geometry, textures, &globalb, "MUSTANGGT")
            .expect("stock Mustang GT");
        let options = stock.body_catalogue.options(BodySlot::Spoiler);
        assert_eq!(
            options[0].solid.as_deref(),
            Some("MUSTANGGT_KIT00_SPOILER_A")
        );
        let pick = options
            .iter()
            .position(|option| option.folder.is_some() && !option.pieces.is_empty())
            .expect("a shared spoiler");
        let mut body = Fitted::default();
        body.choice[BodySlot::Spoiler.index()] = pick;
        let fitted =
            PlayerCarAsset::load_with_body(geometry, textures, &globalb, "MUSTANGGT", &body)
                .expect("fitted Mustang GT");
        let key = |triangle: &super::CarTriangle| {
            triangle
                .p
                .map(|point| point.map(|value| (value * 1000.0).round() as i64))
        };
        let kept: std::collections::HashSet<_> = fitted.body_model.iter().map(key).collect();
        let own: Vec<_> = stock
            .body_model
            .iter()
            .filter(|triangle| !kept.contains(&key(triangle)))
            .collect();
        assert!(own.len() > 50, "{} faces of its own spoiler", own.len());
        for triangle in own {
            for point in triangle.p {
                assert!(
                    point[0] < -1.8 && point[2] > 0.8,
                    "the spoiler's corner {point:?} is off the rear deck"
                );
            }
        }
    }

    /// One read, many builds: a car rebuilt from memory with other parts,
    /// then with its first ones again, is the car a fresh load makes, and
    /// the second build of a choice reads nothing off the card.
    #[test]
    fn a_rebuild_from_memory_is_a_fresh_load() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let mut source =
            super::CarSource::read(GEOMETRY, TEXTURES, &globalb, "240SX").expect("the source");
        source.set_whole();
        let stock = source.build(&Fitted::default()).expect("stock");
        let mut body = Fitted::default();
        for slot in [
            BodySlot::FrontBumper,
            BodySlot::Spoiler,
            BodySlot::SideMirrors,
        ] {
            let options = source.catalogue.options(slot);
            body.choice[slot.index()] = options.len() - 1;
        }
        let started = std::time::Instant::now();
        let fitted = source.build(&body).expect("fitted");
        let first = started.elapsed();
        let started = std::time::Instant::now();
        let again = source.build(&body).expect("fitted again");
        let second = started.elapsed();
        let stock_again = source.build(&Fitted::default()).expect("stock again");
        let fresh = PlayerCarAsset::load_with_body(GEOMETRY, TEXTURES, &globalb, "240SX", &body)
            .expect("a fresh load");
        let same = |a: &PlayerCarAsset, b: &PlayerCarAsset| {
            a.body_model.len() == b.body_model.len()
                && a.triangles.len() == b.triangles.len()
                && a.textures.len() == b.textures.len()
                && a.body_model.iter().zip(&b.body_model).all(|(x, y)| {
                    x.p == y.p && x.texture == y.texture && x.texture_hash == y.texture_hash
                })
        };
        assert!(same(&fitted, &fresh), "the rebuild differs from a load");
        assert!(same(&fitted, &again));
        assert!(same(&stock, &stock_again));
        assert!(!same(&stock, &fitted), "the parts changed nothing");
        // The nitrous's seats on the stock car (`SHOPS2.md` 2.3): one pipe,
        // the hood's nozzles by the scuttle, and one ahead of each front
        // wheel at (1.70, +-0.73, 0.08).
        let seats = &stock.effect_seats;
        assert_eq!(seats.exhausts.len(), 1, "{:?}", seats.exhausts);
        let hood = seats.purge_hood[0].expect("NOS_PURGE_LEFT");
        assert!(
            (hood[0] - 0.958).abs() < 0.01 && (hood[1] - 0.282).abs() < 0.01,
            "{hood:?}"
        );
        assert!((hood[2] - 0.622).abs() < 0.01);
        assert!(seats.purge_hood[1].expect("NOS_PURGE_RIGHT")[1] < 0.0);
        let wheel = seats.purge_wheel[0].expect("wheel 0");
        assert!(
            (wheel[0] - 1.70).abs() < 0.02 && (wheel[1] - 0.73).abs() < 0.02,
            "{wheel:?}"
        );
        assert!((wheel[2] - 0.08).abs() < 0.03, "{wheel:?}");
        assert!(seats.purge_wheel[1].expect("wheel 1")[1] < 0.0);
        // The underglow: the stock bumpers' three front and one rear tube and
        // the skirt's one a side, the first from (1.79, 0.73) to (2.09, 0.40).
        assert_eq!(seats.neon.len(), 6, "{:?}", seats.neon);
        let [start, end] = seats.neon[0];
        assert!((start[0] - 1.79).abs() < 0.01 && (start[1] - 0.73).abs() < 0.01);
        assert!((end[0] - 2.09).abs() < 0.01 && (end[1] - 0.40).abs() < 0.01);
        assert_eq!(fitted.body, body);
        println!("build with parts {first:?}, again {second:?}");
        // Item 113: under a wide body the tubes are the kit's own, not the
        // bumpers' and skirts' inside its shell.
        let mut wide = Fitted::default();
        let kits = source.catalogue.options(BodySlot::Widebody);
        wide.choice[BodySlot::Widebody.index()] = kits.len() - 1;
        let wide_car = source.build(&wide).expect("a wide body");
        let stock_neon = &stock.effect_seats.neon;
        let wide_neon = &wide_car.effect_seats.neon;
        assert!(!wide_neon.is_empty());
        assert_ne!(wide_neon, stock_neon, "the tubes stayed on the bumpers");
        let outer = |tubes: &[[[f32; 3]; 2]]| {
            tubes
                .iter()
                .flatten()
                .map(|point| point[1].abs())
                .fold(0.0f32, f32::max)
        };
        assert!(
            outer(wide_neon) > outer(stock_neon),
            "the kit's tubes {} m out against the skirts' {} m",
            outer(wide_neon),
            outer(stock_neon)
        );
    }
}

#[cfg(test)]
mod rim_tests {
    use crate::car_body::Fitted;
    use crate::car_parts_db::bstring_hash;

    const GEOMETRY: &str = "../nfsu2/CARS/240SX/GEOMETRY.BIN";
    const TEXTURES: &str = "../nfsu2/CARS/240SX/TEXTURES.BIN";
    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    /// A rim fitted to the 240SX stands for its wheel, bound to its own
    /// `_WHEEL` texture out of the wheels' pack, stretched from its 0.184 m
    /// to the record's 0.205 m across, the brake seated at its marker; a
    /// spinner brings its disc; no rim, the car's own wheel again.
    #[test]
    fn a_rim_stands_for_the_wheel() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let mut source =
            super::CarSource::read(GEOMETRY, TEXTURES, &globalb, "240SX").expect("the source");
        assert_eq!((source.rim_class, source.suv), (24, false));
        let stock = source.build(&Fitted::default()).expect("stock");
        assert_eq!(stock.rim, None);
        assert!(stock.spinner_model.is_empty());
        assert_eq!(stock.wheel_lateral_stretch, [1.0; 4]);

        let rim = bstring_hash("5ZIGEN_STYLE01_18_24");
        source.set_rim(Some(rim));
        let fitted = source.build(&Fitted::default()).expect("rim");
        assert_eq!(fitted.rim, Some(rim));
        assert!(fitted.spinner_model.is_empty());
        let wheel_texture = crate::car_rims::continue_hash(0x7B43_AE42, "_WHEEL");
        assert_eq!(wheel_texture, 0x733A_E956);
        let slot = fitted
            .textures
            .iter()
            .position(|texture| texture.hash.0 == wheel_texture)
            .expect("the rim's texture decoded");
        assert!(fitted
            .wheel_model
            .iter()
            .all(|triangle| triangle.texture == Some(slot)));
        assert_ne!(fitted.wheel_model.len(), stock.wheel_model.len());
        // Across: 0.184 m stretched to 0.205 m on a wheel scaled 0.3135/0.3047.
        let stretch = fitted.wheel_lateral_stretch[0];
        assert!((stretch - 1.083).abs() < 0.01, "{stretch}");
        let width = |model: &[super::CarTriangle]| {
            let ys = model.iter().flat_map(|triangle| triangle.p.map(|p| p[1]));
            let (lo, hi) = ys.fold((f32::MAX, f32::MIN), |(lo, hi), y| (lo.min(y), hi.max(y)));
            hi - lo
        };
        let drawn = width(&fitted.wheel_model)
            * stretch
            * (fitted.handling.wheels[0].radius / fitted.wheel_source_radius);
        assert!((drawn - 0.205).abs() < 0.002, "{drawn}");
        assert!(!fitted.brake_model.is_empty());

        let spinner = bstring_hash("SPINNER_STYLE01_18_24");
        source.set_rim(Some(spinner));
        let spun = source.build(&Fitted::default()).expect("spinner");
        assert_eq!(spun.rim, Some(spinner));
        assert!(!spun.spinner_model.is_empty());
        assert!(spun
            .spinner_model
            .iter()
            .all(|triangle| triangle.texture.is_some()));

        assert_eq!(spun.rim_error, None);

        source.set_rim(None);
        let back = source.build(&Fitted::default()).expect("stock again");
        assert_eq!(back.rim, None);
        assert_eq!(back.wheel_model.len(), stock.wheel_model.len());
        // A part that is no rim fits nothing.
        source.set_rim(Some(bstring_hash("240SX_KIT01_FRONT_BUMPER")));
        assert!(source.rim().is_none());
    }

    /// A racer's source keeps no layer of its skin past composing it, and
    /// its skins are the player's car's all the same, the second too, whose
    /// layers are read again.
    #[test]
    fn a_racers_skin_keeps_no_layers() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let read = || {
            super::CarSource::read(
                "../nfsu2/CARS/MIATA/GEOMETRY.BIN",
                "../nfsu2/CARS/MIATA/TEXTURES.BIN",
                &globalb,
                "MIATA",
            )
            .expect("the source")
        };
        let (mut player, mut racer) = (read(), read());
        assert!(racer.set_levels(&globalb));
        let mut pack = crate::car_vinyls::PackFile::open(std::path::Path::new(
            "../nfsu2/CARS/MIATA/VINYLS.BIN",
        ))
        .expect("the vinyls");
        let layers: Vec<(u32, [Option<u32>; 3])> = player
            .vinyl_catalogue
            .vinyls
            .iter()
            .filter(|vinyl| {
                pack.texture(vinyl.texture_hash(&player.base_model))
                    .is_some()
            })
            .step_by(7)
            .take(4)
            .map(|vinyl| (vinyl.hash, [None; 3]))
            .collect();
        assert_eq!(layers.len(), 4);
        let mut skins = Vec::new();
        for worn in [&layers[..2], &layers[2..], &layers[..1]] {
            let skin = |source: &mut super::CarSource| {
                source.set_vinyls(worn);
                source.build(&Fitted::default()).expect("build");
                source.skin().expect("a skin").rgba.clone()
            };
            let own = skin(&mut player);
            assert!(own == skin(&mut racer));
            assert!(!player.vinyl_textures.is_empty());
            assert!(racer.vinyl_textures.is_empty() && racer.doorline_textures.is_none());
            skins.push(own);
        }
        assert!(skins[0] != skins[1] && skins[1] != skins[2] && skins[0] != skins[2]);
    }

    /// The templates a rim and its spinner are painted into have blend 0 in
    /// their pack, and so every rim drawn on the Miata writes its depth: the
    /// SLIPSTREAM, whose own texture is blend 1, had the black face behind
    /// its spokes drawn over them (the 2026-12-25 picture).
    #[test]
    fn a_painted_rim_is_solid() {
        use crate::car_materials::{texture_alpha_in_pack, TextureAlpha};
        let (Ok(globalb), Ok(templates)) = (
            std::fs::read(GLOBALB),
            std::fs::read("../nfsu2/CARS/TEXTURES.BIN"),
        ) else {
            return;
        };
        let directory = gizmo_nfs::Tpk::directory(&templates).expect("directory");
        for name in ["DUMMY_WHEEL", "DUMMY_SPINNER"] {
            for index in 1..=6 {
                let hash = bstring_hash(&format!("{name}{index}"));
                let entry = directory.iter().find(|entry| entry.hash.0 == hash);
                let entry = entry.unwrap_or_else(|| panic!("{name}{index}"));
                assert_eq!(
                    super::pack_blend(&templates, entry),
                    Some(super::RIM_TEMPLATE_BLEND),
                    "{name}{index}"
                );
            }
        }
        let mut source = super::CarSource::read(
            "../nfsu2/CARS/MIATA/GEOMETRY.BIN",
            "../nfsu2/CARS/MIATA/TEXTURES.BIN",
            &globalb,
            "MIATA",
        )
        .expect("the source");
        let pack = crate::car_rims::WheelPack::open(std::path::Path::new("../nfsu2/CARS/WHEELS"))
            .expect("the wheels' textures");
        let (mut own_over, mut spinners) = (0, 0);
        for brand in ["ROTA", "ADVAN", "KONIG", crate::car_rims::SPINNER_BRAND] {
            for style in source.rim_styles(brand) {
                let rim = style.rims.last().expect("a size");
                source.set_rim(Some(rim.hash));
                let car = source.build(&Fitted::default()).expect("build");
                assert_eq!((car.rim, &car.rim_error), (Some(rim.hash), &None));
                for triangle in car.wheel_model.iter().chain(&car.spinner_model) {
                    let texture = &car.textures[triangle.texture.expect("its texture")];
                    let blend = car.blends.get(&texture.hash.0).copied();
                    let alpha = texture_alpha_in_pack(texture.hash.0, &texture.rgba, blend);
                    assert!(
                        matches!(alpha, TextureAlpha::Whole | TextureAlpha::Coverage),
                        "{brand} {} {alpha:?}",
                        rim.label()
                    );
                }
                let entry = pack
                    .directory
                    .iter()
                    .find(|entry| entry.hash.0 == rim.wheel_texture())
                    .expect("in the pack");
                let (bytes, alone) = pack.read(entry).expect("read");
                own_over += usize::from(super::pack_blend(&bytes, &alone) == Some(1));
                assert_eq!(!car.spinner_model.is_empty(), rim.is_spinner());
                spinners += usize::from(rim.is_spinner());
            }
        }
        assert!(own_over >= 5 && spinners == 15, "{own_over} {spinners}");
    }
}

#[cfg(test)]
mod skin_tests {
    use crate::car_body::Fitted;
    use crate::car_parts_db::bstring_hash;

    const GEOMETRY: &str = "../nfsu2/CARS/240SX/GEOMETRY.BIN";
    const TEXTURES: &str = "../nfsu2/CARS/240SX/TEXTURES.BIN";
    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    /// VINYLS.md 3.8 on the car: the 240SX in its stock paint with
    /// `TEAR_038` on the bottom layer in three colours composes the report's
    /// skin (RGBA CRC-32 `D9F5F4EA`) under the doorline, the recipe's layer 5,
    /// and the body's paint faces bind it by the main name and the others.
    /// With the vinyl off the stock car still wears a skin: its paint and its
    /// doorline.
    #[test]
    fn a_vinyl_skins_the_body() {
        use crate::car_vinyls::{compose, rgba_bytes, Layer};
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let mut source =
            super::CarSource::read(GEOMETRY, TEXTURES, &globalb, "240SX").expect("the source");
        let stock = source.build(&Fitted::default()).expect("stock");
        let main = crate::car_materials::SKIN_MAIN;
        let skin_slot = |asset: &super::PlayerCarAsset| {
            asset
                .textures
                .iter()
                .position(|texture| texture.hash.0 == main)
                .expect("the skin among the textures")
        };
        let slot = skin_slot(&stock);
        let painted = stock
            .body_model
            .iter()
            .filter(|triangle| triangle.texture_hash == main)
            .count();
        assert!(painted > 1000, "{painted}");
        assert!(stock
            .body_model
            .iter()
            .filter(|triangle| triangle.texture_hash == main)
            .all(|triangle| triangle.texture == Some(slot)));
        assert_eq!(source.doorline, Some("_DOORLINE"));

        let colours = [
            Some(bstring_hash("VINYL_L1_COLOR03")),
            Some(bstring_hash("VINYL_L1_COLOR05")),
            Some(bstring_hash("VINYL_L1_COLOR10")),
        ];
        source.set_vinyls(&[(0x6E2F_DE05, colours)]);
        let skinned = source.build(&Fitted::default()).expect("skinned");
        let skin = source.skin().expect("a skin");
        assert_eq!((skin.width, skin.height), (512, 512));
        // The vinyl alone is the report's vector; the skin is it under the
        // doorline.
        let (texture_hash, mask_hash) = {
            let found = source.vinyl_catalogue.find(0x6E2F_DE05).expect("the vinyl");
            (
                found.texture_hash(&source.base_model),
                found.mask_hash(&source.base_model),
            )
        };
        let colour = |hash: Option<u32>| {
            hash.and_then(|hash| source.vinyl_catalogue.colour(hash))
                .map(|colour| colour.rgbg)
        };
        let vinyl = Layer {
            vinyl: &source.vinyl_textures[&texture_hash],
            mask: &source.vinyl_textures[&mask_hash],
            remap: Some([colour(colours[0]), colour(colours[1]), colour(colours[2])]),
        };
        let alone = compose(source.base_paint, &[None; 7], &[vinyl]);
        assert_eq!(crate::crc32::checksum(&rgba_bytes(&alone)), 0xD9F5_F4EA);
        let (_, door_texture, door_mask) = source.doorline_textures.as_ref().expect("the doorline");
        let vinyl = Layer {
            vinyl: &source.vinyl_textures[&texture_hash],
            mask: &source.vinyl_textures[&mask_hash],
            remap: Some([colour(colours[0]), colour(colours[1]), colour(colours[2])]),
        };
        let under = compose(
            source.base_paint,
            &[None; 7],
            &[
                vinyl,
                Layer {
                    vinyl: door_texture,
                    mask: door_mask,
                    remap: None,
                },
            ],
        );
        assert_eq!(skin.rgba, rgba_bytes(&under));
        let slot = skin_slot(&skinned);
        for hash in crate::car_materials::skin_hashes("240SX") {
            assert!(skinned
                .body_model
                .iter()
                .filter(|triangle| triangle.texture_hash == hash)
                .all(|triangle| triangle.texture == Some(slot)));
        }
        source.set_vinyls(&[]);
        source.build(&Fitted::default()).expect("stock again");
        assert!(source.skin().is_some());
    }

    /// The stock 240SX's skin is its paint where the doorline's mask is off
    /// and the doorline's own texel where it is on at 128 or more: its door
    /// cards, trim and handles (`0x611F10` without `REMAP`). A front bumper
    /// above stock takes `_DOORLINE_KIT`.
    #[test]
    fn every_car_wears_its_doorline() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let mut source =
            super::CarSource::read(GEOMETRY, TEXTURES, &globalb, "240SX").expect("the source");
        source.build(&Fitted::default()).expect("stock");
        let skin = crate::car_vinyls::texels_of(&source.skin().expect("a skin").rgba);
        let (_, texture, mask) = source.doorline_textures.as_ref().expect("the doorline");
        let base = crate::car_vinyls::texel_of(source.base_paint);
        let swatches: std::collections::HashSet<usize> = (0..7)
            .flat_map(|which| crate::car_vinyls::swatch_texels(which))
            .collect();
        let (mut off, mut on) = (0usize, 0usize);
        for (index, &m) in mask.texels.iter().enumerate() {
            let green = (m >> 8) & 0xFF;
            if swatches.contains(&index) {
                continue;
            }
            if green == 0 {
                assert_eq!(skin[index], base, "texel {index}");
                off += 1;
            } else if green >= 0x80 {
                assert_eq!(skin[index], texture.texels[index], "texel {index}");
                on += 1;
            }
        }
        assert!(on > 20_000 && off > 200_000, "{on} on, {off} off");

        let mut body = Fitted::default();
        let bumper = source
            .catalogue
            .options(crate::car_body::BodySlot::FrontBumper)
            .iter()
            .position(|option| option.level > 0)
            .expect("a bumper above stock");
        body.choice[crate::car_body::BodySlot::FrontBumper.index()] = bumper;
        source.build(&body).expect("kit");
        assert_eq!(source.doorline, Some("_DOORLINE_KIT"));
        assert!(source
            .doorline_textures
            .as_ref()
            .is_some_and(|(suffix, _, _)| *suffix == "_DOORLINE_KIT"));
    }
}

#[cfg(test)]
mod decal_paint_tests {
    use crate::car_body::Fitted;
    use crate::car_decals::{self, LEFT_DOOR, LEFT_QUARTER, POSITIONS, WINDSHIELD, ZONES};
    use crate::car_paint::{Area, Catalogue};
    use crate::car_parts_db::bstring_hash;

    const GEOMETRY: &str = "../nfsu2/CARS/240SX/GEOMETRY.BIN";
    const TEXTURES: &str = "../nfsu2/CARS/240SX/TEXTURES.BIN";
    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    /// A decal on the left door's first position and the windshield's draws
    /// only those two runs of their layouts (2 and 11 triangles,
    /// `decalprobe`), bound to `BBS_RECT` and `BBS_WIDE`; the quarter's
    /// second layout's second position its 4; none, nothing.
    #[test]
    fn decals_draw_their_positions() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let mut source =
            super::CarSource::read(GEOMETRY, TEXTURES, &globalb, "240SX").expect("the source");
        let bbs = source
            .decal_catalogue()
            .variant(false)
            .into_iter()
            .find(|decal| decal.name == "BBS")
            .map(|decal| decal.hash)
            .expect("BBS");
        let mut decals = [None; ZONES * POSITIONS];
        decals[usize::from(car_decals::decal_slot(LEFT_DOOR, 0) - 97)] = Some(bbs);
        decals[usize::from(car_decals::decal_slot(WINDSHIELD, 0) - 97)] = Some(bbs);
        source.set_decals([None; ZONES], decals);
        let fitted = source.build(&Fitted::default()).expect("decals");
        assert_eq!(fitted.decal_model.len(), 2 + 11);
        assert!(fitted.opening_decal_models.iter().all(Vec::is_empty));
        // With the openings apart, the left door's decal rides that door
        // (its layout's slot in the openings' table) and the windshield's
        // stays.
        if let Some(raw) = std::fs::read("../nfsu2/GLOBAL/GlobalB.lzc")
            .ok()
            .and_then(|raw| gizmo_nfs::compression::decompress(&raw).ok())
        {
            let mut opened =
                super::CarSource::read(GEOMETRY, TEXTURES, &globalb, "240SX").expect("the source");
            assert!(opened.set_openings(&raw));
            opened.set_decals([None; ZONES], decals);
            let split = opened.build(&Fitted::default()).expect("opened");
            let moved: Vec<usize> = split.opening_decal_models.iter().map(Vec::len).collect();
            assert_eq!(
                moved.iter().sum::<usize>() + split.decal_model.len(),
                2 + 11
            );
            assert!(moved[2] == 2 || moved[2] == 11, "{moved:?}");
            assert_eq!(moved[0] + moved[1] + moved[3], 0, "{moved:?}");
        }
        let textured = |hash: u32| {
            fitted
                .textures
                .iter()
                .position(|texture| texture.hash.0 == hash)
                .expect("the decal's texture")
        };
        let (rect, wide) = (textured(0x1581_8463), textured(0x1584_535E));
        assert_eq!(
            fitted
                .decal_model
                .iter()
                .filter(|triangle| triangle.texture == Some(rect))
                .count(),
            2
        );
        assert_eq!(
            fitted
                .decal_model
                .iter()
                .filter(|triangle| triangle.texture == Some(wide))
                .count(),
            11
        );
        // The quarter's second layout, its second position.
        let second = source
            .decal_layouts()
            .of_zone(LEFT_QUARTER, false)
            .get(1)
            .map(|layout| layout.hash);
        let mut layouts = [None; ZONES];
        layouts[LEFT_QUARTER] = second;
        let mut decals = [None; ZONES * POSITIONS];
        decals[usize::from(car_decals::decal_slot(LEFT_QUARTER, 1) - 97)] = Some(bbs);
        source.set_decals(layouts, decals);
        let quarter = source.build(&Fitted::default()).expect("quarter");
        assert_eq!(quarter.decal_model.len(), 4);
        source.set_decals([None; ZONES], [None; ZONES * POSITIONS]);
        let bare = source.build(&Fitted::default()).expect("none");
        assert!(bare.decal_model.is_empty());
    }

    /// Item 134: the Corolla's stock tail lamp's `BRAKELIGHT` runs sit on the
    /// placeholders `BRAKELIGHT_LEFT` and `_RIGHT` and take the lamp art,
    /// `COROLLA_KIT00_BRAKELIGHT_OFF`, as the original's replacement table
    /// gives them; they drew white for a `_GLASS_OFF` the pack does not ship.
    /// No tail-lamp triangle is left untextured.
    #[test]
    fn the_corollas_tail_lamps_wear_their_art() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let mut source = super::CarSource::read(
            "../nfsu2/CARS/COROLLA/GEOMETRY.BIN",
            "../nfsu2/CARS/COROLLA/TEXTURES.BIN",
            &globalb,
            "COROLLA",
        )
        .expect("the source");
        let car = source.build(&Fitted::default()).expect("the Corolla");
        let art = car
            .textures
            .iter()
            .position(|texture| texture.hash.0 == 0xAADB_68C8)
            .expect("COROLLA_KIT00_BRAKELIGHT_OFF decoded");
        let placeholders = [0xD947_F346u32, 0x02B5_2399];
        let lamp: Vec<_> = car
            .body_model
            .iter()
            .filter(|triangle| placeholders.contains(&triangle.texture_hash))
            .collect();
        assert!(lamp.len() >= 60, "{} tail-lamp triangles", lamp.len());
        assert!(lamp.iter().all(|triangle| triangle.texture == Some(art)));
    }

    /// Run 0269's screenshots: the Miata's LUNAR headlamps black and its
    /// STREETRAY tail lamps grey in the Body Shop. Their glass sheets are
    /// added in their pack (blend byte 2): the asset carries the byte, and
    /// the sheets upload as added, the art under them whole.
    #[test]
    fn a_styled_lamps_glass_sheet_is_added() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let mut source = super::CarSource::read(
            "../nfsu2/CARS/MIATA/GEOMETRY.BIN",
            "../nfsu2/CARS/MIATA/TEXTURES.BIN",
            &globalb,
            "MIATA",
        )
        .expect("the source");
        let mut fitted = Fitted::default();
        for (slot, label) in [
            (crate::car_body::BodySlot::Headlights, "LUNAR"),
            (crate::car_body::BodySlot::Taillights, "STREETRAY"),
        ] {
            let index = source
                .catalogue
                .options(slot)
                .iter()
                .position(|option| option.label == label)
                .expect(label);
            fitted.choice[slot.index()] = index;
        }
        let car = source.build(&fitted).expect("the Miata");
        // `_GLASS_OFF` and `_OFF` of LUNAR (0xB193A128) and STREETRAY
        // (0x7D59F779).
        for (hash, blend) in [
            (0x6F00_94DBu32, 2u8),
            (0x817F_C46C, 2),
            (0xA785_6682, 0),
            (0x0040_7D53, 0),
        ] {
            assert_eq!(car.blends.get(&hash), Some(&blend), "{hash:08X}");
            let texture = car
                .textures
                .iter()
                .find(|texture| texture.hash.0 == hash)
                .expect("decoded");
            let alpha =
                crate::car_materials::texture_alpha_in_pack(hash, &texture.rgba, Some(blend));
            let want = if blend == 2 {
                crate::car_materials::TextureAlpha::Added
            } else {
                crate::car_materials::TextureAlpha::Whole
            };
            assert_eq!(alpha, want, "{hash:08X}");
        }
    }

    /// Item 134 (run 0103 mark 17): the Mustang GT's styled tail lamps, their
    /// solids clipped to `MUSTANGGT_STYLE10_BRAKELIGH`, take their part's
    /// `TEXTURE_NAME` continued with `_OFF` on every placeholder run, and
    /// draw; with the name cut at the lamp word they drew nothing.
    #[test]
    fn the_mustangs_styled_tail_lamps_wear_their_art() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let mut source = super::CarSource::read(
            "../nfsu2/CARS/MUSTANGGT/GEOMETRY.BIN",
            "../nfsu2/CARS/MUSTANGGT/TEXTURES.BIN",
            &globalb,
            "MUSTANGGT",
        )
        .expect("the source");
        let slot = crate::car_body::BodySlot::Taillights;
        let options = source.catalogue.options(slot).to_vec();
        let placeholders = [0xD947_F346u32, 0x02B5_2399];
        for (index, option) in options.iter().enumerate().skip(1) {
            let mut fitted = Fitted::default();
            fitted.choice[slot.index()] = index;
            let car = source.build(&fitted).expect("the Mustang GT");
            let art = crate::car_materials::continue_hash(
                option.texture_name.expect("a lamp names its texture"),
                "_OFF",
            );
            let art = car
                .textures
                .iter()
                .position(|texture| texture.hash.0 == art)
                .unwrap_or_else(|| panic!("{}'s _OFF decoded", option.label));
            let lamp: Vec<_> = car
                .body_model
                .iter()
                .filter(|triangle| placeholders.contains(&triangle.texture_hash))
                .collect();
            assert!(!lamp.is_empty(), "{} draws its lamps", option.label);
            assert!(
                lamp.iter().all(|triangle| triangle.texture == Some(art)),
                "{}",
                option.label
            );
            // Its lens keeps its own sheet, `_GLASS_OFF`, where it ships one.
            let sheet = crate::car_materials::continue_hash(
                option.texture_name.expect("a lamp names its texture"),
                "_GLASS_OFF",
            );
            if let Some(sheet) = car.textures.iter().position(|t| t.hash.0 == sheet) {
                let glass = [0x000B_CBBFu32, 0x01F4_0B32];
                assert!(
                    car.body_model
                        .iter()
                        .filter(|triangle| glass.contains(&triangle.texture_hash))
                        .all(|triangle| triangle.texture == Some(sheet)),
                    "{}'s lens",
                    option.label
                );
            }
        }
    }

    /// Item 147: a tip at every exhaust marker of the drawn parts. The
    /// Mustang GT's stock rear bumper seats two, at (-2.249, +-0.58, 0.182),
    /// the right one the left's reflection, and the car draws its tip at
    /// both; under a wide body the kit's own markers seat them, not the
    /// hidden bumper's.
    #[test]
    fn the_mustang_draws_a_pipe_each_side() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let mut source = super::CarSource::read(
            "../nfsu2/CARS/MUSTANGGT/GEOMETRY.BIN",
            "../nfsu2/CARS/MUSTANGGT/TEXTURES.BIN",
            &globalb,
            "MUSTANGGT",
        )
        .expect("the source");
        let stock = source.build(&Fitted::default()).expect("the Mustang GT");
        let seats = &stock.effect_seats.exhausts;
        assert_eq!(seats.len(), 2, "{seats:?}");
        for (seat, side) in seats.iter().zip([1.0f32, -1.0]) {
            assert!(
                (seat[0] + 2.249).abs() < 0.01
                    && (seat[1] - 0.58 * side).abs() < 0.01
                    && (seat[2] - 0.182).abs() < 0.01,
                "{seat:?}"
            );
            // The tip's mouth is at its seat: some of the body's triangles
            // touch it.
            let near = stock.body_model.iter().any(|triangle| {
                triangle.p.iter().any(|p| {
                    (p[0] - seat[0]).abs() < 0.03
                        && (p[1] - seat[1]).abs() < 0.12
                        && (p[2] - seat[2]).abs() < 0.12
                })
            });
            assert!(near, "no tip drawn at {seat:?}");
        }
        // A wide body hides the bumper; the pipes move to the kit's markers.
        let slot = crate::car_body::BodySlot::Widebody;
        if source.catalogue.options(slot).len() > 1 {
            let mut fitted = Fitted::default();
            fitted.choice[slot.index()] = 1;
            let kit = source.build(&fitted).expect("a wide body");
            let kit_seats = &kit.effect_seats.exhausts;
            assert!(!kit_seats.is_empty());
            let kit_body = source.catalogue.options(slot)[1].pieces[0][0];
            let markers = crate::car_markers::parse_markers(
                &std::fs::read("../nfsu2/CARS/MUSTANGGT/GEOMETRY.BIN").unwrap(),
            );
            let on_kit = crate::car_markers::exhaust_seats(&markers, |solid| solid == kit_body);
            assert_eq!(kit_seats.len(), on_kit.len(), "{kit_seats:?}");
        }
    }

    /// The stock car leaves the windows' decal strips to the decals (item
    /// 112): `select_stock_car` takes the Corolla's
    /// `DECAL_FRONT_WINDOW_WIDE` and `_REAR_WINDOW_WIDE`, whose placeholder
    /// texture drew two white bands; neither is in the stock set now, and a
    /// windscreen decal still draws its run from the strip.
    #[test]
    fn the_stock_car_wears_no_decal_strip() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        for car in ["COROLLA", "240SX"] {
            let source = super::CarSource::read(
                &format!("../nfsu2/CARS/{car}/GEOMETRY.BIN"),
                &format!("../nfsu2/CARS/{car}/TEXTURES.BIN"),
                &globalb,
                car,
            )
            .expect("the source");
            let strips = source
                .parts
                .iter()
                .filter(|part| part.name.to_ascii_uppercase().contains("_DECAL_"))
                .count();
            assert!(strips > 0, "{car} ships its decal layouts");
            for &index in &source.stock {
                let name = &source.parts[index].name;
                assert!(!super::is_decal_layout(name), "{car} stock {name}");
            }
        }
        let mut source =
            super::CarSource::read(GEOMETRY, TEXTURES, &globalb, "240SX").expect("the source");
        let bbs = source
            .decal_catalogue()
            .variant(false)
            .into_iter()
            .find(|decal| decal.name == "BBS")
            .map(|decal| decal.hash)
            .expect("BBS");
        let mut decals = [None; ZONES * POSITIONS];
        decals[usize::from(car_decals::decal_slot(WINDSHIELD, 0) - 97)] = Some(bbs);
        source.set_decals([None; ZONES], decals);
        let fitted = source
            .build(&Fitted::default())
            .expect("the windscreen's decal");
        assert_eq!(fitted.decal_model.len(), 11);
    }

    /// A rim painted yellow (`RIMS_L1_COLOR04`, `USER_RIMS`) draws a texture
    /// painted through its mask under a name carrying the colour, its
    /// chrome faces in the paint's material; unpainted it is composed in
    /// white. A painted spoiler colour takes its swatch in a skin composed
    /// for it alone.
    #[test]
    fn components_take_their_paint() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let paints = Catalogue::parse(&globalb).expect("the paints");
        let yellow = paints
            .paints
            .iter()
            .find(|paint| paint.name == "RIMS_L1_COLOR04")
            .expect("the paint");
        let mut source =
            super::CarSource::read(GEOMETRY, TEXTURES, &globalb, "240SX").expect("the source");
        source.set_rim(Some(bstring_hash("5ZIGEN_STYLE01_18_24")));
        let white = source.build(&Fitted::default()).expect("rim");
        let wheel = |asset: &super::PlayerCarAsset| {
            asset
                .textures
                .iter()
                .find(|texture| texture.hash.0 == 0x733A_E956)
                .cloned()
                .expect("the rim's texture")
        };
        assert!(wheel(&white).name.ends_with("#FFFFFFFF"));
        source.set_component_paint(Area::Rim, Some(yellow));
        let painted = source.build(&Fitted::default()).expect("painted rim");
        let texture = wheel(&painted);
        assert!(texture.name.ends_with("#80FAEB0A"), "{}", texture.name);
        assert_ne!(texture.rgba, wheel(&white).rgba);
        // Its chrome, silver and gunmetal faces take the paint's material.
        let changed = painted
            .wheel_model
            .iter()
            .zip(&white.wheel_model)
            .filter(|(a, b)| a.shader != b.shader)
            .count();
        assert!(changed > 0, "no rim face took the paint's material");

        let red = paints
            .paints
            .iter()
            .find(|paint| paint.name == "GLOSS_L1_COLOR05")
            .expect("a gloss");
        source.set_component_paint(Area::Spoiler, Some(red));
        source.build(&Fitted::default()).expect("spoiler");
        let skin = source.skin().expect("a skin for the swatch");
        let at = crate::car_vinyls::swatch_texels(1)[0] * 4;
        assert_eq!(&skin.rgba[at..at + 3], &red.rgb);
        source.set_component_paint(Area::Spoiler, None);
        source.build(&Fitted::default()).expect("unpainted");
        // Back to the base's colour at the swatch, in the skin every car
        // wears for its doorline.
        let skin = source.skin().expect("the doorline's skin");
        assert_eq!(&skin.rgba[at..at + 4], &source.base_paint[..]);
    }
}

#[cfg(test)]
mod track_tests {
    use crate::car_body::{BodySlot, Fitted};

    /// A wide body puts the Skyline's wheels on its record's wide track, the
    /// front 0.963 m out against 0.878 and the rear 0.983 against 0.885, and
    /// taking it off puts them back (ours). The SUVs' second
    /// track is narrower than their first, so they have none.
    #[test]
    fn a_wide_body_widens_the_track() {
        const CAR: &str = "../nfsu2/CARS/SKYLINE";
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let mut source = super::CarSource::read(
            &format!("{CAR}/GEOMETRY.BIN"),
            &format!("{CAR}/TEXTURES.BIN"),
            &globalb,
            "SKYLINE",
        )
        .expect("the source");
        let track =
            |asset: &super::PlayerCarAsset| asset.handling.wheels.map(|wheel| wheel.lateral);
        let stock = source.build(&Fitted::default()).expect("stock");
        let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.001);
        assert!(
            near(track(&stock), [0.878, -0.878, -0.885, 0.885]),
            "{:?}",
            track(&stock)
        );
        assert!(
            source.catalogue.options(BodySlot::Widebody).len() > 1,
            "the Skyline's kits"
        );
        let mut body = Fitted::default();
        body.choice[BodySlot::Widebody.index()] = 1;
        let wide = source.build(&body).expect("wide");
        assert!(
            near(track(&wide), [0.963, -0.963, -0.983, 0.983]),
            "{:?}",
            track(&wide)
        );
        let mut handling = wide.handling.clone();
        source.wear_track(&mut handling, &Fitted::default());
        assert!(near(
            handling.wheels.map(|wheel| wheel.lateral),
            track(&stock)
        ));
        let hummer = crate::car_suspension::find_record(&globalb, "HUMMER").expect("the Hummer");
        assert_eq!(super::wide_track(&globalb, hummer), None);
    }
}

#[cfg(test)]
mod level_tests {
    use super::{CarSource, CarTriangle, LevelModels, PlayerCarAsset};
    use crate::car_body::{BodySlot, Fitted};
    use crate::car_lod;
    use gizmo_nfs::Grp;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    fn source(globalb: &[u8], car: &str) -> CarSource {
        let geometry = format!("../nfsu2/CARS/{car}/GEOMETRY.BIN");
        let textures = format!("../nfsu2/CARS/{car}/TEXTURES.BIN");
        let mut source = CarSource::read(&geometry, &textures, globalb, car).expect("the source");
        assert!(source.set_levels(globalb), "{car}'s rows");
        source
    }

    /// The chosen A solids `build` starts from.
    fn chosen(source: &CarSource, body: &Fitted) -> Vec<usize> {
        let skip = |index: usize| gizmo_nfs::group_of(&source.parts[index].name) == Grp::Skip;
        crate::car_body::select(
            &source.stock,
            &source.hashes,
            &skip,
            &source.catalogue,
            body,
        )
    }

    fn bounds(model: &[CarTriangle]) -> ([f32; 3], [f32; 3]) {
        super::triangle_bounds(model).expect("faces")
    }

    /// Each level's body is the rows `0x623080`'s gate and the specialty
    /// pass draw at it, every one of them (no hole) and nothing else: the
    /// bumpers, trunk, skirt and hood gone at D, the mirrors and spoiler to
    /// C. The rows wanted are made here from each chosen solid's row, the
    /// gate (`car_lod::drawn`) and the table's entry over the row's names
    /// (`Family::entries`), not by `level_pairs`, which the build uses. The
    /// wheel pass's wheel at B and C about A's centre, none at D; the
    /// brakes at B alone; each level under the one above.
    #[test]
    fn the_levels_follow_the_rows() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        for car in ["240SX", "RX8", "MUSTANGGT", "SKYLINE", "HUMMER"] {
            let mut source = source(&globalb, car);
            let asset = source.build(&Fitted::default()).expect("the build");
            assert_eq!(asset.levels.len(), 3, "{car}");
            let families = source.families.as_ref().expect("the rows");
            let names: Vec<&str> = source.parts.iter().map(|part| part.name.as_str()).collect();
            let chosen = chosen(&source, &Fitted::default());
            let own = |index: usize| {
                let name = names[index];
                !matches!(
                    gizmo_nfs::group_of(name),
                    Grp::Skip | Grp::Wheel | Grp::Exhaust
                ) && !super::is_wheel_attachment(name)
            };
            let mut above = asset.body_model.len() + asset.hood_model.len();
            for (index, level) in asset.levels.iter().enumerate() {
                let at = index + 1;
                let drawn = families.level_of(&chosen, &source.hashes, &names, at, false);
                assert_eq!(drawn.by_name, 0, "{car} {at}");
                let held = |hash: u32| source.hashes.contains(&hash);
                let mut want: Vec<u32> = Vec::new();
                for &a in chosen.iter().filter(|&&a| own(a)) {
                    let (family, own_level) = families.find(source.hashes[a]).expect("a row");
                    let (slot, row) = (usize::from(family.slot), usize::from(family.row));
                    if !car_lod::drawn(slot, row, at, false) {
                        continue;
                    }
                    let entry = if at <= own_level {
                        Some(source.hashes[a])
                    } else {
                        family.entries(held)[at]
                    };
                    want.extend(entry);
                }
                want.sort_unstable();
                want.dedup();
                let mut got: Vec<u32> = level
                    .solids
                    .iter()
                    .map(|&(solid, _)| source.hashes[solid])
                    .collect();
                got.sort_unstable();
                assert_eq!(got, want, "{car} level {at}");
                for &(solid, a) in &level.solids {
                    let (family, _) = families.find(source.hashes[solid]).expect("a row");
                    let (slot, row) = (usize::from(family.slot), usize::from(family.row));
                    assert!(
                        car_lod::drawn(slot, row, at, false),
                        "{} at {at}",
                        names[solid]
                    );
                    assert_eq!(
                        families.find(source.hashes[a]).map(|(row, _)| row.slot),
                        Some(family.slot)
                    );
                    if at == car_lod::D {
                        assert!(
                            ![1, 2, 9, 10, 11, 7, 12, 32].contains(&slot),
                            "{}",
                            names[solid]
                        );
                    }
                }
                assert!(!level.body_model.is_empty(), "{car} {at}");
                assert!(level.body_model.len() < above, "{car} {at}");
                above = level.body_model.len();
                // The wheel pass to C, its wheel the level's own, about A's
                // centre; the brakes at B.
                assert_eq!(!level.wheel_model.is_empty(), at <= 2, "{car} {at}");
                assert!(level.spinner_model.is_empty());
                if at <= 2 {
                    assert!(
                        level.wheel_model.len() < asset.wheel_model.len(),
                        "{car} {at}"
                    );
                    let (low, high) = bounds(&level.wheel_model);
                    let (a_low, a_high) = bounds(&asset.wheel_model);
                    for axis in 0..3 {
                        assert!((low[axis] - a_low[axis]).abs() < 0.04, "{car} {at} {axis}");
                        assert!(
                            (high[axis] - a_high[axis]).abs() < 0.04,
                            "{car} {at} {axis}"
                        );
                    }
                }
                assert_eq!(!level.brake_model.is_empty(), at == 1, "{car} {at}");
                assert_eq!(!level.rear_brake_model.is_empty(), at == 1, "{car} {at}");
                if at == 1 {
                    // A racer's A brakes are B's (the race's brake level).
                    assert_eq!(level.brake_model.len(), asset.brake_model.len(), "{car}");
                    assert_eq!(level.rear_brake_model.len(), asset.rear_brake_model.len());
                    let (low, high) = bounds(&level.brake_model);
                    let (a_low, a_high) = bounds(&asset.brake_model);
                    for axis in 0..3 {
                        assert!((low[axis] - a_low[axis]).abs() < 0.05, "{car} brake {axis}");
                        assert!(
                            (high[axis] - a_high[axis]).abs() < 0.05,
                            "{car} brake {axis}"
                        );
                    }
                }
            }
        }
    }

    /// The exhaust pass draws the chosen A exhaust at every seat at B and
    /// nothing at C or D (`0x6244D5`): the car's own pipe, a fitted tip in
    /// its place, and none on the Hummer, which has no exhaust.
    #[test]
    fn the_exhaust_tips_are_bs_alone() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let tips = |asset: &PlayerCarAsset| -> Vec<usize> {
            asset
                .levels
                .iter()
                .map(|level: &LevelModels| level.exhaust_triangles)
                .collect()
        };
        for car in ["240SX", "SKYLINE", "MUSTANGGT", "HUMMER"] {
            let mut source = source(&globalb, car);
            let asset = source.build(&Fitted::default()).expect("the build");
            let pipes: usize = chosen(&source, &Fitted::default())
                .iter()
                .map(|&index| &source.parts[index])
                .filter(|part| gizmo_nfs::group_of(&part.name) == Grp::Exhaust)
                .map(|part| part.triangle_count())
                .sum();
            let seats = asset.effect_seats.exhausts.len().max(1);
            assert_eq!(tips(&asset), [pipes * seats, 0, 0], "{car}");
            assert_eq!(pipes == 0, car == "HUMMER", "{car}");
        }
        // A fitted tip, the stock pipe off (`car_body::select`).
        let mut source = source(&globalb, "240SX");
        let option = source
            .catalogue
            .options(BodySlot::ExhaustTip)
            .iter()
            .position(|option| option.level > 0 && option.folder.is_some())
            .expect("a tip");
        let mut body = Fitted::default();
        body.choice[BodySlot::ExhaustTip.index()] = option;
        let fitted = source.build(&body).expect("the tip");
        let b = tips(&fitted);
        assert!(b[0] > 0 && b[1] == 0 && b[2] == 0, "{b:?}");
        let stock = source.build(&Fitted::default()).expect("stock");
        assert_ne!(b[0], tips(&stock)[0], "the tip, not the pipe");
    }

    /// In a race the brake pass takes the brakes' rows at level 1 whatever
    /// the body's (`0x62E03C`, game state 6): a racer's A brakes are its B
    /// solids, fewer faces than the player's car's, which keep A's.
    #[test]
    fn a_racers_brakes_are_the_races_level() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let geometry = "../nfsu2/CARS/240SX/GEOMETRY.BIN";
        let textures = "../nfsu2/CARS/240SX/TEXTURES.BIN";
        let mut player = CarSource::read(geometry, textures, &globalb, "240SX").expect("player");
        let player = player.build(&Fitted::default()).expect("player");
        let racer = source(&globalb, "240SX")
            .build(&Fitted::default())
            .expect("racer");
        assert!(racer.brake_model.len() < player.brake_model.len());
        assert!(racer.rear_brake_model.len() < player.rear_brake_model.len());
        assert!(!racer.brake_model.is_empty() && !racer.rear_brake_model.is_empty());
        // A fitted brake, its folder's B on both axles.
        let mut fitted = source(&globalb, "240SX");
        fitted.set_looks(0, 2);
        let fitted = fitted.build(&Fitted::default()).expect("fitted");
        assert_eq!(fitted.brake_model.len(), fitted.rear_brake_model.len());
        assert_eq!(fitted.levels[0].brake_model.len(), fitted.brake_model.len());
    }

    /// A rim's levels are its own rows out of the brand's bundle, B and C,
    /// and a spinner's disc goes with them; the player's car, with no rows,
    /// builds no levels.
    #[test]
    fn a_rim_and_its_spinner_take_their_levels() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let mut source = source(&globalb, "240SX");
        source.set_rim(Some(crate::car_parts_db::bstring_hash(
            "SPINNER_STYLE01_18_24",
        )));
        let spun = source.build(&Fitted::default()).expect("the spinner");
        assert!(!spun.spinner_model.is_empty());
        for (index, level) in spun.levels.iter().enumerate() {
            let near = index < 2;
            assert_eq!(!level.wheel_model.is_empty(), near);
            assert_eq!(!level.spinner_model.is_empty(), near);
            if near {
                assert!(level.wheel_model.len() <= spun.wheel_model.len());
                assert!(level
                    .wheel_model
                    .iter()
                    .chain(&level.spinner_model)
                    .all(|triangle| triangle.texture.is_some()));
            }
        }
        let geometry = "../nfsu2/CARS/240SX/GEOMETRY.BIN";
        let textures = "../nfsu2/CARS/240SX/TEXTURES.BIN";
        let mut player = CarSource::read(geometry, textures, &globalb, "240SX").expect("player");
        assert!(player
            .build(&Fitted::default())
            .expect("player")
            .levels
            .is_empty());
    }

    /// Each level lands where A does: over the 29 player cars, each with
    /// every one of its own kits fitted in turn (each slot's option of the
    /// kit, `<CAR>_<KIT>_...`, a wide body's too), no face of B, C or D
    /// lies more than 10 cm out of A's body and hood. Placed by their own
    /// matrices, 53 of the 1,642 builds' levels had faces over 5 cm out:
    /// the Supra's stock skirt at B hung 0.9 m under the car, the Eclipse's
    /// KITW02 spread 11 m wide, the Celica's KIT04 bumpers stood 1.3 m over
    /// its roof. By their A's, 4 do, at most 8 cm (the GTO's KIT16 and the
    /// Escalade's, their own shapes). The rows' test cannot see a place;
    /// this one reads the faces built.
    #[test]
    fn the_levels_land_where_their_a_does() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let mut builds = 0;
        let mut cars = 0;
        for car in crate::car_body::UG1_CARS
            .iter()
            .chain(&crate::car_body::UG2_CARS)
            .chain(&crate::car_body::SUV_CARS)
        {
            let geometry = format!("../nfsu2/CARS/{car}/GEOMETRY.BIN");
            let textures = format!("../nfsu2/CARS/{car}/TEXTURES.BIN");
            // The Corsa and the 106 ship no folder of their own.
            let Ok(mut source) = CarSource::read(&geometry, &textures, &globalb, car) else {
                continue;
            };
            assert!(source.set_levels(&globalb), "{car}'s rows");
            cars += 1;
            let kit_of = |option: &crate::car_body::BodyOption| {
                option
                    .solid
                    .as_deref()
                    .filter(|_| option.folder.is_none())
                    .and_then(|solid| solid.split('_').nth(1))
                    .map(str::to_string)
            };
            let mut kits = std::collections::BTreeSet::from([String::new()]);
            for slot in BodySlot::ALL {
                kits.extend(source.catalogue.options(slot).iter().filter_map(kit_of));
            }
            for kit in &kits {
                let mut body = Fitted::default();
                for slot in BodySlot::ALL.into_iter().filter(|_| !kit.is_empty()) {
                    if let Some(option) = source
                        .catalogue
                        .options(slot)
                        .iter()
                        .position(|option| kit_of(option).as_ref() == Some(kit))
                    {
                        body.choice[slot.index()] = option;
                    }
                }
                let asset = source.build(&body).expect("the build");
                builds += 1;
                let a: Vec<CarTriangle> = asset
                    .body_model
                    .iter()
                    .chain(&asset.hood_model)
                    .cloned()
                    .collect();
                let (low, high) = bounds(&a);
                for (index, level) in asset.levels.iter().enumerate() {
                    for triangle in &level.body_model {
                        let out = (0..3)
                            .map(|axis| {
                                let centre = (triangle.p[0][axis]
                                    + triangle.p[1][axis]
                                    + triangle.p[2][axis])
                                    / 3.0;
                                (low[axis] - centre).max(centre - high[axis])
                            })
                            .fold(0.0f32, f32::max);
                        assert!(
                            out <= 0.1,
                            "{car} {kit} at {}: a face {out:.2} m out of A's",
                            index + 1
                        );
                    }
                }
            }
        }
        assert_eq!(cars, 29);
        assert!(builds > 1500, "{builds}");
    }

    /// Every skirt and wide body of the 29 cars stands about its car: 0.74
    /// to 1.35 m to each side, 1.6 m long or more, from the ground up. Turned
    /// by their files' matrices, 22 did not ([`own_seat`]), the 240SX's
    /// `KIT17` skirt 7 cm long. And every stock spoiler that is the car's own
    /// is on its rear deck.
    #[test]
    fn every_kit_stands_as_its_file_has_it() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let (mut kits, mut spoilers) = (0, 0);
        for car in crate::car_body::UG1_CARS
            .iter()
            .chain(&crate::car_body::UG2_CARS)
            .chain(&crate::car_body::SUV_CARS)
        {
            let geometry = format!("../nfsu2/CARS/{car}/GEOMETRY.BIN");
            let textures = format!("../nfsu2/CARS/{car}/TEXTURES.BIN");
            let Ok(mut source) = CarSource::read(&geometry, &textures, &globalb, car) else {
                continue;
            };
            for slot in [BodySlot::Skirt, BodySlot::Widebody] {
                for index in 0..source.catalogue.options(slot).len() {
                    let mut body = Fitted::default();
                    body.choice[slot.index()] = index;
                    let asset = source.build(&body).expect("the build");
                    let Some((low, high)) = asset.slot_boxes[slot.index()] else {
                        assert_eq!(index, 0, "{car} {slot:?} {index} draws nothing");
                        continue;
                    };
                    let sides = [high[1], -low[1]];
                    assert!(
                        sides.iter().all(|side| (0.74..1.35).contains(side))
                            && high[0] - low[0] > 1.6
                            && low[2] > -0.25
                            && high[2] < 2.0,
                        "{car} {slot:?} {index}: {low:.2?} to {high:.2?}"
                    );
                    kits += 1;
                }
            }
            let stock = source.build(&Fitted::default()).expect("the build");
            if let Some((low, high)) = stock.slot_boxes[BodySlot::Spoiler.index()] {
                assert!(
                    high[0] < -1.2 && low[2] > 0.5,
                    "{car}: {low:.2?} to {high:.2?}"
                );
                spoilers += 1;
            }
        }
        assert!(kits > 700, "{kits}");
        assert_eq!(spoilers, 15);
    }

    /// Every car the player can own, with its name (the lists name two the
    /// disc does not hold).
    fn cars(globalb: &[u8]) -> Vec<(&'static str, CarSource)> {
        crate::car_body::UG1_CARS
            .iter()
            .chain(&crate::car_body::UG2_CARS)
            .chain(&crate::car_body::SUV_CARS)
            .filter(|car| std::path::Path::new(&format!("../nfsu2/CARS/{car}")).exists())
            .map(|car| (*car, source(globalb, car)))
            .collect()
    }

    /// Each piece of every option of every car is drawn at its row's A, not
    /// at the level of most triangles: B of the Skyline's COBRA has 252
    /// where A has 153.
    #[test]
    fn every_fitted_piece_is_its_rows_a() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let mut pieces = 0;
        for (car, source) in cars(&globalb) {
            for slot in BodySlot::ALL {
                for (index, option) in source.catalogue.options(slot).iter().enumerate() {
                    if option.folder.is_some() || slot == BodySlot::Widebody && index == 0 {
                        continue;
                    }
                    let mut body = Fitted::default();
                    body.choice[slot.index()] = index;
                    let drawn: Vec<u32> = chosen(&source, &body)
                        .iter()
                        .map(|&at| source.hashes[at])
                        .collect();
                    for piece in &option.pieces {
                        if piece[0] == 0 || !source.hashes.contains(&piece[0]) {
                            continue;
                        }
                        assert!(drawn.contains(&piece[0]), "{car} {slot:?} {}", option.label);
                        assert!(
                            piece[1..].iter().all(|below| *below == 0
                                || *below == piece[0]
                                || !drawn.contains(below)),
                            "{car} {slot:?} {}",
                            option.label
                        );
                        pieces += 1;
                    }
                }
            }
        }
        assert!(pieces > 3000, "{pieces}");
    }

    /// What opens and what glows, on every car: the engine and its bay, the
    /// hood's underside, both of a split hood's halves with theirs, and the
    /// lamps' lenses. The geometry clips a name at 27 letters, so on the
    /// Impreza, the Lancer, the Mustang GT and the Navigator the split hoods
    /// stayed whole, the undersides were not there and the styled lamps had
    /// no glow; and on every car the right half had no underside and the
    /// engine no bay.
    #[test]
    fn what_opens_and_glows_has_every_solid() {
        let Ok(globalb) = std::fs::read(GLOBALB) else {
            return;
        };
        let (mut unders, mut splits, mut lamps, mut bare) = (0, 0, 0, 0);
        for (car, mut source) in cars(&globalb) {
            // The solids with a run of a lens's material. Eighty styles or
            // so have none (every car's TOPAZ and HYDE), and no pack ships a
            // lit lamp's texture: such a lamp lights by its flares alone.
            let lenses: std::collections::HashSet<u32> = source
                .hashes
                .iter()
                .zip(&source.parts)
                .filter(|(_, part)| {
                    part.materials.iter().any(|run| {
                        source.materials.describe(run.shader.0, Grp::Headlight).0
                            == crate::car_materials::SurfaceClass::Lamp
                    })
                })
                .map(|(&hash, _)| hash)
                .collect();
            let faces: std::collections::HashMap<u32, usize> = source
                .hashes
                .iter()
                .zip(&source.parts)
                .map(|(&hash, part)| (hash, part.triangle_count()))
                .collect();
            let solid = |name: String| {
                faces
                    .get(&crate::car_parts_db::bstring_hash(&name))
                    .copied()
            };
            let hoods = source.catalogue.options(BodySlot::Hood).to_vec();
            let lamp_options = [BodySlot::Headlights, BodySlot::Taillights]
                .map(|slot| (slot, source.catalogue.options(slot).to_vec()));
            let mut fitted = |slot: BodySlot, index: usize| {
                let mut body = Fitted::default();
                body.choice[slot.index()] = index;
                source.build(&body).expect("the build")
            };
            let stock = fitted(BodySlot::Hood, 0);
            if let Some(under) = solid(format!("{car}_KIT00_HOOD_UNDER_A")) {
                let hood = solid(format!("{car}_KIT00_HOOD_A")).expect("a hood");
                assert_eq!(stock.hood_model.len(), hood + under, "{car}");
                unders += 1;
            }
            let engine: usize = ["ENGINE_A", "ENGINE_UNLIT_A"]
                .iter()
                .filter_map(|name| solid(format!("{car}_KIT00_{name}")))
                .sum();
            assert!(engine > 0 && stock.engine_model.len() == engine, "{car}");
            for (index, option) in hoods.iter().enumerate() {
                if option.split.is_none() {
                    continue;
                }
                let asset = fitted(BodySlot::Hood, index);
                assert!(asset.hood_split.is_some(), "{car} {}", option.label);
                let unders = &option.split.as_ref().expect("a split").under_solids;
                for (row, (model, under)) in [&asset.hood_model, &asset.hood_half_model]
                    .into_iter()
                    .zip(unders)
                    .enumerate()
                {
                    let half = faces.get(&option.pieces[row][0]).copied().unwrap_or(0);
                    let under = solid(under.clone().expect("an underside")).expect("held");
                    assert!(half > 0 && under > 0);
                    assert_eq!(model.len(), half + under, "{car} {} {row}", option.label);
                }
                splits += 1;
            }
            for (slot, options) in lamp_options {
                for (index, option) in options.iter().enumerate() {
                    let asset = fitted(slot, index);
                    let glow = match slot {
                        BodySlot::Headlights => &asset.headlight_model,
                        _ => &asset.brakelight_model,
                    };
                    let lens = option.pieces.iter().any(|lods| lenses.contains(&lods[0]));
                    assert_eq!(!glow.is_empty(), lens, "{car} {slot:?} {}", option.label);
                    bare += usize::from(!lens);
                    // A flare on each side.
                    let end = if slot == BodySlot::Headlights {
                        1.0
                    } else {
                        -1.0
                    };
                    for side in [1.0, -1.0] {
                        assert!(
                            asset.lamp_markers.iter().any(|marker| {
                                marker.position[0] * end > 0.5 && marker.position[1] * side > 0.2
                            }),
                            "{car} {slot:?} {} {side}",
                            option.label
                        );
                    }
                    lamps += 1;
                }
            }
        }
        println!("{unders} {splits} {lamps} {bare}");
        assert!(unders > 20 && splits > 100 && lamps > 700 && (60..120).contains(&bare));
    }
}
