//! The world and movie cooks behind one seam, so the orchestration in
//! `job.rs` does not depend on how the cook is done. [`driver`] picks the
//! implementation: [`Real`], the port's own cook (`cook_driver`,
//! `movie_cook`, compiled in from `../src`); [`Stub`] only reports progress
//! and writes nothing (for trying the pages without the wait).

#[cfg(not(test))]
use crate::{cook_driver, movie_cook, movie_mvh};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// `progress(fraction of this region or of the movies, what is being done)`.
pub type Progress<'a> = &'a dyn Fn(f32, &str);

/// What a cook did.
#[derive(Clone, Debug, Default)]
pub struct Done {
    pub note: String,
    /// What did not cook (the Vita cooks a missing record itself).
    pub failures: Vec<String>,
    /// A region's source fingerprint, which names its files.
    pub fingerprint: Option<u64>,
}

pub trait Cook: Send + Sync {
    /// For the log and the manifest.
    fn name(&self) -> &'static str;
    /// Whether it writes anything (the stub does not).
    fn writes(&self) -> bool;
    /// The regions in cook order: (bundle name such as `L4RA`, label).
    fn regions(&self) -> Vec<(String, String)>;
    /// Cooks one region's records into `out` (the cook folder itself).
    fn cook_region(
        &self,
        game: &Path,
        region: &str,
        out: &Path,
        progress: Progress,
        cancel: &AtomicBool,
    ) -> Result<Done, String>;
    /// Re-encodes the movies the port plays into `out` (the movie folder
    /// itself) with `ffmpeg`, and writes its `MANIFEST.txt`.
    fn cook_movies(
        &self,
        game: &Path,
        ffmpeg: &Path,
        out: &Path,
        progress: Progress,
        cancel: &AtomicBool,
    ) -> Result<Done, String>;
}

/// The cook this build uses: the stub when `NFSU2_SETUP_STUB_COOK` is set
/// (tests of the pages), else the real one.
pub fn driver() -> Box<dyn Cook> {
    #[cfg(not(test))]
    if std::env::var_os("NFSU2_SETUP_STUB_COOK").is_none() {
        return Box::new(Real);
    }
    Box::new(Stub)
}

/// The regions' labels, by bundle name.
pub const REGIONS: [(&str, &str); 6] = [
    ("L4RA", "Bayview"),
    ("L4RB", "the drag strips"),
    ("L4RC", "the drift lots"),
    ("L4RD", "the organic drags"),
    ("L4RF", "Street X"),
    ("L4RG", "the test tracks"),
];

pub fn label(region: &str) -> String {
    REGIONS
        .iter()
        .find(|(name, _)| *name == region)
        .map_or_else(|| region.to_string(), |(_, label)| label.to_string())
}

#[cfg(not(test))]
fn bundle_name(region: cook_driver::Region) -> String {
    format!("L4R{}", region.letter())
}

/// The port's cook.
#[cfg(not(test))]
pub struct Real;

