//! `manifest.txt`: every file the setup wrote, with its size and SHA-1,
//! the steps finished, and what they were made from. A later run skips a
//! file whose entry still matches it.

use crate::files;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const FILE: &str = "manifest.txt";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub sha1: String,
    pub size: u64,
    /// The file's modified time when written (`files::mtime`).
    pub modified: String,
}

#[derive(Debug)]
pub struct Manifest {
    root: PathBuf,
    /// `key=value` lines: build, cook, movies, game, source.
    pub info: BTreeMap<String, String>,
    /// Steps finished (`done=` lines).
    pub done: Vec<String>,
    /// By path relative to the output, `/`-separated.
    pub files: BTreeMap<String, Entry>,
    flushed: Instant,
}

impl Manifest {
    /// The manifest in `root`, or an empty one.
    pub fn load(root: &Path) -> Manifest {
        let mut m = Manifest {
            root: root.to_path_buf(),
            info: BTreeMap::new(),
            done: Vec::new(),
            files: BTreeMap::new(),
            flushed: Instant::now(),
        };
        let Ok(text) = fs::read_to_string(root.join(FILE)) else {
            return m;
        };
        for line in text.lines() {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() == 4 {
                if let Ok(size) = cols[1].parse() {
                    m.files.insert(
                        cols[3].to_string(),
                        Entry {
                            sha1: cols[0].to_string(),
                            size,
                            modified: cols[2].to_string(),
                        },
                    );
                }
            } else if let Some(step) = line.strip_prefix("done=") {
                m.done.push(step.to_string());
            } else if let Some((k, v)) = line.split_once('=') {
                m.info.insert(k.to_string(), v.to_string());
            }
        }
        m
    }

    /// Whether `rel` is on disk as its entry says, by size and modified
    /// time; `Some(entry)` then.
    pub fn matches(&self, rel: &str) -> Option<&Entry> {
        let entry = self.files.get(rel)?;
        let meta = fs::metadata(files::join(&self.root, rel)).ok()?;
        (meta.is_file() && meta.len() == entry.size && files::mtime(&meta) == entry.modified)
            .then_some(entry)
    }

    /// Records `rel` as written with `sha1`, reading its size and time.
    pub fn record(&mut self, rel: &str, sha1: &str) -> io::Result<()> {
        let meta = fs::metadata(files::join(&self.root, rel))?;
        self.files.insert(
            rel.to_string(),
            Entry {
                sha1: sha1.to_string(),
                size: meta.len(),
                modified: files::mtime(&meta),
            },
        );
        self.flush_now_and_then()
    }

    pub fn is_done(&self, step: &str) -> bool {
        self.done.iter().any(|d| d == step)
    }

    pub fn set_done(&mut self, step: &str) -> io::Result<()> {
        if !self.is_done(step) {
            self.done.push(step.to_string());
        }
        self.save()
    }

    pub fn clear_done(&mut self, prefix: &str) {
        self.done.retain(|d| !d.starts_with(prefix));
    }

    /// Entries whose files are gone are dropped.
    pub fn prune(&mut self) {
        let root = self.root.clone();
        self.files
            .retain(|rel, _| files::join(&root, rel).is_file());
    }

    /// Bytes of the listed files still on disk.
    pub fn bytes_present(&self) -> u64 {
        self.files
            .keys()
            .filter(|rel| self.matches(rel).is_some())
            .map(|rel| self.files[rel].size)
            .sum()
    }

    fn flush_now_and_then(&mut self) -> io::Result<()> {
        if self.flushed.elapsed() >= Duration::from_secs(1) {
            self.save()?;
        }
        Ok(())
    }

    /// Writes the manifest (through a temporary file, so a stop mid-write
    /// leaves the old one).
    pub fn save(&mut self) -> io::Result<()> {
        let mut text = String::new();
        text.push_str(concat!(
            "# ",
            env!("NFSU2_APP_FILE"),
            " manifest: every file the setup wrote into this folder.\n"
        ));
        text.push_str(
            "# Columns: SHA-1, size in bytes, modified time (seconds since 1970), path.\n",
        );
        text.push_str(
            "# The setup reads it to skip what is already here; keep it with the folder.\n",
        );
        for (k, v) in &self.info {
            text.push_str(&format!("{k}={v}\n"));
        }
        for d in &self.done {
            text.push_str(&format!("done={d}\n"));
        }
        for (rel, e) in &self.files {
            text.push_str(&format!(
                "{}\t{}\t{}\t{}\n",
                e.sha1, e.size, e.modified, rel
            ));
        }
        fs::create_dir_all(&self.root)?;
        let tmp = self.root.join(format!("{FILE}.part"));
        fs::write(&tmp, text)?;
        fs::rename(&tmp, self.root.join(FILE))?;
        self.flushed = Instant::now();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_reads_back() {
        let dir = std::env::temp_dir().join(format!("nfsu2-setup-manifest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ux0")).unwrap();
        fs::write(dir.join("ux0").join("a b.txt"), b"abc").unwrap();
        let mut m = Manifest::load(&dir);
        m.info.insert("build".into(), "v1".into());
        m.record("ux0/a b.txt", &files::sha1_bytes(b"abc")).unwrap();
        m.set_done("copy").unwrap();
        let back = Manifest::load(&dir);
        assert_eq!(back.info["build"], "v1");
        assert!(back.is_done("copy"));
        assert_eq!(back.matches("ux0/a b.txt").unwrap().size, 3);
        fs::write(dir.join("ux0").join("a b.txt"), b"abcd").unwrap();
        assert!(back.matches("ux0/a b.txt").is_none());
        fs::remove_dir_all(&dir).unwrap();
    }
}
