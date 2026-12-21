//! The PC game's profiles: a folder `<name>` holding the file `<name>`,
//! its cover photos beside it as `<name> DVD n` and `<name> Magazine n`.
//! The port lists such a folder in its save folder as `<name> (PC)`
//! (`profiles.rs`), so the setup copies them as they are.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// A PC profile file's size and magic (`pc_profile.rs`: the `20CM`
/// container, its header and five blocks).
pub const PROFILE_BYTES: u64 = 0x24 + 0x993E + 0x2AE5 + 0xDFE + 0x33 + 0x43E;
pub const MAGIC: &[u8; 4] = b"20CM";
/// The longest name the port reads (`profile_name::RACE_MAX`).
pub const NAME_MAX: usize = 15;

#[derive(Clone, Debug)]
pub struct Profile {
    pub name: String,
    /// The folders to copy: the profile's, then its covers'.
    pub folders: Vec<String>,
    pub bytes: u64,
    pub modified: Option<std::time::SystemTime>,
}

impl Profile {
    pub fn covers(&self) -> usize {
        self.folders.len() - 1
    }
}

/// Whether the port reads `name` as a profile's (`profile_name::from_file`).
pub fn name_ok(name: &str) -> bool {
    let n = name.chars().count();
    (1..=NAME_MAX).contains(&n) && name.chars().all(|c| c.is_ascii_alphanumeric())
}

fn is_profile_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    let mut head = [0u8; 4];
    meta.len() == PROFILE_BYTES
        && fs::File::open(path)
            .and_then(|mut f| f.read_exact(&mut head))
            .is_ok()
        && &head == MAGIC
}

/// The profiles in `dir`, by name; and the names of profile-like folders
/// the port would not list.
pub fn find(dir: &Path) -> (Vec<Profile>, Vec<String>) {
    let mut folders: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    folders.sort_by_key(|f| f.to_lowercase());
    let mut profiles = Vec::new();
    let mut skipped = Vec::new();
    for name in &folders {
        let file = dir.join(name).join(name);
        if !is_profile_file(&file) {
            continue;
        }
        if !name_ok(name) {
            skipped.push(name.clone());
            continue;
        }
        let mut list = vec![name.clone()];
        for other in &folders {
            let Some(rest) = other
                .strip_prefix(name.as_str())
                .and_then(|r| r.strip_prefix(' '))
            else {
                continue;
            };
            let cover = rest
                .strip_prefix("DVD ")
                .or_else(|| rest.strip_prefix("Magazine "))
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
            if cover && dir.join(other).join(other).is_file() {
                list.push(other.clone());
            }
        }
        let bytes = list
            .iter()
            .filter_map(|f| fs::metadata(dir.join(f).join(f)).ok())
            .map(|m| m.len())
            .sum();
        let modified = fs::metadata(&file).and_then(|m| m.modified()).ok();
        profiles.push(Profile {
            name: name.clone(),
            folders: list,
            bytes,
            modified,
        });
    }
    (profiles, skipped)
}

/// The files to copy for `profile`, as (source, path under the save folder).
pub fn files(dir: &Path, profile: &Profile) -> Vec<(PathBuf, String)> {
    profile
        .folders
        .iter()
        .map(|f| (dir.join(f).join(f), format!("{f}/{f}")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profile_size_is_the_ports() {
        assert_eq!(PROFILE_BYTES, 54_966);
    }

    #[test]
    fn a_profile_and_its_covers_are_found() {
        let dir = std::env::temp_dir().join(format!("nfsu2-setup-saves-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let write = |folder: &str, bytes: &[u8]| {
            fs::create_dir_all(dir.join(folder)).unwrap();
            fs::write(dir.join(folder).join(folder), bytes).unwrap();
        };
        let mut file = vec![0u8; PROFILE_BYTES as usize];
        file[..4].copy_from_slice(MAGIC);
        write("Racer", &file);
        write("Racer DVD 1", b"20CM");
        write("Racer Magazine 12", b"20CM");
        write("Racers", b"not a profile");
        write("Bad Name", &file);
        let (found, skipped) = find(&dir);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Racer");
        assert_eq!(found[0].covers(), 2);
        assert_eq!(skipped, vec!["Bad Name".to_string()]);
        fs::remove_dir_all(&dir).unwrap();
    }
}
