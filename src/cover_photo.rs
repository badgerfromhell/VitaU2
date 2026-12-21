//! The cover photographs (View Rewards part D, `tools/research-rewards/
//! COVER_CAPTURE.md`; N40, N56a): the picture a magazine shoot's Yes saves,
//! its file and View Rewards' view of it.
//!
//! - **The capture** (`0x5CE510(320, 432, 1)`, read back in `0x5D2850` by
//!   `0x5C3120` before Present): a rectangle of the back buffer, [`rect`],
//!   point-sampled into 512 x 512 ([`crop`]), B, G, R, A, the frame's alpha
//!   kept (0 over the photo; the view draws it opaque).
//! - **The file** (`0x4B59D0`, `0x523EF0` -> `0x4D9C60`; the backend
//!   `0x6FC226`, `0x6FCF77`): a `20CM` container ([`encode`], [`decode`]),
//!   block A `[0x10D, 0x100000]`, block B the pixels, its three checksums
//!   `0x6FE173` ([`checksum`]). Named as the PC names it, `<profile>
//!   <description>/<profile> <description>` ([`path`]): the PC save's covers
//!   are so named, though N40 read the key (`0x510AF0`, [`key`]) as the
//!   name; the files decide.
//! - **The description** (`0x523CB0` -> `0x510B80`, [`description`]):
//!   "Magazine n" for types 1 and 3, "DVD n" for 2 and 4, n the row's count
//!   among its kind.
//! - **The save** (`MC_Main` in mode `0xB0`, `save_flow::Flow::
//!   photograph`): a file already there (`0x6FCF77` state 9) asks the
//!   memory card library's own question, its string 7 of
//!   `memcard/LOCALE_<LANG>.loc` ([`loc_string`]), "Do you want to
//!   overwrite previously saved game?", Yes and No (`0x304`, [`buttons`]),
//!   No highlighted (`0x4A36AF`); Yes writes (decision 2), and No (1,
//!   `0x6FD232`) or "Unable to save %1." ([`card_name`]) lead on to the
//!   profile's confirm (`0x4C63C0`'s case 4). The original searches
//!   `root/key`; the port's folder is the PC's name.

use crate::career_shoots::{gallery_mode, Shoot};

/// `0x6FD2D0`: the overwrite question's buttons (`0x6FD2D5` its string,
/// `front_end_menu::memcard::OVERWRITE`).
pub const OVERWRITE_BUTTONS: u16 = 0x304;

/// `MC_Main`'s six buttons' boxes (`0x78DFBC`) and the library's decision
/// (`+0x68`) a press on each sets (`0x4A3AE0`, the screen's `0x0C407210`
/// through `0x4F3780`): `CC` and `D0` 2 (proceed), `CD`, `CE` and `CF` 1
/// (cancel), `D1` 3. The question's two buttons are the first two
/// (`0x4A35C0`): Yes on `CC`, No on `CD`.
pub const PRESS_DECISIONS: [(u32, u8); 6] = [
    (0xB8A7_C6CC, 2),
    (0xB8A7_C6CD, 1),
    (0xB8A7_C6CE, 1),
    (0xB8A7_C6CF, 1),
    (0xB8A7_C6D0, 2),
    (0xB8A7_C6D1, 3),
];

/// The picture's save's name in the library's reports (`%1`,
/// `0x8ADA40`): `0x4D9C60`'s held name (`0x502FD0`), a space and the
/// description, 16 characters of it (`0x43E030` into `0x835BB8`, the
/// descriptor's `+0x58` by `0x4C65F0`).
pub fn card_name(profile: &str, description: &str) -> String {
    format!("{profile} {description}")
        .chars()
        .take(16)
        .collect()
}

/// `0x6FC26F`: a buttons word's string ids from its low byte, while any
/// are left (`0x304` is No, then Yes).
pub fn buttons(word: u16) -> Vec<u8> {
    let mut out = Vec::new();
    let mut word = word;
    while word != 0 {
        out.push((word & 0xFF) as u8);
        word >>= 8;
    }
    out
}

