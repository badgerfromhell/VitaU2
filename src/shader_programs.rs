//! The runtime's own GXM programs (`tools/research-shading/SHADERS.md`):
//! each a Cg source in `shaders/`, compiled on the device by the system's
//! compiler when the card has it (`vita_shaders.c`), and kept on the card
//! under a name that carries a hash of its source, so a program is compiled
//! once and a changed source is compiled again rather than drawn stale.
//! With neither the compiler nor a kept program an effect keeps the path it
//! had.
//!
//! The compiler is `ur0:data/libshacccg.suprx`, which a user extracts on
//! their own console with ShaRKBR33D (SHADERS.md 1b); the runtime never
//! ships it.

/// One program's source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub name: &'static str,
    pub text: &'static str,
    pub fragment: bool,
}

/// The headlamps' pool, projected per pixel (items 57 and 92).
pub const POOL_VERTEX: Source = Source {
    name: "pool_v",
    text: include_str!("../shaders/pool_v.cg"),
    fragment: false,
};
pub const POOL_FRAGMENT: Source = Source {
    name: "pool_f",
    text: include_str!("../shaders/pool_f.cg"),
    fragment: true,
};
/// The pool's vertex program with the world's light stream, for a
/// translucent surface: its term weighed by t0.a v0.a.
pub const POOL_LIT_VERTEX: Source = Source {
    name: "pool_lit_v",
    text: include_str!("../shaders/pool_lit_v.cg"),
    fragment: false,
};
/// The pool on an alpha-tested surface, with [`POOL_LIT_VERTEX`]: the term
/// whole where t0.a v0.a passes the original's test, nothing elsewhere.
pub const POOL_CUTOUT_FRAGMENT: Source = Source {
    name: "pool_cutout_f",
    text: include_str!("../shaders/pool_cutout_f.cg"),
    fragment: true,
};

/// The rain's drops on the lens (N7, `rain_camera`): RAINDROPPC displacing a
/// read of the frame's copy, linked with vita2d's texture vertex program.
pub const DROPS_FRAGMENT: Source = Source {
    name: "drops_f",
    text: include_str!("../shaders/drops_f.cg"),
    fragment: true,
};

/// Over Bright's bright pass and filter (item 57, `bloom`), each linked
/// with vita2d's texture vertex program.
pub const BLOOM_BRIGHT: Source = Source {
    name: "bloom_bright_f",
    text: include_str!("../shaders/bloom_bright_f.cg"),
    fragment: true,
};
pub const BLOOM_BLUR: Source = Source {
    name: "bloom_blur_f",
    text: include_str!("../shaders/bloom_blur_f.cg"),
    fragment: true,
};

/// The car in one pass (item 62, A6): `IDI_CAR_FX`'s sum of the texture
/// at the tint, the light per vertex, the specular at texA and the cube
/// along the reflected vector, where the car was drawn plain and then
/// three passes went over it (`vita_texture_bridge.c`).
pub const CAR_LIT_VERTEX: Source = Source {
    name: "car_lit_v",
    text: include_str!("../shaders/car_lit_v.cg"),
    fragment: false,
};
pub const CAR_LIT_FRAGMENT: Source = Source {
    name: "car_lit_f",
    text: include_str!("../shaders/car_lit_f.cg"),
    fragment: true,
};

/// Over Bright's last filter, subtraction and strength in one (item 62,
/// A5b): the chain in five scenes, the kernel the original's.
pub const BLOOM_FINAL: Source = Source {
    name: "bloom_final_f",
    text: include_str!("../shaders/bloom_final_f.cg"),
    fragment: true,
};

/// The light trails' coronas (item 215, `light_trails`): into the trails'
/// target, weighed by whether the frame has them in view
/// (`vita_texture_bridge.c`).
pub const TRAIL_VERTEX: Source = Source {
    name: "trail_v",
    text: include_str!("../shaders/trail_v.cg"),
    fragment: false,
};
pub const TRAIL_FRAGMENT: Source = Source {
    name: "trail_f",
    text: include_str!("../shaders/trail_f.cg"),
    fragment: true,
};

