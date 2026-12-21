//! The movie cook (item 170, the 2026-10-09 ruling; MOVIES.md 3): each
//! playable movie's VP6 pictures decoded by the port's own decoder (every
//! frame ffmpeg's bit for bit, `cfc296b`) and its EA sound by the port's
//! (nearer the original's float filter `0x734BF4` than ffmpeg's floor),
//! then H.264 and AAC by ffmpeg, into the [`crate::movie_mvh`] container
//! the Vita's hardware decoder plays. Host only: it runs `ffmpeg` with
//! libx264, aac and soxr (8.0.1 on Linux, 8.1 on Windows), by the path in
//! [`Options::ffmpeg`]; on Windows with no console window of its own.
//!
//! The defaults are the source's own: its 512 x 512 and its 25 fps
//! (`819175/32767`, which the original's admission counts against,
//! `0x6FEE07`). The 2026-10-09 request (960 x 544 at 29.97, CRF 22) is one
//! flag away: 29.97 repeats one picture in five, and 960 x 544 is an
//! upscale for about 40% more bits (the challenge in the worklog).
//!
//! ffmpeg's EA demuxer is not used: it floors the sound and ends a file at
//! `SCEl`, where 16 movies carry 594 more pictures after it.

use crate::ea_movie;
use crate::movie_mvh::{self, Cooked, Header};
use crate::vp6;
use std::ffi::OsStr;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The cook's choices.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// The pictures scaled to this (lanczos); none, the source's own.
    pub size: Option<(u16, u16)>,
    /// The output rate as a fraction; none, the source's own.
    pub rate: Option<(u32, u32)>,
    pub crf: u8,
    /// ffmpeg's decode of the cook checked against itself, its Adler-32s
    /// kept for the device's check.
    pub verify: bool,
    /// The intermediate `.h264` and `.aac` kept beside the cook.
    pub keep_raw: bool,
    /// The ffmpeg to run: a path, or a name found on the `PATH`.
    pub ffmpeg: PathBuf,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            size: None,
            rate: None,
            crf: 20,
            verify: false,
            keep_raw: false,
            ffmpeg: PathBuf::from(FFMPEG),
        }
    }
}

/// What a cook made.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub name: String,
    pub pictures: usize,
    pub keyframes: usize,
    pub sound_frames: usize,
    pub bytes: usize,
    pub crc: u32,
}

/// The source's fingerprint: its size and the CRC-32 of its first and last
/// 64 KiB.
pub fn fingerprint(file: &[u8]) -> (u64, u32, u32) {
    let span = 64 * 1024;
    let first = &file[..file.len().min(span)];
    let last = &file[file.len().saturating_sub(span)..];
    (
        file.len() as u64,
        crate::crc32::checksum(first),
        crate::crc32::checksum(last),
    )
}

/// The ffmpeg [`Options`] runs by default: the one on the `PATH`.
pub const FFMPEG: &str = "ffmpeg";

