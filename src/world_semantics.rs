#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ObjectFamily {
    Panorama,
    Sky,
    Terrain,
    Building,
    Prop,
    Sign,
    Vegetation,
    Wall,
    Animation,
    Other,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[repr(u8)]
pub enum WorldAlphaMode {
    // Ordinary world textures use binary alpha as a cutout, but continuous
    // alpha is an auxiliary material channel rather than literal opacity.
    OpaqueOrCutout = 0,
    Cutout = 1,
    Blend = 2,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[repr(u8)]
pub enum BodyCollisionRole {
    Structural = 0,
    Rail = 1,
    Prop = 2,
}

impl ObjectFamily {
    pub fn label(self) -> &'static str {
        match self {
            Self::Panorama => "PAN panorama",
            Self::Sky => "sky",
            Self::Terrain => "TRN terrain",
            Self::Building => "XB building",
            Self::Prop => "XO prop",
            Self::Sign => "XS sign",
            Self::Vegetation => "XT vegetation",
            Self::Wall => "XW wall",
            Self::Animation => "ANM animation",
            Self::Other => "other",
        }
    }
}

pub fn object_family(name: &str) -> ObjectFamily {
    let upper = name.trim().to_ascii_uppercase();

    // Region G's hills and skyline are `TRN_PANARAMA_AIRPORT` and
    // `TRN_PANARAMAB_01`, the data's spelling (item 90).
    if upper.starts_with("PAN_") || upper.contains("PANARAMA") || upper.contains("PANORAMA") {
        ObjectFamily::Panorama
    } else if upper == "SKYDOME" || upper.starts_with("SKY_") {
        ObjectFamily::Sky
    } else if upper.starts_with("TRN_") {
        ObjectFamily::Terrain
    } else if upper.starts_with("XB_") {
        ObjectFamily::Building
    } else if upper.starts_with("XO_") {
        ObjectFamily::Prop
    } else if upper.starts_with("XS_") {
        ObjectFamily::Sign
    } else if upper.starts_with("XT_") {
        ObjectFamily::Vegetation
    } else if upper.starts_with("XW_") {
        ObjectFamily::Wall
    } else if upper.starts_with("ANM_") {
        ObjectFamily::Animation
    } else {
        ObjectFamily::Other
    }
}

/// Panorama geometry that is worth drawing as a backdrop.
///
/// The `PAN_*` family is the distant city: 25 objects, 21,657 triangles, every
/// texture resolving. It has been discarded since the port began, which is why
/// the horizon is black.
///
/// Two exclusions. `SKYDOME` binds two hashes, `2414A01E` and `5FB8BCD1`, that
/// live in `TRACKS/LOC4DYNTEX.BIN`, a TPK whose index uses `0x33310003` where
/// the runtime's parser wants `0x33310004`; until that is decoded it would
/// render in the missing-material colour. And ten `PAN_*` objects carrying a
/// `_Z` marker are parked about a kilometre below the map, at z -986 to -551
/// against a world that spans -35 to 576, with grid-cell names like
/// `PAN_Hotels_Z_F99` and `PAN_Stadium_Z_E96`. Parked geometry is either
/// disabled or repositioned by something this runtime does not implement;
/// either way it is not scenery.
pub fn is_drawable_backdrop(name: &str) -> bool {
    if object_family(name) != ObjectFamily::Panorama {
        return false;
    }
    !name.to_ascii_uppercase().contains("_Z")
}

pub fn is_local_world_object(name: &str) -> bool {
    !matches!(
        object_family(name),
        ObjectFamily::Panorama | ObjectFamily::Sky
    )
}

/// Some supplemental scenery records package only distant backdrop materials
/// under a generic object name such as `Object01`.  They are not local world
/// geometry even though their object family alone cannot identify them.
/// Excluding only aggregates whose every material is explicitly panorama/LOD
/// keeps mixed and ordinary scenery available without region-specific hacks.
pub fn is_distant_lod_aggregate(
    object_name: &str,
    mesh_name: &str,
    texture_names: &[&str],
) -> bool {
    if object_family(object_name) != ObjectFamily::Other || texture_names.is_empty() {
        return false;
    }

    let generic_name = format!("{object_name} {mesh_name}").to_ascii_uppercase();
    let is_generic_container = generic_name.contains("OBJECT")
        || generic_name.contains("SCENERY")
        || generic_name.contains("MESH");
    is_generic_container
        && texture_names.iter().all(|name| {
            let upper = name.to_ascii_uppercase();
            [
                "PANORAMA",
                "PANARAMA",
                "SKYLINE",
                "TREELINE",
                "TREES_FENCES",
                "LOD_",
            ]
            .iter()
            .any(|marker| upper.contains(marker))
                || upper.ends_with("LOD")
                || upper.contains("ROADLOD")
        })
}

pub fn can_supply_drive_contact(name: &str) -> bool {
    if matches!(
        object_family(name),
        ObjectFamily::Panorama | ObjectFamily::Sky | ObjectFamily::Animation
    ) {
        return false;
    }

    let upper = name.to_ascii_uppercase();
    ![
        "CEILING",
        "SKY",
        "VISTA",
        "SPOTLIGHT",
        "LIGHTWALL",
        "SHOPBEAM",
    ]
    .iter()
    .any(|needle| upper.contains(needle))
}

/// Original scenery vehicles whose upper deck is intentionally part of the
/// free-roam driving space. This is an object family rule, not a coordinate or
/// instance exception: the trainyard uses the same flatbed solid repeatedly.
pub fn is_driveable_deck(name: &str) -> bool {
    name.to_ascii_uppercase().contains("TRAINFLATBED")
}

/// Only explicitly road-like material runs may be opened where visible chunk
/// partitions cross the free-roam route. Real tunnel and retaining walls stay.
pub fn is_route_opening_candidate(
    object_name: &str,
    mesh_name: &str,
    texture_name: Option<&str>,
) -> bool {
    let named = format!("{object_name} {mesh_name}").to_ascii_uppercase();
    let texture = texture_name.unwrap_or_default().to_ascii_uppercase();
    if [
        "WALL", "TUNNEL", "TUNROOF", "BRIDGE", "RAIL", "FENCE", "BARRIER",
    ]
    .iter()
    .any(|needle| named.contains(needle) || texture.contains(needle))
    {
        return false;
    }
    // Terrain chops often contain a temporary vertical cap at a streaming
    // boundary. It is only discarded later when that cap genuinely crosses
    // RoutesFreeRoam, so cliffs and retaining faces away from the route stay.
    if object_family(object_name) == ObjectFamily::Terrain {
        return true;
    }
    ["ROAD", "LANE", "INTERSECT", "SIDEWALK", "ASPHALT"]
        .iter()
        .any(|needle| texture.contains(needle))
        && ["ROAD", "TERRAIN", "INTERSECT"]
            .iter()
            .any(|needle| named.contains(needle))
}

/// Original doors, gates and drive-through shells may be closed scenery in an
/// unloaded event state. Keep them solid away from the route and open only at
/// a recorded route crossing over visible drive support.
pub fn is_route_conditional_furniture(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    [
        "DOOR",
        "GARAGE",
        "SHUTTER",
        "ROLLGATE",
        "SECURITYGATE",
        "WAREHOUSEDRIVE",
    ]
    .iter()
    .any(|needle| upper.contains(needle))
}

/// Names that mark an additive light effect rather than a surface.
///
/// Shared by [`world_alpha_mode`] and [`body_collision_role`] so a beam
/// cannot be drawn as an emitter and collided with as a wall at the same
/// time, which is exactly what happened in v29: the light cones stopped
/// rendering magenta because their textures finally resolved, and the only
/// thing that had been keeping them out of the collision world was the skip
/// for a Blend material with no texture. Resolving the texture re-armed 56
/// chassis contacts on one hanging light.
/// The bare `SFX_` prefix is deliberately not here, and neither is `NEON`.
///
/// `SFX_` says which pack a texture ships in, not that every surface using it
/// is additive. A traffic light's entire fixture binds
/// `SFX_TRAFFICLIGHTYELLOW`, so the prefix made the housing additive too: the
/// lights read as see-through and vanished completely when the emissive
/// master went to zero. `SFX_NEONBARB` is the race barrier's neon strip and
/// `XO_TrackBarrier_Player_00` uses it over the whole barrier, which would
/// make hundreds of solid barriers per region transparent.
///
/// What is left names an effect outright. The light cones and beams that
/// prompted the prefix in the first place are covered by
/// [`LIGHT_EFFECT_MATERIAL_HASHES`] regardless of their name.
/// `BEAM` alone is not here either: `ARC_A_CROSSBEAM_GR` is a hanging light's
/// structural crossbeam and has to keep stopping the car.
const EFFECT_NAME_NEEDLES: [&str; 7] = [
    "LIGHT_BEAM",
    "SHOPBEAM",
    "GLOW",
    "FLARE",
    "CORONA",
    "SPOTLIGHT",
    // The stadium's spotlight beams (`XO_Spotstadium_1a_fun`, 16 triangles,
    // the cone alone): run 0151's three walls on the drift track, reaching
    // from the lamps at 117 m down to the field. Its texture (`FFDBA2DF`)
    // is the generators' and a construction piece's too, so the name.
    "SPOTSTADIUM",
];

