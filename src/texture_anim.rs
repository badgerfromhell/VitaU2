//! The world's texture animations: a texture that steps through frames,
//! which the original plays and this runtime did not until 2026-09-25.
//!
//! Run 0041 marked the roundabout's ceiling in record 196, "should have an
//! animated sparkling effect", and run 0042 a saxophone sign in record 205,
//! "should have some light animation". Both records bind animated
//! textures: `ANM_BILLBOARDLITES_A_LL` and `ARC_SKYDOME_A_LL`.
//!
//! **Where they are.** A `0xB0300100` container beside a TPK: `0x30300101`
//! a header, `0x30300102` the animations, `0x34` bytes each (a name of
//! `0x18`, the base texture's hash at `+0x18`, the frame count at `+0x1C`
//! and frames a second at `+0x20`), and `0x30300103` every animation's
//! frame hashes in order, 16 bytes each, the first frame being the base
//! texture itself. `STREAML4RA.BUN` holds three: the shared pool Y0's -
//! the billboard lights (3 frames at 15 a second), the water (14 at 12)
//! and `ARC_SKYDOME_A_LL` (4 at 10) - and the railway crossing's blinking
//! lamp twice, in H32 and J32 (2 at 2).
//! `tools/research-map-cars-shops/texanim.py` dumps them.
//!
//! **How they play**, as far as read: a material bound to the base texture
//! draws frame `floor(time * fps) mod frames`. The player of the original is
//! not traced; the counts and rates are the data's.

const CONTAINER: u32 = 0xB030_0100;
const ANIMATIONS: u32 = 0x3030_0102;
const FRAMES: u32 = 0x3030_0103;
const ANIMATION_BYTES: usize = 0x34;
const FRAME_BYTES: usize = 0x10;

/// One animated texture.
#[derive(Clone, Debug, PartialEq)]
pub struct TextureAnimation {
    pub name: String,
    /// The texture a material binds: the first frame.
    pub base: u32,
    /// Every frame's texture hash, the base first.
    pub frames: Vec<u32>,
    pub fps: f32,
}

/// `0x7875BC`: the 60 Hz clock's tick, seconds.
pub const TICK: f32 = 1.0 / 60.0;

/// The records beside Y0 a region's animated textures and scrolling rows
/// come out of (research note N85, `n85_port_audit_spec.json`): Bayview's A29
/// (`SFX_PULSEBLINKA_DM`'s row) and H32 and J32 (the railway crossing's
/// lamp), Street X's B98 (`ANM_WATERA_`'s 14 frames and their 14 rows) and
/// C98 (`SFX_LIGHTSA_DM`'s row); Region D's own copies of A29, H32 and
/// J32 and its Y1, Y2 and Y4, each a `TRN_WATER_SURFACE_A_LL` row
/// (`0x5EF5_4374`, 8 materials).
pub fn records_beside_y0(region: &str) -> &'static [&'static str] {
    match region {
        "L4RA" => &["A29", "H32", "J32"],
        "L4RF" => &["B98", "C98"],
        "L4RD" => &["A29", "H32", "J32", "Y1", "Y2", "Y4"],
        _ => &[],
    }
}

impl TextureAnimation {
    /// `0x490020`: the frame at `ticks` of the 60 Hz clock (`0x7FB720`,
    /// which stands while the game does): the ticks to seconds in f32 at
    /// [`TICK`], times the rate, truncated, wrapped by the count.
    pub fn frame_at_ticks(&self, ticks: i64) -> u32 {
        self.frames
            .get(self.phase_at_ticks(ticks))
            .copied()
            .unwrap_or(self.base)
    }

    /// Which of [`TextureAnimation::frames`] that is.
    pub fn phase_at_ticks(&self, ticks: i64) -> usize {
        if self.frames.is_empty() || !(self.fps > 0.0) {
            return 0;
        }
        let seconds = ticks as f32 * TICK;
        let step = (seconds * self.fps) as i64;
        step.rem_euclid(self.frames.len() as i64) as usize
    }

    /// The frame to draw `seconds` into the run.
    pub fn frame_at(&self, seconds: f32) -> u32 {
        if self.frames.is_empty() || !(self.fps > 0.0) || !seconds.is_finite() {
            return self.base;
        }
        let step = (seconds.max(0.0) * self.fps) as u64;
        self.frames[(step % self.frames.len() as u64) as usize]
    }
}

/// Every texture animation in a bundle or a record's bytes.
pub fn parse(bytes: &[u8]) -> Vec<TextureAnimation> {
    let mut out = Vec::new();
    walk(bytes, 0, bytes.len(), &mut |id, start, end| {
        if id == CONTAINER {
            parse_container(&bytes[start..end], &mut out);
        }
    });
    out
}