/// Motion Blur's filter and its mix over the frame (N60's layer 1,
/// `screen_fx`), each linked with vita2d's texture vertex program.
pub const MOTION_BLUR: Source = Source {
    name: "motion_blur_f",
    text: include_str!("../shaders/motion_blur_f.cg"),
    fragment: true,
};
pub const MOTION_MIX: Source = Source {
    name: "motion_mix_f",
    text: include_str!("../shaders/motion_mix_f.cg"),
    fragment: true,
};

/// Enhanced Contrast's filter (N60's layer 3, `screen_contrast`), linked
/// with vita2d's texture vertex program (`vita_bloom.c`).
pub const CONTRAST: Source = Source {
    name: "contrast_f",
    text: include_str!("../shaders/contrast_f.cg"),
    fragment: true,
};

/// The movies' picture (item 170, `movie_player`): VP6's three planes to
/// colour by the original's tables, linked with vita2d's texture vertex
/// program (`vita_movie.c`).
pub const MOVIE_FRAGMENT: Source = Source {
    name: "movie_f",
    text: include_str!("../shaders/movie_f.cg"),
    fragment: true,
};

/// The world's alpha-cut materials at the original's alpha test (run 0165),
/// linked with vita2d's texture vertex program (`vita_texture_bridge.c`).
pub const CUTOUT_FRAGMENT: Source = Source {
    name: "cutout_f",
    text: include_str!("../shaders/cutout_f.cg"),
    fragment: true,
};

/// The car's environment pass (item 14, `car_envmap`): the cube looked up
/// per pixel along the interpolated reflected vector (`vita_texture_bridge.c`).
pub const ENVMAP_VERTEX: Source = Source {
    name: "envmap_v",
    text: include_str!("../shaders/envmap_v.cg"),
    fragment: false,
};
pub const ENVMAP_FRAGMENT: Source = Source {
    name: "envmap_f",
    text: include_str!("../shaders/envmap_f.cg"),
    fragment: true,
};

/// The world's opaque faces in one pass (item 62, A3): the texture and the
/// light per vertex together, patched opaque (`vita_texture_bridge.c`),
/// where the world drew plain and its light pass multiplied it again.
pub const WORLD_LIT_VERTEX: Source = Source {
    name: "world_lit_v",
    text: include_str!("../shaders/world_lit_v.cg"),
    fragment: false,
};
pub const WORLD_LIT_FRAGMENT: Source = Source {
    name: "world_lit_f",
    text: include_str!("../shaders/world_lit_f.cg"),
    fragment: true,
};

/// The same with the headlamps' pool in it (item 62, A4): a batch in the
/// beam drawn once, `IDI_WORLDHEADLIGHT_FX`'s sum, where it was drawn by
/// the world's passes and then again by the pool's program.
pub const WORLD_BEAM_VERTEX: Source = Source {
    name: "world_beam_v",
    text: include_str!("../shaders/world_beam_v.cg"),
    fragment: false,
};
pub const WORLD_BEAM_FRAGMENT: Source = Source {
    name: "world_beam_f",
    text: include_str!("../shaders/world_beam_f.cg"),
    fragment: true,
};

/// The world's alpha-tested materials lit per vertex (item 60's rest,
/// `world_lit`): `world_lit_f`'s sum with the original's test at 95/255 on
/// the texel's alpha times the vertex's, linked with `world_lit_v` and no
/// blend (`vita_texture_bridge.c`), where a cutout took its band's one
/// colour through `cutout_f`.
pub const WORLD_CUTOUT_FRAGMENT: Source = Source {
    name: "world_cutout_f",
    text: include_str!("../shaders/world_cutout_f.cg"),
    fragment: true,
};

