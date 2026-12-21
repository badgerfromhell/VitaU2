//! Hashing, sizes and folder relations.

use sha1::{Digest, Sha1};
use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const BUFFER: usize = 4 << 20;

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha1_bytes(bytes: &[u8]) -> String {
    hex(&Sha1::digest(bytes))
}

/// A file's SHA-1 and size; `on_bytes` sees every block read. `None` when
/// cancelled.
pub fn sha1_file(
    path: &Path,
    cancel: &AtomicBool,
    on_bytes: &mut dyn FnMut(u64),
) -> io::Result<Option<(String, u64)>> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha1::new();
    let mut buf = vec![0u8; BUFFER];
    let mut total = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
        on_bytes(n as u64);
    }
    Ok(Some((hex(&hasher.finalize()), total)))
}

/// A path's parts for comparison: absolute, `.` and `..` resolved, the
/// existing part canonical, lower case.
pub fn normal(path: &Path) -> Vec<String> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    // Canonicalise the longest existing ancestor, then add the rest.
    let mut existing = absolute.clone();
    let mut rest = Vec::new();
    while !existing.exists() {
        match (existing.file_name(), existing.parent()) {
            (Some(name), Some(parent)) => {
                rest.push(name.to_os_string());
                existing = parent.to_path_buf();
            }
            _ => break,
        }
    }
    let mut base = fs::canonicalize(&existing).unwrap_or(existing);
    for name in rest.into_iter().rev() {
        base.push(name);
    }
    let mut parts: Vec<String> = Vec::new();
    for c in base.components() {
        match c {
            Component::Prefix(p) => {
                // `\\?\D:` and `D:` alike.
                let s = p.as_os_str().to_string_lossy().to_lowercase();
                parts.push(s.trim_start_matches(r"\\?\").to_string());
            }
            Component::RootDir | Component::CurDir => {}
            Component::ParentDir => {
                parts.pop();
            }
            Component::Normal(n) => parts.push(n.to_string_lossy().to_lowercase()),
        }
    }
    parts
}

/// Whether `inner` is `outer` or inside it.
pub fn is_within(inner: &Path, outer: &Path) -> bool {
    let (i, o) = (normal(inner), normal(outer));
    !o.is_empty() && i.len() >= o.len() && i[..o.len()] == o[..]
}

/// The output's path for a `/`-separated relative name.
pub fn join(root: &Path, rel: &str) -> PathBuf {
    let mut p = root.to_path_buf();
    for part in rel.split('/') {
        p.push(part);
    }
    p
}

/// A file's modified time as `seconds.nanoseconds` since 1970.
pub fn mtime(meta: &fs::Metadata) -> String {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or_else(
            || "0".to_string(),
            |d| format!("{}.{:09}", d.as_secs(), d.subsec_nanos()),
        )
}

/// Bytes in GB as Windows shows them (1 GB = 2^30 bytes).
pub fn gb(bytes: u64) -> String {
    format!("{:.2} GB", bytes as f64 / (1u64 << 30) as f64)
}

/// Free bytes for the caller on the drive holding `path` (or its nearest
/// existing parent).
pub fn free_space(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let mut dir = path.to_path_buf();
    while !dir.exists() {
        dir = dir.parent()?.to_path_buf();
    }
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free = 0u64;
    let ok = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(free)
}

/// Every file under `root`, as `/`-separated paths relative to it.
pub fn walk(root: &Path) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            match entry.file_type() {
                Ok(t) if t.is_dir() => stack.push((entry.path(), rel)),
                Ok(t) if t.is_file() => {
                    out.push((rel, entry.metadata().map_or(0, |m| m.len())));
                }
                _ => {}
            }
        }
    }
    out.sort_by_key(|(rel, _)| rel.to_lowercase());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn within_ignores_case_and_dots() {
        assert!(is_within(
            Path::new(r"C:\Games\NFS\out"),
            Path::new(r"c:\games\nfs")
        ));
        assert!(is_within(
            Path::new(r"C:\Games\NFS"),
            Path::new(r"C:\Games\NFS\")
        ));
        assert!(is_within(
            Path::new(r"C:\Games\x\..\NFS\a"),
            Path::new(r"C:\Games\NFS")
        ));
        assert!(!is_within(
            Path::new(r"C:\Games\NFS2"),
            Path::new(r"C:\Games\NFS")
        ));
        assert!(!is_within(
            Path::new(r"C:\Games"),
            Path::new(r"C:\Games\NFS")
        ));
    }

    #[test]
    fn sha1_of_abc() {
        assert_eq!(
            sha1_bytes(b"abc"),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
    }
}
