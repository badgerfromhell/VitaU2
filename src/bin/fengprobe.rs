//! Draws an FEng screen to PNG through the runtime's own decoder (`feng`),
//! as the original composes it (`tools/research-run46-51/fengrender.py`):
//! the package's objects at their `Init`, textures by their pack's blend
//! byte, strings in their font. Answers "does the Rust port draw what the
//! research's renders show?".
//!
//! Usage: fengprobe <game-root> <bundle> <package.fng> <out.png> [--list] [--tracks NAME] [--init|--rest] [--language NAME] [OBJECT=SCRIPT@MS ...]
//!
//! `--rest`, the default, draws the packages as the original's init and
//! open broadcast leave them (`feng::Package::rest`, flag 0x40 aside), as
//! the runtime draws them; `--init` at `Init`'s first key, as the package
//! stores them and the runtime drew them before (`fenginit` lists what
//! differs).
//!
//! or a photo shoot's screen (item 70), `fengprobe <nfsu2>
//! GLOBAL/InGameCommon.bun UI_ShowCase_Preview.fng shot.png --shoot picture
//! --art BB_MASTHEAD_01`
//!
//! e.g. `fengprobe <nfsu2> GLOBAL/InGameCommon.bun UI_pause.fng pause.png`
//! or the World Map as the runtime fills it,
//! `fengprobe <nfsu2> GLOBAL/GLOBALB.BUN UI_InGame_WorldMap.fng map.png --worldmap x --zoom 1`
//! or, the drag HUD as a test run fills it,
//! `fengprobe <nfsu2> GLOBAL/InGameDrag.bun HUD_Drag.fng drag.png --drag 6200,80,3,7000,6500,0.3,0.6,6400,400`
//! or the SMS screens and envelope as the runtime fills them (item 70,
//! N55), `--sms mailbox|delete|dialog` on `UI_SMS_Mailbox.fng` or
//! `UI_EngageMessageDialog.fng`, `--sms envelope2|envelope4` on
//! `GLOBAL/InGameFreeRoam.bun`'s `HUD_SingleRace.fng`; or the outrun's bar
//! and message as the runtime fills them (S13), `--outrun 0,120` (the
//! player's gap and the other's) on the same package; or Race Stats as the
//! runtime fills it (item 175, N33), three sample racers on
//! `GLOBAL/InGameRace.bun`'s `UI_PostRaceStats.fng`, `--stats
//! circuit|sprint|drag|drift[,INDEX]`, the racer INDEX's page (0 the
//! winner's); or the crib's World Map as the runtime fills it (item 70,
//! `career_crib_map`), `--cribmap ROW[,PAGE]` on `FRONTEND/FrontB.lzc`'s
//! `UI_CareerWorldMap.fng`, stages 1 to 3 latched, the row's map zoomed

//!
//! or the dyno's Chart as a run fills it (item 80, `dyno_screens`), its
//! curves a made-up engine's, `--dyno PROGRESS` on
//! `GLOBAL/InGamePerformanceTuning.bun`'s `UI_PerformanceDyno_Chart.fng`,
//! or its Results, `--dyno 1` on `UI_PerformanceDyno_Results.fng`; or one
//! of the tuning's four setting screens (`tuning_screens`), `--tuning
//! CATEGORY[,CURRENT[,PRESSES]]` on the same bundle's package for it, a
//! 240SX with every Extreme part, the CURRENT row (or curve point) moved
//! PRESSES steps up (below 0 down); `--metric` for its units

#![allow(dead_code)]