/// A translucent world material fogged at its own depth (item 60's rest,
/// `world_lit`): `world_lit_v`'s outputs and the fog's factor of the clip's
/// w, and `world_lit_f`'s sum mixed toward the fog's colour, blended over
/// (`vita_texture_bridge.c`). Drawn after the fog's layers (N7), which
/// would fog a surface that writes no depth by what lies behind it.
pub const WORLD_FOG_VERTEX: Source = Source {
    name: "world_fog_v",
    text: include_str!("../shaders/world_fog_v.cg"),
    fragment: false,
};

pub const WORLD_FOG_FRAGMENT: Source = Source {
    name: "world_fog_f",
    text: include_str!("../shaders/world_fog_f.cg"),
    fragment: true,
};

/// Depth of Field (N86, `depth_of_field`): the second pass's depth into the
/// frame's alpha, linked with a world or car buffer's positions, and the
/// composite of the frame and its half-size blur, linked with vita2d's
/// texture vertex program (`vita_bloom.c`).
pub const DEPTH_ALPHA_VERTEX: Source = Source {
    name: "depth_alpha_v",
    text: include_str!("../shaders/depth_alpha_v.cg"),
    fragment: false,
};
pub const DEPTH_ALPHA_FRAGMENT: Source = Source {
    name: "depth_alpha_f",
    text: include_str!("../shaders/depth_alpha_f.cg"),
    fragment: true,
};
pub const DOF_FRAGMENT: Source = Source {
    name: "dof_f",
    text: include_str!("../shaders/dof_f.cg"),
    fragment: true,
};

/// Where the compiled programs are kept, beside `cooked/` and `save/`.
pub const CACHE_DIR: &str = concat!(env!("NFSU2_DATA_ROOT"), "/shaders");

/// The compile's options as `vita_shaders.c` sets them, in the hash: a
/// change to them compiles every program again.
const OPTIONS: &str = "O3 fastmath fastint fx";

/// FNV-1a over the options and the source.
pub fn source_hash(source: &Source) -> u32 {
    let mut hash = 0x811C_9DC5u32;
    for byte in OPTIONS.bytes().chain(source.text.bytes()) {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

/// The kept program's file.
pub fn cache_path(source: &Source) -> String {
    format!(
        "{CACHE_DIR}/{}-{:08x}.gxp",
        source.name,
        source_hash(source)
    )
}

/// Where a program came from, for the run log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Kept,
    Compiled { ms: u32 },
    Absent(String),
}

impl Origin {
    pub fn describe(&self) -> String {
        match self {
            Origin::Kept => "kept".to_string(),
            Origin::Compiled { ms } => format!("compiled in {ms} ms"),
            Origin::Absent(why) => format!("absent ({why})"),
        }
    }
}

/// A compiled program, 16-byte aligned as GXM's own are, and kept for as
/// long as the shader patcher holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gxp {
    words: Vec<u128>,
    len: usize,
}

