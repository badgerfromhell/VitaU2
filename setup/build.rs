//! Embeds what the setup writes and cannot make itself:
//!
//! - the app, `NFSU2_VITA_VPK` (default the port's own build,
//!   `../target/armv7-sony-vita-newlibeabihf/release/nfsu2-vita.vpk`). With
//!   `--features public` it must be the port's public build, whose card
//!   folder the setup then writes;
//! - ffmpeg for the movie cook, `NFSU2_VITA_FFMPEG` (default the lean build
//!   `ffmpeg-lean/build.sh` makes, copied to
//!   `../../tools/installer/ffmpeg-lean/bin/`), zstd-compressed, with its licence
//!   (`NFSU2_VITA_FFMPEG_LICENSE`, default `LICENSE.txt` one folder above
//!   `bin/`) and source note (`NFSU2_VITA_FFMPEG_SOURCE`, default
//!   `licenses/ffmpeg-source.txt`). `NFSU2_VITA_FFMPEG=none` builds without
//!   it; the movie step is then skipped;
//! - the game's data folder on the card, as the port's `build.rs` has it:
//!   `ux0:data/NFSU2PORT` with `--features public`, `ux0:data/NFSU2VITA`
//!   without. `NFSU2_DATA_ROOT` is that card path, for the port's modules
//!   compiled in; `SETUP_DATA_DIR` the output's `ux0/data/...` folder;
//! - the build label and the cook's folders, read from the port's sources so
//!   they cannot disagree with a .vpk built from the same commit
//!   (`NFSU2_VITA_BUILD_LABEL` overrides the label);
//! - the port's licence and the app's third-party notices, `LICENSE` and
//!   `licenses/vpk-third-party.txt`: at the repository's root in the public
//!   tree, under `publish/root/` in the development one. The public setup
//!   needs both; a development one without them leaves them out.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn main() {
    let here = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let repo = here.parent().unwrap().to_path_buf();
    let beside = repo.parent().unwrap().to_path_buf();
    for name in [
        "NFSU2_VITA_VPK",
        "NFSU2_VITA_FFMPEG",
        "NFSU2_VITA_FFMPEG_LICENSE",
        "NFSU2_VITA_FFMPEG_SOURCE",
        "NFSU2_VITA_BUILD_LABEL",
    ] {
        println!("cargo:rerun-if-env-changed={name}");
    }

    // The data folder, the port's `build.rs`'s.
    let public = env::var_os("CARGO_FEATURE_PUBLIC").is_some();
    let root = if public {
        "ux0:data/NFSU2PORT"
    } else {
        "ux0:data/NFSU2VITA"
    };
    println!("cargo:rustc-env=NFSU2_DATA_ROOT={root}");
    println!("cargo:rustc-env=SETUP_DATA_DIR={}", card_to_folder(root));

    // The app's name as players read it: the public build's is its
    // repository's, VitaU2. `NFSU2_APP_RULE` underlines the capitals.
    let (name, caps) = if public {
        ("VitaU2", "VITAU2")
    } else {
        ("NFSU2 Vita", "NFSU2 VITA")
    };
    println!("cargo:rustc-env=NFSU2_APP_NAME={name}");
    println!("cargo:rustc-env=NFSU2_APP_CAPS={caps}");
    println!("cargo:rustc-env=NFSU2_APP_RULE={}", "=".repeat(caps.len()));
    // The setup's own file names: the .vpk it writes, the output folder.
    let file = if public { "VitaU2" } else { "NFSU2-Vita" };
    println!("cargo:rustc-env=NFSU2_APP_FILE={file}");

    // The app.
    let vpk = env::var_os("NFSU2_VITA_VPK")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            repo.join("target")
                .join("armv7-sony-vita-newlibeabihf")
                .join("release")
                .join("nfsu2-vita.vpk")
        });
    println!("cargo:rerun-if-changed={}", vpk.display());
    let bytes = fs::read(&vpk).unwrap_or_else(|e| {
        panic!(
            "the .vpk to embed, {}: {e}; set NFSU2_VITA_VPK to its path",
            vpk.display()
        )
    });
    write_if_changed(&out.join("app.vpk"), &bytes);

    // The port's label and cook folders.
    let src = repo.join("src");
    let label = env::var("NFSU2_VITA_BUILD_LABEL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            let version = package_version(&repo.join("Cargo.toml"));
            port_const(&src.join("main.rs"), "BUILD_LABEL", public, root, &version)
        });
    let cook = port_const(
        &src.join("record_cook.rs"),
        "COOKED_RECORD_DIRECTORY",
        public,
        root,
        "",
    );
    let movies = port_const(
        &src.join("movie_mvh.rs"),
        "COOKED_MOVIE_DIRECTORY",
        public,
        root,
        "",
    );
    println!("cargo:rustc-env=SETUP_BUILD_LABEL={label}");
    println!("cargo:rustc-env=SETUP_COOK_DIR={}", card_to_folder(&cook));
    println!(
        "cargo:rustc-env=SETUP_MOVIE_DIR={}",
        card_to_folder(&movies)
    );

    // The port's licence and the app's notices.
    for (name, rel) in [
        ("LICENSE.txt", "LICENSE"),
        ("vpk-third-party.txt", "licenses/vpk-third-party.txt"),
    ] {
        let found = [repo.join(rel), repo.join("publish").join("root").join(rel)]
            .into_iter()
            .find(|p| p.is_file());
        let text = match found {
            Some(path) => {
                println!("cargo:rerun-if-changed={}", path.display());
                fs::read(&path).unwrap()
            }
            None if public => panic!("the public setup needs {rel} at the repository's root"),
            None => {
                println!("cargo:warning=no {rel}: the output's licenses/ goes without it");
                Vec::new()
            }
        };
        write_if_changed(&out.join(name), &text);
    }

    // ffmpeg.
    let ffmpeg = match env::var("NFSU2_VITA_FFMPEG") {
        Ok(v) if v.eq_ignore_ascii_case("none") || v.is_empty() => None,
        Ok(v) => Some(PathBuf::from(v)),
        Err(_) => Some(
            beside
                .join("tools")
                .join("installer")
                .join("ffmpeg-lean")
                .join("bin")
                .join("ffmpeg.exe"),
        ),
    };
    let zst = out.join("ffmpeg.exe.zst");
    let licence_out = out.join("ffmpeg-LICENSE.txt");
    let source_out = out.join("ffmpeg-SOURCE.txt");
    match ffmpeg.filter(|p| p.is_file()) {
        Some(exe) => {
            println!("cargo:rerun-if-changed={}", exe.display());
            let licence = env::var_os("NFSU2_VITA_FFMPEG_LICENSE")
                .map(PathBuf::from)
                .unwrap_or_else(|| exe.parent().unwrap().parent().unwrap().join("LICENSE.txt"));
            let source = env::var_os("NFSU2_VITA_FFMPEG_SOURCE")
                .map(PathBuf::from)
                .unwrap_or_else(|| here.join("licenses").join("ffmpeg-source.txt"));
            println!("cargo:rerun-if-changed={}", licence.display());
            println!("cargo:rerun-if-changed={}", source.display());
            compress(&exe, &zst);
            let text = fs::read(&licence)
                .unwrap_or_else(|e| panic!("ffmpeg's licence, {}: {e}", licence.display()));
            write_if_changed(&licence_out, &text);
            let text = fs::read(&source)
                .unwrap_or_else(|e| panic!("ffmpeg's source note, {}: {e}", source.display()));
            write_if_changed(&source_out, &text);
        }
        None => {
            println!("cargo:warning=no ffmpeg embedded: the movie step will be skipped");
            write_if_changed(&zst, b"");
            write_if_changed(&licence_out, b"");
            write_if_changed(&source_out, b"");
        }
    }
}