fn parse_container(bytes: &[u8], out: &mut Vec<TextureAnimation>) {
    let mut entries = Vec::<(String, u32, usize, f32)>::new();
    let mut frames = Vec::<u32>::new();
    walk(bytes, 0, bytes.len(), &mut |id, start, end| {
        let body = &bytes[start..end];
        match id {
            ANIMATIONS => {
                for record in body.chunks_exact(ANIMATION_BYTES) {
                    let name_end = record[..0x18].iter().position(|b| *b == 0).unwrap_or(0x18);
                    let name = String::from_utf8_lossy(&record[..name_end]).into_owned();
                    let (Some(base), Some(count), Some(fps)) = (
                        u32_at(record, 0x18),
                        u32_at(record, 0x1C),
                        u32_at(record, 0x20),
                    ) else {
                        continue;
                    };
                    entries.push((name, base, count as usize, fps as f32));
                }
            }
            FRAMES => {
                frames.extend(
                    body.chunks_exact(FRAME_BYTES)
                        .filter_map(|frame| u32_at(frame, 0)),
                );
            }
            _ => {}
        }
    });
    let mut at = 0usize;
    for (name, base, count, fps) in entries {
        let Some(run) = frames.get(at..at + count) else {
            break;
        };
        at += count;
        out.push(TextureAnimation {
            name,
            base,
            frames: run.to_vec(),
            fps,
        });
    }
}