/// A command for `ffmpeg`; on Windows it opens no console window
/// (`CREATE_NO_WINDOW`), so a windowed program running the cook shows none.
pub fn ffmpeg_command(ffmpeg: &Path) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Whether the ffmpeg at `ffmpeg` answers.
pub fn ffmpeg_present_at(ffmpeg: &Path) -> bool {
    ffmpeg_command(ffmpeg)
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Whether the `ffmpeg` on the `PATH` answers.
pub fn ffmpeg_present() -> bool {
    ffmpeg_present_at(Path::new(FFMPEG))
}

/// A picture's visible planes, Y then U then V, row by row (yuv420p).
fn planes(picture: &vp6::Picture, out: &mut Vec<u8>) {
    out.clear();
    for y in 0..picture.height {
        out.extend_from_slice(&picture.y[y * picture.y_stride..][..picture.width]);
    }
    for plane in [picture.u, picture.v] {
        for y in 0..picture.height / 2 {
            out.extend_from_slice(&plane[y * picture.uv_stride..][..picture.width / 2]);
        }
    }
}

fn run(command: &mut Command, what: &str) -> Result<(), String> {
    let output = command
        .stderr(Stdio::piped())
        .output()
        .map_err(|error| format!("{what}: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let tail = String::from_utf8_lossy(&output.stderr);
        let tail: String = tail.lines().rev().take(4).collect::<Vec<_>>().join(" / ");
        Err(format!("{what} failed: {tail}"))
    }
}

/// `source` (a `.vp6`) cooked into `out_dir/<name>.mvh`.
pub fn cook(source: &Path, out_dir: &Path, options: &Options) -> Result<Report, String> {
    let name = source
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or("no name")?
        .to_string();
    let file = std::fs::read(source).map_err(|error| format!("{}: {error}", source.display()))?;
    let movie = ea_movie::parse(&file).ok_or("not an EA movie")?;
    let (width, height) = (usize::from(movie.width), usize::from(movie.height));
    let source_rate = (819_175u32, 32_767u32);
    let rate_text = |rate: (u32, u32)| format!("{}/{}", rate.0, rate.1);
    let keyframes: Vec<usize> = movie
        .video
        .iter()
        .enumerate()
        .filter(|(_, (key, _))| *key)
        .map(|(index, _)| index)
        .collect();
    std::fs::create_dir_all(out_dir).map_err(|error| error.to_string())?;
    let h264 = out_dir.join(format!("{name}.h264"));
    let aac = out_dir.join(format!("{name}.aac"));

    // The pictures: the port's VP6, raw to ffmpeg's libx264, an access unit
    // delimiter before every picture, no B-frames, the source's keyframes
    // forced and no others.
    let rate = f64::from(source_rate.0) / f64::from(source_rate.1);
    let force = keyframes
        .iter()
        .map(|&index| format!("{:.6}", index as f64 / rate))
        .collect::<Vec<_>>()
        .join(",");
    let mut video = ffmpeg_command(&options.ffmpeg);
    video.args(["-hide_banner", "-loglevel", "error", "-y"]);
    video.args(["-f", "rawvideo", "-pix_fmt", "yuv420p"]);
    video.args(["-s", &format!("{width}x{height}")]);
    video.args(["-r", &rate_text(source_rate), "-i", "-"]);
    if let Some((w, h)) = options.size {
        video.args(["-vf", &format!("scale={w}:{h}:flags=lanczos")]);
    }
    if let Some(out_rate) = options.rate {
        video.args(["-r", &rate_text(out_rate)]);
    }
    video.args(["-c:v", "libx264", "-profile:v", "high", "-level", "4.0"]);
    video.args(["-crf", &options.crf.to_string(), "-bf", "0", "-refs", "3"]);
    video.args([
        "-x264-params",
        "aud=1:scenecut=0:keyint=100000:min-keyint=1",
    ]);
    video.args([
        "-force_key_frames",
        &force,
        "-color_range",
        "pc",
        "-f",
        "h264",
    ]);
    video.arg(&h264);
    let mut child = video
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("ffmpeg: {error}"))?;
    {
        let mut stdin = child.stdin.take().ok_or("no stdin")?;
        let mut decoder = vp6::Decoder::new();
        let mut buffer = Vec::with_capacity(width * height * 3 / 2);
        for (index, (_, payload)) in movie.video.iter().enumerate() {
            decoder
                .decode(payload)
                .map_err(|error| format!("picture {index}: {error:?}"))?;
            let picture = decoder.picture().ok_or("no picture")?;
            planes(&picture, &mut buffer);
            stdin
                .write_all(&buffer)
                .map_err(|error| format!("ffmpeg's input: {error}"))?;
        }
    }
    let output = child
        .wait_with_output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "libx264 failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }

    // The sound: the port's EA decode at its own rate, to 48 kHz by soxr,
    // AAC at 160 kb/s in ADTS.
    let audio = movie.audio.ok_or("no sound")?;
    let mut decoder = ea_movie::AudioDecoder::default();
    let mut samples = Vec::new();
    for block in &movie.audio_blocks {
        decoder.block(block, audio.channels, &mut samples);
    }
    let channels = audio.channels.max(1);
    encode_aac_with(&options.ffmpeg, &samples, audio.rate, channels, &aac)?;

    // Read back, checked: a unit a source picture at the source's rate, the
    // IDRs where its keyframes were.
    let stream = std::fs::read(&h264).map_err(|error| error.to_string())?;
    let pictures = movie_mvh::split_annexb_au(&stream);
    if options.rate.is_none() {
        if pictures.len() != movie.video.len() {
            return Err(format!(
                "{} access units for {} pictures",
                pictures.len(),
                movie.video.len()
            ));
        }
        let idrs: Vec<usize> = pictures
            .iter()
            .enumerate()
            .filter(|(_, (key, _))| *key)
            .map(|(index, _)| index)
            .collect();
        if idrs != keyframes {
            return Err(format!("IDRs at {idrs:?}, keyframes at {keyframes:?}"));
        }
    }
    let adts = std::fs::read(&aac).map_err(|error| error.to_string())?;
    let sound: Vec<Vec<u8>> = movie_mvh::split_adts(&adts)
        .into_iter()
        .map(<[u8]>::to_vec)
        .collect();
    let checks = if options.verify {
        framecrc(&options.ffmpeg, &h264)?
    } else {
        Vec::new()
    };
    let (source_size, source_first, source_last) = fingerprint(&file);
    let (out_w, out_h) = options.size.unwrap_or((movie.width, movie.height));
    let out_rate = options.rate.unwrap_or(source_rate);
    let per_channel = samples.len() / channels;
    let header = Header {
        version: movie_mvh::COOKED_MOVIE_VERSION,
        width: out_w,
        height: out_h,
        frames: pictures.len() as u32,
        rate_numerator: out_rate.0,
        rate_denominator: out_rate.1,
        bottom_up: true,
        refs: 3,
        audio_rate: 48_000,
        channels: 2,
        samples: (per_channel as u64 * 48_000 / u64::from(audio.rate.max(1))) as u32,
        // ffmpeg's AAC encoder's initial padding: one frame.
        priming: movie_mvh::AAC_FRAME,
        keyframes: pictures.iter().filter(|(key, _)| *key).count() as u32,
        source_size,
        source_first,
        source_last,
    };
    let cooked = Cooked {
        header,
        pictures,
        sound,
        checks,
    };
    let bytes = movie_mvh::write(&cooked);
    let path = out_dir.join(format!("{name}.{}", movie_mvh::EXTENSION));
    std::fs::write(&path, &bytes).map_err(|error| error.to_string())?;
    if !options.keep_raw {
        let _ = std::fs::remove_file(&h264);
        let _ = std::fs::remove_file(&aac);
    }
    Ok(Report {
        name,
        pictures: cooked.pictures.len(),
        keyframes: cooked.header.keyframes as usize,
        sound_frames: cooked.sound.len(),
        bytes: bytes.len(),
        crc: crate::crc32::checksum(&bytes),
    })
}

/// The sound's step of [`cook`] by the `ffmpeg` on the `PATH`: `samples`
/// (interleaved, `channels` at `rate`) to 48 kHz by soxr and AAC at 160
/// kb/s in ADTS, into `out`. Its own function so the hardware check's host
/// test (`pcm_check`) encodes on the cook's real arguments.
pub fn encode_aac(samples: &[i16], rate: u32, channels: usize, out: &Path) -> Result<(), String> {
    encode_aac_with(Path::new(FFMPEG), samples, rate, channels, out)
}

/// [`encode_aac`] by the ffmpeg at `ffmpeg`.
pub fn encode_aac_with(
    ffmpeg: &Path,
    samples: &[i16],
    rate: u32,
    channels: usize,
    out: &Path,
) -> Result<(), String> {
    let mut sound = ffmpeg_command(ffmpeg);
    sound.args(["-hide_banner", "-loglevel", "error", "-y"]);
    sound.args(["-f", "s16le", "-ar", &rate.to_string()]);
    sound.args(["-ac", &channels.to_string(), "-i", "-"]);
    sound.args(["-af", "aresample=48000:resampler=soxr", "-ac", "2"]);
    sound.args(["-c:a", "aac", "-b:a", "160k", "-f", "adts"]);
    sound.arg(out);
    let mut child = sound
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("ffmpeg: {error}"))?;
    {
        let mut stdin = child.stdin.take().ok_or("no stdin")?;
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        stdin
            .write_all(&bytes)
            .map_err(|error| format!("ffmpeg's input: {error}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "aac failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(())
}

/// ffmpeg's decode of `h264`: each picture's Adler-32 (`-f framecrc`).
fn framecrc(ffmpeg: &Path, h264: &Path) -> Result<Vec<u32>, String> {
    let output = ffmpeg_command(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(h264)
        .args(["-f", "framecrc", "-"])
        .stderr(Stdio::piped())
        .output()
        .map_err(|error| format!("ffmpeg: {error}"))?;
    if !output.status.success() {
        return Err("framecrc failed".into());
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.rsplit(',').next())
        .filter_map(|crc| u32::from_str_radix(crc.trim().trim_start_matches("0x"), 16).ok())
        .collect())
}

/// The movies the runtime never plays, by name: the PC's boot logos and
/// notice (`ealogo`, `THX_logo`, `PSA`), which nothing in the port asks for,
/// and `blank`, the original's silent one-picture placeholder, which the
/// port does not play either (a missing movie passes at once,
/// `movie_queue`) and the cook cannot take (no sound).
pub const NOT_PLAYED: [&str; 4] = ["ealogo", "THX_logo", "PSA", "blank"];

/// Whether the runtime plays the movie `name` (a file stem, any case).
pub fn played(name: &str) -> bool {
    !NOT_PLAYED
        .iter()
        .any(|unplayed| unplayed.eq_ignore_ascii_case(name))
}

/// The movies the runtime plays out of the game at `game`, by name: every
/// `.vp6` in its `MOVIES` folder (a put-aside `.vp6.bak` not) the runtime
/// asks for: the career's scenes, the races' intros and outros, the shops'
/// and the tutorials (`movie_queue`), and `FMVOpening`, the front end's
/// attract movie, when the install has it. Not the [`NOT_PLAYED`] ones.
pub fn movies(game: &Path) -> Vec<PathBuf> {
    movies_in(&game.join("MOVIES"))
        .into_iter()
        .filter(|path| path.file_stem().and_then(OsStr::to_str).is_some_and(played))
        .collect()
}

/// Every `.vp6` in `dir` (the put-aside `.bak` ones not), by name, played
/// or not.
pub fn movies_in(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<_> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("vp6"))
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// The manifest's line for a report.
pub fn manifest_line(report: &Report) -> String {
    format!(
        "{}.{} pictures={} keyframes={} sound_frames={} bytes={} crc32={:08X}",
        report.name,
        movie_mvh::EXTENSION,
        report.pictures,
        report.keyframes,
        report.sound_frames,
        report.bytes,
        report.crc
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Scene16 end to end, when ffmpeg and the data are there: 415 access
    /// units (ffmpeg's EA demuxer stops at 391), the IDRs at the source's
    /// keyframes, the sound to the header's count at 48 kHz, written to a
    /// scratch directory and removed.
    /// The game's tree: `NFSU2_DATA`, else `../nfsu2` beside the package.
    fn game() -> PathBuf {
        PathBuf::from(std::env::var("NFSU2_DATA").unwrap_or_else(|_| "../nfsu2".to_string()))
    }

    /// The played movies: the boot logos, the notice and `blank` left out
    /// whatever their case, every other `.vp6` in; on this install the 24
    /// `movies/v1` holds (its `FMVOpening` put aside as a `.bak`).
    #[test]
    fn the_played_movies() {
        assert!(!played("ealogo") && !played("THX_LOGO") && !played("psa") && !played("blank"));
        assert!(played("Scene01") && played("FMVOpening") && played("DragTut"));
        let all = movies_in(&game().join("MOVIES"));
        if all.is_empty() {
            return;
        }
        let names: Vec<String> = movies(&game())
            .iter()
            .filter_map(|path| path.file_stem()?.to_str().map(str::to_string))
            .collect();
        assert!(names.iter().all(|name| played(name)));
        assert_eq!(
            names.len(),
            all.len()
                - all
                    .iter()
                    .filter(|path| path.ends_with("blank.vp6"))
                    .count()
        );
        if !game().join("MOVIES/FMVOpening.vp6").exists() {
            assert_eq!(names.len(), 24);
        }
    }

    #[test]
    fn scene16_cooks_end_to_end() {
        let source = game().join("MOVIES/Scene16.vp6");
        let source = source.as_path();
        if !source.exists() || !ffmpeg_present() {
            return;
        }
        let out = std::env::temp_dir().join(format!("moviecook-{}", std::process::id()));
        let report = cook(source, &out, &Options::default()).expect("Scene16 cooks");
        assert_eq!(report.pictures, 415);
        let file = std::fs::read(out.join("Scene16.mvh")).unwrap();
        let cooked = movie_mvh::read(&file).unwrap();
        let bytes = std::fs::read(source).unwrap();
        let movie = ea_movie::parse(&bytes).unwrap();
        let keys: Vec<bool> = movie.video.iter().map(|(key, _)| *key).collect();
        assert_eq!(
            cooked
                .pictures
                .iter()
                .map(|(key, _)| *key)
                .collect::<Vec<_>>(),
            keys
        );
        let audio = movie.audio.unwrap();
        let want = u64::from(audio.samples) * 48_000 / u64::from(audio.rate);
        assert!((i64::from(cooked.header.samples) - want as i64).abs() < 64);
        let frames = cooked.sound.len() as u64 * u64::from(movie_mvh::AAC_FRAME);
        assert!(frames >= want, "{frames} AAC samples for {want}");
        assert_eq!(cooked.header.width, 512);
        let _ = std::fs::remove_dir_all(&out);
    }
}