/// Whether an already-uppercased object/mesh/texture name is a light effect.
pub fn is_light_effect(combined_uppercase: &str) -> bool {
    EFFECT_NAME_NEEDLES
        .iter()
        .any(|needle| combined_uppercase.contains(needle))
}

/// Material hashes that are light cones and beams, identified by where they
/// are bound rather than by a texture name.
///
/// The name test cannot see these, because no pack in the install carries
/// them: they are among the handful of hashes that resolve nowhere, so the
/// material has no name to match and renders in the missing-material colour.
/// Measured across seven regions spanning the map, these two are bound to
/// nineteen light-fixture families — `XO_HangingLight`, `XO_SteelMillLightA`,
/// `XO_LightPoleB/D/F/G`, `XO_MegaLightA/D`, `XO_SecurityLiteA`,
/// `XO_SpotlightA_Beam*`, `XO_ShopBeam_*` and seven `XO_TreeSpotlight*`
/// colours — and to nothing else at all.
///
/// The distinction matters within a single fixture: a hanging light's
/// crossbeam (`ARC_A_CROSSBEAM_GR`) and pole (`ARC_LI_STPL02`) resolve
/// normally and stay solid, while the two cone faces beneath them do not.
/// Keying on the object name would take the whole lamp post out of the world.
const LIGHT_EFFECT_MATERIAL_HASHES: [u32; 2] = [0x2E95_CE7C, 0x2E95_CE7D];

/// Whether a material is a light cone or beam, by texture name or by hash.
pub fn is_light_effect_material(combined_uppercase: &str, texture_hash: u32) -> bool {
    is_light_effect(combined_uppercase) || LIGHT_EFFECT_MATERIAL_HASHES.contains(&texture_hash)
}

/// As [`body_collision_role`], but also given the material's texture hash.
///
/// Runtime callers use this one. The name-only form remains for callers that
/// genuinely have only a name.
pub fn body_collision_role_for_material(
    object_name: &str,
    mesh_name: &str,
    texture_name: Option<&str>,
    texture_hash: u32,
) -> Option<BodyCollisionRole> {
    if LIGHT_EFFECT_MATERIAL_HASHES.contains(&texture_hash) {
        return None;
    }
    body_collision_role(object_name, mesh_name, texture_name)
}

/// As [`world_alpha_mode`], but also given the material's texture hash.
pub fn world_alpha_mode_for_material(
    object_name: &str,
    mesh_name: &str,
    texture_name: Option<&str>,
    texture_hash: u32,
    shader: u32,
    flags: u32,
    texture_evidence: TextureAlphaEvidence,
) -> WorldAlphaMode {
    if LIGHT_EFFECT_MATERIAL_HASHES.contains(&texture_hash) {
        return WorldAlphaMode::Blend;
    }
    let named = world_alpha_mode(object_name, mesh_name, texture_name, shader, flags);
    match (named, texture_evidence) {
        // The name proposed a cutout and the texture has no holes to cut.
        (WorldAlphaMode::Cutout, TextureAlphaEvidence::ProvedOpaque) => {
            WorldAlphaMode::OpaqueOrCutout
        }
        // The name never thought to propose one and the texture is a mask.
        // `OpaqueOrCutout` forces alpha to 255 on upload, so leaving these
        // alone fills a crane's lattice, a scaffold's bracing and a wire
        // fence's mesh with solid black.
        (WorldAlphaMode::OpaqueOrCutout, TextureAlphaEvidence::ProvedPunchThrough) => {
            WorldAlphaMode::Cutout
        }
        _ => named,
    }
}

/// A texture's own pack bytes, which the original draws a material by
/// (`0x5BCC30`, research `tools/research-run41-42/LIGHTS.md` 1.1): the blend
/// `+0x56` and the alpha test `+0x55`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PackBlend {
    pub blend: u8,
    pub alpha_test: u8,
}

impl PackBlend {
    /// The runtime's pass for it:
    ///
    /// - blend 2 is added (SRCALPHA/ONE in the original, no fog, no depth
    ///   write): the Blend pass;
    /// - blend 1 (and 3 and 4, which the same state takes) is drawn over at
    ///   the texture's alpha with no depth write: the runtime's cutout pass,
    ///   which blends, does not discard and writes no depth, with the alpha
    ///   kept;
    /// - blend 0 with the alpha test on is a true cutout, at 95/255 in the
    ///   original;
    /// - blend 0 otherwise is opaque.
    ///
    /// Over the map the runtime's name rules drew 94 blend 2 textures opaque
    /// or as cutouts (36,070 triangles: the neon, the lit windows, the
    /// spots), 45 blend 1 textures opaque (the banner, the lamp posts'
    /// glass), and one opaque metal added; for blend 0 they already agreed
    /// with the test byte.
    pub fn alpha_mode(self) -> WorldAlphaMode {
        match self.blend {
            2 => WorldAlphaMode::Blend,
            1 | 3 | 4 => WorldAlphaMode::Cutout,
            _ if self.alpha_test == 1 => WorldAlphaMode::Cutout,
            _ => WorldAlphaMode::OpaqueOrCutout,
        }
    }
}

/// The world's textures whose pack blend byte is 1, 3 or 4 (`+0x56`), which
/// [`PackBlend::alpha_mode`] sends to the cutout pass: the original draws
/// every one of them with no depth write (`0x5BCC30`: `ZWRITEENABLE` 0 for
/// a blend byte other than 0, `0x5BCD79`, `0x5BCD86`), which the port's
/// cutout pass, writing depth since item 172 for the true cutouts, did not,
/// so a translucent panel hid the additive layers behind it (item 198: a
/// race barrier's chevrons). Every region's, by `alphacensus`'s
/// TRANSLUCENT list (2026-11-08), and out of `InGameCommon.bun`, which the
/// census does not walk, the race barriers' two panels and the start line's
/// paint (`worldsweep textures`, 2026-12-26), sorted for the search; the cooked batches do not
/// keep the byte, so the table stands in for a recook.
pub const TRANSLUCENT_TEXTURES: [u32; 56] = [
    0x0DE3_9984, // SFX_SMOKE_B_CS (GLOBAL/InGameCommon.bun, the race barriers' panel; item 198)
    0x0FEF_89A3, // SGN_THEREGALLE
    0x1B9B_7380, // ARC_GLASSBLUEWIN_B_ALPH
    0x1D5C_E492, // SGN_COOPERFIELD
    0x2F6D_BD95, // SGN_ALECIAISAAC_NEON
    0x3140_3F6D, // ARC_BLDING_E_F
    0x3405_A420, // OBJ_FENCE_CHNLINK
    0x3434_88C2, // ARC_STADIUMSCOREBOARD01
    0x394E_686B, // SGN_CLOCKGLOW
    0x3AEC_E8FF, // ARC_NEONRED
    0x438C_C032, // ARC_GLASSAWNING
    0x43F4_01A2, // OBJ_DYNO_ENGINE02_VC
    0x46ED_7488, // ARC_BUILD_05
    0x4A58_71B5, // ADS_BURGERKING_SFRONT_B
    0x4C65_F124, // OBJ_BANDEROLLE_A_SA
    0x5029_715F, // SGN_GEMINI
    0x5429_838C, // SGN_HOTEL_VERONA
    0x5ED7_4102, // TRN_CITYGRIDB_DM_
    0x65C0_77D3, // ARC_WINDGLASSA_GL
    0x660F_9F30, // SGN_VICTORF_LB
    0x6B09_8DF4, // TRN_WATERFALL_A
    0x7465_8A5B, // ARC_WIND_STORELIT
    0x7815_2C3D, // SGN_CONVCENTER
    0x7A6F_8C82, // ORG_BUSHJUNIPER_A_AAL
    0x7A82_7E8F, // SGN_MORGANINN
    0x817D_2B0B, // SGN_WORLDTRAVEL_NEON
    0x8687_B0E9, // SGN_THEMARQUIS
    0x8766_0ED4, // ARC_OFFICEMYLARPANELS_A
    0x8BC3_1481, // ARC_CLOCK_02
    0x8BC3_1482, // ARC_CLOCK_03
    0x8EA0_D217, // SGN_OBSERVATORY_B_AP
    0x924F_3BF4, // TRN_CITYGRIDC
    0x944F_4C9C, // OBJ_TRACKBARRIERB_B_BC (GLOBAL/InGameCommon.bun, a race barrier's panel)
    0x96D3_5495, // STARTLINE (GLOBAL/InGameCommon.bun, the paint on the road)
    0x9881_33FF, // ARC_NEONBASE
    0x9881_630C, // ARC_NEONBLUE
    0x9ACA_63C0, // RDP_AIRPORT_SKIDS_KT
    0x9E63_3EA5, // ARC_FENCEWALL
    0xA907_0439, // TRN_SHADOWA
    0xA90B_4595, // ARC_NEONGREEN
    0xA919_722F, // ARC_GHOUSEBLDING_01
    0xA91E_D97B, // SGN_THEMARQUISHILITES
    0xBC49_2695, // SGN_MEGALOWNEON_RB
    0xC16F_F0BD, // ARC_BESTBUY_WINDOWS_LV
    0xC3B7_B2D2, // SGN_WOLGRAMS
    0xC469_E309, // TRN_OCEANA_DM
    0xC841_D7AB, // TRN_WATERFALL_A_LL
    0xD151_2FEB, // ARC_STADIUMBRIDGE01_GL
    0xDE21_8D6B, // ARC_UC_TOP_LB
    0xE472_A060, // SGN_AVERSONHOTEL
    0xE69D_4349, // ARC_NEONSTRIPS
    0xED4C_55C0, // ARC_LADDER
    0xEFC7_DA79, // SGN_SHOP_AMYS
    0xF411_1523, // ANM_BLD_LIGHT
    0xF5BD_D75E, // ARC_STADIUMSCAFFOLDING0
    0xFB63_A3BA, // OBJ_LAMPOSTA
];