impl Gxp {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let mut words = vec![0u128; bytes.len().div_ceil(16)];
        for (word, chunk) in words.iter_mut().zip(bytes.chunks(16)) {
            let mut full = [0u8; 16];
            full[..chunk.len()].copy_from_slice(chunk);
            *word = u128::from_le_bytes(full);
        }
        Self {
            words,
            len: bytes.len(),
        }
    }

    pub fn as_ptr(&self) -> *const u8 {
        self.words.as_ptr() as *const u8
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The bytes again, for the check below and the cache.
    pub fn bytes(&self) -> Vec<u8> {
        self.words
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .take(self.len)
            .collect()
    }

    /// Whether it starts as a GXP does, `GXP\0`: a kept file that does not
    /// is not handed to GXM.
    pub fn looks_like_gxp(&self) -> bool {
        self.len >= 4 && self.bytes()[..4] == *b"GXP\0"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hash names the source and the options: the file name changes
    /// with either, and stays with neither.
    #[test]
    fn a_program_is_kept_under_its_source() {
        let path = cache_path(&POOL_VERTEX);
        assert!(path.starts_with(concat!(env!("NFSU2_DATA_ROOT"), "/shaders/pool_v-")));
        assert!(path.ends_with(".gxp"));
        assert_eq!(path, cache_path(&POOL_VERTEX));
        let changed = Source {
            text: "void main() {}",
            ..POOL_VERTEX
        };
        assert_ne!(cache_path(&changed), path);
        assert_ne!(source_hash(&POOL_VERTEX), source_hash(&POOL_FRAGMENT));
    }

    /// Kept 16-byte aligned, and the same bytes out.
    #[test]
    fn a_gxp_is_aligned_and_whole() {
        let bytes: Vec<u8> = b"GXP\0".iter().copied().chain(0u8..29).collect();
        let gxp = Gxp::from_bytes(&bytes);
        assert_eq!(gxp.as_ptr() as usize % 16, 0);
        assert_eq!(gxp.len(), bytes.len());
        assert_eq!(gxp.bytes(), bytes);
        assert!(gxp.looks_like_gxp());
        assert!(!Gxp::from_bytes(b"nope").looks_like_gxp());
    }

    /// The drops' source names its two uniforms and its two texture units,
    /// which `vita_drops.c` looks up and binds.
    #[test]
    fn the_drops_source_names_the_bridges_parameters() {
        for name in [
            "uOffset", "uAlpha", "displace", "scene", "TEXUNIT0", "TEXUNIT1",
        ] {
            assert!(DROPS_FRAGMENT.text.contains(name), "{name}");
        }
        assert!(DROPS_FRAGMENT.fragment);
    }

    /// The movie's source binds its three planes to the units
    /// `vita_movie.c` sets, and carries the original's four coefficients.
    #[test]
    fn the_movie_source_is_the_tables() {
        for name in ["TEXUNIT0", "TEXUNIT1", "TEXUNIT2"] {
            assert!(MOVIE_FRAGMENT.text.contains(name), "{name}");
        }
        for k in crate::movie_player::CHROMA {
            let written = format!("{}f", f64::from(k));
            assert!(MOVIE_FRAGMENT.text.contains(&written), "{written}");
        }
        assert!(MOVIE_FRAGMENT.fragment);
    }

    /// The one-pass world sources name what the bridge looks up in them
    /// (item 62, A3 and A4), and no Cg keyword or standard function is used
    /// as a name: v73 shipped a program the device's compiler refused for
    /// `major`.
    #[test]
    fn the_one_pass_world_sources_name_the_bridges_parameters() {
        for source in [WORLD_LIT_VERTEX, WORLD_BEAM_VERTEX] {
            for name in ["aPosition", "aTexcoord", "aLight", "wvp", "TEXCOORD1"] {
                assert!(source.text.contains(name), "{} {name}", source.name);
            }
            assert!(!source.fragment);
        }
        assert!(WORLD_BEAM_VERTEX.text.contains("uBeam"));
        assert!(WORLD_BEAM_VERTEX.text.contains("TEXCOORD2"));
        for name in ["uTint", "tex", "TEXUNIT0"] {
            assert!(WORLD_LIT_FRAGMENT.text.contains(name), "{name}");
            assert!(WORLD_BEAM_FRAGMENT.text.contains(name), "{name}");
        }
        for name in ["headlights", "clip", "uColour", "TEXUNIT1", "TEXUNIT2"] {
            assert!(WORLD_BEAM_FRAGMENT.text.contains(name), "{name}");
        }
        assert!(WORLD_LIT_FRAGMENT.fragment && WORLD_BEAM_FRAGMENT.fragment);
        // Over Bright's final program (A5b): the filter's taps and the mix,
        // B on unit 0 and the frame on unit 1.
        for name in ["uTaps", "uMix", "tex", "frame", "TEXUNIT0", "TEXUNIT1"] {
            assert!(BLOOM_FINAL.text.contains(name), "{name}");
        }
        assert!(BLOOM_FINAL.fragment);
        assert!(
            BLOOM_FINAL.text.contains("uMix.yzw"),
            "the strength's three"
        );
        // The light trails' coronas (item 215): the world's light stream's
        // attributes, the corona on unit 0 and the frame on unit 1.
        for name in ["aPosition", "aTexcoord", "aLight", "wvp"] {
            assert!(TRAIL_VERTEX.text.contains(name), "{name}");
        }
        for name in ["uScale", "tex", "frame", "TEXUNIT0", "TEXUNIT1"] {
            assert!(TRAIL_FRAGMENT.text.contains(name), "{name}");
        }
        assert!(!TRAIL_VERTEX.fragment && TRAIL_FRAGMENT.fragment);
        // The car's one pass (A6): its four streams' attributes, its two
        // matrices, the tint, the scale and the cube on unit 1.
        for name in [
            "aPosition",
            "aTexcoord",
            "aLight",
            "aSpecular",
            "aWeight",
            "aReflect",
            "wvp",
            "uTurn",
        ] {
            assert!(CAR_LIT_VERTEX.text.contains(name), "{name}");
        }
        for name in ["uTint", "uScale", "tex", "atlas", "TEXUNIT0", "TEXUNIT1"] {
            assert!(CAR_LIT_FRAGMENT.text.contains(name), "{name}");
        }
        assert!(!CAR_LIT_VERTEX.fragment && CAR_LIT_FRAGMENT.fragment);
        for source in [
            POOL_VERTEX,
            POOL_LIT_VERTEX,
            POOL_FRAGMENT,
            POOL_CUTOUT_FRAGMENT,
            WORLD_LIT_VERTEX,
            WORLD_LIT_FRAGMENT,
            WORLD_CUTOUT_FRAGMENT,
            WORLD_FOG_VERTEX,
            WORLD_FOG_FRAGMENT,
            WORLD_BEAM_VERTEX,
            WORLD_BEAM_FRAGMENT,
            BLOOM_FINAL,
            CAR_LIT_VERTEX,
            CAR_LIT_FRAGMENT,
            CONTRAST,
            DEPTH_ALPHA_VERTEX,
            DEPTH_ALPHA_FRAGMENT,
            DOF_FRAGMENT,
            TRAIL_VERTEX,
            TRAIL_FRAGMENT,
        ] {
            // The code alone: the comments say what they like.
            let code: String = source
                .text
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            for word in [
                "lit", "major", "minor", "half", "fixed", "pack", "texture", "near", "far",
            ] {
                let used_as_name = code
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .any(|token| token == word);
                assert!(!used_as_name, "{} uses `{word}` as a name", source.name);
            }
        }
    }

    /// The per-vertex cutout program (item 60's rest) names what the bridge
    /// looks up, reads the light from `world_lit_v`'s varying, tests at the
    /// original's reference, 95/255 as `cutout_f` has it, on the texel's
    /// alpha times the vertex's, and still doubles the colour.
    #[test]
    fn the_world_cutout_source_tests_at_the_originals_reference() {
        let source = WORLD_CUTOUT_FRAGMENT.text;
        for name in ["uTint", "tex", "TEXUNIT0", "TEXCOORD1", "discard"] {
            assert!(source.contains(name), "{name}");
        }
        assert!(WORLD_CUTOUT_FRAGMENT.fragment);
        let reference = format!("{:.8}f", 95.0f64 / 255.0);
        assert!(source.contains(&reference), "{reference}");
        assert!(CUTOUT_FRAGMENT.text.contains(&reference));
        assert!(source.contains("texel.a * vLight.a"));
        assert!(source.contains("2.0f * texel.rgb * vLight.rgb * uTint.rgb"));
        assert!(WORLD_LIT_FRAGMENT
            .text
            .contains("2.0f * texel.rgb * vLight.rgb * uTint.rgb"));
        assert_ne!(
            cache_path(&WORLD_CUTOUT_FRAGMENT),
            cache_path(&WORLD_LIT_FRAGMENT)
        );
    }

    /// The fogged translucent pair names what the bridge looks up, keeps
    /// `world_lit_v`'s attributes for its streams, takes the factor of the
    /// clip's w as `rain::FogDraw::factor` has it, and mixes the doubled
    /// sum toward the fog's colour before the blend.
    #[test]
    fn the_world_fog_sources_fog_at_the_surfaces_own_depth() {
        let vertex = WORLD_FOG_VERTEX.text;
        for name in [
            "aPosition",
            "aTexcoord",
            "aLight",
            "wvp",
            "uFog",
            "TEXCOORD2",
        ] {
            assert!(vertex.contains(name), "{name}");
        }
        assert!(vertex.contains("clamp((uFog.x - vPosition.w) * uFog.y, uFog.z, 1.0f)"));
        assert!(vertex.contains("1.0f - (1.0f - whole) * uFog.w"));
        let fragment = WORLD_FOG_FRAGMENT.text;
        for name in ["uTint", "uFogColour", "tex", "TEXUNIT0", "TEXCOORD2"] {
            assert!(fragment.contains(name), "{name}");
        }
        assert!(fragment.contains("2.0f * texel.rgb * vLight.rgb * uTint.rgb"));
        assert!(fragment.contains("lerp(uFogColour.rgb, shaded, vFog)"));
        assert!(fragment.contains("texel.a * vLight.a * uTint.a"));
        assert!(!WORLD_FOG_VERTEX.fragment && WORLD_FOG_FRAGMENT.fragment);
        assert_ne!(cache_path(&WORLD_FOG_VERTEX), cache_path(&WORLD_LIT_VERTEX));
        assert_ne!(
            cache_path(&WORLD_FOG_FRAGMENT),
            cache_path(&WORLD_LIT_FRAGMENT)
        );
    }

    /// The pool's term takes the same fog factor as the fog program, for a
    /// translucent batch's pool drawn after it in the fog, the bridge's
    /// `uFog` (0, 0, 1, 0) leaving it whole everywhere else.
    #[test]
    fn the_pool_sources_fog_the_term_at_the_surfaces_depth() {
        let vertex = POOL_VERTEX.text;
        for name in ["wvp", "uBeam", "uBias", "uFog", "TEXCOORD2"] {
            assert!(vertex.contains(name), "{name}");
        }
        assert!(vertex.contains("clamp((uFog.x - vPosition.w) * uFog.y, uFog.z, 1.0f)"));
        assert!(vertex.contains("1.0f - (1.0f - whole) * uFog.w"));
        // The factor from the clip's w before the bias moves z.
        let fog_at = vertex.find("vFog =").unwrap();
        assert!(fog_at < vertex.find("vPosition.z -= uBias").unwrap());
        let fragment = POOL_FRAGMENT.text;
        assert!(fragment.contains("float vFog : TEXCOORD2"));
        assert!(fragment.contains("weight * vFog * uColour.rgb"));
    }

    /// The pool on a translucent surface weighed by t0.a v0.a: the light
    /// stream's variant writes the vertex's alpha where the plain one
    /// writes 1, into the one fragment program's weight; the rest of the
    /// two vertex programs the same.
    #[test]
    fn the_pool_on_a_translucent_surface_takes_the_vertex_alpha() {
        let fragment = POOL_FRAGMENT.text;
        assert!(fragment.contains("float vCover : TEXCOORD3"));
        assert!(fragment.contains("lerp(1.0f, texel.a, uAlpha) * vCover"));
        assert!(POOL_VERTEX.text.contains("vCover = 1.0f;"));
        let lit = POOL_LIT_VERTEX.text;
        assert!(lit.contains("float4 aLight,"));
        assert!(lit.contains("vCover = aLight.a;"));
        let body = |text: &'static str| -> String {
            let start = text.find("void main(").unwrap();
            text[start..]
                .lines()
                .filter(|line| !line.contains("aLight") && !line.contains("vCover ="))
                .collect::<Vec<_>>()
                .join(
                    "
",
                )
        };
        assert_eq!(body(POOL_VERTEX.text), body(lit));
        assert!(!POOL_LIT_VERTEX.fragment);
        assert_ne!(cache_path(&POOL_LIT_VERTEX), cache_path(&POOL_VERTEX));
    }

    /// The pool on an alpha-tested surface: the cutout program's own test,
    /// t0.a v0.a over 95/255 (`world_cutout_f.cg`), the term whole past it
    /// with no alpha weight, and the rest of the term as the translucent
    /// pool's: the same inputs, beam, clip and fog.
    #[test]
    fn the_pool_on_an_alpha_tested_surface_is_whole_where_the_test_passes() {
        let tested = POOL_CUTOUT_FRAGMENT.text;
        assert!(POOL_CUTOUT_FRAGMENT.fragment);
        assert!(tested.contains(
            "if (texel.a * vCover <= 0.37254902f) {
        discard;"
        ));
        assert!(WORLD_CUTOUT_FRAGMENT
            .text
            .contains("if (coverage <= 0.37254902f) {"));
        assert!(!tested.contains("uAlpha"));
        assert!(tested.contains(
            "return float4(2.0f * texel.rgb * beam * fall * vFog * uColour.rgb, texel.a);"
        ));
        let pool = POOL_FRAGMENT.text;
        for line in [
            "float2 vTexcoord : TEXCOORD0,",
            "float4 vBeam : TEXCOORD1,",
            "float vFog : TEXCOORD2,",
            "float vCover : TEXCOORD3,",
            "uniform sampler2D headlights : TEXUNIT1,",
            "uniform sampler2D clip : TEXUNIT2,",
            "uniform float4 uColour",
            "float depth = max(vBeam.w, 0.001f);",
            "float3 beam = tex2D(headlights, vBeam.xy / depth).rgb;",
            "float fall = tex2D(clip, float2(uColour.w * vBeam.w + 0.5f, 0.5f)).r;",
        ] {
            assert!(tested.contains(line), "{line}");
            assert!(pool.contains(line), "{line}");
        }
    }

    /// Enhanced Contrast's filter names what `vita_bloom.c` binds: the
    /// tint, the scale and the frame, gain map and ramp on units 0 to 2.
    #[test]
    fn the_contrast_source_names_the_bridges_parameters() {
        for name in ["uTint", "uScale", "TEXUNIT0", "TEXUNIT1", "TEXUNIT2"] {
            assert!(CONTRAST.text.contains(name), "{name}");
        }
        assert!(CONTRAST.fragment);
    }

    /// Depth of Field's sources name what `vita_bloom.c` and the bridge
    /// look up: the position, the matrix and the range; the frame on unit 0,
    /// its blur on 1 and the three uniforms.
    #[test]
    fn the_depth_of_field_sources_name_the_bridges_parameters() {
        for name in ["aPosition", "wvp", "uRange", "vDepth"] {
            assert!(DEPTH_ALPHA_VERTEX.text.contains(name), "{name}");
        }
        assert!(DEPTH_ALPHA_FRAGMENT.text.contains("vDepth"));
        for name in ["uDof", "TEXUNIT0", "TEXUNIT1"] {
            assert!(DOF_FRAGMENT.text.contains(name), "{name}");
        }
        assert!(!DEPTH_ALPHA_VERTEX.fragment && DEPTH_ALPHA_FRAGMENT.fragment);
        assert!(DOF_FRAGMENT.fragment);
    }

    /// The sources name what the bridge looks up in them.
    #[test]
    fn the_pool_sources_name_the_bridges_parameters() {
        for name in ["aPosition", "aTexcoord", "wvp", "uBeam", "uBias"] {
            assert!(POOL_VERTEX.text.contains(name), "{name}");
        }
        for name in ["uColour", "uAlpha", "headlights", "clip", "TEXUNIT2"] {
            assert!(POOL_FRAGMENT.text.contains(name), "{name}");
        }
    }
}