/// `ux0:data/NFSU2VITA/cooked/v24` as the output's `ux0/data/NFSU2VITA/cooked/v24`.
fn card_to_folder(card: &str) -> String {
    card.replacen(':', "/", 1)
}

/// The value of the port's `const name: &str` in `file`, for this flavour:
/// a definition under `#[cfg(feature = "public")]` or
/// `#[cfg(not(feature = "public"))]` counts only in its own. Its value is a
/// literal, or `concat!` of literals, `env!("NFSU2_DATA_ROOT")` (`root`) and
/// `env!("CARGO_PKG_VERSION")` (`version`).
fn port_const(file: &Path, name: &str, public: bool, root: &str, version: &str) -> String {
    println!("cargo:rerun-if-changed={}", file.display());
    let text = fs::read_to_string(file)
        .unwrap_or_else(|e| panic!("the port's source {}: {e}", file.display()));
    let lines: Vec<&str> = text.lines().collect();
    let head = format!("const {name}: &str =");
    for (i, line) in lines.iter().enumerate() {
        let line = line.trim_start();
        let Some(rest) = line
            .strip_prefix("pub ")
            .unwrap_or(line)
            .strip_prefix(head.as_str())
        else {
            continue;
        };
        // The attributes above it (doc comments between are skipped).
        let mut wanted = true;
        for above in lines[..i].iter().rev().map(|l| l.trim()) {
            if above.starts_with("///") {
                continue;
            }
            if !above.starts_with("#[") {
                break;
            }
            let attr: String = above.chars().filter(|c| !c.is_whitespace()).collect();
            if attr == "#[cfg(feature=\"public\")]" {
                wanted = public;
            } else if attr == "#[cfg(not(feature=\"public\"))]" {
                wanted = !public;
            }
        }
        if !wanted {
            continue;
        }
        // The expression, to its `;` (rustfmt may break it over lines).
        let mut expr = rest.to_string();
        for next in &lines[i + 1..] {
            if expr.contains(';') {
                break;
            }
            expr.push_str(next);
        }
        let expr = expr.split(';').next().unwrap_or_default();
        return eval_str(expr, root, version)
            .unwrap_or_else(|| panic!("{}: `{name}` = {expr} is not read", file.display()));
    }
    panic!("{} holds no `{name}` for this build", file.display())
}