/// A string of the memory card library's table (`0x6FDD62`, `0x8B0254`):
/// `LOCH`, then chunks, `LOCI` mapping id `n` to string `n - 1` and `LOCL`
/// the strings' offsets, UTF-16LE to the NUL
/// (`tools/research-drag-shift/scratch/memcard_loc.py`).
pub fn loc_string(loc: &[u8], id: u8) -> Option<String> {
    let word = |at: usize| Some(u32::from_le_bytes(loc.get(at..at + 4)?.try_into().ok()?));
    if loc.get(..4)? != b"LOCH" || id == 0 {
        return None;
    }
    let mut at = word(4)? as usize;
    let mut table = None;
    while at + 8 <= loc.len() {
        let size = word(at + 4)? as usize;
        if &loc[at..at + 4] == b"LOCL" {
            table = Some(at);
        }
        if size == 0 {
            break;
        }
        at += size;
    }
    let table = table?;
    let count = word(table + 12)? as usize;
    let slot = usize::from(id) - 1;
    if slot >= count {
        return None;
    }
    let start = table + word(table + 16 + 4 * slot)? as usize;
    let mut units = Vec::new();
    let mut p = start;
    loop {
        let unit = u16::from_le_bytes(loc.get(p..p + 2)?.try_into().ok()?);
        if unit == 0 {
            break;
        }
        units.push(unit);
        p += 2;
    }
    Some(String::from_utf16_lossy(&units))
}

/// The capture's side (`0x5C3120`'s render target).
pub const SIDE: usize = 512;
/// Block B, the pixels (`0x5BA030(1)`).
pub const BYTES: usize = SIDE * SIDE * 4;
/// The whole file: the header, block A and block B.
pub const FILE_BYTES: usize = 0x1C + 8 + BYTES;
/// `0x4D433032`, "20CM" on disk.
const MAGIC: u32 = 0x4D43_3032;
/// Block A's version (`0x4D9C60`, `0x4A9850`).
const VERSION: u32 = 0x10D;
/// `0x510AD0`, `0x510AE0`: the request.
pub const REQUEST: [i32; 2] = [320, 432];
/// The canvas the request is of (`0x7A3C20` = 1/640, `0x7A3C1C` = 1/480).
pub const CANVAS: [u32; 2] = [640, 480];

/// `0x510AF0`: the profile padded with `_` to 7 characters (cut to 7, the
/// original's precondition), then `'0' + index` under 10, else `'7' +
/// index` (`'A'..`).
pub fn key(profile: &str, index: usize) -> String {
    let mut out = profile.chars().take(7).collect::<String>();
    while out.chars().count() < 7 {
        out.push('_');
    }
    let code = if index < 10 {
        b'0' + index as u8
    } else {
        b'7' + index as u8
    };
    out.push(code as char);
    out
}

/// `0x510B80`: "Magazine n" or "DVD n", n the 1-based count of rows of the
/// same gallery from row 0 to `index`.
pub fn description(rows: &[Shoot], index: usize) -> Option<String> {
    let row = rows.get(index)?;
    let mode = gallery_mode(row.kind);
    let n = rows[..=index]
        .iter()
        .filter(|other| gallery_mode(other.kind) == mode)
        .count();
    Some(if mode == 1 {
        format!("Magazine {n}")
    } else {
        format!("DVD {n}")
    })
}

/// The profile as a file name: the characters the card's file system
/// refuses made `_` (ours).
fn file_safe(profile: &str) -> String {
    profile
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect()
}

/// The folder and the file, as the PC save names them:
/// `<dir>/<profile> <description>/<profile> <description>`, extensionless.
pub fn path(dir: &str, profile: &str, description: &str) -> (String, String) {
    let name = format!("{} {description}", file_safe(profile));
    let folder = format!("{dir}/{name}");
    let file = format!("{folder}/{name}");
    (folder, file)
}

/// `0x6FE173` (table `0x8145E0`): CRC-32 on `0x04C11DB7`, MSB first, the
/// first four bytes loaded big-endian and inverted, each later byte
/// shifted in, the result inverted (`tools/research-run44/mccrc.py`).
pub fn checksum(bytes: &[u8]) -> u32 {
    if bytes.len() < 4 {
        return 0;
    }
    let table = table();
    let mut crc = !u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    for &byte in &bytes[4..] {
        crc = ((crc << 8) | u32::from(byte)) ^ table[(crc >> 24) as usize];
    }
    !crc
}

fn table() -> [u32; 256] {
    std::array::from_fn(|i| {
        let mut c = (i as u32) << 24;
        for _ in 0..8 {
            c = if c & 0x8000_0000 != 0 {
                (c << 1) ^ 0x04C1_1DB7
            } else {
                c << 1
            };
        }
        c
    })
}