/// A texture the cutout pass draws with no depth write
/// ([`TRANSLUCENT_TEXTURES`]).
pub fn translucent_texture(hash: u32) -> bool {
    TRANSLUCENT_TEXTURES.binary_search(&hash).is_ok()
}

/// The same for a texture with its pack's blend byte at hand: the byte
/// where the pack gave one, the table for a texture out of the cook, whose
/// byte is 0. The table alone is the city's: none of the shop sets' thirty
/// is in it, and `ARC_LI_STWN10_L` is blend 1 in the showroom's pack and
/// blend 2 in the city's.
pub fn draws_translucent(hash: u32, blend: u8) -> bool {
    matches!(blend, 1 | 3 | 4) || translucent_texture(hash)
}

/// The pass for a material whose texture resolved: its pack's bytes decide,
/// as they do in the original. A texture that resolved nowhere keeps the
/// name rules of [`world_alpha_mode_for_material`].
#[allow(clippy::too_many_arguments)]
pub fn world_alpha_mode_for_texture(
    object_name: &str,
    mesh_name: &str,
    texture_name: Option<&str>,
    texture_hash: u32,
    shader: u32,
    flags: u32,
    texture_evidence: TextureAlphaEvidence,
    pack: Option<PackBlend>,
) -> WorldAlphaMode {
    match pack {
        Some(pack) => pack.alpha_mode(),
        None => world_alpha_mode_for_material(
            object_name,
            mesh_name,
            texture_name,
            texture_hash,
            shader,
            flags,
            texture_evidence,
        ),
    }
}

/// What the material's own texture says about whether it can be a cutout.
///
/// The name needles above are a proposal, not a finding. Measured over all 368
/// records, 36.0% of the world's triangles classify as cutout and **51.7% of
/// those bind a texture that cannot produce a single non-opaque texel**: every
/// `XO_StreetLight*` in Bayview, because `STREET` contains `TREE`; the condo
/// walls, because their texture is `ARC_RES_STNFENCE_01`; the brick boundary
/// fences that §v29 believed it had already excused; and on the `XT_` family,
/// every trunk, bark, planter and concrete hedge base.
///
/// That is not cosmetic. The cutout pass draws with depth write disabled, so
/// 577,265 triangles of solid scenery stopped occluding anything, including
/// their own back faces - the reported see-through lamp posts and the hedge
/// you can look inside and watch the texture run backwards.
///
/// It overrides in both directions, but only on proof. A texture that did not
/// resolve proves nothing, and a texture whose alpha takes intermediate values
/// is carrying a material channel rather than an outline: `ARC_FACTORYBRICK_01`
/// is continuous across solid brick, which is the wall v29 could see through.
/// Both of those keep the name's answer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextureAlphaEvidence {
    /// No upload path this texture can take produces a texel below full
    /// opacity.
    ProvedOpaque,
    /// Alpha is a mask: effectively every texel is either clear or solid.
    ProvedPunchThrough,
    /// Alpha is continuous, or the texture did not resolve at all.
    Unproven,
}

impl TextureAlphaEvidence {
    /// The decoded texture's [`TextureAlphaShape`], or `None` when the
    /// material's texture hash resolved nowhere.
    ///
    /// [`TextureAlphaShape`]: crate::world_texture_decode::TextureAlphaShape
    pub fn from_shape(shape: Option<crate::world_texture_decode::TextureAlphaShape>) -> Self {
        use crate::world_texture_decode::TextureAlphaShape;
        match shape {
            Some(TextureAlphaShape::Opaque) => Self::ProvedOpaque,
            Some(TextureAlphaShape::PunchThrough) => Self::ProvedPunchThrough,
            Some(TextureAlphaShape::Continuous) | None => Self::Unproven,
        }
    }
}

