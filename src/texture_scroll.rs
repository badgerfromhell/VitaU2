//! The world's scrolling textures (item 59): 23 textures whose UVs move,
//! the casino's rolling neon, the blinking strips, the waterfalls and the
//! water among them (`tools/research-run41-42/LIGHTS.md` 1.3, `scrolltex.py`).
//!
//! **Where**: each texture's own info record in its pack, `+0x52` the kind,
//! `+0x58` the step, `+0x5A` and `+0x5C` the two speeds and `+0x5E` and
//! `+0x60` two static offsets ([`crate::world_tpk::WorldTextureEntry`]).
//! Nineteen are in the shared pool Y0, one in A29 (`SFX_PULSEBLINKA_DM`) and
//! one in `InGameCommon.bun` (`OBJ_TRACKBARRIERB_NEON_`).
//!
//! **How** (`0x5BCDDF`, gated with the texture animations by
//! `g_AnimatedTextureEnable`, feeding every world vertex shader's
//! `TextureOffset`, `oT0 = uv + TextureOffset`): with `t` the world's time in
//! seconds, kind 1 takes `T = t`, kind 2 `T = floor(t / (step / 256))`, and
//! the offset is `frac(T S / 1024)` along u and `frac(T T' / 1024)` along v,
//! `frac` being `x - trunc(x)`; kind 3 is a fixed `-off / 1024` each way.
//!
//! The runtime's world program takes no offset, so a scrolling batch is drawn
//! from a copy of its vertices with the offset added, made each frame (ours).

use crate::world_tpk::WorldTextureEntry;

/// One texture's scroll.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scroll {
    pub kind: u8,
    /// `+0x58`: kind 2's step, 256ths of a second.
    pub step: i16,
    /// `+0x5A`, `+0x5C`: 1024ths of the texture a second, or a step.
    pub speed: [i16; 2],
    /// `+0x5E`, `+0x60`: kind 3's offsets, 1024ths, negated.
    pub offset: [i16; 2],
}

impl Scroll {
    /// The scroll a pack's entry carries, if it scrolls at all.
    pub fn from_entry(entry: &WorldTextureEntry) -> Option<Self> {
        (1..=3).contains(&entry.scroll_kind).then_some(Self {
            kind: entry.scroll_kind,
            step: entry.scroll[0],
            speed: [entry.scroll[1], entry.scroll[2]],
            offset: [entry.scroll[3], entry.scroll[4]],
        })
    }

    /// The offset to add to the texture's UVs `seconds` into the world's
    /// time.
    pub fn offset_at(&self, seconds: f64) -> [f32; 2] {
        let seconds = if seconds.is_finite() {
            seconds.max(0.0)
        } else {
            0.0
        };
        let moved = |time: f64| {
            self.speed
                .map(|speed| frac(time * f64::from(speed) / 1024.0))
        };
        match self.kind {
            1 => moved(seconds),
            2 => {
                let step = f64::from(self.step) / 256.0;
                if step > 0.0 {
                    moved((seconds / step).floor())
                } else {
                    [0.0; 2]
                }
            }
            3 => self.offset.map(|offset| -f32::from(offset) / 1024.0),
            _ => [0.0; 2],
        }
    }
}

fn frac(value: f64) -> f32 {
    (value - value.trunc()) as f32
}