/// The `20CM` file of a picture's `BYTES` (`0x6FC226`).
pub fn encode(bgra: &[u8]) -> Vec<u8> {
    let mut a = Vec::with_capacity(8);
    a.extend_from_slice(&VERSION.to_le_bytes());
    a.extend_from_slice(&(BYTES as u32).to_le_bytes());
    let mut out = Vec::with_capacity(FILE_BYTES);
    for word in [
        MAGIC,
        (0x1C + a.len() + bgra.len()) as u32,
        a.len() as u32,
        bgra.len() as u32,
        checksum(&a),
        checksum(bgra),
    ] {
        out.extend_from_slice(&word.to_le_bytes());
    }
    let header = checksum(&out);
    out.extend_from_slice(&header.to_le_bytes());
    out.extend_from_slice(&a);
    out.extend_from_slice(bgra);
    out
}

/// The picture of a `20CM` file, refused on a bad magic, size, version or
/// any of the three checksums (`0x6FD2F6`, `0x4A9850`).
pub fn decode(file: &[u8]) -> Option<&[u8]> {
    decode_sized(file, BYTES)
}

/// The payload of a `20CM` file whose payload is `bytes` long: a picture's
/// or a profile's (`pc_profile`), checked as [`decode`] checks.
pub fn decode_sized(file: &[u8], bytes: usize) -> Option<&[u8]> {
    let word = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    let (magic, size, size_a, size_b) =
        (word(0)?, word(4)?, word(8)? as usize, word(0xC)? as usize);
    if magic != MAGIC || size as usize != file.len() || size_a != 8 || size_b != bytes {
        return None;
    }
    let a = file.get(0x1C..0x1C + size_a)?;
    let b = file.get(0x1C + size_a..0x1C + size_a + size_b)?;
    let ok = checksum(&file[..0x18]) == word(0x18)?
        && checksum(a) == word(0x10)?
        && checksum(b) == word(0x14)?
        && word(0x1C)? == VERSION
        && word(0x20)? as usize == bytes;
    ok.then_some(b)
}

/// `0x5C3120`'s rectangle on a `width x height` buffer: `a = trunc(320 W /
/// 640)`, `b = trunc(432 H / 480)`, then `W/2 - a/2 - 10`, `W/2 + a/2 + 3`,
/// `H/2 - b/2 - 4`, `H/2 + b/2 - 6`, the halves truncating, no clamp.
pub fn rect(width: u32, height: u32) -> [i32; 4] {
    let a = (REQUEST[0] as f32 * width as f32 * (1.0 / 640.0)) as i32;
    let b = (REQUEST[1] as f32 * height as f32 * (1.0 / 480.0)) as i32;
    let (w, h) = (width as i32 / 2, height as i32 / 2);
    [w - a / 2 - 10, h - b / 2 - 4, w + a / 2 + 3, h + b / 2 - 6]
}

/// `StretchRect` with no filter: the rectangle `[x0, y0, x1, y1)` of a
/// framebuffer of `R, G, B, A` pixels, `stride` pixels a row and `rows`
/// rows, point-sampled into [`SIDE`] squared, out as `B, G, R, A`.
/// Samples outside the buffer read black.
pub fn crop(fb: &[u8], stride: usize, rows: usize, rect: [f32; 4]) -> Vec<u8> {
    let mut out = vec![0u8; BYTES];
    let (width, height) = (rect[2] - rect[0], rect[3] - rect[1]);
    for y in 0..SIDE {
        let sy = (rect[1] + (y as f32 + 0.5) * height / SIDE as f32).floor();
        for x in 0..SIDE {
            let sx = (rect[0] + (x as f32 + 0.5) * width / SIDE as f32).floor();
            if sx < 0.0 || sy < 0.0 || sx as usize >= stride || sy as usize >= rows {
                continue;
            }
            let at = 4 * (sy as usize * stride + sx as usize);
            let Some(px) = fb.get(at..at + 4) else {
                continue;
            };
            let o = 4 * (y * SIDE + x);
            out[o..o + 4].copy_from_slice(&[px[2], px[1], px[0], px[3]]);
        }
    }
    out
}