/// Classifies visible geometry that may participate in chassis collision.
/// Names are used as semantic families rather than per-instance exceptions;
/// triangle orientation and volume are still decided by the caller.
///
/// Runtime callers want [`body_collision_role_for_material`], which also sees
/// the material hash.
pub fn body_collision_role(
    object_name: &str,
    mesh_name: &str,
    texture_name: Option<&str>,
) -> Option<BodyCollisionRole> {
    let combined = format!(
        "{} {} {}",
        object_name,
        mesh_name,
        texture_name.unwrap_or_default(),
    )
    .to_ascii_uppercase();
    let named = format!("{object_name} {mesh_name}").to_ascii_uppercase();

    // An emitter is not a surface, whether or not its texture was found.
    if is_light_effect(&combined) {
        return None;
    }

    // Neither is the horizon. Until v41 nothing here needed to say so, because
    // `is_local_world_object` kept the panorama out of the region builders
    // entirely; now that it is admitted for drawing, this is the only thing
    // standing between the car and the distant city.
    if matches!(
        object_family(object_name),
        ObjectFamily::Panorama | ObjectFamily::Sky
    ) {
        return None;
    }

    // A neon sign is a light, and does not stop a car.
    //
    // Run 0033's invisible wall: the car was stopped dead twice in the
    // middle of the road at (-489.5, -889.0) by triangle 113850 of
    // `XB_HarborA_Neon_1a_LL_00`, `kind visual one_sided 1`, with nothing
    // drawn where the wall was. Cycling SURFACES, COLLISION and PHANTOM
    // showed nothing, because the geometry is a thin one-sided billboard.
    //
    // This is keyed on the **object** name, not the combined name, and
    // deliberately not added to `EFFECT_NAME_NEEDLES`. `SFX_NEONBARB` is a
    // texture the race barrier `XO_TrackBarrier_Player_00` wears over its
    // whole length; a `NEON` needle tested against the texture would make
    // hundreds of solid barriers per region both transparent and
    // pass-through. An object called `..._Neon_...` is the sign itself.
    if object_name.to_ascii_uppercase().contains("NEON") {
        return None;
    }

    // A cat's eye is a road stud, not an obstacle. Run 0133 mark 2 ("Hit
    // somethin invisible"): on record 40's hill road at 146 km/h, all four
    // wheels off over a crest, the chassis met `XO_CatsEyeOrange_1a_00`,
    // 0.19 m over the road at (-2123.4, 1972.4), lost 26 km/h and was thrown
    // into the fence, landing rolled 42 degrees: a face over 0.18 m stands as
    // a wall to a car with no wheel down. The original's collision has no
    // wall within 4 m of it (`groundprobe --walls`). Keyed on the object
    // name, as the neon is: `SFX_CATSEYE_A` is also the texture of the
    // guardrails' reflectors, and the guardrails stand.
    if object_name.to_ascii_uppercase().contains("CATSEYE") {
        return None;
    }
    // Nor is a runway light (run 0153 marks 1 and 2, the airport's URL
    // track: "These cat eyes needs to be coded to be drivethrhable"): each
    // `XO_RunwayLight*` stands 0.6 m over the tarmac and stopped the car,
    // and the original's collision has no wall within 3 m of either.
    if object_name.to_ascii_uppercase().contains("RUNWAYLIGHT") {
        return None;
    }

    // Which road furniture breaks is not decided here. Until v51 it was: every
    // sign and a list of names (cones, bins, barrels, barriers) passed
    // through, and that list disagreed with the original in both directions.
    // The original keeps its own, the `SMOKEABLE` scenery group, and names
    // instances rather than objects; `region_cook` applies it per instance
    // (`scenery_groups`). Of what the names got wrong: `XO_GarbageBinA/B/C`
    // and `XO_IP_Garbagecan` do not break and passed through, benches, patio
    // furniture and the swinging `XO_FenceF` gates do break and stood, and a
    // billboard's post (`XS_PerformanceShop`) passed through with every other
    // sign. So a sign is a prop like any other here, and a caller without the
    // group sees every breakable prop as solid.

    // Light *fixtures* are not here. Lamp posts, light poles, traffic lights,
    // stadium and construction lights were pass-through by name from the
    // first runtime until v51, which also took the pole out from under every
    // cone the hash rule below already removes. The original disagrees on
    // both counts: `SMOKEABLE`, its list of props that break when hit
    // (`L4RA.BUN` group chunk `0x34108`, see `scenerygroups`), holds 601
    // instances and not one light of any kind among ~5,000 placed, and its
    // own collision stands a hexagonal prism at each lamp post (`0x121A` in
    // `0x34134`, see `origwalls`). Run 0035 stopped inside medians
    // and corner islands with a lamp post standing in them.
    if [
        "SPOTLIGHT",
        "LIGHTWALL",
        "SHOPBEAM",
        "LIGHTSOURCE",
        "GLOW",
        "FLARE",
        "LENS",
        "CORONA",
        "VISTA",
        "SKYDOME",
        "WATER",
        "FOAM",
        "SPRAY",
    ]
    .iter()
    .any(|needle| combined.contains(needle))
    {
        return None;
    }

    if [
        "RAIL", "FENCE", "BARRIER", "GUARD", "GATE", "BOLLARD", "CURB",
    ]
    .iter()
    .any(|needle| named.contains(needle))
    {
        return Some(BodyCollisionRole::Rail);
    }

    match object_family(object_name) {
        ObjectFamily::Terrain | ObjectFamily::Building | ObjectFamily::Wall => {
            Some(BodyCollisionRole::Structural)
        }
        // XO is the original physical-prop family and XS its signs. What breaks
        // among them is the `SMOKEABLE` group's to say, per instance, so here
        // they all stand.
        ObjectFamily::Prop | ObjectFamily::Sign => Some(BodyCollisionRole::Prop),
        ObjectFamily::Vegetation => {
            let texture = texture_name.unwrap_or_default().to_ascii_uppercase();
            let is_tree = ["TREE", "PALM"].iter().any(|needle| named.contains(needle));
            let is_boundary = ["HEDGE", "PERGOLA", "GAZEBO"]
                .iter()
                .any(|needle| named.contains(needle));
            let is_trunk = ["TRUNK", "BARK", "WOOD"]
                .iter()
                .any(|needle| texture.contains(needle));
            let is_foliage = ["LEAF", "FOLIAGE", "BRANCH", "BUSH", "SHRUB"]
                .iter()
                .any(|needle| texture.contains(needle));
            // What the plant stands in. The living textures the vegetation
            // family binds are `ORG_`; the planter's pot (`OBJ_PLANTERGREY`),
            // a palm bed's granite wall (`ARC_GRANNITWALL`) and a hedge's
            // concrete base (`ARK_WALLCONBASE`) carry the architecture and
            // object prefixes, and all passed through until run 0036 marked
            // two of them. The original has walls of its own around them
            // (`0x1200` in `0x34134`).
            let is_built = ["OBJ_", "ARC_", "ARK_", "WAL_"]
                .iter()
                .any(|prefix| texture.starts_with(prefix));
            ((((is_tree && is_trunk) || is_boundary) && !is_foliage) || is_built)
                .then_some(BodyCollisionRole::Prop)
        }
        // A number of static scenery definitions use generic names instead of
        // the documented XB/XW families. Distant generic LOD aggregates are
        // removed by `is_distant_lod_aggregate` before this classifier runs;
        // the remaining opaque/cutout geometry is safer as static structure
        // than as an unexplained hole through a building corner.
        ObjectFamily::Other => Some(BodyCollisionRole::Structural),
        _ => None,
    }
}

pub fn can_supply_body_collision(name: &str) -> bool {
    body_collision_role(name, "", None).is_some()
}

pub fn is_race_event_object(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper.starts_with("ZPM_") && upper.contains("STARTFIN")
}

pub fn world_alpha_mode(
    object_name: &str,
    mesh_name: &str,
    texture_name: Option<&str>,
    shader: u32,
    flags: u32,
) -> WorldAlphaMode {
    let texture = texture_name.unwrap_or_default().to_ascii_uppercase();
    let object_mesh = format!("{object_name} {mesh_name}").to_ascii_uppercase();
    let combined = format!("{object_mesh} {texture}");

    // These names identify actual additive/translucent world effects. The
    // material shader field is only 0/0xFF in the measured road/scenery runs,
    // so it cannot distinguish ordinary diffuse alpha from effects by itself.
    if is_light_effect(&combined) {
        return WorldAlphaMode::Blend;
    }

    // Masonry is never a cutout, whatever the object is called.
    //
    // `FENCE` in an object name used to be enough, and Bayview's boundary
    // walls are named for the job they do rather than what they are made of:
    // `XW_FDBrick4MFenceB_1a_BS_00` is four metres of solid brick with
    // twenty-four vertical faces. Alpha-testing it punched holes wherever the
    // brick texture's alpha channel carried something that was not opacity,
    // which is the reported "I can see outlines through the brick fences".
    let masonry = [
        "BRICK",
        "CONCRETE",
        "CEMENT",
        "STUCCO",
        "MASONRY",
        "CINDER",
        "STONEWALL",
    ]
    .iter()
    .any(|needle| texture.contains(needle));

    if !masonry
        && (matches!(object_family(object_name), ObjectFamily::Vegetation)
            || [
                "CHAINLINK",
                "FENCE",
                "GRATE",
                "LEAF",
                "TREE",
                "BUSH",
                "SHRUB",
                "PLANT",
                "PALM",
            ]
            .iter()
            .any(|needle| combined.contains(needle)))
    {
        return WorldAlphaMode::Cutout;
    }

    // 0x40 consistently marks structural terrain/road runs in the world
    // census. Those runs must never become translucent merely because their
    // DXT alpha channel contains a road mask. Keep the raw fields in the
    // signature so newly decoded categories can be added without ID lists.
    let _structural_surface = flags & 0x40 != 0 || shader == 0;
    WorldAlphaMode::OpaqueOrCutout
}

pub fn bounds_xy(min: [f32; 3], max: [f32; 3]) -> Option<([f32; 2], [f32; 2])> {
    if !min.iter().chain(max.iter()).all(|value| value.is_finite()) {
        return None;
    }

    Some((
        [min[0].min(max[0]), min[1].min(max[1])],
        [min[0].max(max[0]), min[1].max(max[1])],
    ))
}

pub fn bounds_intersect(a: ([f32; 2], [f32; 2]), b: ([f32; 2], [f32; 2])) -> bool {
    a.1[0] >= b.0[0] && b.1[0] >= a.0[0] && a.1[1] >= b.0[1] && b.1[1] >= a.0[1]
}

