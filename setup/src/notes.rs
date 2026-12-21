//! The text files the setup writes: the README, the loading screen's note,
//! the licences.

use crate::files::gb;
use crate::job::{APP_FILE, APP_NAME, DATA_DIR, PUBLIC, VPK_NAME};
use crate::user_art;

/// The port's data folder on the card, `ux0:data/NFSU2PORT` (public) or
/// `ux0:data/NFSU2VITA`.
fn data_card() -> String {
    DATA_DIR.replacen('/', ":", 1)
}

/// The data folder's own name, `NFSU2PORT` or `NFSU2VITA`.
fn data_name() -> &'static str {
    DATA_DIR.rsplit('/').next().unwrap_or(DATA_DIR)
}

/// What the README states about this output.
pub struct ReadmeInfo {
    pub build: String,
    pub cook_dir: String,
    pub movie_dir: String,
    pub game_files: bool,
    pub movies: bool,
    pub world_cooked: bool,
    pub profiles: Vec<String>,
    /// Bytes under `ux0/` in the output.
    pub card_bytes: u64,
}

pub fn readme(info: &ReadmeInfo) -> String {
    let card = |p: &str| p.replacen('/', ":", 1);
    let cook = card(&info.cook_dir);
    let movies = card(&info.movie_dir);
    let title = format!("{APP_NAME} ({})", info.build);
    let mut t = String::new();
    t.push_str(&format!(
        "{title}
{rule}

This folder was made by {APP_FILE}-Setup from your own installed copy of
Need for Speed Underground 2 for the PC. It holds everything the PS Vita
port needs. Neither the port nor the setup comes with any game files: the
files under ux0/data/nfsu2/ are copies from your install, so keep this
folder for yourself and do not share it.

What is here
------------

  {VPK_NAME:<33}the app; install it with VitaShell
  ux0/data/nfsu2/                  the game files the port reads, copied unchanged
  {cook_dir}/   the world, prepared for the Vita
  {movie_dir}/    the movies, re-encoded for the Vita's video decoder

The world's six region streams (TRACKS/STREAML4R*.BUN) and the original
movies (MOVIES/*.vp6) are left out of ux0/data/nfsu2/: the cook folder
holds what the port reads of the streams (the .vsx files), and the movie
folder stands in for the movies. A Vita that already has the whole
ux0:data/nfsu2/ folder works the same.
  {save_dir:<33}SAVE_MANUAL.txt, and the PC profiles you chose
  {image_dir:<33}your own loading screen (see README.txt there)
  manifest.txt                     every file the setup wrote, its size and SHA-1
  setup-log.txt                    {log_note}
  licenses/                        the licences and third-party notices

The ux0 folder holds {card_size} in this run.
",
        rule = "=".repeat(title.len()),
        cook_dir = info.cook_dir,
        movie_dir = info.movie_dir,
        save_dir = format!("{DATA_DIR}/save/"),
        image_dir = format!("{DATA_DIR}/image/"),
        log_note = if PUBLIC {
            "what the setup did in its last run"
        } else {
            "what the setup did, run by run"
        },
        card_size = gb(info.card_bytes),
    ));
    if !info.game_files {
        t.push_str(
            "\nThe game files were not included in this run (the \"Include the game files\"\n\
             tick was off): ux0:data/nfsu2/ must already hold them on the Vita.\n",
        );
    }
    if !info.movies {
        t.push_str(&format!(
            "\nThe movies were not re-encoded in this run, so this folder is missing or\n\
             incomplete:\n  {movie_dir}/\n\
             The game then plays the original movies in software, which works but is\n\
             slower. Run the setup again with the movies ticked to add them.\n",
            movie_dir = info.movie_dir
        ));
    }
    if !info.world_cooked {
        t.push_str(&format!(
            "\nThis setup build has no world cook, so this folder is empty:\n  {cook_dir}/\n\
             The game cooks what it needs on the Vita, which is very slow and can run\n\
             out of memory.\n",
            cook_dir = info.cook_dir
        ));
    }
    t.push_str(&format!(
        "
What the Vita needs
-------------------

- A PS Vita or PS TV with HENkaku Enso (any firmware; the guide at
  https://vita.hacks.guide/ covers every version, 3.74 included).
- \"Enable Unsafe Homebrew\" ticked in HENkaku Settings (Settings on the
  home screen). VitaShell's USB mode and ShaRKBR33D need it.
- VitaShell: https://github.com/TheOfficialFloW/VitaShell/releases
  (VitaShell.vpk), or from VitaDeploy's app downloader.
- The shader compiler, ur0:data/libshacccg.suprx. Install ShaRKBR33D
  (https://github.com/Rinnegatamante/ShaRKBR33D/releases) and run it once
  on Wi-Fi with internet; it works in stages and asks to be started again
  between them, and ends by writing that file. Without it the game runs
  with plainer effects, and says which on the main menu when it starts.
- Free space on ux0: for this folder's ux0 ({card_size}) and a few MB more
  for the app, its saves and logs.
- Nothing else. No clock plugin: the game sets its own clocks (the
  highest, 444 MHz, unless Clock speed says otherwise, and again each time
  the Vita wakes from sleep), and a PSVshell profile for this game would
  override them.

Putting it on the Vita
----------------------

1. Connect the Vita to the PC: in VitaShell press START, set \"SELECT
   button\" to USB and \"USB device\" to Memory Card, leave the settings and
   press SELECT. The memory card shows in Windows as a drive. (On a PS TV,
   or without a cable, use FTP instead: \"SELECT button\" set to FTP, then
   SELECT; VitaShell shows the address, usually port 1337. FTP is slow for
   gigabytes. A card reader, or an SD2Vita card in the PC, works too.)
2. Copy the CONTENTS of this folder's ux0 folder onto the root of that
   drive, merging with what is there: the drive's data folder should end
   up holding nfsu2 and {data_name}. Never copy the ux0 folder itself into
   the card (that makes ux0:ux0/..., which the game does not read). This is
   about {card_size}; check the card has the room first. If a file fails
   over USB, copy it again (over FTP if need be).
3. Copy {VPK_NAME} to the card too, for example into its downloads
   folder (ux0:downloads/).
4. Eject the drive in Windows, then close VitaShell's USB screen.
5. In VitaShell, go to ux0:downloads/, highlight {VPK_NAME}, press X
   and confirm the install.
6. Start the game from the home screen.

Saves
-----

The port keeps its saves as text in {data}/save/;
SAVE_MANUAL.txt there explains every line.
",
        card_size = gb(info.card_bytes),
        data = data_card(),
        data_name = data_name(),
    ));
    if info.profiles.is_empty() {
        t.push_str(&format!(
            "
No PC profiles were copied in this run. To add one later, run the setup again
and tick it, or copy the profile's folder (and its \"<name> DVD n\" and
\"<name> Magazine n\" folders) from the PC game's save folder,
%LOCALAPPDATA%\\NFS Underground 2\\, into {data}/save/.
",
            data = data_card(),
        ));
    } else {
        t.push_str(&format!(
            "
PC profiles copied: {}. Each shows in the game's profile list as
\"<name> (PC)\", beside the Vita's own profiles. Loading one reads its career
into save/<name>/career.txt, which the Vita then keeps playing; the PC file
itself is never written. If you copy a newer PC file over it later, the game
reads it again, and the career it replaces goes to save/deleted/.
",
            info.profiles.join(", ")
        ));
    }
    t.push_str(&format!(
        "
Your own loading screen
-----------------------

Put a picture named loadingscreen.png (or .bmp) in {data}/image/.
The README.txt there gives the sizes and formats.

Updating
--------

Run the newer setup into this same folder: it skips every file whose
manifest.txt entry still matches and writes only what changed. Then install
the new {VPK_NAME} over the old one and copy over what is new, usually
a new cooked folder ({cook}) and the .vpk. An older cooked/vNN folder on
the Vita can be deleted. The saves are never touched by an update.

Uninstalling
------------

Delete the app from the home screen: touch and hold its icon until the
icons shake, tap it and choose Delete. Then delete ux0:data/nfsu2/ and
{data}/ in VitaShell. The last one holds your saves: copy its
save folder off first if you want them.

Problems and bug reports
------------------------

- {log_line}
- Windows may stop the setup with \"Windows protected your PC\" because it is
  not signed: choose More info, then Run anyway. If there is no Run anyway,
  open the file's Properties and tick Unblock. Smart App Control, where it
  is on, blocks unsigned programs outright; it is turned off in Windows
  Security.
- Modded installs, and versions other than the 1.2 patch, are untested and
  may not work. The setup says so when it finds one.
- Movies location: {movies}; cook location: {cook}.

This is an unofficial fan project, not affiliated with or endorsed by
Electronic Arts. Need for Speed and Underground are trademarks of
Electronic Arts Inc.
",
        cook = cook,
        movies = movies,
        data = data_card(),
        log_line = if PUBLIC {
            format!(
                "The game keeps the log of its last run in {}/log.csv. Send it,
  with this folder's setup-log.txt and manifest.txt, when you report a
  problem where you got this setup.",
                data_card()
            )
        } else {
            format!(
                "The game writes a log of every run in {}/logs/. Send the
  newest one, with this folder's setup-log.txt and manifest.txt, when you
  report a problem where you got this setup.",
                data_card()
            )
        },
    ));
    t
}

pub fn image_readme() -> String {
    let [w, h] = user_art::SCREEN;
    format!(
        "Your own loading screen
=======================

Put a picture in this folder ({dir}/) to replace the
loading screen's art. The game tries these names in order and uses the
first that reads:

  {names}

- PNG: any common kind (grey, RGB, RGBA or palette; 8 or 16 bits a
  channel), not interlaced.
- BMP: 24 or 32 bits, uncompressed.
- .rgb: raw {w} x {h}, three bytes a pixel (red, green, blue), rows from
  the top.

The screen is {w} x {h}. A picture that size is shown pixel for pixel;
any other size is scaled to fit whole and centred, with black bars where
the shapes differ. Up to {max} pixels a side. Transparency is ignored.

A picture that does not read is skipped (the log says why) and the game's
own loading screen is shown. Delete the file to go back to it.
",
        dir = user_art::IMAGE_DIR,
        names = user_art::LOADING_SCREEN.join(", then "),
        max = user_art::MAX_SIDE,
    )
}

const SETUP_THIRD_PARTY: &str = include_str!("../licenses/setup-third-party.txt");

pub fn licenses_readme(port: bool, vpk: bool, ffmpeg: bool) -> String {
    let mut t = String::from(
        "Licences and notices
====================
",
    );
    if port {
        t.push_str(
            "
LICENSE.txt
    The GNU General Public License, version 3: the licence of the port's
    own code and of this setup (version 3 or, at your option, any later
    version).
",
        );
    }
    if vpk {
        t.push_str(&format!(
            "
vpk-third-party.txt
    What the app ({VPK_NAME}) is built with besides its own code, each
    part's licence, and the licence texts.
"
        ));
    }
    t.push_str(&format!(
        "
setup-third-party.txt
    The crates {APP_FILE}-Setup.exe is built from, and their licences.
"
    ));
    if ffmpeg {
        t.push_str(
            "
ffmpeg/
    FFmpeg, which the setup carries to re-encode the movies: its licence
    (GPL version 2 or later) and where its source is.
",
        );
    }
    t.push_str(
        "
Need for Speed Underground 2 is (c) Electronic Arts Inc. No part of it is
included with the port or the setup.
",
    );
    t
}

/// The licence files: (path under `licenses/`, text). `port` and `vpk`, the
/// port's licence and the app's notices, are left out when empty.
pub fn licenses(port: &str, vpk: &str, ffmpeg: Option<(&str, &str)>) -> Vec<(String, String)> {
    let mut out = vec![(
        "README.txt".to_string(),
        licenses_readme(!port.is_empty(), !vpk.is_empty(), ffmpeg.is_some()),
    )];
    if !port.is_empty() {
        out.push(("LICENSE.txt".to_string(), port.to_string()));
    }
    if !vpk.is_empty() {
        out.push(("vpk-third-party.txt".to_string(), vpk.to_string()));
    }
    out.push((
        "setup-third-party.txt".to_string(),
        SETUP_THIRD_PARTY.to_string(),
    ));
    if let Some((licence, source)) = ffmpeg {
        out.push(("ffmpeg/LICENSE.txt".to_string(), licence.to_string()));
        out.push(("ffmpeg/SOURCE.txt".to_string(), source.to_string()));
    }
    out
}

/// The disclaimer on the first page and in the console.
pub const DISCLAIMER: &str = "\
This setup prepares the PS Vita port of Need for Speed Underground 2 from a \
copy of the PC game installed on this computer.

- No game files come with the port or the setup. You need your own, \
legitimate copy of the PC game, installed.
- Your installed game is only read, never changed. The setup writes only \
into the output folder you choose, and copies (never moves or changes) \
any PC saves you pick.
- The port is tested against the PC game with the official 1.2 patch. \
Modded installs and other versions are untested and may not work.
- This is an unofficial fan project, not affiliated with or endorsed by \
Electronic Arts.";

#[cfg(test)]
mod tests {
    use super::*;

    /// The notes name this build's data folder and never the other one.
    #[test]
    fn the_notes_name_this_builds_folder() {
        let (this, other) = if PUBLIC {
            ("NFSU2PORT", "NFSU2VITA")
        } else {
            ("NFSU2VITA", "NFSU2PORT")
        };
        for profiles in [vec![], vec!["Racer".to_string()]] {
            let text = readme(&ReadmeInfo {
                build: "test".into(),
                cook_dir: crate::job::COOK_DIR.into(),
                movie_dir: crate::job::MOVIE_DIR.into(),
                game_files: false,
                movies: false,
                world_cooked: false,
                profiles,
                card_bytes: 1 << 30,
            }) + &image_readme();
            assert!(text.contains(&format!("ux0:data/{this}/save/")));
            assert!(text.contains(&format!("ux0/data/{this}/image/")));
            assert!(!text.contains(other));
            // The public build's one log; the development build's folder.
            let log = if PUBLIC { "/log.csv." } else { "/logs/." };
            assert!(text.contains(&format!("ux0:data/{this}{log}")));
        }
    }

    /// The licences folder holds the port's licence and the app's notices
    /// when the build has them, and its README names only what is there.
    #[test]
    fn the_licences_folder_lists_what_it_holds() {
        let names = |files: &[(String, String)]| -> Vec<String> {
            files.iter().map(|(n, _)| n.clone()).collect()
        };
        let all = licenses("GPL", "notices", Some(("ffmpeg's", "where")));
        assert_eq!(
            names(&all),
            [
                "README.txt",
                "LICENSE.txt",
                "vpk-third-party.txt",
                "setup-third-party.txt",
                "ffmpeg/LICENSE.txt",
                "ffmpeg/SOURCE.txt"
            ]
        );
        let bare = licenses("", "", None);
        assert_eq!(names(&bare), ["README.txt", "setup-third-party.txt"]);
        assert!(!bare[0].1.contains("LICENSE.txt") && !bare[0].1.contains("vpk-third"));
        // The public setup always carries both (`build.rs` refuses without).
        if PUBLIC {
            assert!(!crate::job::PORT_LICENSE.is_empty() && !crate::job::VPK_NOTICES.is_empty());
        }
    }
}
