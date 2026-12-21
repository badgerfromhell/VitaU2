//! Finding the game, the PC saves and a place for the output.

use crate::files;
use std::path::{Path, PathBuf};

/// The files a game folder must hold.
pub const REQUIRED: [&str; 3] = [
    "GLOBAL/GLOBALB.BUN",
    "TRACKS/STREAML4RA.BUN",
    "LANGUAGES/English.bin",
];

const KEY: &str = r"SOFTWARE\EA GAMES\Need for Speed Underground 2";
const VALUES: [&str; 3] = ["Install Dir", "InstallDir", "Path"];

/// The install folders the registry names, then the usual places.
pub fn candidates() -> Vec<(PathBuf, &'static str)> {
    use winreg::enums::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    };
    use winreg::RegKey;
    let mut out: Vec<(PathBuf, &'static str)> = Vec::new();
    // The game is 32-bit: its machine key sits in the 32-bit view
    // (WOW6432Node); both views of both hives are read. Key names are not
    // case-sensitive ("EA Games" and "EA GAMES" alike).
    let keys = [
        (
            HKEY_CURRENT_USER,
            KEY_WOW64_32KEY,
            "registry (current user)",
        ),
        (
            HKEY_CURRENT_USER,
            KEY_WOW64_64KEY,
            "registry (current user)",
        ),
        (
            HKEY_LOCAL_MACHINE,
            KEY_WOW64_32KEY,
            "registry (machine, 32-bit)",
        ),
        (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY, "registry (machine)"),
    ];
    for (hive, view, from) in keys {
        let Ok(key) = RegKey::predef(hive).open_subkey_with_flags(KEY, KEY_READ | view) else {
            continue;
        };
        for value in VALUES {
            if let Ok(dir) = key.get_value::<String, _>(value) {
                let dir = dir.trim().trim_matches('"').to_string();
                if !dir.is_empty() {
                    out.push((PathBuf::from(dir), from));
                }
            }
        }
    }
    for base in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(pf) = std::env::var_os(base) {
            out.push((
                Path::new(&pf)
                    .join("EA GAMES")
                    .join("Need for Speed Underground 2"),
                "usual place",
            ));
        }
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
    {
        out.push((dir.clone(), "the setup's folder"));
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                if entry.file_type().is_ok_and(|t| t.is_dir()) {
                    out.push((entry.path(), "beside the setup"));
                }
            }
        }
    }
    let mut seen = Vec::new();
    out.retain(|(p, _)| {
        let n = files::normal(p);
        let fresh = !seen.contains(&n);
        seen.push(n);
        fresh
    });
    out
}

/// The first candidate that is a game folder.
pub fn find_game() -> Option<(PathBuf, &'static str)> {
    candidates().into_iter().find(|(p, _)| validate(p).is_ok())
}

/// Whether `dir` holds the game: the required files it lacks otherwise.
pub fn validate(dir: &Path) -> Result<(), Vec<&'static str>> {
    if !dir.is_dir() {
        return Err(REQUIRED.to_vec());
    }
    let missing: Vec<&str> = REQUIRED
        .iter()
        .copied()
        .filter(|rel| !files::join(dir, rel).is_file())
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(missing)
    }
}

/// `<parent of game>\<APP_FILE>`: `NFSU2-Vita`, or a public build's `VitaU2`.
pub fn default_output(game: &Path) -> PathBuf {
    let game = game.components().collect::<PathBuf>();
    game.parent().unwrap_or(&game).join(crate::job::APP_FILE)
}

/// Why `out` cannot take the output, if it cannot.
pub fn output_problem(game: &Path, out: &Path, saves: Option<&Path>) -> Option<String> {
    if out.as_os_str().is_empty() {
        return Some("Choose an output folder.".into());
    }
    if !out.is_absolute() {
        return Some("The output folder must be a full path (with its drive).".into());
    }
    if files::is_within(out, game) {
        return Some("The output folder is inside the game folder: choose another.".into());
    }
    if files::is_within(game, out) {
        return Some("The game folder is inside the output folder: choose another.".into());
    }
    if let Some(saves) = saves {
        if files::is_within(out, saves) || files::is_within(saves, out) {
            return Some("The output folder overlaps the PC saves folder: choose another.".into());
        }
    }
    if out.is_file() {
        return Some("The output path is a file.".into());
    }
    None
}

/// A folder that is not empty and holds no earlier output.
pub fn output_note(out: &Path) -> Option<String> {
    let mut entries = std::fs::read_dir(out).ok()?;
    let any = entries.next().is_some();
    (any && !out.join(crate::manifest::FILE).is_file()).then(|| {
        "The folder is not empty and holds no earlier setup output; the setup adds README.txt, \
         ux0\\ and its other files beside what is there."
            .to_string()
    })
}

/// The PC game's save folder: `%LOCALAPPDATA%\NFS Underground 2`, else the
/// one under Documents.
pub fn saves_folder() -> Option<PathBuf> {
    let mut tries = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        tries.push(Path::new(&local).join("NFS Underground 2"));
    }
    if let Some(home) = std::env::var_os("USERPROFILE") {
        tries.push(Path::new(&home).join("Documents").join("NFS Underground 2"));
    }
    tries.into_iter().find(|p| p.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_beside_the_game() {
        assert_eq!(
            default_output(Path::new(r"D:\Games\NFSU2\")),
            Path::new(r"D:\Games").join(crate::job::APP_FILE)
        );
    }

    #[test]
    fn output_refused_inside_the_game_and_around_it() {
        let game = Path::new(r"D:\Games\NFSU2");
        assert!(output_problem(game, Path::new(r"D:\Games\NFSU2\out"), None).is_some());
        assert!(output_problem(game, Path::new(r"D:\Games"), None).is_some());
        assert!(output_problem(
            game,
            &Path::new(r"D:\Games").join(crate::job::APP_FILE),
            None
        )
        .is_none());
        assert!(output_problem(game, Path::new(r"relative"), None).is_some());
    }
}
