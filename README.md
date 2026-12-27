# VitaU2

A PS Vita version of Need for Speed: Underground 2, made from the PC game you
own.

This is a new engine, written in Rust, that runs on the PS Vita and reads the
original PC game's files at run time. The world, the cars, the textures, the
handling, the sound, the music, the movies and the menus all come from your
own copy of the game. What the engine does with them is reimplemented to
behave the way the original does.

**This repository holds none of the game's files or assets, and neither do
its releases.** You need your own legally owned copy of the PC game.

Help, news and talk: the [VitaU2 Discord](https://discord.gg/CHPz5ycWes).

## What it is, and what it is not

It is:

- a homebrew app for a PS Vita or PS TV running HENkaku Enso;
- a Windows setup program that prepares your installed PC game's files for
  the Vita;
- free software, under the GNU General Public License, version 3 or later.

It is not:

- an emulator, or a translation of the PC game's executable;
- a copy of the game, or a way to play it without owning it;
- finished: this is a 0.9x release, and parts of the original are missing or
  not yet right (see [Known limits](#known-limits));
- an official product. It is not affiliated with, endorsed by or supported by
  Electronic Arts.

## Disclaimer

Need for Speed and Need for Speed Underground are trademarks of Electronic
Arts Inc. This project is not affiliated with or endorsed by Electronic Arts.
It contains none of the game's files or assets: no models, textures, sound,
music, movies or text. Those are read from the copy you own, at run time. The
few numbers the engine needs from the PC executable's own tables are written
into the source as small tables, each with the address it was read from.
Requests for game files will be closed.

The software comes with no warranty (see [LICENSE](LICENSE)). Homebrew runs
outside Sony's protections; use it at your own risk, and keep a copy of your
saves.

## Requirements

- **The PC game:** Need for Speed: Underground 2, a legally owned copy,
  installed on a Windows PC and patched to version 1.2. Other versions and
  modded installs are untested; the setup says so when it finds one.
- **A Windows PC** (Windows 10 or 11, 64-bit) to run the setup.
- **A PS Vita or PS TV** with HENkaku Enso, on any firmware. The guide at
  <https://vita.hacks.guide/> covers every version.
  - "Enable Unsafe Homebrew" ticked in HENkaku Settings (Settings on the home
    screen).
  - [VitaShell](https://github.com/TheOfficialFloW/VitaShell/releases), to
    copy files and install the app.
  - The system's shader compiler, `ur0:data/libshacccg.suprx`. Install
    [ShaRKBR33D](https://github.com/Rinnegatamante/ShaRKBR33D/releases) and
    run it once on Wi-Fi; it works in stages, asks to be started again between
    them, and ends by writing that file. Without it the game still runs, with
    plainer lighting and effects, and says which on the main menu.
- **Space on the memory card (ux0:):** about 3 GB. The game's files take about
  1.2 GB (`ux0:data/nfsu2/`) and the port's folder about 1.7 GB
  (`ux0:data/NFSU2PORT/`), plus a few MB for the app, its saves and its log.
  The setup needs the same room on the PC for its output folder.

## Install

1. **Download** `VitaU2-Setup-<version>.exe` from the
   [Releases](../../releases) page.
2. **Run it** on the PC with the game installed. It finds the game from the
   registry or its usual folder (or you pick the folder), shows what it found,
   checks the install, and writes everything into an output folder
   (`VitaU2` beside the game folder unless you choose another). Your
   installed game is only read, never changed.

   The output folder holds:

   | What | Where |
   |---|---|
   | The app | `VitaU2.vpk` |
   | The game files the port reads, copied unchanged | `ux0/data/nfsu2/` |
   | The world, prepared for the Vita | `ux0/data/NFSU2PORT/cooked/` |
   | The movies, re-encoded for the Vita's video decoder | `ux0/data/NFSU2PORT/movies/` |
   | Save folder, its manual, and the PC profiles you chose | `ux0/data/NFSU2PORT/save/` |
   | Where your own loading screen picture can go | `ux0/data/NFSU2PORT/image/` |
   | Step-by-step instructions for this output | `README.txt` |
   | Every file written, its size and SHA-1 | `manifest.txt` |
   | What the setup did in its last run | `setup-log.txt` |
   | Third-party notices | `licenses/` |

   The setup can also run from a console; `VitaU2-Setup.exe --help` lists
   its options.
3. **Copy to the card.** In VitaShell press START, set "SELECT button" to USB
   and "USB device" to Memory Card, leave the settings and press SELECT; the
   memory card shows on the PC as a drive. Copy the *contents* of the output
   folder's `ux0` folder onto the root of that drive, merging with what is
   there, so the drive's `data` folder ends up holding `nfsu2` and
   `NFSU2PORT`. Do not copy the `ux0` folder itself onto the card. Copy
   `VitaU2.vpk` to the card too, for example into `ux0:downloads/`.
   (Without a cable, or on a PS TV, use VitaShell's FTP mode instead; an
   SD2Vita card in a card reader works too.)
4. **Install the app.** Eject the drive, close VitaShell's USB screen, go to
   `ux0:downloads/`, highlight `VitaU2.vpk`, press X and confirm.
5. **Get the shader compiler** with ShaRKBR33D, if this Vita does not have it
   yet (see [Requirements](#requirements)).

**Updating:** run the newer setup into the same output folder. It skips every
file that is still current and writes only what changed. Install the new
`.vpk` over the old one and copy what is new to the card, usually a new
`cooked/` folder and the `.vpk`. An older `cooked/vNN` folder on the card can
then be deleted. Saves are never touched by an update.

**Uninstalling:** delete the app from the home screen, then delete
`ux0:data/nfsu2/` and `ux0:data/NFSU2PORT/` in VitaShell. The second holds
your saves: copy its `save` folder off first if you want to keep them.

## First launch

Start **VitaU2** from the home screen.

- At the first start the game asks for its language, as the original does,
  with the Vita's own language selected. It can be changed later in the
  options.
- If the shader compiler is missing, a notice over the main menu says which
  effects are left out and how to get it. X or CIRCLE closes it and the game
  carries on.
- The game sets the Vita's clock speeds itself (the highest unless the Clock
  speed option says otherwise) and sets them again after sleep. No clock
  plugin is needed; a PSVshell profile for this game would override them.
- Saves are text files in `ux0:data/NFSU2PORT/save/`; `SAVE_MANUAL.txt` there
  explains every line. PC profiles the setup copied appear in the profile list
  as `<name> (PC)`. Loading one reads its career into a save of the Vita's
  own; the PC file is never written.
- Controls can be changed in the options, per controller type.

## Reporting a bug

Open an issue on the [Issues](../../issues) page, or post in #bug-reports on
the [Discord](https://discord.gg/CHPz5ycWes). Please give:

- the version (from the release you installed);
- the hardware: PS Vita 1000, 2000 or PS TV, and the firmware;
- what happened, what you expected, and where (a race, a part of the city, a
  menu), with the steps to make it happen again if you know them;
- **the log**, `ux0:data/NFSU2PORT/log.csv`.

The game keeps one log, and **writes it over each time the game is started
from the home screen**. Going back to the main menu inside the game keeps it.
So copy it off the card right after the problem, before starting the game
again. It stops growing at 20 MB, which still attaches to an issue whole.

It is a CSV file with a row every few moments and a row for each event. It
holds the version; frame, physics, streaming and drawing times; memory use;
which parts of the world are loaded; the car's position in the world, speed,
gear and engine speed; the camera; the settings; which game files were opened;
and warnings and errors. It holds nothing personal: profile names are written
as `user`, what you type is logged by its length only, and the game never
reads the Vita's user name, account, console or network identifiers.

For a problem with the setup, attach `setup-log.txt` from the output folder,
and say what the setup showed.

Please never attach game files.

## Known limits

- LAN play is new and early: some of its screens (View Car, View Track Map)
  are not built yet, and it has been tested on few setups. As in the
  original, its races have no computer racers and no traffic.
- The frame rate aims at 30 frames a second. The busiest parts of the city,
  and races with a full field, can drop below it; the Vita's processor is the
  limit there. The options trade detail for speed.
- Without the shader compiler, lighting and effects are plainer (see
  [Requirements](#requirements)).
- Only the PC version 1.2 data is tested. Other versions, other languages'
  installs and modded installs may fail the setup's check or misbehave.
- Some parts of the original are missing, simplified or not yet as the
  original, and new bugs are expected. Reports help.
- On a PS TV, which has no touch screen, everything is reached with buttons;
  the touch shortcuts are not available.
- The setup runs on Windows only.

## Building from source

The app is built on Linux or in WSL 2 (Ubuntu). It needs:

- **The VitaSDK** in `/usr/local/vitasdk`, with the `libvita2d` package
  (<https://vitasdk.org/>). The continuous integration uses the official
  Docker image `vitasdk/vitasdk:2026.08`, which has both.
- **A host C compiler** (`build-essential` on Ubuntu), for Rust's build
  scripts.
- **Rust nightly**, with the `rust-src` component. The project is built with
  `nightly-2026-08-23`; a later nightly usually works.
- **cargo-vita** 0.2.2.

```sh
export VITASDK=/usr/local/vitasdk
export PATH="$VITASDK/bin:$PATH"

rustup toolchain install nightly-2026-08-23 --component rust-src
cargo +nightly-2026-08-23 install cargo-vita --version 0.2.2 --locked

git clone <this repository's URL> VitaU2
cd VitaU2
rustup override set nightly-2026-08-23

# The .vpk: target/armv7-sony-vita-newlibeabihf/release/nfsu2-vita.vpk
cargo vita build vpk --release --bin nfsu2-vita

# A compile check of the Vita build, without packaging
cargo vita build eboot --release --bin nfsu2-vita

# The tests, on the host
cargo test --release --bin pcdrive --bin worldaudit
```

`src/main.rs` builds only for the Vita, so the tests live in the modules and
run through the host binaries. Some tests compare against the original game's
files; they look for a 1.2 install beside the clone, in `../nfsu2/`, and skip
when it is not there.

Format with `cargo fmt` before sending a change.

**The setup** is built on Windows with Rust nightly (the MSVC toolchain, with
the Visual Studio C++ build tools). It embeds the `.vpk`, by default the one
in this clone's `target/armv7-sony-vita-newlibeabihf/release/`, and
optionally ffmpeg for the movies:

```powershell
cd setup
$env:NFSU2_VITA_VPK = "C:\path\to\nfsu2-vita.vpk"   # if it is not in target/
$env:NFSU2_VITA_FFMPEG = "none"                     # or the path of the lean ffmpeg.exe
cargo +nightly-2026-08-23 build --release
# setup\target\release\VitaU2-Setup.exe
```

Without ffmpeg the setup skips the movie step, and the game plays the original
movies in software, which works but is slower. The lean ffmpeg is built on
Linux by `setup/ffmpeg-lean/build.sh`, from the source archives and the
llvm-mingw toolchain named at the top of that script; give its
`prefix/bin/ffmpeg.exe` as `NFSU2_VITA_FFMPEG` and ffmpeg's `COPYING.GPLv2` as
`NFSU2_VITA_FFMPEG_LICENSE`. The release workflow,
`.github/workflows/release.yml`, runs the whole sequence.

## Versions

Releases are numbered `0.9x.y` until the project is complete enough to be
called 1.0.0.

- `0.91.4` is the first public release.
- A release of small fixes raises the last number: `0.91.5`, `0.91.6`.
- A release with a major addition raises the middle one: `0.92.0`.

A tag `v<version>` on a commit whose `Cargo.toml` has that version builds the
release.

What each release changed is in [CHANGELOG.md](CHANGELOG.md).

## The setup and Windows security

The setup is not code-signed, so Windows SmartScreen may stop it with "Windows
protected your PC": choose **More info**, then **Run anyway**. If there is no
Run anyway, open the file's Properties and tick **Unblock**. Smart App Control,
where it is on, blocks unsigned programs outright. Some antivirus programs also
flag unsigned programs that unpack and run a helper, as the setup does with
ffmpeg for the movies.

Each release lists the SHA-256 of every file in `SHA256SUMS`, and every
release is built from its tag by the workflow in this repository, so you can
check what you downloaded, or build it yourself.

## Community and support

The [VitaU2 Discord](https://discord.gg/CHPz5ycWes) has help with the install,
bug reports, news of releases, and people running it on their own Vitas.

VitaU2 is free and stays free: nothing in it is behind a payment. If you'd
like to buy the developer a coffee anyway, there's a
[Ko-fi](https://ko-fi.com/badgerfromhell), also behind the Sponsor button at
the top of this page. Need for Speed: Underground 2 belongs to Electronic
Arts, so a tip is for the port's work only, never for the game.

## Licence

The project's own code is free software under the **GNU General Public
License, version 3 or later** (GPL-3.0-or-later). The full text is in
[LICENSE](LICENSE).

It uses third-party software under its own licences:

- **The app (.vpk):** [licenses/vpk-third-party.txt](licenses/vpk-third-party.txt)
  lists every part built into it, with the licence texts: the Rust crates and
  standard library, vita2d, newlib, pthread-embedded, GCC's runtime library and
  the VitaSDK's import stubs. pthread-embedded is under the LGPL 2.1 and linked
  statically; its source is attached to every release, and this repository is
  the app's complete source, so the app can be relinked with a modified copy.
  `src/debug/` comes from the vita-rust examples (MIT or Apache-2.0).
- **The setup:** [setup/licenses/setup-third-party.txt](setup/licenses/setup-third-party.txt)
  lists its crates and their licences.
- **FFmpeg in the setup:** the setup carries a build of FFmpeg with x264 and
  libsoxr, which as a whole is under the GNU GPL, version 2 or later. It runs
  as a separate program to re-encode the movies and is not part of the app.
  Its exact source archives (FFmpeg, x264 and libsoxr) and its build script
  are attached to every release; [setup/licenses/ffmpeg-source.txt](setup/licenses/ffmpeg-source.txt)
  says what they are.

Need for Speed: Underground 2 is (c) Electronic Arts Inc. None of it is
included here.