/// The authored hue of an additive material, taken from the solid's own vertex
/// colours and returned as `0x00RRGGBB`.
///
/// NFSU2 marks the shops in free roam with coloured beams, and every one of
/// them binds the same greyscale `SFX_LIGHT_BEAMA` texture. The colour is not
/// in the artwork; it is in the vertex colours of the beam mesh, which a
/// textured draw throws away. Measured over the whole map, one colour per
/// shop family:
///
/// | Object | Vertex colour | Reads as |
/// |---|---|---|
/// | `XO_ShopBeam_GRAPHICS` | `FF3F0000` | red |
/// | `XO_ShopBeam_BODY` | `FF003D00` | green |
/// | `XO_ShopBeam_PERFORMANCE` | `FF001757` | blue |
/// | `XO_ShopBeam_SPECIALTIES` | `FF333300` | yellow |
/// | `XO_ShopBeam_GARAGE` | `FF28004A` | purple |
/// | `XO_ShopBeam_CARLOT` | `FF055656` | cyan |
///
/// Read as `0xAARRGGBB` those are the paint, body and performance colours the
/// game is remembered for, which is also what fixes the channel order: the
/// reverse reading swaps red and blue and contradicts it.
///
/// The magnitudes are 16-25% of full, so using them directly would leave every
/// emitter nearly invisible under the additive pass. The hue is taken and the
/// level is left to the emissive master, which is already tuned on hardware.
/// Channel-wise maximum rather than an average, because a beam mesh shades
/// from its bright end to its dim one and the bright end is the colour.
///
/// *Superseded 2026-09-25* for the cook by [`mean_colour`]: the original
/// adds `sat(2 tex vc)`, the mesh's own colour doubled, not a normalised hue
/// under a master (`tools/research-run41-42/LIGHTS.md` 1.1).
pub fn emissive_hue(colours: impl IntoIterator<Item = u32>) -> u32 {
    let mut peak = [0u8; 3];
    for colour in colours {
        let bytes = colour.to_be_bytes();
        for channel in 0..3 {
            peak[channel] = peak[channel].max(bytes[channel + 1]);
        }
    }
    let brightest = peak.iter().copied().max().unwrap_or(0);
    if brightest == 0 {
        // No authored colour, or an authored black. Either way the emitter
        // keeps whatever the master gives it rather than disappearing.
        return 0x00FF_FFFF;
    }
    let scale = |channel: u8| -> u32 { ((channel as u32 * 255) / brightest as u32).min(255) };
    (scale(peak[0]) << 16) | (scale(peak[1]) << 8) | scale(peak[2])
}

/// The mean of a mesh's vertex colours, `0x00RRGGBB` out of `0xAARRGGBB`:
/// the colour an added material is drawn in, which the original's shaders
/// double (`sat(2 tex vc)`). An authored black stays black, since the
/// original adds nothing for it; a mesh with no vertices gives white.
///
/// The vertex alpha, which the original multiplies into the texture's
/// (`a = tex.a vc.a`), is left out: `alphacensus` finds it 255 under 98% of
/// the blended triangles and 190 to 247 under the rest, the distant `PAN_`
/// flare mist and one fountain's neon.
pub fn mean_colour(colours: impl IntoIterator<Item = u32>) -> u32 {
    let mut sum = [0u64; 3];
    let mut count = 0u64;
    for colour in colours {
        let bytes = colour.to_be_bytes();
        for channel in 0..3 {
            sum[channel] += u64::from(bytes[channel + 1]);
        }
        count += 1;
    }
    if count == 0 {
        return 0x00FF_FFFF;
    }
    let mean = |channel: usize| ((sum[channel] + count / 2) / count) as u32;
    (mean(0) << 16) | (mean(1) << 8) | mean(2)
}

/// **Authored, not canon**: the scale on the player's garage beam's colour
/// (`XO_ShopBeam_GARAGE`), so it reads as bright as the other shops' beams.
///
/// Every shop beam is the same mesh, texture and pass, and only the vertex
/// colour tells the families apart (`tools/research-run43/SHOPS.md` 1.1);
/// no code tints them. The garage's purple, a mean of (46, 0, 80), has a
/// Rec. 709 luma of 15.6 against 43.8 for the other five families' mean and
/// 47.9 for the green body shop beam run 0043's mark 6 liked; mark 1 found
/// it "not opaque enough". The ruling: if the original's value was all
/// there is, the pink is to match the other shops in its own hue: 2.82
/// brings its luma to the others' mean, (130, 0, 226). The road's sheen under
/// it is the road reflection (item 57), not this.
pub const GARAGE_BEAM_SCALE: f32 = 2.82;