fn walk(data: &[u8], start: usize, end: usize, visit: &mut dyn FnMut(u32, usize, usize)) {
    let mut at = start;
    while at + 8 <= end {
        let (Some(id), Some(size)) = (u32_at(data, at), u32_at(data, at + 4)) else {
            return;
        };
        let size = size as usize;
        if size > end - at - 8 {
            return;
        }
        visit(id, at + 8, at + 8 + size);
        if id & 0x8000_0000 != 0 && id != CONTAINER {
            walk(data, at + 8, at + 8 + size, visit);
        }
        at += 8 + size;
    }
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stream's three containers: Y0's billboard lights, water and sky
    /// dome, and the railway crossing's lamp in each of its two records.
    #[test]
    fn the_stream_holds_the_marked_animations() {
        let Some(stream) = ["../nfsu2/TRACKS/STREAML4RA.BUN"]
            .iter()
            .find_map(|path| std::fs::read(path).ok())
        else {
            return;
        };
        let animations = parse(&stream);
        let find = |name: &str| {
            animations
                .iter()
                .find(|animation| animation.name == name)
                .unwrap_or_else(|| panic!("{name} missing"))
        };
        let lights = find("ANM_BILLBOARDLITES_A_LL");
        assert_eq!(lights.base, 0x4494_239C);
        assert_eq!(lights.frames, vec![0x4494_239C, 0xFF9B_A0AD, 0xFF9B_A0AE]);
        assert_eq!(lights.fps, 15.0);
        let water = find("ANM_WATERA_");
        assert_eq!((water.frames.len(), water.fps), (14, 12.0));
        assert_eq!(water.frames[0], water.base);
        let dome = find("ARC_SKYDOME_A_LL");
        assert_eq!(
            (dome.base, dome.frames.len(), dome.fps),
            (0xCAC9_9EC7, 4, 10.0)
        );
        let crossing = animations
            .iter()
            .filter(|animation| animation.name == "SFX_RAILCROSSBLINKR")
            .count();
        assert_eq!(crossing, 2);
        assert_eq!(animations.len(), 5);
    }

    /// The crossing's lamp out of H32's record alone, as the boot reads it:
    /// the animation, and both its frames in the record's own pack.
    #[test]
    fn the_crossing_comes_whole_out_of_its_record() {
        let (Ok(bundle), stream) = (
            std::fs::read("../nfsu2/TRACKS/L4RA.BUN"),
            "../nfsu2/TRACKS/STREAML4RA.BUN",
        ) else {
            return;
        };
        let directory = crate::track_streamer::parse_track_streamer(&bundle).expect("directory");
        for name in ["H32", "J32"] {
            let record = directory.find_name(name).expect(name);
            let bytes = crate::vita_stream::read_stream_record(stream, record).expect("read");
            let animations = parse(&bytes);
            assert_eq!(animations.len(), 1, "{name}");
            assert_eq!(animations[0].name, "SFX_RAILCROSSBLINKR");
            assert_eq!(animations[0].frames, vec![0x7CE0_E583, 0x4EBB_6D34]);
            assert_eq!(animations[0].fps, 2.0);
            let tpk = crate::world_tpk::parse_world_tpk(&bytes).expect("pack");
            for hash in &animations[0].frames {
                let entry = tpk.entry(*hash).expect("frame in the pack");
                crate::world_texture_decode::decode_world_texture(&bytes, &tpk, entry)
                    .expect("decodes");
            }
        }
    }

    /// Street X's water out of B98 alone (N85): its 14 frames at 12 a
    /// second, every one in the record's own pack, and a row of its own each;
    /// C98's lights' row.
    #[test]
    fn street_x_water_comes_out_of_b98() {
        let (Ok(bundle), stream) = (
            std::fs::read("../nfsu2/TRACKS/L4RF.BUN"),
            "../nfsu2/TRACKS/STREAML4RF.BUN",
        ) else {
            return;
        };
        let directory = crate::track_streamer::parse_track_streamer(&bundle).expect("directory");
        let read = |name: &str| {
            let record = directory.find_name(name).expect(name);
            crate::vita_stream::read_stream_record(stream, record).expect("read")
        };
        let bytes = read("B98");
        let animations = parse(&bytes);
        let water = animations
            .iter()
            .find(|animation| animation.name == "ANM_WATERA_")
            .expect("ANM_WATERA_");
        assert_eq!((water.frames.len(), water.fps), (14, 12.0));
        assert_eq!(water.base, 0x636C_197D);
        let tpk = crate::world_tpk::parse_world_tpk(&bytes).expect("pack");
        for hash in &water.frames {
            tpk.entry(*hash).expect("frame in the pack");
        }
        let mut scrolls = Vec::new();
        crate::texture_scroll::collect(&bytes, &mut scrolls);
        for hash in &water.frames {
            assert!(scrolls.iter().any(|(row, _, _)| row == hash), "{hash:08X}");
        }
        let mut lights = Vec::new();
        crate::texture_scroll::collect(&read("C98"), &mut lights);
        assert!(lights.iter().any(|(row, _, _)| *row == 0xF8CE_2F6B));
    }

    /// Region D's records beside Y0 (N85's rows 56 to 59): the water
    /// surface's row in Y1, Y2 and Y4, the pulse's in A29, the crossing
    /// lamp's two frames in H32.
    #[test]
    fn region_ds_rows_come_out_of_its_records() {
        let (Ok(bundle), stream) = (
            std::fs::read("../nfsu2/TRACKS/L4RD.BUN"),
            "../nfsu2/TRACKS/STREAML4RD.BUN",
        ) else {
            return;
        };
        let directory = crate::track_streamer::parse_track_streamer(&bundle).expect("directory");
        let read = |name: &str| {
            let record = directory.find_name(name).expect(name);
            crate::vita_stream::read_stream_record(stream, record).expect("read")
        };
        for name in ["Y1", "Y2", "Y4"] {
            let mut scrolls = Vec::new();
            crate::texture_scroll::collect(&read(name), &mut scrolls);
            assert!(
                scrolls.iter().any(|(row, _, _)| *row == 0x5EF5_4374),
                "{name}"
            );
        }
        let mut pulse = Vec::new();
        crate::texture_scroll::collect(&read("A29"), &mut pulse);
        assert!(pulse.iter().any(|(row, _, _)| *row == 0x06D5_7459));
        let lamp = parse(&read("H32"));
        assert!(lamp
            .iter()
            .any(|animation| animation.base == 0x7CE0_E583 && animation.frames.len() == 2));
        for name in records_beside_y0("L4RD") {
            directory.find_name(name).expect(name);
        }
    }

    /// `0x490020` on the 60 Hz clock: 15 fps steps every fourth tick.
    #[test]
    fn the_frame_steps_on_the_ticks() {
        let animation = TextureAnimation {
            name: "A".into(),
            base: 1,
            frames: vec![1, 2, 3],
            fps: 15.0,
        };
        assert_eq!(animation.frame_at_ticks(0), 1);
        assert_eq!(animation.frame_at_ticks(3), 1);
        assert_eq!(animation.frame_at_ticks(4), 2);
        assert_eq!(animation.frame_at_ticks(12), 1);
        assert_eq!(animation.frame_at_ticks(59), 3);
    }

    #[test]
    fn the_frame_steps_at_the_rate_and_wraps() {
        let animation = TextureAnimation {
            name: "A".into(),
            base: 1,
            frames: vec![1, 2, 3],
            fps: 15.0,
        };
        assert_eq!(animation.frame_at(0.0), 1);
        assert_eq!(animation.frame_at(1.0 / 15.0 + 0.001), 2);
        assert_eq!(animation.frame_at(3.0 / 15.0 + 0.001), 1);
        assert_eq!(animation.frame_at(f32::NAN), 1);
    }
}