#[cfg(not(test))]
impl Cook for Real {
    fn name(&self) -> &'static str {
        "cook_driver"
    }

    fn writes(&self) -> bool {
        true
    }

    fn regions(&self) -> Vec<(String, String)> {
        cook_driver::REGIONS
            .iter()
            .map(|r| {
                let name = bundle_name(*r);
                let label = label(&name);
                (name, label)
            })
            .collect()
    }

    fn cook_region(
        &self,
        game: &Path,
        region: &str,
        out: &Path,
        progress: Progress,
        cancel: &AtomicBool,
    ) -> Result<Done, String> {
        let r = cook_driver::REGIONS
            .iter()
            .copied()
            .find(|r| bundle_name(*r) == region)
            .ok_or_else(|| format!("no region {region}"))?;
        let report = cook_driver::cook_region(
            game,
            r,
            out,
            &|p: cook_driver::Progress| {
                let text = if p.name.is_empty() {
                    format!("{} records", p.total)
                } else {
                    format!("{} of {} records, {}", p.done, p.total, p.name)
                };
                progress(p.done as f32 / p.total.max(1) as f32, &text);
            },
            cancel,
        )?;
        Ok(Done {
            note: format!(
                "{} records, {} bytes, fingerprint {:016x}, {:.1} s",
                report.written, report.bytes, report.fingerprint, report.seconds
            ),
            failures: report.failures,
            fingerprint: Some(report.fingerprint),
        })
    }

    fn cook_movies(
        &self,
        game: &Path,
        ffmpeg: &Path,
        out: &Path,
        progress: Progress,
        cancel: &AtomicBool,
    ) -> Result<Done, String> {
        if !movie_cook::ffmpeg_present_at(ffmpeg) {
            return Err(format!("{} does not run", ffmpeg.display()));
        }
        // As `moviecook --verify` does: every .vp6 named in the manifest,
        // the played ones cooked, checked by ffmpeg's own decode.
        let options = movie_cook::Options {
            ffmpeg: ffmpeg.to_path_buf(),
            verify: true,
            ..Default::default()
        };
        std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
        let all = movie_cook::movies_in(&game.join("MOVIES"));
        let played = all
            .iter()
            .filter(|p| stem(p).is_some_and(movie_cook::played))
            .count();
        let mut manifest = String::new();
        let mut cooked = 0;
        let mut failures = Vec::new();
        for path in &all {
            let name = stem(path).unwrap_or_default();
            if !movie_cook::played(name) {
                manifest.push_str(&format!("{name}: not played, not cooked\n"));
                continue;
            }
            if cancel.load(Ordering::Relaxed) {
                return Err("cancelled".into());
            }
            progress(cooked as f32 / played.max(1) as f32, name);
            match movie_cook::cook(path, out, &options) {
                Ok(report) => {
                    manifest.push_str(&movie_cook::manifest_line(&report));
                    manifest.push('\n');
                }
                Err(error) if error == "no sound" => {
                    let _ = std::fs::remove_file(out.join(format!("{name}.h264")));
                    manifest.push_str(&format!("{name}: no sound, left to the VP6\n"));
                }
                Err(error) => {
                    failures.push(format!("{name}: {error}"));
                    manifest.push_str(&format!("{name}: did not cook, left to the VP6\n"));
                }
            }
            cooked += 1;
        }
        manifest.insert_str(
            0,
            &format!(
                "cooked movies v{} for {}\n",
                movie_mvh::COOKED_MOVIE_VERSION,
                movie_mvh::COOKED_MOVIE_DIRECTORY
            ),
        );
        std::fs::write(out.join("MANIFEST.txt"), manifest)
            .map_err(|e| format!("{}: {e}", out.display()))?;
        progress(1.0, "");
        Ok(Done {
            note: format!("{} of {played} movies", played - failures.len()),
            failures,
            fingerprint: None,
        })
    }
}

#[cfg(not(test))]
fn stem(path: &Path) -> Option<&str> {
    path.file_stem().and_then(|s| s.to_str())
}

/// Reports progress and writes nothing.
pub struct Stub;

impl Stub {
    fn pretend(progress: Progress, cancel: &AtomicBool, what: &str) -> Result<Done, String> {
        const TICKS: u32 = 25;
        for tick in 0..=TICKS {
            if cancel.load(Ordering::Relaxed) {
                return Err("cancelled".into());
            }
            progress(tick as f32 / TICKS as f32, what);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Ok(Done {
            note: "stub: nothing written".into(),
            ..Default::default()
        })
    }
}

impl Cook for Stub {
    fn name(&self) -> &'static str {
        "stub (no cook)"
    }

    fn writes(&self) -> bool {
        false
    }

    fn regions(&self) -> Vec<(String, String)> {
        REGIONS
            .iter()
            .map(|(n, l)| (n.to_string(), l.to_string()))
            .collect()
    }

    fn cook_region(
        &self,
        _game: &Path,
        region: &str,
        _out: &Path,
        progress: Progress,
        cancel: &AtomicBool,
    ) -> Result<Done, String> {
        Self::pretend(progress, cancel, region)
    }

    fn cook_movies(
        &self,
        _game: &Path,
        _ffmpeg: &Path,
        _out: &Path,
        progress: Progress,
        cancel: &AtomicBool,
    ) -> Result<Done, String> {
        Self::pretend(progress, cancel, "movies")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_region_has_a_label() {
        let regions = Stub.regions();
        assert_eq!(regions.len(), 6);
        for (name, label) in regions {
            assert_eq!(label, super::label(&name));
            assert_ne!(name, label);
        }
    }
}