#[allow(dead_code)]
#[path = "../car_aero.rs"]
mod car_aero;
#[allow(dead_code)]
#[path = "../car_body.rs"]
mod car_body;
#[allow(dead_code)]
#[path = "../car_driveline.rs"]
mod car_driveline;
#[path = "../car_dyno.rs"]
mod car_dyno;
#[allow(dead_code)]
#[path = "../car_markers.rs"]
mod car_markers;
#[path = "../car_materials.rs"]
mod car_materials;
#[allow(dead_code)]
#[path = "../car_parts_db.rs"]
mod car_parts_db;
#[path = "../car_ratings.rs"]
mod car_ratings;
#[allow(dead_code)]
#[path = "../car_suspension.rs"]
mod car_suspension;
#[allow(dead_code)]
#[path = "../car_tuning.rs"]
mod car_tuning;
#[allow(dead_code)]
#[path = "../car_upgrades.rs"]
mod car_upgrades;
#[path = "../career.rs"]
#[allow(dead_code)]
mod career;
#[path = "../career_crib_map.rs"]
mod career_crib_map;
#[path = "../crc32.rs"]
mod crc32;
#[path = "../dyno_screens.rs"]
mod dyno_screens;
#[allow(dead_code)]
#[path = "../fe_screen_sounds.rs"]
mod fe_screen_sounds;
#[path = "../fe_sounds.rs"]
mod fe_sounds;
#[allow(dead_code)]
#[path = "../fe_touch.rs"]
mod fe_touch;
#[path = "../feng.rs"]
mod feng;
#[path = "../g_meter.rs"]
mod g_meter;
#[allow(dead_code)]
#[path = "../generic_dialog.rs"]
mod generic_dialog;
#[allow(dead_code)]
#[path = "../help_bar.rs"]
mod help_bar;
#[path = "../language.rs"]
mod language;
#[allow(dead_code)]
#[path = "../minimap.rs"]
mod minimap;
/// `career`'s one call into the movies, which would pull the sound in.
mod movie_queue {
    pub fn shop_row_movie(row: &[u8]) -> String {
        let field = row.get(0x20..0x40).unwrap_or_default();
        let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
        String::from_utf8_lossy(&field[..end]).into_owned()
    }
}
/// `pause_menu`'s two settings that name their steps from a module of the
/// career and of the world, which would pull both in: the probe draws no
/// settings page, so no step's name is read.
mod career_start {
    pub const LABELS: [&str; 0] = [];
}
mod drawn_walls {
    pub struct DrawnWalls;
    impl DrawnWalls {
        pub const LABELS: [&'static str; 0] = [];
    }
}
#[path = "../cash_hud.rs"]
#[allow(dead_code)]
mod cash_hud;
#[allow(dead_code)]
#[path = "../options_canon.rs"]
mod options_canon;
#[path = "../outrun_hud.rs"]
mod outrun_hud;
#[allow(dead_code)]
#[path = "../pad_bindings.rs"]
mod pad_bindings;
#[allow(dead_code)]
#[path = "../pause_menu.rs"]
mod pause_menu;
#[path = "../photo_shoot.rs"]
mod photo_shoot;
#[path = "../race_hud.rs"]
mod race_hud;
#[path = "../race_records.rs"]
#[allow(dead_code)]
mod race_records;
#[path = "../race_stats.rs"]
mod race_stats;
#[path = "../rear_zones.rs"]
#[allow(dead_code)]
mod rear_zones;
#[allow(dead_code)]
#[path = "../shop_prices.rs"]
mod shop_prices;
#[allow(dead_code)]
#[path = "../shops.rs"]
mod shops;
/// `car_upgrades`' race modes, which would pull the races in: the probe's
/// car is tuned for none.
mod test_track {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Mode {}
    pub fn race_mode(_: &mut [u8], _: Mode, _: &[f32], _: usize) -> Option<usize> {
        None
    }
}
#[path = "../sms_data.rs"]
#[allow(dead_code)]
mod sms_data;
#[path = "../sms_display.rs"]
#[allow(dead_code)]
mod sms_display;
#[path = "../sms_mailbox.rs"]
#[allow(dead_code)]
mod sms_mailbox;
#[path = "../sms_manager.rs"]
#[allow(dead_code)]
mod sms_manager;
#[path = "../sms_screen.rs"]
#[allow(dead_code)]
mod sms_screen;
#[allow(dead_code)]
#[path = "../spec_json.rs"]
mod spec_json;
#[allow(dead_code)]
#[path = "../test_panel.rs"]
mod test_panel;
#[allow(dead_code)]
#[path = "../tuning_menu.rs"]
mod tuning_menu;
#[path = "../tuning_screens.rs"]
mod tuning_screens;
#[path = "../world_map.rs"]
mod world_map;
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[path = "../world_tpk.rs"]
mod world_tpk;

use std::collections::HashMap;

const W: usize = 640;
const H: usize = 480;

/// The bundles whose packs the front end draws from.
const TEXTURE_BUNDLES: [&str; 6] = [
    "GLOBAL/InGameCommon.bun",
    "GLOBAL/InGameFreeRoam.bun",
    "GLOBAL/GLOBALB.BUN",
    "GLOBAL/GLOBALA.BUN",
    "FRONTEND/FrontB.lzc",
    "GLOBAL/HUD_CustomTextures_ALL.bin",
];

fn read(root: &str, name: &str) -> Option<Vec<u8>> {
    let raw = std::fs::read(format!("{root}/{name}")).ok()?;
    Some(if raw.starts_with(b"JDLZ") {
        gizmo_nfs::compression::decompress(&raw).ok()?
    } else {
        raw
    })
}

type Texture = feng::Texture;

/// RGB and a destination alpha, as `fengrender.py`'s `Frame`.
struct Frame {
    rgb: Vec<[f32; 3]>,
    alpha: Vec<f32>,
}

impl Frame {
    fn quad(&mut self, quad: &feng::Quad, texture: Option<&Texture>) {
        let [c0, c1, _, c3] = quad.corners;
        let (ax, ay) = (c1[0] - c0[0], c1[1] - c0[1]);
        let (bx, by) = (c3[0] - c0[0], c3[1] - c0[1]);
        let det = ax * by - ay * bx;
        if det.abs() < 1e-9 {
            return;
        }
        let xs = quad.corners.map(|c| c[0]);
        let ys = quad.corners.map(|c| c[1]);
        let min = |v: [f32; 4]| v.iter().copied().fold(f32::INFINITY, f32::min);
        let max = |v: [f32; 4]| v.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let x0 = min(xs).floor().max(0.0) as usize;
        let x1 = (max(xs).ceil() as i64).min(W as i64 - 1);
        let y0 = min(ys).floor().max(0.0) as usize;
        let y1 = (max(ys).ceil() as i64).min(H as i64 - 1);
        if x1 < 0 || y1 < 0 {
            return;
        }
        let blend = match texture.map_or(1, |t| t.blend) {
            3 | 4 => 1,
            b if quad.glyph => {
                let _ = b;
                1
            }
            b => b,
        };
        for y in y0..=y1 as usize {
            for x in x0..=x1 as usize {
                let (dx, dy) = (x as f32 + 0.5 - c0[0], y as f32 + 0.5 - c0[1]);
                let s = (dx * by - dy * bx) / det;
                let t = (ax * dy - ay * dx) / det;
                if !(0.0..1.0).contains(&s) || !(0.0..1.0).contains(&t) {
                    continue;
                }
                let [tl, tr, br, bl] = quad.colours.map(|c| c.map(f32::from));
                let colour: [f32; 4] = std::array::from_fn(|k| {
                    (tl[k] * (1.0 - s) + tr[k] * s) * (1.0 - t)
                        + (bl[k] * (1.0 - s) + br[k] * s) * t
                });
                let (r, g, b, a) = match texture {
                    Some(tex) => {
                        let u = quad.uv[0] + (quad.uv[2] - quad.uv[0]) * s;
                        let v = quad.uv[1] + (quad.uv[3] - quad.uv[1]) * t;
                        let (tw, th) = (tex.width as usize, tex.height as usize);
                        let tx = ((u * tw as f32) as i64).rem_euclid(tw as i64) as usize;
                        let ty = ((v * th as f32) as i64).rem_euclid(th as i64) as usize;
                        let q = (ty * tw + tx) * 4;
                        let texel = |k: usize| f32::from(tex.rgba.get(q + k).copied().unwrap_or(0));
                        (
                            texel(0) * colour[0] / 255.0,
                            texel(1) * colour[1] / 255.0,
                            texel(2) * colour[2] / 255.0,
                            texel(3) * colour[3] / 255.0,
                        )
                    }
                    None => (colour[0], colour[1], colour[2], colour[3]),
                };
                if texture.is_some_and(|t| t.alpha_test && t.blend == 0) && a < 95.0 {
                    continue;
                }
                let pixel = y * W + x;
                let af = a / 255.0;
                let da = self.alpha[pixel] / 255.0;
                let (sf, df, na) = match blend {
                    0 => (1.0, 0.0, a),
                    2 => (af, 1.0, (self.alpha[pixel] + a * af).min(255.0)),
                    5 => (da, 1.0 - da, a * da + self.alpha[pixel] * (1.0 - da)),
                    6 => (da, 1.0, (a * da + self.alpha[pixel]).min(255.0)),
                    _ => (af, 1.0 - af, a * af + self.alpha[pixel] * (1.0 - af)),
                };
                for (k, value) in [r, g, b].into_iter().enumerate() {
                    self.rgb[pixel][k] = (self.rgb[pixel][k] * df + value * sf).min(255.0);
                }
                self.alpha[pixel] = na.min(255.0);
            }
        }
    }
}

fn write_png(path: &str, rgb: &[[f32; 3]]) {
    let mut raw = Vec::with_capacity((W * 3 + 1) * H);
    for row in rgb.chunks(W) {
        raw.push(0);
        for pixel in row {
            raw.extend(pixel.map(|v| v.clamp(0.0, 255.0) as u8));
        }
    }
    let mut zlib = vec![0x78, 0x01];
    let blocks = raw.len().div_ceil(65_535);
    for (index, block) in raw.chunks(65_535).enumerate() {
        zlib.push(u8::from(index == blocks - 1));
        let length = block.len() as u16;
        zlib.extend_from_slice(&length.to_le_bytes());
        zlib.extend_from_slice(&(!length).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    let (mut s1, mut s2) = (1u32, 0u32);
    for byte in &raw {
        s1 = (s1 + u32::from(*byte)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    zlib.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        png.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        png.extend_from_slice(&body);
        png.extend_from_slice(&crc32::checksum(&body).to_be_bytes());
    };
    let mut header = Vec::new();
    header.extend_from_slice(&(W as u32).to_be_bytes());
    header.extend_from_slice(&(H as u32).to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &header);
    chunk(b"IDAT", &zlib);
    chunk(b"IEND", &[]);
    std::fs::write(path, png).expect("png write");
}

fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 4 {
        eprintln!(
            "Usage: fengprobe <game-root> <bundle> <package.fng> <out.png> [--init|--rest] [OBJECT=SCRIPT@MS ...]"
        );
        std::process::exit(1);
    }
    let root = &args[0];
    let bundle = read(root, &args[1]).expect("the bundle");
    let (_, body) = feng::packages(&bundle)
        .into_iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(&args[2]))
        .expect("the package");
    let package = feng::Package::parse(&body);
    // `--list`: every object's index, hash, kind, parent, rest alpha,
    // position and size, text, a string's justification, leading and
    // maximum width (`Sj`, `Sl`, `Sw`) and scripts,
    // for finding what a screen's code writes to.
    // `--tracks NAME` (or a hash as eight hex digits): the named objects' scripts, each track's first word,
    // its keys (time and words, the first absolute, the rest deltas on it)
    // and the script's events, for reading what a script animates.
    if let Some(at) = args.iter().position(|arg| arg == "--tracks") {
        let name = args.get(at + 1).map(String::as_str).unwrap_or("");
        // A name, or an object's hash as eight hex digits.
        let indices: Vec<usize> = match (name.len(), u32::from_str_radix(name, 16)) {
            (8, Ok(hash)) => (0..package.objects.len())
                .filter(|&index| package.objects[index].hash == hash)
                .collect(),
            _ => package.named(name),
        };
        for &index in &indices {
            let object = &package.objects[index];
            for script in &object.scripts {
                println!(
                    "{name} script {:08X} length {} flags {} chain {:?}",
                    script.id,
                    script.length,
                    script.flags,
                    script.chain.map(|id| format!("{id:08X}"))
                );
                for track in &script.tracks {
                    let words = |values: &[u32]| {
                        values
                            .iter()
                            .map(|&w| {
                                if track.param_type == 1 || track.param_type == 6 {
                                    format!("{}", w as i32)
                                } else {
                                    format!("{:.2}", f32::from_bits(w))
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(",")
                    };
                    println!(
                        "  track word {:?} type {} base [{}] keys {}",
                        track.offset,
                        track.param_type,
                        words(&track.base),
                        track
                            .keys
                            .iter()
                            .map(|(time, values)| format!("{time}:[{}]", words(values)))
                            .collect::<Vec<_>>()
                            .join(" ")
                    );
                }
                for event in &script.events {
                    println!(
                        "  event {:08X} to {:08X} at {}",
                        event.message, event.target, event.time
                    );
                }
            }
        }
    }
    if args.iter().any(|arg| arg == "--list") {
        for (index, object) in package.objects.iter().enumerate() {
            let scripts: Vec<String> = object
                .scripts
                .iter()
                .map(|script| format!("{:08X}/{}", script.id, script.length))
                .collect();
            // The rest's alpha, position (x, y, z: the level) and size.
            let word = |k: usize| object.rest_words.get(k).copied().unwrap_or(0);
            let float = |k: usize| f32::from_bits(word(k));
            println!(
                "{index:3} {:08X} guid {:08X} kind {} flags {:X} parent {:?} a {} at ({:.1}, {:.1}, {:.0}) size ({:.1}, {:.1}) text {:?} label {:?} just {} leading {} max width {} scripts {}",
                object.hash,
                object.guid,
                object.kind,
                object.flags,
                object.parent.map(|parent| format!("{parent:08X}")),
                word(3),
                float(7),
                float(8),
                float(9),
                float(14),
                float(15),
                object.text,
                object.label_hash.map(|label| format!("{label:08X}")),
                object.justification,
                object.leading,
                object.max_width,
                scripts.join(" ")
            );
        }
    }
    // `--language NAME` (`FRENCH`, `KOREAN`, ...): that language's text and
    // its fonts over GLOBALA's, as the front end loads them
    // (`feng::fonts_with_language`); English by default.
    let shown = args
        .windows(2)
        .find(|pair| pair[0] == "--language")
        .and_then(|pair| {
            language::Language::ALL
                .into_iter()
                .find(|l| l.name().eq_ignore_ascii_case(&pair[1]))
        })
        .unwrap_or(language::Language::English);
    language::set_current(shown);
    let language_file = read(root, shown.file()).unwrap_or_default();
    let strings = language::Strings::parse_wide(&language_file);
    let fonts = feng::fonts_with_language(
        &read(root, "GLOBAL/GLOBALA.BUN").unwrap_or_default(),
        &language_file,
    );
    // The package's own bundle first (`InGameDrag.bun` carries the drag
    // HUD's art), then the front end's.
    let mut all_packs = feng::texture_packs(&bundle);
    for name in TEXTURE_BUNDLES {
        if let Some(bytes) = read(root, name) {
            all_packs.extend(feng::texture_packs(&bytes));
        }
    }
    // The language fonts' glyphs and the custom gauges, packed a texture a
    // block.
    let packed_files = [
        "LANGUAGES/LanguageTextures.bin",
        "GLOBAL/HUD_CustomTextures_00.bin",
        // The photo shoots' art (`--shoot`).
        photo_shoot::ART_LOW,
        photo_shoot::ART_HIGH,
    ]
    .iter()
    .filter_map(|name| read(root, name))
    .map(|bytes| {
        let table = feng::packed_textures(&bytes);
        (bytes, table)
    })
    .collect::<Vec<_>>();
    // `--cribmap ROW[,PAGE]`: the crib's World Map on page PAGE's row ROW,
    // its map read and zoomed as the runtime's frames would.
    let crib_map = args
        .windows(2)
        .find(|pair| pair[0] == "--cribmap")
        .and_then(|pair| {
            let mut fields = pair[1].split(',').map(|f| f.parse::<usize>().unwrap_or(0));
            let (row, page) = (fields.next().unwrap_or(0), fields.next().unwrap_or(0));
            let globalb = read(root, "GLOBAL/GLOBALB.BUN")?;
            let catalogue = career::Catalogue::parse(&globalb)?;
            let tracks = career_crib_map::track_records(&globalb);
            let latched = [false, true, true, true, false, false, false, false];
            let records = race_records::Records::default();
            let mut screen =
                career_crib_map::Screen::open(&catalogue, &tracks, &records, &latched, &|hash| {
                    hash % 3 == 0
                });
            for _ in 0..page {
                screen.press(career_crib_map::Input::Right);
            }
            for _ in 0..row {
                screen.press(career_crib_map::Input::Down);
            }
            let mut bound = None;
            for _ in 0..120 {
                if let Some(track) = screen.tick(1.0 / 60.0) {
                    screen.loaded(track, true);
                    bound = Some(track);
                }
            }
            eprintln!(
                "crib map: stage {} row {} of {}, {:?}, map {:?} uv {:?}",
                screen.stage(),
                screen.selected,
                screen.rows().len(),
                screen.row(),
                bound,
                screen.uv
            );
            Some(screen)
        });
    // The World Map's image takes the track's own map (`0x4E0440`), its DXT3
    // alpha empty, drawn opaque as the runtime makes it.
    let crib_track = crib_map.as_ref().and_then(|screen| screen.bound);
    let track_map = feng::feng_hash(&match crib_track {
        Some(track) => career_crib_map::Screen::map_name(track),
        None => "TRACKMAP4000".to_string(),
    });
    if let Some(bytes) = read(
        root,
        &format!("TRACKS/TRACKMAP{}.BIN", crib_track.unwrap_or(4000)),
    ) {
        all_packs.push(bytes);
    }
    let texture = |hash: u32| -> Option<Texture> {
        let mut found = feng::pack_texture(&all_packs, hash).or_else(|| {
            packed_files.iter().find_map(|(bytes, table)| {
                let entry = table.iter().find(|entry| entry.hash == hash)?;
                feng::packed_texture(bytes, entry)
            })
        })?;
        if hash == track_map {
            for pixel in found.rgba.chunks_exact_mut(4) {
                pixel[3] = 255;
            }
        }
        Some(found)
    };
    // Changes as `fengrender.py`'s arguments: --only OBJ, --hide OBJ,
    // --tex OBJ=TEXTURE, --text OBJ=TEXT, --rot OBJ=DEG, --color OBJ=R,G,B,
    // --alpha OBJ=A, --uv OBJ=U0,V0,U1,V1, --script OBJ=SCRIPT@MS,
    // --pos OBJ=X,Y, --size OBJ=W,H, --tint OBJ=R,G,B,
    // --message HEX@MS, or a file of them after --args.
    let mut specs = args[4..].to_vec();
    if let Some(at) = specs.iter().position(|a| a == "--args") {
        let file = specs.get(at + 1).cloned().unwrap_or_default();
        specs.drain(at..(at + 2).min(specs.len()));
        for line in std::fs::read_to_string(file).unwrap_or_default().lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            specs.extend(line.splitn(2, ' ').map(str::to_string));
        }
    }
    // `--rest`, the default: every package drawn as its init and open
    // broadcast leave it (`feng::Package::rest`, the PC's but for flag
    // 0x40), as `feng::quads` draws; `--init` at `Init`'s first key.
    let at_init = specs.iter().any(|arg| arg == "--init");
    specs.retain(|arg| arg != "--rest" && arg != "--init");
    let mut changes = feng::Changes::default();
    let mut at = 0;
    while at + 1 < specs.len() {
        let (flag, value) = (specs[at].as_str(), specs[at + 1].clone());
        at += 2;
        let (object, rest) = value.split_once('=').unwrap_or((&value, ""));
        let floats = |text: &str| -> Vec<f32> {
            text.split(',')
                .filter_map(|v| v.trim().parse().ok())
                .collect()
        };
        match flag {
            "--only" => {
                changes
                    .only
                    .get_or_insert_with(Default::default)
                    .insert(u32::from_str_radix(object, 16).unwrap_or(feng::feng_hash(object)));
            }
            // An object by its name, or by its hash as eight hex digits.
            "--hide" | "--show" => {
                let hash = match u32::from_str_radix(object, 16) {
                    Ok(hash) if object.len() == 8 => hash,
                    _ => feng::feng_hash(object),
                };
                changes.by_hash.entry(hash).or_default().hidden = Some(flag == "--hide");
            }
            "--tex" => changes.object(object).texture = Some(feng::feng_hash(rest)),
            // An object by its name, or by its hash as eight hex digits.
            "--text" => {
                let hash = match u32::from_str_radix(object, 16) {
                    Ok(hash) if object.len() == 8 => hash,
                    _ => feng::feng_hash(object),
                };
                changes.by_hash.entry(hash).or_default().text = Some(rest.to_string());
            }
            "--rot" => changes.object(object).rotation = rest.parse().ok(),
            "--alpha" => changes.object(object).alpha = rest.parse::<f32>().ok().map(|a| a as u8),
            "--color" => {
                let c = floats(rest);
                if c.len() >= 3 {
                    changes.object(object).colour = Some([c[0] as u8, c[1] as u8, c[2] as u8, 255]);
                }
            }
            // A position, a size or a colour by the object's name or hash.
            "--pos" | "--size" | "--tint" => {
                let hash = match u32::from_str_radix(object, 16) {
                    Ok(hash) if object.len() == 8 => hash,
                    _ => feng::feng_hash(object),
                };
                let change = changes.by_hash.entry(hash).or_default();
                match (flag, &floats(rest)[..]) {
                    ("--pos", &[x, y]) => change.position = Some([x, y]),
                    ("--size", &[w, h]) => change.size = Some([w, h]),
                    (_, &[r, g, b]) => change.colour = Some([r as u8, g as u8, b as u8, 255]),
                    _ => {}
                }
            }
            "--uv" => {
                let c = floats(rest);
                if c.len() >= 4 {
                    changes.object(object).uv = Some([c[0], c[1], c[2], c[3]]);
                }
            }
            // A message as the package routes it, MS after it was sent
            // (`feng::deliver_at`), e.g. the parts browsers' side column
            // `--message 9F2182F0@100`.
            "--message" => {
                if let Some((message, ms)) = value.split_once('@') {
                    if let Ok(message) = u32::from_str_radix(message, 16) {
                        feng::deliver_at(
                            &mut changes,
                            &package,
                            message,
                            ms.parse().unwrap_or(0.0),
                        );
                    }
                }
            }
            // An object by its name or its hash, as `--hide` takes it.
            "--script" => {
                if let Some((script, ms)) = rest.split_once('@') {
                    let hash = match u32::from_str_radix(object, 16) {
                        Ok(hash) if object.len() == 8 => hash,
                        _ => feng::feng_hash(object),
                    };
                    changes.by_hash.entry(hash).or_default().script =
                        Some((feng::feng_hash(script), ms.parse().unwrap_or(0.0)));
                }
            }
            _ => {}
        }
    }
    // An icon screen as the runtime fills it: --icon NAME=LABEL (repeated; a
    // NAME of `#HEX` is the texture's hash), --selected N, --header TEXT, and
    // --mini COUNT:SELECTED for a mini-icon column beside it.
    let icons = specs
        .windows(2)
        .filter(|pair| pair[0] == "--icon")
        .filter_map(|pair| pair[1].split_once('='))
        .map(|(icon, label)| feng::IconRow {
            icon: match icon.strip_prefix('#') {
                Some(hex) => u32::from_str_radix(hex, 16).unwrap_or(0),
                None => feng::feng_hash(icon),
            },
            label: label.to_string(),
        })
        .collect::<Vec<_>>();
    if !icons.is_empty() {
        let value = |flag: &str| {
            specs
                .windows(2)
                .find(|pair| pair[0] == flag)
                .map(|pair| pair[1].clone())
        };
        let selected = value("--selected")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0usize);
        let (_, size) = feng::icon_master(&package);
        changes = feng::icon_screen(
            &package,
            &icons,
            selected,
            feng::scroller::target(selected, size),
            value("--header").as_deref(),
            300.0,
        );
        if let Some((count, at)) = value("--mini").as_deref().and_then(|v| v.split_once(':')) {
            let (count, at) = (count.parse().unwrap_or(0), at.parse().unwrap_or(0));
            // The rims' and spinners' sizes, their side column shown.
            let mut column = feng::SideColumn::default();
            column.step(&package, true, 0.0);
            column.step(&package, true, 1_000.0);
            column.changes(&mut changes, &package);
            feng::mini_column(
                &mut changes,
                &package,
                count,
                at,
                feng::column::target(at, 16.0),
            );
        }
    }
    // The options list as the runtime fills it: --row NAME=VALUE (repeated;
    // VALUE `slider:0.6:TEXT` for a slider, `<TEXT>` for arrows, a leading
    // `~` greys the row), --selected N, --header TEXT, --page TEXT.
    let list_rows = specs
        .windows(2)
        .filter(|pair| pair[0] == "--row")
        .filter_map(|pair| pair[1].split_once('='))
        .map(|(name, value)| {
            let (greyed, name) = match name.strip_prefix('~') {
                Some(rest) => (true, rest),
                None => (false, name),
            };
            let mut row = feng::ListRow {
                name: name.to_string(),
                greyed,
                ..Default::default()
            };
            if let Some(rest) = value.strip_prefix("slider:") {
                let (share, text) = rest.split_once(':').unwrap_or((rest, ""));
                row.slider = share.parse().ok();
                row.arrows = true;
                row.value = text.to_string();
            } else if let Some(inner) = value.strip_prefix('<').and_then(|v| v.strip_suffix('>')) {
                row.arrows = true;
                row.value = inner.to_string();
            } else {
                row.value = value.to_string();
            }
            row
        })
        .collect::<Vec<_>>();
    if !list_rows.is_empty() {
        let value = |flag: &str| {
            specs
                .windows(2)
                .find(|pair| pair[0] == flag)
                .map(|pair| pair[1].clone())
        };
        let selected = value("--selected")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0usize);
        let first = selected
            .saturating_sub(feng::list::VISIBLE / 2)
            .min(list_rows.len().saturating_sub(feng::list::VISIBLE));
        changes = feng::options_list(
            &package,
            &fonts,
            &list_rows,
            selected,
            first,
            value("--header").as_deref(),
            value("--page").as_deref(),
            500.0,
        );
    }
    // The parts browser as the runtime fills it: --cat ICON=LABEL (repeated),
    // --category N, --parts COUNT,SELECTED, --name, --price, --total, --header.
    let categories = specs
        .windows(2)
        .filter(|pair| pair[0] == "--cat")
        .filter_map(|pair| pair[1].split_once('='))
        .map(|(icon, label)| feng::IconRow {
            icon: feng::texture_hash_named(&all_packs, icon).unwrap_or(feng::feng_hash(icon)),
            label: label.to_string(),
        })
        .collect::<Vec<_>>();
    if !categories.is_empty() {
        let value = |flag: &str| {
            specs
                .windows(2)
                .find(|pair| pair[0] == flag)
                .map(|pair| pair[1].clone())
        };
        let category = value("--category")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0usize);
        let (_, size) = feng::icon_master(&package);
        let parts = value("--parts").and_then(|v| {
            let (count, selected) = v.split_once(',')?;
            let (count, selected) = (count.parse().ok()?, selected.parse().ok()?);
            Some((count, selected, feng::column::target(selected, 16.0)))
        });
        // In a list, the side column as its `ASSLESS` leaves it.
        let mut column = feng::SideColumn::default();
        column.step(&package, parts.is_some(), 0.0);
        column.step(&package, parts.is_some(), 1_000.0);
        changes = feng::parts_browser(
            &package,
            &feng::PartsBrowser {
                // --mini-icon NAME: one icon on every row (the vinyls').
                mini_icon: value("--mini-icon")
                    .map(|name| feng::texture_hash_named(&all_packs, &name).unwrap_or(0)),
                header: value("--header").unwrap_or_default(),
                categories,
                category,
                category_slide: feng::scroller::target(category, size),
                parts,
                name: value("--name").unwrap_or_default(),
                price: value("--price").unwrap_or_default(),
                total: value("--total").unwrap_or_default(),
                column,
            },
            300.0,
        );
    }
    // The package screen: --package HEADER, --icon rows as above, --selected N,
    // --part NAME=PRICE (repeated; PRICE `installed` or `owned`), --discount
    // LABEL, --saving AMOUNT, --total, --bars A,A',T,T',H,H' (installed and
    // previewed).
    if let Some(header) = specs
        .windows(2)
        .find(|pair| pair[0] == "--package")
        .map(|pair| pair[1].clone())
    {
        let value = |flag: &str| {
            specs
                .windows(2)
                .find(|pair| pair[0] == flag)
                .map(|pair| pair[1].clone())
        };
        let rows = specs
            .windows(2)
            .filter(|pair| pair[0] == "--icon")
            .filter_map(|pair| pair[1].split_once('='))
            .map(|(icon, label)| feng::IconRow {
                icon: feng::texture_hash_named(&all_packs, icon).unwrap_or(feng::feng_hash(icon)),
                label: label.to_string(),
            })
            .collect::<Vec<_>>();
        let parts = specs
            .windows(2)
            .filter(|pair| pair[0] == "--part")
            .filter_map(|pair| pair[1].split_once('='))
            .map(|(name, price)| feng::PackagePart {
                name: name.to_string(),
                price: price.parse().ok(),
                installed: price == "installed",
                owned: price == "installed" || price == "owned",
            })
            .collect::<Vec<_>>();
        let selected = value("--selected")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0usize);
        let (_, size) = feng::icon_master(&package);
        let bars = value("--bars")
            .map(|v| {
                v.split(',')
                    .filter_map(|x| x.parse::<f32>().ok())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let bar = |k: usize| {
            (
                bars.get(2 * k).copied().unwrap_or(0.3),
                bars.get(2 * k + 1).copied().unwrap_or(0.5),
            )
        };
        changes = feng::package_screen(
            &package,
            &feng::PackageScreen {
                header: Some(header),
                rows,
                selected,
                slide: feng::scroller::target(selected, size),
                contents: (!parts.is_empty()).then_some(parts),
                discount: (
                    value("--discount").unwrap_or_else(|| "10% Discount:".to_string()),
                    value("--saving").unwrap_or_else(|| "250".to_string()),
                ),
                total: value("--total").unwrap_or_default(),
                bars: [bar(0), bar(1), bar(2)],
                words: ("Installed".to_string(), "Owned".to_string()),
            },
            300.0,
        );
    }
    // The brand screen (`UI_PerformanceBrandSelect.fng`): --brandrow
    // NAME=BRAND:ICON (repeated; ICON the brand's name, `SKUNK2`, a trailing
    // `:<>` for a row whose brand steps), --selected N.
    let brand_rows = specs
        .windows(2)
        .filter(|pair| pair[0] == "--brandrow")
        .filter_map(|pair| pair[1].split_once('='))
        .map(|(name, rest)| {
            let mut fields = rest.split(':');
            let brand = fields.next().unwrap_or_default().to_string();
            let icon = fields.next().unwrap_or_default();
            feng::BrandScreenRow {
                name: name.to_string(),
                brand,
                icon: feng::feng_hash(&format!("DECAL_ICON_{icon}")),
                arrows: fields.next() == Some("<>"),
            }
        })
        .collect::<Vec<_>>();
    if !brand_rows.is_empty() {
        let selected = specs
            .windows(2)
            .find(|pair| pair[0] == "--selected")
            .and_then(|pair| pair[1].parse().ok())
            .unwrap_or(0usize);
        changes = feng::brand_screen(&package, &fonts, &brand_rows, selected, 300.0);
    }
    // The parts screen: --partrow NAME=PRICE (repeated), --selected N, --bars
    // T,T',P,P', --figures TORQUE,POWER.
    let part_rows = specs
        .windows(2)
        .filter(|pair| pair[0] == "--partrow")
        .filter_map(|pair| pair[1].split_once('='))
        .map(|(name, price)| feng::ListRow {
            name: name.to_string(),
            value: price.to_string(),
            ..Default::default()
        })
        .collect::<Vec<_>>();
    if !part_rows.is_empty() {
        let value = |flag: &str| {
            specs
                .windows(2)
                .find(|pair| pair[0] == flag)
                .map(|pair| pair[1].clone())
        };
        let selected = value("--selected")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0usize);
        let visible = feng::parts_screen::VISIBLE;
        let first = selected
            .saturating_sub(visible / 2)
            .min(part_rows.len().saturating_sub(visible));
        let bars = value("--bars")
            .map(|v| {
                v.split(',')
                    .filter_map(|x| x.parse::<f32>().ok())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let bar = |k: usize| {
            (
                bars.get(2 * k).copied().unwrap_or(0.3),
                bars.get(2 * k + 1).copied().unwrap_or(0.5),
            )
        };
        let figures = value("--figures").unwrap_or_default();
        let (torque, power) = figures.split_once(',').unwrap_or(("", ""));
        // A value of "Installed" or "Owned" is drawn as the original marks it.
        let purchased = part_rows
            .iter()
            .map(|row| row.value == "Installed" || row.value == "Owned")
            .collect::<Vec<_>>();
        changes = feng::parts_screen(
            &package,
            &fonts,
            &part_rows,
            &purchased,
            selected,
            first,
            [bar(0), bar(1)],
            [torque, power],
            300.0,
        );
    }
    // The paint screen: --swatches COUNT,SELECTED (a hue ramp stands in for
    // the paints), --icon rows for the types, --name, --price, --total;
    // --vinyl-colours, a vinyl's colours (no name bar).
    if let Some(spec) = specs
        .windows(2)
        .find(|pair| pair[0] == "--swatches")
        .map(|pair| pair[1].clone())
    {
        let value = |flag: &str| {
            specs
                .windows(2)
                .find(|pair| pair[0] == flag)
                .map(|pair| pair[1].clone())
        };
        let (count, selected) = spec.split_once(',').unwrap_or((&spec, "0"));
        let count = count.parse::<usize>().unwrap_or(60);
        let selected = selected.parse::<usize>().unwrap_or(0);
        let swatches = (0..count)
            .map(|k| {
                let h = k as f32 / count.max(1) as f32 * 6.0;
                let x = (1.0 - (h % 2.0 - 1.0).abs()) * 255.0;
                let (r, g, b) = match h as usize {
                    0 => (255.0, x, 0.0),
                    1 => (x, 255.0, 0.0),
                    2 => (0.0, 255.0, x),
                    3 => (0.0, x, 255.0),
                    4 => (x, 0.0, 255.0),
                    _ => (255.0, 0.0, x),
                };
                [r as u8, g as u8, b as u8]
            })
            .collect();
        let types = specs
            .windows(2)
            .filter(|pair| pair[0] == "--icon")
            .filter_map(|pair| pair[1].split_once('='))
            .map(|(icon, label)| feng::IconRow {
                icon: feng::texture_hash_named(&all_packs, icon).unwrap_or(feng::feng_hash(icon)),
                label: label.to_string(),
            })
            .collect::<Vec<_>>();
        let (_, size) = feng::icon_master(&package);
        changes = feng::paint_screen(
            &package,
            &feng::PaintScreen {
                types,
                selected_type: 1,
                slide: feng::scroller::target(1, size),
                swatches,
                selected,
                name: value("--name").unwrap_or_default(),
                price: value("--price").unwrap_or_default(),
                total: value("--total").unwrap_or_default(),
                focused: true,
                dimmed: false,
                vinyl_colours: specs.iter().any(|spec| spec == "--vinyl-colours"),
            },
            300.0,
        );
    }
    // The HUD as the runtime fills it: --hud RPM,KMH,GEAR,LIMITER,REDLINE,BOOST,FILL[,DRIFT]
    // (BOOST and FILL `-` for a car without them; DRIFT the drift HUD's angle).
    if let Some(spec) = specs
        .windows(2)
        .find(|pair| pair[0] == "--hud")
        .map(|pair| pair[1].clone())
    {
        let v = spec.split(',').collect::<Vec<_>>();
        let number = |k: usize| v.get(k).and_then(|x| x.parse::<f32>().ok());
        changes = feng::hud::changes(
            &feng::hud::Gauges {
                rpm: number(0).unwrap_or(0.0),
                speed: number(1).unwrap_or(0.0) / 3.6,
                kmh: true,
                gear: number(2).unwrap_or(2.0) as usize,
                clutch_in: true,
                limiter: number(3).unwrap_or(7000.0),
                redline: number(4).unwrap_or(6500.0),
                turbo: number(5),
                nitrous: number(6),
                hud_index: 0,
                tints: [None; 3],
                shift: None,
                drift_angle: number(7),
                clock: 0.0,
            },
            &strings,
        );
    }
    // The drag HUD as the runtime fills it: --drag
    // RPM,KMH,GEAR,LIMITER,REDLINE,BOOST,FILL,SHIFTRPM,WINDOW (`-` for none).
    if let Some(spec) = specs
        .windows(2)
        .find(|pair| pair[0] == "--drag")
        .map(|pair| pair[1].clone())
    {
        let v = spec.split(',').collect::<Vec<_>>();
        let number = |k: usize| v.get(k).and_then(|x| x.parse::<f32>().ok());
        let rpm = number(0).unwrap_or(0.0);
        let gear = number(2).unwrap_or(2.0) as usize;
        let pulse = match (number(7), number(8)) {
            (Some(point), Some(window)) => {
                feng::hud::drag_pulse(rpm, point, window, false, gear).map(|pulse| (pulse, 0.0))
            }
            _ => None,
        };
        let gauges = feng::hud::DragGauges {
            rpm,
            limiter: number(3).unwrap_or(7000.0),
            redline: number(4).unwrap_or(6500.0),
            speed: number(1).unwrap_or(0.0) / 3.6,
            kmh: true,
            gear,
            clutch_in: true,
            needle: (-43.0, 43.0),
            turbo: number(5),
            nitrous: number(6),
            pulse,
            nitrous_height: 256.0,
            position: Some((1, 2)),
            race_time: Some(12.34),
            heat: number(9).unwrap_or(0.0),
            heat_height: 256.0,
            message: None,
            redline_blink: None,
            clock: 0.0,
        };
        changes = feng::hud::drag_changes(&gauges, &package, &strings);
        changes.only = Some(
            feng::hud::drag_groups(&gauges)
                .into_iter()
                .flat_map(|(objects, _)| objects)
                .collect(),
        );
    }
    // Race Stats as the runtime fills it (item 175, N33): --stats
    // circuit|sprint|drag|drift[,INDEX] on three sample racers, the third
    // totaled on the second lap.
    if let Some(spec) = specs
        .windows(2)
        .find(|pair| pair[0] == "--stats")
        .map(|pair| pair[1].clone())
    {
        let (name, index) = spec
            .split_once(',')
            .map_or((spec.as_str(), 0), |(name, index)| {
                (name, index.parse::<usize>().unwrap_or(0))
            });
        let kind = race_stats::Kind {
            drift: name == "drift",
            drag: name == "drag",
            no_laps: name == "sprint" || name == "drag",
            laps: if name == "circuit" || name == "drift" {
                3
            } else {
                1
            },
        };
        let laps = |times: &[i64]| {
            if kind.drag || kind.no_laps {
                Vec::new()
            } else {
                times.to_vec()
            }
        };
        let racer =
            |rank: u32, name: &str, car: &str, result: u8, finish: i64| race_stats::Record {
                rank,
                name: name.to_string(),
                car: car.to_string(),
                result,
                finish,
                local: rank == 1,
                ..race_stats::Record::default()
            };
        let mut records = vec![
            race_stats::Record {
                top: 61.2,
                average: 38.4,
                shifts: race_stats::Shifts {
                    total: 14,
                    perfect: 9,
                    last: 4,
                },
                best_lap: 88_000,
                laps: laps(&[92_040, 88_000, 90_000]),
                score: 12_345.9,
                best_drift: 4_210,
                longest_drift: 6.25,
                ..racer(1, "Player", "240SX", 1, 270_040)
            },
            race_stats::Record {
                top: 58.0,
                average: 36.1,
                shifts: race_stats::Shifts {
                    total: 12,
                    perfect: 2,
                    last: 4,
                },
                best_lap: 86_000,
                laps: laps(&[86_000, 98_040, 99_000]),
                score: 9_870.0,
                best_drift: 2_500,
                longest_drift: 4.0,
                ..racer(2, "Racer", "RX-8", 1, 283_040)
            },
            race_stats::Record {
                top: 40.0,
                laps: laps(&[84_000, 0, 0]),
                ..racer(3, "Other", "Golf", 9, 0)
            },
        ];
        race_stats::rank_laps(&mut records, kind.laps);
        let index = index.min(records.len() - 1);
        changes = race_stats::changes(
            &package,
            &records,
            index,
            kind,
            0,
            0,
            index > 0,
            false,
            &strings,
        );
        for (name, change) in [
            "RACER_DATA",
            "OPTION_DATA_1",
            "OPTION_DATA_2",
            "TIME_DATA_1",
            "POSITION_DATA_1",
        ]
        .map(|name| (name, changes.by_hash.get(&feng::feng_hash(name))))
        {
            println!(
                "{name}: {:?} at {:?}",
                change.and_then(|c| c.text.clone()),
                change.and_then(|c| c.position)
            );
        }
    }
    // The World Map as the runtime fills it (item 71): --worldmap, --zoom ROW
    // (0, Full Map, to 5) and a sample legend, the second row picked and
    // the rings at the window's centre.
    if specs.iter().any(|arg| arg == "--worldmap") {
        let row = specs
            .windows(2)
            .find(|pair| pair[0] == "--zoom")
            .and_then(|pair| pair[1].parse::<usize>().ok())
            .unwrap_or(0)
            .min(5);
        let view = world_map::View::row(&world_map::ZOOM_ROWS[row]);
        // The drag and the Body shop crossed out of the maps.
        let crossed = [0x40C9_1BA7, 0x40C7_F697];
        let line = |icon: &str, tint: [u8; 3], label: u32, sponsor: bool| feng::LegendLine {
            icon: feng::feng_hash(icon),
            tint,
            label: strings.get(label).unwrap_or("?").to_string(),
            sponsor,
            hidden: crossed.contains(&label),
            faded: crossed.contains(&label),
        };
        changes = feng::world_map_screen(
            &package,
            &feng::WorldMapScreen {
                map_texture: track_map,
                uv: view.uv(),
                legend: vec![
                    line("MINIMAP_ICON_SAFE_HOUSE", [91, 2, 125], 0x9D53_BD10, false),
                    line("MINIMAP_ICON_CIRCUIT", [165, 60, 233], 0x268D_063C, true),
                    line("MINIMAP_ICON_CIRCUIT", [50, 130, 200], 0x40C9_1BA7, false),
                    line("MINIMAP_ICON_SAFE_HOUSE", [16, 112, 16], 0x40C7_F697, false),
                    line("MINIMAP_ICON_COP_STAR", [190, 180, 45], 0x2E37_E28B, false),
                ],
                selected_row: Some(1),
                rings: view.canvas_of(view.centre()),
                region: strings
                    .get(world_map::ZOOM_ROWS[row].label)
                    .map(str::to_string),
                triggers: ["L".to_string(), "R".to_string()],
                buttons: [
                    "X GPS or Teleport".to_string(),
                    format!(
                        "SELECT {}",
                        strings.get(world_map::filter_words(false)).unwrap_or("?")
                    ),
                    "CIRCLE Back".to_string(),
                    "Sticks: cursor, zoom".to_string(),
                    format!("SQUARE {}", strings.label("DEACTIVATE_GPS").unwrap_or("?")),
                ],
                // No touch in a still.
                keys: [0; 5],
                row_key: 0,
            },
            400.0,
        );
    }
    if let Some(screen) = crib_map.as_ref() {
        changes = screen.changes(&package, 0, &strings, 0.0);
    }
    // An icon row as the pause screens' code fills it, which the post-race
    // menu and the sponsor contract share (N37): --iconrow SELECTED,HASH,...
    // (the textures' hashes in hex), settled on the selection.
    if let Some(pair) = specs.windows(2).find(|pair| pair[0] == "--iconrow") {
        let mut fields = pair[1].split(',');
        let selected = fields
            .next()
            .and_then(|field| field.parse::<usize>().ok())
            .unwrap_or(0);
        let rows = fields
            .filter_map(|field| u32::from_str_radix(field, 16).ok())
            .map(|icon| feng::IconRow {
                icon,
                label: String::new(),
            })
            .collect::<Vec<_>>();
        let target = feng::scroller::target(selected, feng::icon_master(&package).1);
        for (hash, change) in
            feng::icon_screen(&package, &rows, selected, target, None, 0.0).by_hash
        {
            changes.by_hash.entry(hash).or_insert(change);
        }
    }
    // The photo shoots' screens as the runtime fills them (item 70, N40,
    // N46): --shoot engage|tabs|drive|showoff|picture|question|reward on
    // the screen's own package, the art by name with --art NAME (the
    // camera's, repeated for the extra) or --cover BACK,MAST,CHICK,EXTRA; a
    // question is drawn over the picture, a cover's back under it.
    let mut layers: Vec<(feng::Package, feng::Changes)> = Vec::new();
    if let Some(screen) = specs
        .windows(2)
        .find(|pair| pair[0] == "--shoot")
        .map(|pair| pair[1].clone())
    {
        let named = |flag: &str| -> Vec<Option<u32>> {
            specs
                .windows(2)
                .filter(|pair| pair[0] == flag)
                .flat_map(|pair| pair[1].split(',').map(str::to_string).collect::<Vec<_>>())
                .map(|name| (!name.is_empty() && name != "-").then(|| feng::feng_hash(&name)))
                .collect()
        };
        let art = named("--art");
        let mut camera = photo_shoot::Camera::new(photo_shoot::SetupPick::default());
        camera.mode = match screen.as_str() {
            "drive" => photo_shoot::Mode::ControlCar,
            "showoff" => photo_shoot::Mode::ShowOff,
            "picture" => photo_shoot::Mode::Picture,
            "question" => photo_shoot::Mode::Question { yes: true },
            _ => photo_shoot::Mode::Tabs,
        };
        camera.tab = match camera.mode {
            photo_shoot::Mode::ControlCar => photo_shoot::CONTROL_CAR,
            photo_shoot::Mode::ShowOff => photo_shoot::SHOW_OFF,
            _ => photo_shoot::TAKE_PICTURE,
        };
        let frontb = read(root, "FRONTEND/FrontB.lzc").unwrap_or_default();
        let from_frontb = |name: &str| {
            feng::packages(&frontb)
                .into_iter()
                .find(|(each, _)| each.eq_ignore_ascii_case(name))
                .map(|(_, body)| feng::Package::parse(&body))
        };
        match screen.as_str() {
            "engage" => {
                let text = photo_shoot::engage_text(2, "Simon", &strings);
                changes = photo_shoot::engage_changes(&text, 1000.0, &strings);
            }
            "reward" => {
                let cover = named("--cover");
                let slot = |k: usize| cover.get(k).copied().flatten();
                let art = photo_shoot::CoverArt {
                    back: slot(0),
                    mast: slot(1),
                    chick: slot(2),
                    extra: slot(3),
                };
                if let Some(back) = from_frontb(photo_shoot::BACK_PACKAGE) {
                    layers.push((back, photo_shoot::back_changes(&art)));
                }
                changes = photo_shoot::reward_changes(&art, 300.0, &strings);
            }
            _ => {
                let shown = photo_shoot::Art {
                    mast: art.first().copied().flatten(),
                    extra: art.get(1).copied().flatten(),
                    ms: 1000.0,
                };
                changes =
                    photo_shoot::preview_changes(&package, &camera, shown, 1000.0, 300.0, &strings);
            }
        }
        if screen == "question" {
            layers.push((package.clone(), changes.clone()));
            if let Some(small) = from_frontb(photo_shoot::QUESTION_PACKAGE) {
                layers.push((
                    small,
                    photo_shoot::question_changes(true, true, 300.0, &strings),
                ));
            }
        }
    }
    // The SMS screens (item 70, N55, `sms_screen`) on GLOBALB's messages:
    // twelve in the inbox, the first three read, the fourth selected; the
    // delete prompt over it; the first night's message alone; or the HUD's
    // envelope in state 2 or 4.
    if let Some(screen) = specs
        .windows(2)
        .find(|pair| pair[0] == "--sms")
        .map(|pair| pair[1].clone())
    {
        let globalb = read(root, "GLOBAL/GLOBALB.BUN").unwrap_or_default();
        let data = sms_data::MessageData::parse(&globalb).expect("GLOBALB's messages");
        let entry = |definition: usize, read: u8| sms_manager::Entry {
            definition,
            flags: sms_manager::Flags::from_bytes([read, 0, 0, 0]),
            body: 0,
            argument: 0,
            subject: 0,
        };
        let mut manager = sms_manager::Manager::default();
        if screen == "dialog" {
            let first_night = data
                .messages
                .iter()
                .position(|m| m.name == "SMS_INSTRUCTION")
                .unwrap_or(0);
            manager.entries.push(entry(first_night, 0));
        } else {
            for definition in 0..12 {
                manager
                    .entries
                    .push(entry(definition, u8::from(definition < 3)));
            }
        }
        match screen.as_str() {
            "envelope2" | "envelope4" => {
                let state = if screen == "envelope2" { 2 } else { 4 };
                let sender = sms_screen::manager_sender(&manager, &data);
                changes = sms_screen::envelope_changes(state, sender, 300.0).unwrap_or_default();
            }
            _ => {
                // Opened at 0, every press a tick later (the opening tick
                // ignores Delete).
                let (mut view, _) = sms_screen::Screen::open(&mut manager, &data, 0);
                for _ in 0..3 {
                    view.input(sms_screen::Input::Down, &mut manager, &data, 1);
                }
                if screen == "delete" {
                    view.input(sms_screen::Input::Delete, &mut manager, &data, 1);
                }
                match &view.page {
                    sms_screen::Page::Dialog { entry, .. } => {
                        let text = sms_screen::dialog_text(&manager, &data, *entry, &strings);
                        let mut words: Vec<u16> = text.body.encode_utf16().collect();
                        words.push(0);
                        let font = fonts.get(&feng::feng_hash(sms_display::BODY_FONT));
                        let cut = sms_display::body_rows(
                            Some(&words),
                            sms_display::BODY_WIDTH,
                            font,
                            &|_| 0,
                            None,
                        );
                        let rows: Vec<String> = cut
                            .rows
                            .iter()
                            .map(|r| String::from_utf16_lossy(r))
                            .collect();
                        println!("{} body rows: {:?}", rows.len(), rows);
                        changes = sms_screen::dialog_changes(&text, &rows, 0);
                    }
                    sms_screen::Page::Mailbox {
                        mailbox,
                        first,
                        question,
                    } => {
                        changes =
                            sms_screen::mailbox_changes(mailbox, *first, &manager, &data, &strings);
                        layers.push((package.clone(), changes.clone()));
                        if let Some(yes) = *question {
                            let frontb = read(root, "FRONTEND/FrontB.lzc").unwrap_or_default();
                            if let Some(small) = feng::packages(&frontb)
                                .into_iter()
                                .find(|(each, _)| {
                                    each.eq_ignore_ascii_case(photo_shoot::QUESTION_PACKAGE)
                                })
                                .map(|(_, body)| feng::Package::parse(&body))
                            {
                                let mut ask =
                                    photo_shoot::question_changes(yes, false, 300.0, &strings);
                                sms_screen::delete_prompt(
                                    &mut ask,
                                    [
                                        photo_shoot::question::BODY,
                                        photo_shoot::question::YES,
                                        photo_shoot::question::NO,
                                    ],
                                    &strings,
                                );
                                layers.push((small, ask));
                            }
                        }
                    }
                }
            }
        }
    }
    // The outrun's HUD (S13, `outrun_hud`) as the runtime fills it, its
    // fifth frame on: `--outrun PLAYER,OTHER`, the two gaps in metres.
    if let Some(gaps) = specs
        .windows(2)
        .find(|pair| pair[0] == "--outrun")
        .map(|pair| pair[1].clone())
    {
        let (player, other) = gaps.split_once(',').expect("--outrun PLAYER,OTHER");
        let (player, other): (f32, f32) = (player.parse().unwrap(), other.parse().unwrap());
        let mut hud = outrun_hud::Hud::default();
        let mut view = None;
        for k in 0..6 {
            view = Some(hud.step(&outrun_hud::Frame {
                now: k as f32 * 0.1,
                player_gap: player,
                others: vec![Some(other)],
                leader: player <= other,
                racing: true,
                feet: false,
            }));
        }
        let width = texture(outrun_hud::BAR).map_or(256.0, |texture| texture.width as f32);
        let (group, message) = outrun_hud::changes(&view.unwrap(), &package, width, &strings);
        changes.by_hash.extend(group.by_hash);
        changes.by_hash.extend(message.by_hash);
        let mut only = group.only.unwrap_or_default();
        only.extend(message.only.unwrap_or_default());
        changes.only = Some(only);
        println!(
            "outrun: bar {width} wide, {:?}",
            changes.by_hash.get(&outrun_hud::BAR)
        );
    }
    // The challenge's prompt (S13), `--outrun-prompt MS`.
    if let Some(ms) = specs
        .windows(2)
        .find(|pair| pair[0] == "--outrun-prompt")
        .map(|pair| pair[1].parse::<f32>().unwrap_or(0.0))
    {
        changes = outrun_hud::prompt_changes(ms);
    }
    // The tuning's setting screens: `--tuning CATEGORY[,CURRENT[,PRESSES]]`.
    if let Some(spec) = specs
        .windows(2)
        .find(|pair| pair[0] == "--tuning")
        .map(|pair| pair[1].clone())
    {
        let mut parts = spec.split(',');
        let name = parts.next().unwrap_or_default().to_ascii_lowercase();
        let mut number = || parts.next().and_then(|n| n.parse::<i32>().ok());
        let (current, presses) = (number().unwrap_or(0) as usize, number().unwrap_or(0));
        let category = tuning_menu::Category::ALL
            .into_iter()
            .find(|category| {
                format!("{category:?}")
                    .to_ascii_lowercase()
                    .starts_with(&name)
            })
            .expect("a tuning category");
        let metric = specs.iter().any(|arg| arg == "--metric");
        let globalb = read(root, "GLOBAL/GLOBALB.BUN").expect("GLOBALB");
        let shop = car_upgrades::Shop::parse(&globalb).expect("the shop");
        let mut fitted = shop.fit(&car_upgrades::Levels([3; 9])).parts;
        shop.fit_aero(&mut fitted, [3; 4], false);
        let mut tuner = car_tuning::Tuner::for_car(
            &globalb,
            "240SX",
            &shop.fit_parts(fitted),
            car_tuning::Setup::default(),
        )
        .expect("the tuner");
        tuner.metric = metric;
        let mut widgets = tuning_menu::Widgets::default();
        let rows = tuning_menu::rows(&tuner, category, &strings);
        let row = &rows[current.min(rows.len() - 1)];
        for _ in 0..presses.abs() {
            widgets.step(&mut tuner, row.setting, row.point, presses.signum());
        }
        let rows = tuning_menu::rows(&tuner, category, &strings);
        for row in &rows {
            println!("{row:?}");
        }
        let focus = tuning_screens::Focus {
            selected: current,
            first: tuning_screens::first_row(0, current, tuning_screens::visible(category)),
            point: current,
            nitrous: widgets.nitrous(&tuner),
            // The highlight at its brightest.
            pulse_ms: 600.0,
        };
        let filled =
            || tuning_screens::changes(&package, category, &rows, &focus, metric, &fonts, &strings);
        // What a frame of the page costs to lay out.
        let started = std::time::Instant::now();
        for _ in 0..200 {
            std::hint::black_box(feng::quads(&package, &filled(), &fonts, &strings));
        }
        println!("{:.0} us a frame", started.elapsed().as_secs_f64() * 5000.0);
        changes = filled();
    }
    // The dyno's two pages: `--dyno PROGRESS`.
    let mut dyno_lines = Vec::new();
    if let Some(progress) = specs
        .windows(2)
        .find(|pair| pair[0] == "--dyno")
        .map(|pair| pair[1].parse::<f32>().unwrap_or(1.0))
    {
        let engine = |scale: f64| car_dyno::Engine {
            idle: 800.0,
            redline: 7500.0,
            limiter: 8000.0,
            curve: [0.20, 0.24, 0.28, 0.31, 0.33, 0.33, 0.31, 0.28, 0.24].map(|t| t * scale),
        };
        let run = car_dyno::Results {
            top_speed: 60.0,
            zero_to_60: 6.5,
            zero_to_100: 15.25,
            peak_torque: 0.33,
            peak_torque_rpm: 5200.0,
            peak_power: 210.0,
            peak_power_rpm: 7100.0,
            ..Default::default()
        };
        if package.name.eq_ignore_ascii_case(dyno_screens::RESULTS) {
            let bars = [0.6, 0.45, 0.3];
            changes = dyno_screens::results(
                &package,
                false,
                Some(&run),
                None,
                Some(&run),
                bars,
                &strings,
            );
        } else {
            changes = dyno_screens::chart(false, progress, Some(&run), &strings);
            dyno_screens::curves(
                &car_dyno::chart(&engine(1.0), false),
                Some(&car_dyno::chart(&engine(0.7), false)),
                false,
                progress,
                |a, b, colour| dyno_lines.push((a, b, colour)),
            );
        }
    }
    if layers.is_empty() || specs.iter().all(|arg| arg != "--shoot" && arg != "--sms") {
        layers.clear();
        layers.push((package.clone(), changes.clone()));
    } else if !layers.iter().any(|(each, _)| each.name == package.name) {
        layers.push((package.clone(), changes.clone()));
    }
    if at_init {
        for (package, _) in &mut layers {
            for object in &mut package.objects {
                object.rest_words = object.init_words.clone();
                object.rest_matrix = object.init_matrix;
            }
        }
    }
    let quads: Vec<feng::Quad> = layers
        .iter()
        .flat_map(|(package, changes)| feng::quads(package, changes, &fonts, &strings))
        .collect();
    if std::env::var_os("FENG_CORNERS").is_some() {
        for quad in quads.iter().filter(|quad| !quad.glyph) {
            let [a, _, c, _] = quad.corners;
            println!(
                "{:08X} ({:.1},{:.1})-({:.1},{:.1})",
                package
                    .objects
                    .get(quad.object)
                    .map_or(0, |object| object.hash),
                a[0],
                a[1],
                c[0],
                c[1]
            );
        }
    }
    let mut cache = HashMap::<u32, Option<Texture>>::new();
    let mut frame = Frame {
        rgb: vec![[64.0, 72.0, 80.0]; W * H],
        alpha: vec![0.0; W * H],
    };
    let mut missing = std::collections::BTreeSet::new();
    for quad in &quads {
        let texture = quad
            .texture
            .and_then(|hash| cache.entry(hash).or_insert_with(|| texture(hash)).as_ref());
        if quad.texture.is_some() && texture.is_none() {
            missing.insert(format!("{:08X}", quad.texture.unwrap()));
            continue;
        }
        frame.quad(quad, texture);
    }
    for (a, b, [red, green, blue, alpha]) in dyno_lines {
        let steps = (b[0] - a[0]).abs().max((b[1] - a[1]).abs()).ceil().max(1.0);
        let share = f32::from(alpha) / 255.0;
        for step in 0..=steps as usize {
            let t = step as f32 / steps;
            let at = [0, 1].map(|k| (a[k] + (b[k] - a[k]) * t) as usize);
            let under = &mut frame.rgb[at[1] * W + at[0]];
            for (channel, over) in under.iter_mut().zip([red, green, blue]) {
                *channel += (f32::from(over) - *channel) * share;
            }
        }
    }
    write_png(&args[3], &frame.rgb);
    println!(
        "{}: {} objects, {} quads, {} textures missing {:?}",
        package.name,
        package.objects.len(),
        quads.len(),
        missing.len(),
        missing
    );
}
