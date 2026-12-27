//! Which objects stand differently once the original's package init and
//! open broadcast have run (`0x54E4A0`: `Init` and its chain on the dt-0
//! tick, the alpha-0 gate of `0x541DB0`, the open broadcast's responses
//! through `0x541FC0`, and flag `0x40`'s hide `0x51C860`), against the
//! port's `Init` at t = 0 (`tools/research-push/FENG_INIT.md` 4).
//!
//! Per package: each counted object (the topmost of a subtree whose own
//! visibility at rest differs) with why (the chain's walk, the open
//! responses, flag `0x40`), its subtree's drawn objects and area, and the
//! port code naming it; the objects whose place moves (pivot, position,
//! turn or size, words 4 to 16), z alone among them, which is the draw
//! level `0x51B850` sorts by and so changes what overlaps what; then
//! the objects the port's code shows by `hidden = Some(false)` (or
//! `Some(!..)`, within four lines of a mention) that rest hidden on the PC:
//! the screens draw the rest (`feng::quads`), so they draw nothing unless
//! their show script is run. That list is found by text, so it is a guide. With no package named, the packages
//! the port's source names (`*.fng` in `src/`).
//!
//! Usage: fenginit <game-root> [package.fng ...]
//!
//! e.g. `fenginit <nfsu2> UI_PostRaceStats.fng`

#[allow(dead_code)]
#[path = "../car_materials.rs"]
mod car_materials;
#[allow(dead_code)]
#[path = "../cash_hud.rs"]
mod cash_hud;
#[allow(dead_code)]
#[path = "../crc32.rs"]
mod crc32;
#[path = "../fe_touch.rs"]
#[allow(dead_code)]
mod fe_touch;
#[allow(dead_code)]
#[path = "../feng.rs"]
mod feng;
#[path = "../feng_census.rs"]
mod feng_census;
#[allow(dead_code)]
#[path = "../g_meter.rs"]
mod g_meter;
#[allow(dead_code)]
#[path = "../help_bar.rs"]
mod help_bar;
#[allow(dead_code)]
#[path = "../language.rs"]
mod language;
#[path = "../pad_bindings.rs"]
#[allow(dead_code)]
mod pad_bindings;
#[allow(dead_code)]
#[path = "../race_hud.rs"]
mod race_hud;
#[path = "../rear_zones.rs"]
#[allow(dead_code)]
mod rear_zones;
#[allow(dead_code)]
#[path = "../spec_json.rs"]
mod spec_json;
#[allow(dead_code)]
#[path = "../test_panel.rs"]
mod test_panel;
#[allow(dead_code)]
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[allow(dead_code)]
#[path = "../world_tpk.rs"]
mod world_tpk;

use std::collections::{BTreeSet, HashMap};

const SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src");

/// The port's source, file by file (relative name, lines).
fn sources() -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    let mut dirs = vec![std::path::PathBuf::from(SOURCE)];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                let name = path
                    .strip_prefix(SOURCE)
                    .map_or_else(|_| path.display().to_string(), |p| p.display().to_string());
                out.push((name, text.lines().map(str::to_string).collect()));
            }
        }
    }
    out.sort();
    out
}