/// The string literals and known `env!`s of `expr`, joined in order.
fn eval_str(expr: &str, root: &str, version: &str) -> Option<String> {
    let mut out = String::new();
    let mut rest = expr.trim();
    let mut any = false;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("env!(\"") {
            let (var, tail) = after.split_once("\")")?;
            out.push_str(match var {
                "NFSU2_DATA_ROOT" => root,
                "CARGO_PKG_VERSION" if !version.is_empty() => version,
                _ => return None,
            });
            rest = tail;
            any = true;
        } else if let Some(after) = rest.strip_prefix('"') {
            let (literal, tail) = after.split_once('"')?;
            if literal.contains('\\') {
                return None;
            }
            out.push_str(literal);
            rest = tail;
            any = true;
        } else if let Some(tail) = rest.strip_prefix("concat!(") {
            rest = tail;
        } else {
            let c = rest.chars().next()?;
            if !(c.is_whitespace() || c == ',' || c == ')') {
                return None;
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    any.then_some(out)
}

/// `[package]`'s `version` in a `Cargo.toml`.
fn package_version(manifest: &Path) -> String {
    println!("cargo:rerun-if-changed={}", manifest.display());
    let text = fs::read_to_string(manifest).unwrap_or_default();
    let mut in_package = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package {
            if let Some(value) = line.strip_prefix("version") {
                if let Some(value) = value.trim_start().strip_prefix('=') {
                    return value.trim().trim_matches('"').to_string();
                }
            }
        }
    }
    String::new()
}

fn write_if_changed(path: &Path, bytes: &[u8]) {
    if fs::read(path).ok().as_deref() != Some(bytes) {
        fs::write(path, bytes).unwrap();
    }
}

/// zstd level 19 on every core, skipped when the source is the one compressed last.
fn compress(exe: &Path, zst: &Path) {
    let meta = fs::metadata(exe).unwrap();
    let stamp = format!("{} {:?}", meta.len(), meta.modified().ok());
    let stamp_file = zst.with_extension("stamp");
    if zst.is_file() && fs::read_to_string(&stamp_file).ok().as_deref() == Some(stamp.as_str()) {
        return;
    }
    let start = Instant::now();
    let input = fs::read(exe).unwrap();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()) as u32;
    let mut encoder = zstd::stream::Encoder::new(Vec::new(), 19).unwrap();
    encoder.multithread(threads).unwrap();
    std::io::copy(&mut &input[..], &mut encoder).unwrap();
    let packed = encoder.finish().unwrap();
    fs::write(zst, &packed).unwrap();
    fs::write(&stamp_file, stamp).unwrap();
    println!(
        "cargo:warning=ffmpeg embedded: {} -> {} bytes, zstd 19 on {threads} threads in {:.1} s",
        input.len(),
        packed.len(),
        start.elapsed().as_secs_f64()
    );
}