/// A saved cover's View (`UI_MagazineView.fng`, `FrontB.lzc`; the
/// constructor `0x553BE0`, the handler `0x565B50`), as the original draws
/// it: nothing placed by the port.
///
/// - **The picture**: `MAGIMAGE` (344.1 x 428.7 at (0, -6) on the canvas)
///   takes the loaded image's texture (`0x495400(pkg, "MagImage", +0x24)`,
///   `0x565CF2`) and is shown (`0x495500`, `0x565CFD`) on each update
///   (`0xC98356BA`) once the read came back (`+0x51`). The image is made
///   320 x 432 (`0x4889F0`, `0x565BBB`, `0x565BC0`): [`REQUEST`].
/// - **The frame**: the package's four `U2_magazine_texture` pieces around
///   it, drawn as the package has them.
/// - **The buttons**: the help bar is closed by the constructor (its gate
///   `0x8384D8 + 0x6C` cleared and `0x542990(0)`, `0x2BAC0CEE` sent,
///   `0x553C35..0x553C4F`), so the bar's Back and Continue are not drawn
///   ([`crate::help_bar::closes_bar`]). The package's own PC button,
///   `BACK_BUTTON` with `Button5`'s "Back", stays at its `INIT` (the
///   glow's `INIT` chains to `HIDE`); the mouse's message (`0x9803F6E2`,
///   `0x565D0A`) pulses it under the pointer and a press on it is BACK
///   (`0x52D100`, `0x55DDA0(0x911AB364)`, `0x565D72`): the front touch's
///   tap ([`view_touch`]). BACK goes to the gallery (`0x565C8C`).
pub mod view {
    /// `MAGIMAGE`, the picture's object.
    pub const MAGIMAGE: u32 = 0xD1CC_9C37;
    /// `BACK_BUTTON`, the PC's Back board (`0x565D0D`).
    pub const BACK_BUTTON: u32 = 0x1C7F_CF8B;
    /// `Button5`, its "Back" (`BACK`).
    pub const BACK_LABEL: u32 = 0xB8A7_C6D0;
    /// The four frame pieces, `U2_magazine_texture` each.
    pub const FRAME: [u32; 4] = [0xF894_E63B, 0xF894_E61A, 0xF894_E302, 0x1641_F9E1];
}

/// The View for the front touch: a tap on `BACK_BUTTON` or its "Back" is
/// BACK, as the PC's click (`0x565D40..0x565D77`).
pub fn view_touch(package: &crate::feng::Package) {
    let bits = crate::fe_touch::menu_bits(crate::fe_touch::message::PAD_BACK);
    let keys = [(view::BACK_BUTTON, bits), (view::BACK_LABEL, bits)];
    crate::feng::touch_layout::set(
        package,
        crate::feng::touch_layout::Rows::Keys {
            keys: crate::fe_touch::hash_keys(package, &keys),
        },
    );
}