/// The runs of `[A-Za-z0-9_]` in a line, with the byte after each.
fn words(line: &str) -> Vec<(&str, Option<u8>)> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut start = None;
    for (at, &b) in bytes.iter().chain(std::iter::once(&b' ')).enumerate() {
        let word = b.is_ascii_alphanumeric() || b == b'_';
        match (word, start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                out.push((&line[from..at], bytes.get(at).copied()));
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// The package names the source holds (`NAME.fng`, any case).
fn port_packages(sources: &[(String, Vec<String>)]) -> Vec<String> {
    let mut names = BTreeSet::new();
    for (_, lines) in sources {
        for line in lines {
            let lower = line.to_ascii_lowercase();
            let mut from = 0;
            while let Some(at) = lower[from..].find(".fng") {
                let end = from + at;
                let start = lower[..end]
                    .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .map_or(0, |k| k + 1);
                if start < end {
                    names.insert(format!("{}.fng", &lower[start..end]));
                }
                from = end + 4;
            }
        }
    }
    names.remove("package.fng");
    names.into_iter().collect()
}

/// What the source names: every string literal's word and every eight-digit
/// hex literal, by hash, with where; a `format!` pattern's `{}` tried as
/// 0 to 20; and the constants bound to one, followed through their name.
struct Names {
    /// hash -> the literal it came from.
    literal: HashMap<u32, String>,
    /// hash -> (file, line index) of each mention.
    places: HashMap<u32, Vec<(usize, usize)>>,
}

impl Names {
    fn read(sources: &[(String, Vec<String>)]) -> Self {
        let mut names = Names {
            literal: HashMap::new(),
            places: HashMap::new(),
        };
        let mut constants: Vec<(String, u32)> = Vec::new();
        for (file, (_, lines)) in sources.iter().enumerate() {
            for (row, line) in lines.iter().enumerate() {
                let mut hashes = Vec::new();
                for (k, piece) in line.split('"').enumerate() {
                    if k % 2 == 1 && !piece.is_empty() && piece.len() < 64 {
                        if piece
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                        {
                            let hash = feng::feng_hash(piece);
                            // An upper-case spelling first: the packages'.
                            let name = names.literal.entry(hash).or_insert_with(|| piece.into());
                            if name.bytes().any(|b| b.is_ascii_lowercase())
                                && !piece.bytes().any(|b| b.is_ascii_lowercase())
                            {
                                *name = piece.into();
                            }
                            hashes.push(hash);
                        } else if let Some((head, tail)) = piece.split_once('{') {
                            let tail = tail.split_once('}').map_or("", |(_, t)| t);
                            let plain =
                                |s: &str| s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
                            if !head.is_empty() && plain(head) && plain(tail) {
                                for n in 0..=20 {
                                    let name = format!("{head}{n}{tail}");
                                    let hash = feng::feng_hash(&name);
                                    names.literal.entry(hash).or_insert(name);
                                    hashes.push(hash);
                                }
                            }
                        }
                    }
                }
                for (word, _) in words(line) {
                    let digits = word.strip_prefix("0x").unwrap_or("").replace('_', "");
                    if digits.len() == 8 {
                        if let Ok(hash) = u32::from_str_radix(&digits, 16) {
                            hashes.push(hash);
                        }
                    }
                }
                let trimmed = line.trim_start();
                let bound = ["const ", "pub const ", "static ", "pub static "]
                    .iter()
                    .find_map(|prefix| trimmed.strip_prefix(prefix));
                if let (Some(rest), Some(&hash)) = (bound, hashes.first()) {
                    if let Some((ident, _)) = rest.split_once(':') {
                        constants.push((ident.trim().to_string(), hash));
                    }
                }
                for hash in hashes {
                    names.places.entry(hash).or_default().push((file, row));
                }
            }
        }
        // The constants' uses, by their name as a whole word.
        let by_ident: HashMap<&str, u32> = constants
            .iter()
            .map(|(ident, hash)| (ident.as_str(), *hash))
            .collect();
        for (file, (_, lines)) in sources.iter().enumerate() {
            for (row, line) in lines.iter().enumerate() {
                for (word, after) in words(line) {
                    if let (Some(&hash), false) = (by_ident.get(word), after == Some(b':')) {
                        let places = names.places.entry(hash).or_default();
                        if !places.contains(&(file, row)) {
                            places.push((file, row));
                        }
                    }
                }
            }
        }
        names
    }

    fn name(&self, object: &feng::Object) -> String {
        self.literal
            .get(&object.hash)
            .cloned()
            .unwrap_or_else(|| format!("#{:08X}", object.hash))
    }
}

fn kind(object: &feng::Object) -> &'static str {
    match object.kind {
        feng::kind::IMAGE => "image",
        feng::kind::STRING => "string",
        feng::kind::GROUP => "group",
        feng::kind::MOVIE => "movie",
        feng::kind::COLOURED_IMAGE => "cimage",
        feng::kind::MULTI_IMAGE => "mimage",
        _ => "other",
    }
}

fn script_name(id: u32) -> String {
    const NAMES: [&str; 22] = [
        "INIT",
        "HIDE",
        "HIDDEN",
        "SHOW",
        "CALL",
        "FADEIN",
        "FADEOUT",
        "FADE_IN",
        "FADE_OUT",
        "HIGHLIGHT",
        "UNHIGHLIGHT",
        "DIM",
        "UNDIM",
        "BLINK",
        "STATIC",
        "IDLE",
        "ANIMATE",
        "ANIMATION",
        "PULSE",
        "FLASH",
        "NORMAL",
        "INACTIVE",
    ];
    NAMES
        .iter()
        .find(|name| feng::feng_hash(name) == id)
        .map_or_else(|| format!("{id:08X}"), |name| name.to_string())
}

fn walk_text(object: &feng::Object, walk: &[u32], last: bool, animated: bool) -> String {
    let mut text = walk
        .iter()
        .map(|&id| script_name(id))
        .collect::<Vec<_>>()
        .join("->");
    if last && animated {
        let looping = walk
            .last()
            .and_then(|&id| object.script(id))
            .is_some_and(|s| s.chain.is_none());
        text.push_str(if looping { " (loops)" } else { " (cycle)" });
    }
    text
}

fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let Some(root) = args.first() else {
        eprintln!("Usage: fenginit <game-root> [package.fng ...]");
        std::process::exit(1);
    };
    let sources = sources();
    let names = Names::read(&sources);
    let wanted = if args.len() > 1 {
        args[1..].to_vec()
    } else {
        port_packages(&sources)
    };
    let packages = feng_census::packages_named(root, &wanted);
    let missing = wanted
        .iter()
        .filter(|name| {
            !packages
                .iter()
                .any(|(_, package)| package.name.eq_ignore_ascii_case(name))
        })
        .cloned()
        .collect::<Vec<_>>();
    println!(
        "packages {} of {} named, missing {missing:?}",
        packages.len(),
        wanted.len()
    );
    let (mut extra, mut reverse, mut init_movers, mut rest_movers) = (0, 0, 0, 0);
    let (mut init_levels, mut rest_levels) = (0, 0);
    let mut masters_moved = 0;
    let mut shown_hidden = Vec::new();
    let places = |hash: u32| -> Vec<String> {
        names
            .places
            .get(&hash)
            .map(|places| {
                places
                    .iter()
                    .map(|&(file, row)| format!("{}:{}", sources[file].0, row + 1))
                    .collect()
            })
            .unwrap_or_default()
    };
    for (bundle, package) in &packages {
        let census = feng_census::census(package);
        let objects = &package.objects;
        println!(
            "\n== {} ({bundle}) open {:?}",
            package.name,
            census
                .open_messages
                .iter()
                .map(|(ms, message)| format!("{message:08X}@{ms}"))
                .collect::<Vec<_>>()
        );
        let mut rows = census.rows.clone();
        rows.sort_by(|a, b| b.area.total_cmp(&a.area));
        for row in &rows {
            let object = &objects[row.index];
            let rest = &census.rests[row.index];
            let mut why = Vec::new();
            if object.flags & feng_census::FLAG_CONSOLE != 0 {
                why.push("flag 0x40".to_string());
            }
            for (k, (message, walk)) in rest.walks.iter().enumerate() {
                let last = k + 1 == rest.walks.len();
                let text = walk_text(object, walk, last, rest.animated);
                why.push(if *message == 0 {
                    format!("init {text}")
                } else {
                    format!("open {message:08X} {text}")
                });
            }
            let refs = places(object.hash);
            println!(
                "  {:<5} {:<28} {:08X} {:<6} flags {:08X} alpha {:>3} -> {:?} | {} | drawn {} area {:.0} | code {}{}",
                if row.port_extra { "EXTRA" } else { "MISS" },
                names.name(object),
                object.guid,
                kind(object),
                object.flags,
                row.init_alpha,
                row.rest_alpha,
                why.join("; "),
                row.drawn,
                row.area,
                if refs.is_empty() { "-".to_string() } else { refs.len().to_string() },
                if object.text.is_empty() {
                    String::new()
                } else {
                    format!(" {:?}", object.text.chars().take(24).collect::<String>())
                },
            );
            if row.port_extra {
                extra += 1;
            } else {
                reverse += 1;
            }
        }
        for (label, movers) in [("init", &census.init_movers), ("rest", &census.rest_movers)] {
            for mover in movers {
                let object = &objects[mover.index];
                let name = names.name(object);
                let rest = match label {
                    "init" => &census.after_init[mover.index],
                    _ => &census.rests[mover.index],
                };
                // The turn about the screen's normal, which a script may
                // change with the size (a vertical bar turned).
                let degrees = |words: &[u32]| {
                    let [z, w] = [12, 13].map(|k| feng::float(words, k));
                    (2.0 * z.atan2(w)).to_degrees().round()
                };
                let mut changed = mover
                    .words
                    .iter()
                    .map(|&k| feng_census::place_word(k))
                    .collect::<Vec<_>>();
                changed.dedup();
                println!(
                    "  MOVED {label} {:<28} {:08X} {:<6} {} | x,y,z,w,h {:?} -> {:?} turn {} -> {} | {}",
                    name,
                    object.guid,
                    kind(object),
                    changed.join(","),
                    mover.init,
                    mover.rest,
                    degrees(&object.init_words),
                    degrees(&rest.words),
                    rest.walks
                        .iter()
                        .map(|(m, w)| format!("{m:08X} {}", walk_text(object, w, false, false)))
                        .collect::<Vec<_>>()
                        .join("; ")
                );
                if name.ends_with("_MASTER") {
                    masters_moved += 1;
                }
            }
            let level_only = movers.iter().filter(|mover| mover.level_only()).count();
            if label == "init" {
                init_movers += movers.len();
                init_levels += level_only;
            } else {
                rest_movers += movers.len();
                rest_levels += level_only;
            }
        }
        // Shown by the port's code through `hidden = Some(false)` or
        // `Some(!..)` near a mention, but resting hidden (its own alpha or
        // a parent's) on the PC, flag 0x40 aside.
        let by_guid = objects
            .iter()
            .enumerate()
            .map(|(index, object)| (object.guid, index))
            .collect::<HashMap<_, _>>();
        for (index, object) in objects.iter().enumerate() {
            let hidden_at_rest = std::iter::successors(Some(index), |&at| {
                objects[at]
                    .parent
                    .and_then(|guid| by_guid.get(&guid).copied())
            })
            .any(|at| feng_census::alpha_range(&objects[at], &census.rests[at]).1 as i32 <= 0);
            if !hidden_at_rest || names.places.get(&object.hash).is_none() {
                continue;
            }
            let shows = names.places[&object.hash]
                .iter()
                .filter(|&&(file, row)| {
                    let lines = &sources[file].1;
                    (row..(row + 4).min(lines.len())).any(|k| {
                        let line = &lines[k];
                        line.contains("hidden")
                            && (line.contains("Some(false)") || line.contains("Some(!"))
                    })
                })
                .map(|&(file, row)| format!("{}:{}", sources[file].0, row + 1))
                .collect::<Vec<_>>();
            if !shows.is_empty() {
                shown_hidden.push(format!(
                    "  {:<32} {:<28} {:08X} rest alpha {:?} | {}",
                    package.name,
                    names.name(object),
                    object.guid,
                    feng_census::alpha_range(object, &census.rests[index]),
                    shows.join(" ")
                ));
            }
        }
    }
    println!("\nShown by `hidden = Some(false)` and resting hidden on the PC:");
    for line in &shown_hidden {
        println!("{line}");
    }
    println!(
        "\ntotal: {} counted, {extra} drawn by the port and not the PC, {reverse} the reverse; \
         placed differently by Init's walk {init_movers} ({init_levels} only the level z), \
         at rest {rest_movers} ({rest_levels} only the level z), masters {masters_moved}",
        extra + reverse
    );
}