/// Every scrolling texture in the packs of `bytes` (a bundle or a record),
/// by hash, with its name; the first of a hash met wins, as the packs'.
pub fn collect(bytes: &[u8], out: &mut Vec<(u32, String, Scroll)>) {
    let Ok(pack) = crate::world_tpk::parse_world_tpk(bytes) else {
        return;
    };
    for entry in &pack.entries {
        if let Some(scroll) = Scroll::from_entry(entry) {
            if !out.iter().any(|(hash, _, _)| *hash == entry.hash) {
                out.push((entry.hash, entry.name.clone(), scroll));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(name: &str) -> Option<Vec<u8>> {
        let bundle = std::fs::read("../nfsu2/TRACKS/L4RA.BUN").ok()?;
        let directory = crate::track_streamer::parse_track_streamer(&bundle).ok()?;
        crate::vita_stream::read_stream_record(
            "../nfsu2/TRACKS/STREAML4RA.BUN",
            directory.find_name(name)?,
        )
        .ok()
    }

    /// Y0's, A29's and `InGameCommon.bun`'s scrolls as `LIGHTS.md` 1.3
    /// tables them: 21 names (the water's fourteen among them), the blinking
    /// lights stepping a quarter second, the neon rolling back, the
    /// waterfall's v moving 0.9375 a second.
    #[test]
    fn the_packs_carry_the_tabled_scrolls() {
        let (Some(y0), Some(a29), Ok(common)) = (
            record("Y0"),
            record("A29"),
            std::fs::read("../nfsu2/GLOBAL/InGameCommon.bun"),
        ) else {
            return;
        };
        let mut scrolls = Vec::new();
        collect(&y0, &mut scrolls);
        collect(&a29, &mut scrolls);
        collect(&common, &mut scrolls);
        let find = |name: &str| {
            scrolls
                .iter()
                .find(|(_, found, _)| found == name)
                .map(|(_, _, scroll)| *scroll)
                .unwrap_or_else(|| panic!("{name} missing"))
        };
        let lights = find("SFX_LIGHTSBLINKINGA_DM");
        assert_eq!((lights.kind, lights.step, lights.speed), (2, 64, [400, 0]));
        let neon = find("SGN_NEONROLLING_A_LL");
        assert_eq!((neon.kind, neon.speed[0]), (2, 0));
        assert!((f64::from(neon.step) / 256.0 - 0.199).abs() < 0.001);
        assert_eq!(neon.speed[1], -800);
        let waterfall = find("TRN_WATERFALL_A");
        assert_eq!((waterfall.kind, waterfall.speed), (1, [0, 960]));
        let barrier = find("OBJ_TRACKBARRIERB_NEON_");
        assert_eq!((barrier.kind, barrier.speed[0]), (2, -320));
        let pulse = find("SFX_PULSEBLINKA_DM");
        assert_eq!(pulse.kind, 1);
        assert_eq!(scrolls.len(), 23, "{scrolls:?}");
        let water = scrolls
            .iter()
            .filter(|(_, name, _)| name.starts_with("ANM_WATERA_"))
            .count();
        assert_eq!(water, 14);
    }

    /// The formula: a stepped scroll moves a whole step each period and
    /// wraps, a smooth one moves with the time, a static one stands.
    #[test]
    fn the_offset_follows_the_kind() {
        let lights = Scroll {
            kind: 2,
            step: 64,
            speed: [400, 0],
            offset: [0, 0],
        };
        assert_eq!(lights.offset_at(0.2), [0.0, 0.0]);
        assert_eq!(lights.offset_at(0.3), [0.390_625, 0.0]);
        assert_eq!(lights.offset_at(0.6), [0.781_25, 0.0]);
        assert_eq!(lights.offset_at(0.8), [0.171_875, 0.0]);
        let neon = Scroll {
            kind: 2,
            step: 51,
            speed: [0, -800],
            offset: [0, 0],
        };
        assert_eq!(neon.offset_at(0.25), [0.0, -0.781_25]);
        let waterfall = Scroll {
            kind: 1,
            step: 0,
            speed: [0, 960],
            offset: [0, 0],
        };
        let [u, v] = waterfall.offset_at(2.0);
        assert_eq!(u, 0.0);
        assert!((v - 0.875).abs() < 1e-6);
        let fixed = Scroll {
            kind: 3,
            step: 0,
            speed: [0, 0],
            offset: [512, -256],
        };
        assert_eq!(fixed.offset_at(99.0), [-0.5, 0.25]);
        assert_eq!(waterfall.offset_at(f64::NAN), [0.0, 0.0]);
    }
}