/// The colour an added material is drawn in: its mesh's mean colour
/// ([`mean_colour`]), and the garage beam's brought up by
/// [`GARAGE_BEAM_SCALE`].
pub fn added_tint(object_name: &str, mean: u32) -> u32 {
    if !object_name
        .to_ascii_uppercase()
        .starts_with("XO_SHOPBEAM_GARAGE")
    {
        return mean;
    }
    let scale = |shift: u32| -> u32 {
        let channel = ((mean >> shift) & 0xFF) as f32 * GARAGE_BEAM_SCALE;
        (channel.round() as u32).min(255) << shift
    };
    scale(16) | scale(8) | scale(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The translucent table is sorted with no repeats (its search needs
    /// it), holds the barrier's panel, and its hashes are the names' own.
    #[test]
    fn the_translucent_textures_are_sorted_and_named() {
        assert!(TRANSLUCENT_TEXTURES
            .windows(2)
            .all(|pair| pair[0] < pair[1]));
        // `SFX_SMOKE_B_CS` and `OBJ_FENCE_CHNLINK` in, `SFX_NEONBARB`
        // (blend 2) out, by their names' `bStringHash`.
        assert!(translucent_texture(0x0DE3_9984));
        assert!(translucent_texture(0x3405_A420));
        assert!(!translucent_texture(0x1E23_2D56));
    }

    /// Only the garage's beam is brought up, and in its own hue.
    #[test]
    fn the_garage_beam_matches_the_other_shops() {
        assert_eq!(
            added_tint("XO_ShopBeam_GARAGE_1a_RR_00", 0x002E_0050),
            0x0082_00E2
        );
        assert_eq!(
            added_tint("XO_ShopBeam_BODY_1a_RR_00", 0x0000_4300),
            0x0000_4300
        );
        assert_eq!(
            added_tint("XO_SpotlightA_1a_RR_00", 0x0060_5040),
            0x0060_5040
        );
        // Held to a byte.
        assert_eq!(
            added_tint("XO_SHOPBEAM_GARAGE_1B", 0x00FF_0000),
            0x00FF_0000
        );
    }

    /// The pack's bytes decide the pass, as `0x5BCC30` does.
    #[test]
    fn the_pack_bytes_pick_the_pass() {
        let pass = |blend, alpha_test| PackBlend { blend, alpha_test }.alpha_mode();
        assert_eq!(pass(2, 2), WorldAlphaMode::Blend);
        assert_eq!(pass(2, 0), WorldAlphaMode::Blend);
        assert_eq!(pass(1, 2), WorldAlphaMode::Cutout);
        assert_eq!(pass(0, 1), WorldAlphaMode::Cutout);
        assert_eq!(pass(0, 2), WorldAlphaMode::OpaqueOrCutout);
        assert_eq!(pass(0, 0), WorldAlphaMode::OpaqueOrCutout);
        // A resolved texture's bytes overrule the names: a spotlight's
        // housing metal is opaque, a neon sign is added.
        let evidence = TextureAlphaEvidence::Unproven;
        assert_eq!(
            world_alpha_mode_for_texture(
                "XO_TreeSpotlightB_1a_00",
                "",
                Some("ARC_RJB_BLKSHNYMETL"),
                0,
                0,
                0,
                evidence,
                Some(PackBlend {
                    blend: 0,
                    alpha_test: 0
                }),
            ),
            WorldAlphaMode::OpaqueOrCutout
        );
        assert_eq!(
            world_alpha_mode_for_texture(
                "XO_TreeSpotlightB_1a_00",
                "",
                Some("ARC_RJB_BLKSHNYMETL"),
                0,
                0,
                0,
                evidence,
                None,
            ),
            WorldAlphaMode::Blend,
            "unresolved, the name rules still answer"
        );
    }

    #[test]
    fn a_glow_keeps_its_mesh_colour() {
        // The shop beams' authored colours, dim as authored.
        assert_eq!(mean_colour([0xFF3F_0000, 0xFF3F_0000]), 0x003F_0000);
        assert_eq!(mean_colour([0xFF00_0000, 0xFF20_4060]), 0x0010_2030);
        assert_eq!(mean_colour(std::iter::empty()), 0x00FF_FFFF);
    }

    #[test]
    fn recognizes_original_object_families() {
        assert_eq!(object_family("PAN_Hotels"), ObjectFamily::Panorama);
        assert_eq!(object_family("SKYDOME"), ObjectFamily::Sky);
        assert_eq!(
            object_family("TRN_CS_ROADA_CHOP_N11_R0"),
            ObjectFamily::Terrain
        );
        assert_eq!(object_family("XB_OLDTOWN_THEATRE"), ObjectFamily::Building);
        assert_eq!(object_family("XO_TRACKBARRIER"), ObjectFamily::Prop);
    }

    #[test]
    fn panoramas_and_ceiling_helpers_do_not_supply_ground() {
        assert!(!is_local_world_object("PAN_SkylineLandmarks"));
        assert!(!can_supply_drive_contact("PAN_IndustrialNorthBridge_CHOP_"));
        assert!(!can_supply_drive_contact("TRN_CS_CeilingsA_NRND_CHOP_E17_"));
        assert!(can_supply_drive_contact("TRN_CS_ROADA_CHOP_N11_R0"));
        assert!(is_race_event_object("ZPM_4105_FW_StartFinGraphic"));
        assert!(!is_race_event_object("XO_FreewaySign_1a_00"));
    }

    #[test]
    fn generic_distant_lod_bundles_do_not_become_local_scenery() {
        assert!(is_distant_lod_aggregate(
            "Object01",
            "OBJECT01",
            &[
                "ARC_PANARAMABUILDINGSC_",
                "TRN_COASTROADLOD_A_DM",
                "TRN_TREELINEA_DM",
                "TRN_TREES_FENCES_LOD_A_",
            ],
        ));
        assert!(!is_distant_lod_aggregate(
            "Object01",
            "OBJECT01",
            &["TRN_COASTROADLOD_A_DM", "RDP_LANEA_YS_AA_KT"],
        ));
        assert!(!is_distant_lod_aggregate(
            "TRN_CS_ROADA_CHOP_D24_R0",
            "TRN_CS_ROADA_CHOP_D24_R0",
            &["RDP_ROADSTRIP_MC"],
        ));
    }

    #[test]
    fn body_collision_uses_structural_families() {
        assert!(can_supply_body_collision("TRN_CN_TerrainA_CHOP_G17_R2"));
        assert!(can_supply_body_collision("XB_OLDTOWN_THEATRE"));
        assert!(can_supply_body_collision("XO_FreewayBarrier_1a_00"));
        // A sign stands unless the original lists the instance as breakable.
        assert!(can_supply_body_collision("XS_FreewaySign_1a_00"));
        assert!(can_supply_body_collision("XW_ConcreteWall_1a_00"));
        assert_eq!(
            body_collision_role("XO_FreewayBarrier_1a_00", "", None),
            Some(BodyCollisionRole::Rail),
        );
        assert_eq!(
            body_collision_role(
                "TRN_CS_ROADA_CHOP_O26_R0",
                "TRN_CS_ROADA_CHOP_O26_R0",
                Some("ROAD_TUNNEL"),
            ),
            Some(BodyCollisionRole::Structural),
        );
        assert_eq!(
            body_collision_role(
                "XO_TreeSpotlight_1a_00",
                "XO_TREESPOTLIGHT_1A_00",
                Some("SFX_SPOTLIGHT"),
            ),
            None,
        );
        // Fixtures are solid; the original lists none of them as breakable.
        for fixture in [
            "XO_ConstLight_1a_00",
            "XO_MegaLightA_1a_00",
            "XO_LightPoleB_1a_00",
            "XO_StreetLightM_1a_DW_00",
            "XO_StreetLightCb_1a_00",
            "XO_TrafficLightC_1a_00",
        ] {
            assert_eq!(
                body_collision_role(fixture, "", Some("ARC_METAL3")),
                Some(BodyCollisionRole::Prop),
                "{fixture}",
            );
        }
        // And their cones and glows still are not.
        assert_eq!(
            body_collision_role("XO_StreetLightM_1a_DW_00", "", Some("SFX_FLARE_GLOWA")),
            None,
        );
        assert_eq!(
            body_collision_role_for_material("XO_LightPoleB_1a_00", "", None, 0x2E95_CE7D),
            None,
        );
        // A cat's eye is a road stud (run 0133 mark 2); a guardrail wearing
        // the cat's eyes' texture stands.
        assert_eq!(
            body_collision_role("XO_CatsEyeOrange_1a_00", "", Some("SFX_CATSEYE_A")),
            None,
        );
        assert_eq!(
            body_collision_role("XW_Guardrail_A_2a_DM_00", "", Some("SFX_CATSEYE_A")),
            Some(BodyCollisionRole::Rail),
        );
        // The airport's runway lights (run 0153) and the stadium's beams
        // (run 0151) are no walls.
        assert_eq!(
            body_collision_role("XO_RunwayLightD_2a_BK_00", "", None),
            None
        );
        assert_eq!(
            body_collision_role("XO_Spotstadium_1a_fun", "XO_SPOTSTADIUM_1A_FUN", None),
            None
        );
        assert_eq!(
            body_collision_role("XO_Umbrella_1a_00", "", None),
            Some(BodyCollisionRole::Prop),
        );
        assert_eq!(
            body_collision_role("XO_ContainerA_1a_00", "", None),
            Some(BodyCollisionRole::Prop)
        );
        assert_eq!(
            body_collision_role("XO_ForkLiftA_1a_CK_00", "", None),
            Some(BodyCollisionRole::Prop)
        );
        assert_eq!(
            body_collision_role("XO_CratesA_CK_1a_00", "", None),
            Some(BodyCollisionRole::Prop),
        );
        // Breakability is per instance now (`scenery_groups`), not by name.
        assert_eq!(
            body_collision_role("XO_TrafficCone_1a_00", "", None),
            Some(BodyCollisionRole::Prop)
        );
        assert_eq!(
            body_collision_role("XO_GarbageBinA_1a_00", "", None),
            Some(BodyCollisionRole::Prop)
        );
        assert_eq!(
            body_collision_role("XS_PerformanceShop_1a_RB_00", "", None),
            Some(BodyCollisionRole::Prop)
        );
        assert!(is_driveable_deck("XO_TrainFlatBedA_1a_BS_00"));
        assert!(!is_driveable_deck("XO_TrainBoxCarA_1a_BS_00"));
        assert_eq!(
            body_collision_role("XO_TrainFlatBedA_1a_BS_00", "", None),
            Some(BodyCollisionRole::Prop),
        );
        assert_eq!(
            body_collision_role("XO_TrainBoxCarA_1a_BS_00", "", None),
            Some(BodyCollisionRole::Prop),
        );
        assert_eq!(
            body_collision_role(
                "XO_FountainBaseC_1a_00",
                "XO_FOUNTAINBASEC_1A_00",
                Some("FOUNTAIN_STONE"),
            ),
            Some(BodyCollisionRole::Prop),
        );
        assert_eq!(
            body_collision_role(
                "XO_RoundFountainA_1a_LL_00",
                "XO_ROUNDFOUNTAINA_1A_LL_00",
                Some("ARC_FOUNTAIN_STONE"),
            ),
            Some(BodyCollisionRole::Prop),
        );
        assert_eq!(
            body_collision_role(
                "XO_FountainWatC_1a_00",
                "XO_FOUNTAINWATC_1A_00",
                Some("FOUNTAIN_WATER"),
            ),
            None,
        );
        assert_eq!(
            body_collision_role("XT_ParkTree_1a_00", "XT_PARKTREE_1A_00", Some("TREE_BARK"),),
            Some(BodyCollisionRole::Prop),
        );
        assert_eq!(
            body_collision_role(
                "XT_ParkTree_1a_00",
                "XT_PARKTREE_1A_00",
                Some("TREE_LEAVES"),
            ),
            None,
        );
        assert_eq!(
            body_collision_role(
                "XT_HedgeMul_A_1a_AP_00",
                "XT_HEDGEMUL_A_1A_AP_00",
                Some("ORG_HEDGEMULHOLL_A_AP"),
            ),
            Some(BodyCollisionRole::Prop),
        );
        assert_eq!(
            body_collision_role(
                "XT_PergolasA_1a_DM_00",
                "XT_PERGOLASA_1A_DM_00",
                Some("ARC_PERGOLASA_DM"),
            ),
            Some(BodyCollisionRole::Prop),
        );
        assert!(is_route_opening_candidate(
            "TRN_CS_RoadA_CHOP_M17_R0",
            "TRN_CS_RoadA_CHOP_M17_R0",
            Some("RDP_ROADSTRIP_COBBLESTO"),
        ));
        assert!(!is_route_opening_candidate(
            "TRN_CN_TunnelA_NRND_CHOP_O8_R0",
            "TRN_CN_TunnelA_NRND_CHOP_O8_R0",
            Some("ARC_TUNWALL01"),
        ));
        assert!(is_route_opening_candidate(
            "TRN_IP_TerrainA_NR_CHOP_H8_R0",
            "TRN_IP_TERRAINA_NR_CHOP_H8_R0",
            Some("CEBFD125"),
        ));
        assert!(is_route_conditional_furniture("XO_GreenHDoor_00"));
        assert!(is_route_conditional_furniture(
            "XB_WarehouseDriveA_1a_CK_00"
        ));
        // Every crash barrel in the map is in `SMOKEABLE`, which is what
        // lets them through now; by name alone a barrel is a prop.
        assert_eq!(
            body_collision_role(
                "XO_CrashBarrelA_1a_00",
                "XO_CRASHBARRELA_1A_00",
                Some("CRASH_BARREL"),
            ),
            Some(BodyCollisionRole::Prop),
        );
        assert_eq!(
            body_collision_role(
                "XW_CurbCementA_1a_CK_00",
                "XW_CURBCEMENTA_1A_CK_00",
                Some("CEMENT"),
            ),
            Some(BodyCollisionRole::Rail),
        );
        assert!(!can_supply_body_collision("PAN_SkylineLandmarks"));
        assert!(!can_supply_body_collision("SKYDOME"));
        assert!(!can_supply_body_collision("XT_Palm_1a_00"));
        // The pot a plant stands in is solid; the plant is not.
        assert_eq!(
            body_collision_role("XT_PlanterRoundBig_1a_00", "", Some("OBJ_PLANTERGREY")),
            Some(BodyCollisionRole::Prop)
        );
        assert_eq!(
            body_collision_role("XT_PalmPlanterA_1a_00", "", Some("ARC_GRANNITWALL")),
            Some(BodyCollisionRole::Prop)
        );
        assert_eq!(
            body_collision_role("XT_PlanterRoundBig_1a_00", "", Some("ORG_DRACAENAGR")),
            None
        );
        assert!(!can_supply_body_collision("ANM_Fountain"));
        assert_eq!(
            body_collision_role("Object17", "STATIC_BUILDING_SHELL", Some("BRICK")),
            Some(BodyCollisionRole::Structural),
        );
    }

    #[test]
    fn bounds_are_normalized_and_edge_inclusive() {
        let a = bounds_xy([4.0, 3.0, 1.0], [1.0, 6.0, 2.0]).unwrap();
        assert_eq!(a, ([1.0, 3.0], [4.0, 6.0]));
        assert!(bounds_intersect(a, ([4.0, 0.0], [8.0, 3.0])));
        assert!(!bounds_intersect(a, ([4.1, 0.0], [8.0, 2.9])));
    }

    #[test]
    fn world_alpha_uses_content_semantics_not_continuous_texture_alpha() {
        assert_eq!(
            world_alpha_mode(
                "TRN_CN_RoadA_CHOP_G17_R1",
                "TRN_CN_ROADA_CHOP_G17_R1",
                Some("RDP_INTERSECTMIDTILE"),
                0,
                0x40,
            ),
            WorldAlphaMode::OpaqueOrCutout,
        );
        assert_eq!(
            world_alpha_mode(
                "XT_Palm_1a_00",
                "XT_PALM_1A_00",
                Some("TRN_PALM_A"),
                0xff,
                0,
            ),
            WorldAlphaMode::Cutout,
        );
        assert_eq!(
            world_alpha_mode(
                "XO_TreeSpotlight_1a_00",
                "XO_TREESPOTLIGHT_1A_00",
                Some("SFX_SPOTLIGHT"),
                0xff,
                0,
            ),
            WorldAlphaMode::Blend,
        );
        assert_eq!(
            world_alpha_mode(
                "XO_TreeSpotlight_1a_00",
                "XO_TREESPOTLIGHT_1A_00",
                None,
                0xff,
                0,
            ),
            WorldAlphaMode::Blend,
        );
    }

    /// The two fixtures the v29 hardware run kept hitting: 56 chassis
    /// contacts on one hanging light at (-1250, -1610) and more at (682,
    /// -1690) and (552, -1828). Each binds a single `SFX_LIGHT_BEAM`
    /// material, so the authored binding is what says "emitter" — the object
    /// name says only "light", which a solid lamp post also says.
    ///
    /// This is why v29 made it worse rather than better. The beams were
    /// already solid in v28; loading the global packs only stopped them being
    /// magenta. The rule keyed on the texture being *missing*, so resolving
    /// it could never have helped.
    #[test]
    fn light_beams_do_not_collide() {
        assert_eq!(
            body_collision_role(
                "XO_HangingLight_1a_00",
                "XO_HANGINGLIGHT_1A_00",
                Some("SFX_LIGHT_BEAMA")
            ),
            None,
        );
        assert_eq!(
            body_collision_role(
                "XO_SteelMillLightA_1a_00",
                "XO_STEELMILLLIGHTA_1A_00",
                Some("SFX_LIGHT_BEAMB")
            ),
            None,
        );
    }

    /// The classification comes from the material, so a beam whose texture
    /// pack is absent still reads as ordinary scenery. That is the pre-v29
    /// state and it is a real limitation, not an intended behaviour: it is
    /// pinned here so a future change that removes the dependency is
    /// recognised as the fix rather than as a regression.
    #[test]
    fn an_unresolved_beam_is_not_yet_recognised_as_an_emitter() {
        assert_eq!(
            body_collision_role("XO_HangingLight_1a_00", "XO_HANGINGLIGHT_1A_00", None),
            Some(BodyCollisionRole::Prop),
        );
    }

    /// And the same name test has to keep drawing them as emitters, or they
    /// would become invisible instead of non-solid.
    #[test]
    fn the_same_names_still_draw_as_emitters() {
        assert_eq!(
            world_alpha_mode(
                "XO_HangingLight_1a_00",
                "XO_HANGINGLIGHT_1A_00",
                Some("SFX_LIGHT_BEAMA"),
                0,
                0,
            ),
            WorldAlphaMode::Blend
        );
    }

    /// Solid scenery that merely has "light" in its name is not an effect.
    /// A fixture's pole and housing still have to stop the car.
    #[test]
    fn ordinary_scenery_still_collides() {
        assert!(body_collision_role(
            "XW_FDBrick8MFenceB_1a_BS_00",
            "XW_FDBRICK8MFENCEB_1A_BS_00",
            Some("ARC_BRICKWALL")
        )
        .is_some());
        assert!(body_collision_role(
            "XO_ContainerPileA_2a_00",
            "XO_CONTAINERPILEA_2A_00",
            Some("OBJ_CONTAINER_TOPS")
        )
        .is_some());
        assert!(
            !is_light_effect("XB_TRAIN_WHSEA_1A_00 ARC_WAREHOUSE"),
            "a warehouse is not a light effect",
        );
    }

    /// The light-cone material, identified by hash because it has no name.
    /// This is the case the name test could never reach, and the one the v29
    /// hardware run kept driving into: `2E95CE7D` is bound on nineteen light
    /// fixture families across the map and on nothing else.
    #[test]
    fn a_light_cone_material_is_an_emitter_without_a_texture_name() {
        for object in [
            "XO_HangingLight_1a_00",
            "XO_SteelMillLightA_1a_00",
            "XO_LightPoleB_1a_00",
            "XO_MegaLightA_1a_00",
            "XO_TreeSpotlightGreen_1a_RB_00",
            "XO_SecurityLiteA_1a_00",
        ] {
            assert_eq!(
                body_collision_role_for_material(object, "", None, 0x2E95_CE7D),
                None,
                "{object} cone must not collide",
            );
            assert_eq!(
                world_alpha_mode_for_material(
                    object,
                    "",
                    None,
                    0x2E95_CE7C,
                    0,
                    0,
                    TextureAlphaEvidence::Unproven,
                ),
                WorldAlphaMode::Blend,
                "{object} beam must read as an emitter",
            );
        }
    }

    /// And the rest of the same fixture stays solid. A hanging light's
    /// crossbeam and pole resolve to real textures and are structural; only
    /// the cone faces go. Keying on the object name would delete the post.
    #[test]
    fn the_rest_of_a_light_fixture_still_collides() {
        assert!(
            body_collision_role_for_material(
                "XO_HangingLight_1a_00",
                "XO_HANGINGLIGHT_1A_00",
                Some("ARC_A_CROSSBEAM_GR"),
                0x1234_5678,
            )
            .is_some(),
            "the crossbeam is structure, not light",
        );
        assert!(
            body_collision_role_for_material(
                "XO_HangingLight_1a_00",
                "XO_HANGINGLIGHT_1A_00",
                Some("ARC_LI_STPL02"),
                0x8765_4321,
            )
            .is_some(),
            "the pole is structure, not light",
        );
    }

    /// Other unresolved hashes are ordinary scenery that happens to be
    /// missing its artwork — the forklifts, cargo ships, container end caps
    /// and track barriers in the same census. Those must keep colliding, or
    /// a fifth of the world's material bindings would stop stopping the car.
    #[test]
    fn other_unresolved_materials_are_not_treated_as_emitters() {
        for (object, hash) in [
            ("XO_ForkLiftA_1a_CK_00", 0x9510_46E8u32),
            ("XO_CargoshipA_1a_00", 0xFC34_3B6Cu32),
            ("XO_ContainerA_1a_00", 0x2F93_D9E1u32),
            ("XO_TrackBarrierB_A_1a_00", 0x1E23_2D56u32),
        ] {
            assert!(
                body_collision_role_for_material(object, "", None, hash).is_some(),
                "{object} must still be solid",
            );
        }
    }

    /// A traffic light's whole fixture binds one `SFX_`-prefixed texture, so
    /// the bare prefix made the housing additive: see-through, and gone
    /// entirely when the emissive master reached zero. The prefix says which
    /// pack a texture ships in, not that the surface is additive.
    #[test]
    fn a_traffic_light_is_solid_scenery_not_an_emitter() {
        assert_eq!(
            world_alpha_mode(
                "XO_TrafficLightC_1a_00",
                "XO_TRAFFICLIGHTC_1A_00",
                Some("SFX_TRAFFICLIGHTYELLOW"),
                0,
                0,
            ),
            WorldAlphaMode::OpaqueOrCutout
        );
    }

    /// And the race barrier, which wears a neon strip over its whole body.
    /// Hundreds of instances per region would otherwise go transparent.
    #[test]
    fn a_neon_trimmed_barrier_is_still_solid() {
        assert_eq!(
            world_alpha_mode(
                "XO_TrackBarrier_Player_00",
                "XO_TRACKBARRIER_PLAYER_00",
                Some("SFX_NEONBARB"),
                0,
                0,
            ),
            WorldAlphaMode::OpaqueOrCutout
        );
    }

    /// The things that really are additive still are.
    #[test]
    fn genuine_effects_still_blend() {
        for texture in ["SFX_LIGHT_BEAMA", "HEADLIGHTGLOW", "SFX_LENSFLARE"] {
            assert_eq!(
                world_alpha_mode("XO_HangingLight_1a_00", "", Some(texture), 0, 0),
                WorldAlphaMode::Blend,
                "{texture}",
            );
        }
    }

    /// Bayview names its boundary walls for the job they do, not the material
    /// they are made of. Alpha-testing four metres of brick punched holes in
    /// it wherever the texture's alpha carried something else.
    #[test]
    fn a_brick_wall_named_fence_is_not_a_cutout() {
        assert_eq!(
            world_alpha_mode(
                "XW_FDBrick4MFenceB_1a_BS_00",
                "XW_FDBRICK4MFENCEB_1A_BS_00",
                Some("ARC_FACTORYBRICK_01"),
                0,
                0,
            ),
            WorldAlphaMode::OpaqueOrCutout
        );
    }

    /// The three largest misclassifications in the census, each fixed by the
    /// texture rather than by another name. `STREET` contains `TREE`, which
    /// put every lamp post in Bayview into the cutout pass; `STNFENCE` is a
    /// stone wall; and on the `XT_` family the needle never looked at the
    /// material at all, so a tree's bark went with its leaves.
    #[test]
    fn an_opaque_texture_refuses_a_cutout_the_name_asked_for() {
        for (object, mesh, texture) in [
            (
                "XO_StreetLightD_1a_00",
                "XO_STREETLIGHTD_1A_00",
                "ARC_A_CROSSBEAM_GR",
            ),
            (
                "XW_Condo_WallA_1a_00",
                "XW_CONDO_WALLA_1A_00",
                "ARC_RES_STNFENCE_01",
            ),
            (
                "XT_PalmCoconutA_1b_00",
                "XT_PALMCOCONUTA_1B_00",
                "ORG_PALMTREEBARK",
            ),
        ] {
            assert_eq!(
                world_alpha_mode(object, mesh, Some(texture), 0, 0),
                WorldAlphaMode::Cutout,
                "{object} should still be proposed as a cutout by name alone",
            );
            assert_eq!(
                world_alpha_mode_for_material(
                    object,
                    mesh,
                    Some(texture),
                    0x1234_5678,
                    0,
                    0,
                    TextureAlphaEvidence::ProvedOpaque,
                ),
                WorldAlphaMode::OpaqueOrCutout,
                "{object} binds an opaque texture and cannot be a cutout",
            );
        }
    }

    /// The evidence only ever demotes. A texture that carries alpha keeps the
    /// cutout, and so does one that resolved nowhere: absence is not proof,
    /// and demoting on it would turn missing foliage into solid rectangles.
    #[test]
    fn alpha_bearing_and_unresolved_textures_keep_their_cutout() {
        for evidence in [
            TextureAlphaEvidence::ProvedPunchThrough,
            TextureAlphaEvidence::Unproven,
        ] {
            assert_eq!(
                world_alpha_mode_for_material(
                    "XT_SycamoreTreeA_1a_RB_00",
                    "XT_SYCAMORETREEA_1A_RB_00",
                    Some("ORG_SYCMULHOLLAND_A_CK"),
                    0x1234_5678,
                    0,
                    0,
                    evidence,
                ),
                WorldAlphaMode::Cutout,
                "{evidence:?} must not demote a leaf card",
            );
        }
        assert_eq!(
            TextureAlphaEvidence::from_shape(Some(
                crate::world_texture_decode::TextureAlphaShape::Opaque
            )),
            TextureAlphaEvidence::ProvedOpaque,
        );
    }

    /// An emitter stays additive whatever its texture is made of. The light
    /// cones resolve nowhere at all, so evidence about them never exists, but
    /// the ones that do resolve must not be demoted either.
    #[test]
    fn an_opaque_texture_does_not_demote_an_emitter() {
        assert_eq!(
            world_alpha_mode_for_material(
                "XO_TreeSpotlightB_1a_00",
                "XO_TREESPOTLIGHTB_1A_00",
                Some("ARC_RJB_BLKSHNYMETL"),
                0x2E95_CE7C,
                0,
                0,
                TextureAlphaEvidence::ProvedOpaque,
            ),
            WorldAlphaMode::Blend
        );
    }

    /// An actual chain-link fence still needs its holes.
    #[test]
    fn a_chainlink_fence_is_still_a_cutout() {
        assert_eq!(
            world_alpha_mode(
                "XW_OilLinkFenceA_2b_00",
                "XW_OILLINKFENCEA_2B_00",
                Some("ARC_CHAINLINK_A"),
                0,
                0,
            ),
            WorldAlphaMode::Cutout
        );
    }
}

#[cfg(test)]
mod emissive_hue_tests {
    use super::emissive_hue;

    #[test]
    fn a_shop_beam_keeps_its_hue_and_gains_its_brightness() {
        // XO_ShopBeam_BODY, measured across the map.
        assert_eq!(emissive_hue([0xFF00_3D00, 0xFF00_4900]), 0x0000_FF00);
        // XO_ShopBeam_GRAPHICS, the paint shop.
        assert_eq!(emissive_hue([0xFF3F_0000, 0xFF4B_0000]), 0x00FF_0000);
    }

    #[test]
    fn performance_blue_keeps_the_ratio_between_its_channels() {
        // FF001757: the green channel is 23/87 of the blue one and stays so.
        let hue = emissive_hue([0xFF00_1757]);
        assert_eq!(hue & 0xFF, 255);
        assert_eq!((hue >> 16) & 0xFF, 0);
        assert_eq!((hue >> 8) & 0xFF, (23 * 255) / 87);
    }

    #[test]
    fn an_unlit_or_black_material_is_left_alone_rather_than_erased() {
        assert_eq!(emissive_hue([0xFF00_0000]), 0x00FF_FFFF);
        assert_eq!(emissive_hue([]), 0x00FF_FFFF);
    }

    #[test]
    fn a_white_material_stays_white() {
        assert_eq!(emissive_hue([0xFFFF_FFFF]), 0x00FF_FFFF);
    }
}
