//! Cooks the playable movies for the Vita's hardware decoder (item 170):
//! each played `.vp6`'s pictures and sound decoded by the port, encoded by
//! ffmpeg to H.264 and AAC, into the `.mvh` container `movie_mvh` reads,
//! with a `MANIFEST.txt`. This is a cook: run it only in the session that
//! packages the build that plays it, into `vita-build/movies-v1/`, which
//! goes to the data folder's `movies/v1/` on the card. The movies the
//! runtime never plays (`movie_cook::NOT_PLAYED`: the PC's logos, its
//! notice and `blank`) are not cooked; the manifest names them.
//!
//! Usage: moviecook <MOVIES dir> <out dir> [--only Scene16,DragTut]
//!        [--size 512x512] [--rate 25] [--crf 20] [--verify] [--keep-raw]
//!        [--ffmpeg <path>]
//!
//! The defaults are the source's 512 x 512 at 25 fps; the 2026-10-09
//! request was `--size 960x544 --rate 29.97 --crf 22`. `--ffmpeg` names the
//! ffmpeg to run, the one on the `PATH` by default.

#![allow(dead_code)]

#[path = "../accel_trans.rs"]
mod accel_trans;
#[path = "../aems.rs"]
mod aems;
#[path = "../aems_data.rs"]
mod aems_data;
#[path = "../ai_driver.rs"]
mod ai_driver;
#[path = "../ai_driver_tables.rs"]
mod ai_driver_tables;
#[path = "../ai_steering.rs"]
mod ai_steering;
#[path = "../car_audio.rs"]
mod car_audio;
#[path = "../crc32.rs"]
mod crc32;
#[path = "../ea_movie.rs"]
mod ea_movie;
#[path = "../gear_change.rs"]
mod gear_change;
#[path = "../movie_cook.rs"]
mod movie_cook;
#[path = "../movie_mvh.rs"]
mod movie_mvh;
#[path = "../native_math.rs"]
mod native_math;
#[path = "../sound_tables.rs"]
mod sound_tables;
#[path = "../spec_json.rs"]
mod spec_json;
#[path = "../vp6.rs"]
mod vp6;

use std::path::PathBuf;

const USAGE: &str = "moviecook <MOVIES dir> <out dir> [--only A,B] [--size WxH] [--rate 25|29.97|N/D] [--crf N] [--verify] [--keep-raw] [--ffmpeg <path>]";

fn rate(text: &str) -> Option<(u32, u32)> {
    match text {
        "25" => Some((819_175, 32_767)),
        "29.97" => Some((30_000, 1_001)),
        _ => {
            let (n, d) = text.split_once('/')?;
            Some((n.parse().ok()?, d.parse().ok()?))
        }
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut positional = Vec::new();
    let mut options = movie_cook::Options::default();
    let mut only: Option<Vec<String>> = None;
    let mut at = 0;
    while at < args.len() {
        let arg = args[at].as_str();
        let mut value = || {
            at += 1;
            args.get(at)
                .cloned()
                .ok_or(format!("{arg} needs a value\n{USAGE}"))
        };
        match arg {
            "--only" => only = Some(value()?.split(',').map(str::to_string).collect()),
            "--size" => {
                let v = value()?;
                let (w, h) = v.split_once('x').ok_or("--size is WxH")?;
                options.size = Some((
                    w.parse().map_err(|_| "--size's width")?,
                    h.parse().map_err(|_| "--size's height")?,
                ));
            }
            "--rate" => {
                let v = value()?;
                let parsed = rate(&v).ok_or("--rate is 25, 29.97 or N/D")?;
                // The source's own rate is no change.
                options.rate = (parsed != (819_175, 32_767)).then_some(parsed);
            }
            "--crf" => options.crf = value()?.parse().map_err(|_| "--crf is a number")?,
            "--verify" => options.verify = true,
            "--keep-raw" => options.keep_raw = true,
            "--ffmpeg" => options.ffmpeg = PathBuf::from(value()?),
            _ => positional.push(args[at].clone()),
        }
        at += 1;
    }
    if positional.len() != 2 {
        return Err(USAGE.into());
    }
    if !movie_cook::ffmpeg_present_at(&options.ffmpeg) {
        return Err(format!("{} does not run", options.ffmpeg.display()));
    }
    let (source, out) = (PathBuf::from(&positional[0]), PathBuf::from(&positional[1]));
    let mut manifest = String::new();
    for path in movie_cook::movies_in(&source) {
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if only
            .as_ref()
            .is_some_and(|only| !only.iter().any(|n| n == name))
        {
            continue;
        }
        if !movie_cook::played(name) {
            let line = format!("{name}: not played, not cooked");
            println!("{line}");
            manifest.push_str(&line);
            manifest.push('\n');
            continue;
        }
        match movie_cook::cook(&path, &out, &options) {
            Ok(report) => {
                let line = movie_cook::manifest_line(&report);
                println!("{line}");
                manifest.push_str(&line);
                manifest.push('\n');
            }
            // A movie with no sound is left to the VP6: the player's cooked
            // path wants the AAC (ours: the cook passes it over). `blank`,
            // the original's 1-frame placeholder, was the one; it is now
            // not played, above.
            Err(error) if error == "no sound" => {
                let _ = std::fs::remove_file(out.join(format!("{name}.h264")));
                let line = format!("{name}: no sound, left to the VP6");
                println!("{line}");
                manifest.push_str(&line);
                manifest.push('\n');
            }
            Err(error) => {
                eprintln!("{name}: {error}");
                return Err(format!("{name} did not cook"));
            }
        }
    }
    manifest.insert_str(
        0,
        &format!(
            "cooked movies v{} for {}\n",
            movie_mvh::COOKED_MOVIE_VERSION,
            movie_mvh::COOKED_MOVIE_DIRECTORY
        ),
    );
    std::fs::create_dir_all(&out).map_err(|error| error.to_string())?;
    std::fs::write(out.join("MANIFEST.txt"), manifest).map_err(|error| error.to_string())?;
    Ok(())
}