/// The View's changes: `MAGIMAGE` hidden until the picture is read, then
/// showing `texture`; everything else as the package has it.
pub fn view_changes(texture: Option<u32>) -> crate::feng::Changes {
    let mut changes = crate::feng::Changes::default();
    let image = changes.by_hash.entry(view::MAGIMAGE).or_default();
    image.hidden = Some(texture.is_none());
    image.texture = texture;
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `0x4A3AE0`'s boxes and decisions, `0x4A35C0`'s two, and BACK's
    /// test of the library's `+0x18` against the cover save's 4: the
    /// question's BACK does nothing (`save_flow::Flow::photograph`).
    #[test]
    fn back_leaves_the_overwrite_question_up() {
        use crate::front_end_menu::{Input, ProfileStep};
        use crate::save_flow::{Flow, Library};
        let mut library = Library::default();
        let all = |_: &str| true;
        let (mut flow, _) =
            Flow::photograph(Some("ME"), false, true, card_name("ME", "DVD 1"), &library);
        assert_eq!((flow.step, flow.focus), (ProfileStep::Overwrite, 1));
        assert_eq!(
            flow.input(Input::Back, &all, &mut library),
            Default::default()
        );
        assert_eq!((flow.step, flow.focus), (ProfileStep::Overwrite, 1), "BACK");
        flow.input(Input::Right, &all, &mut library);
        assert_eq!(flow.focus, 0);
        assert!(
            flow.input(Input::Accept, &all, &mut library).picture,
            "Yes: 2"
        );
        assert_eq!(PRESS_DECISIONS[0].1, 2);
        assert_eq!(PRESS_DECISIONS[1].1, 1);
    }

    #[test]
    fn the_overwrite_question_is_the_librarys() {
        use crate::front_end_menu::memcard::{NO, OVERWRITE, YES};
        assert_eq!(buttons(OVERWRITE_BUTTONS), [NO.0, YES.0]);
        assert_eq!(card_name("ME", "Magazine 3"), "ME Magazine 3");
        assert_eq!(card_name("LONGNAME", "Magazine 12"), "LONGNAME Magazin");
        let Ok(english) = std::fs::read("../nfsu2/memcard/LOCALE_ENGLISH.loc") else {
            return;
        };
        for (id, text) in [OVERWRITE, YES, NO] {
            assert_eq!(loc_string(&english, id).as_deref(), Some(text));
        }
        assert_eq!(loc_string(&english, 15), None);
        let dir = std::fs::read_dir("../nfsu2/memcard").unwrap();
        let mut files = 0;
        for entry in dir.flatten() {
            let loc = std::fs::read(entry.path()).unwrap();
            for id in [OVERWRITE.0, YES.0, NO.0] {
                assert!(loc_string(&loc, id).is_some_and(|s| !s.is_empty()));
            }
            files += 1;
        }
        assert_eq!(files, 17);
    }

    #[test]
    fn the_key_pads_the_profile_and_codes_the_row() {
        assert_eq!(key("Racer", 0), "Racer__0");
        assert_eq!(key("Al", 12), "Al_____C");
        assert_eq!(key("Longername", 9), "Longern9");
    }

    #[test]
    fn the_rectangle_is_the_originals() {
        // N40's six vectors (`n40_capture_spec.json`).
        assert_eq!(rect(640, 480), [150, 20, 483, 450]);
        assert_eq!(rect(800, 600), [190, 26, 603, 564]);
        assert_eq!(rect(1280, 720), [310, 32, 963, 678]);
        assert_eq!(rect(960, 544), [230, 24, 723, 510]);
        assert_eq!(rect(641, 481), [150, 20, 483, 450]);
        assert_eq!(rect(0, 0), [-10, -4, 3, -6]);
        assert_eq!(rect(1280, 960), [310, 44, 963, 906]);
    }

    #[test]
    fn a_file_round_trips_and_a_flipped_pixel_fails() {
        let px = (0..BYTES).map(|i| (i * 7 % 251) as u8).collect::<Vec<_>>();
        let file = encode(&px);
        assert_eq!(file.len(), FILE_BYTES);
        assert_eq!(&file[..4], b"20CM");
        assert_eq!(decode(&file), Some(&px[..]));
        let mut bad = file.clone();
        bad[0x24 + 1000] ^= 1;
        assert_eq!(decode(&bad), None);
    }

    #[test]
    fn the_crop_maps_its_corners_and_swaps_red_and_blue() {
        let (w, h) = (960usize, 544usize);
        let mut fb = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let at = 4 * (y * w + x);
                fb[at..at + 4].copy_from_slice(&[(x % 256) as u8, (y % 256) as u8, 7, 200]);
            }
        }
        let out = crop(&fb, w, h, [287.0, 23.0, 665.0, 510.0]);
        // B, G, R, A of the first sample, (287, 23).
        assert_eq!(&out[..4], &[7, 23, (287 % 256) as u8, 200]);
        let last = 4 * (SIDE * SIDE - 1);
        assert_eq!(
            &out[last..last + 4],
            &[7, (509 % 256) as u8, (664 % 256) as u8, 200]
        );
    }

    /// The PC save's own covers: each decodes, and encodes back byte for
    /// byte, which pins the checksum and the layout to the original's.
    #[test]
    fn the_pc_covers_read_and_write_back_exactly() {
        let Ok(dir) = std::fs::read_dir("../NFS Underground 2-savebackup") else {
            return;
        };
        let mut covers = 0;
        for entry in dir.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !(name.contains(" DVD ") || name.contains(" Magazine ")) {
                continue;
            }
            let file = std::fs::read(entry.path().join(&name)).unwrap();
            let px = decode(&file).unwrap_or_else(|| panic!("{name} refused"));
            assert_eq!(encode(px), file, "{name}");
            covers += 1;
        }
        assert_eq!(covers, 26);
    }

    #[test]
    fn the_descriptions_count_by_gallery() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let rows = crate::career_shoots::rows(&globalb);
        assert_eq!(rows.len(), 30);
        for (index, expected) in [
            (0, "DVD 1"),
            (1, "Magazine 1"),
            (2, "Magazine 2"),
            (3, "DVD 2"),
            (29, "Magazine 20"),
            (21, "DVD 10"),
        ] {
            assert_eq!(description(&rows, index).as_deref(), Some(expected));
        }
        let (folder, file) = path("save", "P:1", "DVD 1");
        assert_eq!(folder, "save/P_1 DVD 1");
        assert_eq!(file, "save/P_1 DVD 1/P_1 DVD 1");
    }
}
