"""Writes setup/src/known_files.rs: the files of a clean 1.2 install that
the Vita port reads, with their sizes and SHA-1s. Names, sizes and hashes
only; no file content goes into the table.

Usage: py -3 setup/tools/gen_known_files.py [game-folder]

The game folder defaults to $NFSU2_DATA, then to ../nfsu2 beside the
repository (the reference install: retail data, 1.2 patch).

Classes (the keep-list):
  R  read by the port at run time (whole or in part)
  M  a movie the port plays (its cooked copy checks the original)
  D  Region D, the organic drags
  O  optional: copied when present (FMVOpening.vp6, renamed .bak on the
     reference install)
Files read by nothing (other languages, unused tracks, ...) and the PC's
own files are left off; their names go into UNUSED so the check can tell
a known extra file from an unknown one. A file a clean install does not
have (a local backup, a shortcut) is in neither list: it is named on the
console and left out.
"""

import hashlib
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
SETUP = os.path.dirname(HERE)
REPO = os.path.dirname(SETUP)
OUT = os.path.join(SETUP, "src", "known_files.rs")

PC = {"speed2.exe", "nfsug2v1_2us.exe", "dinput8.dll",
      "server.dll", "server.cfg", "uniws.exe", "eauninstall.exe", "safemode.bat",
      "patches.ini", "filelist.txt", "nfsu_icon.ico", "00000000.016", "00000000.256"}

VERSION_FILE = "FRONTEND/FrontB.lzc"

# The languages the port offers (`language::OFFERED`): each one's text,
# credits and card words are read when it is the one chosen.
OFFERED = ("english", "french", "german", "italian", "spanish", "dutch", "swedish",
           "danish", "korean")


def classify(r):
    """r: the path relative to the game folder, lower case, '/' separated."""
    top = r.split("/")[0]
    if r in PC or top == "support":
        return "P"
    if top == "memcard":
        # `front_end_menu::memcard::locale_file`.
        return "R" if r in {f"memcard/locale_{l}.loc" for l in OFFERED} else "N"
    if top == "credits":
        # `credits::file_name`: English's NA_ or UK_, the rest by name.
        names = {f"credits/{l}.txt" for l in OFFERED if l != "english"}
        names |= {"credits/na_english.txt", "credits/uk_english.txt"}
        return "R" if r in names else "N"
    if top == "languages":
        # `language::Language::file`, the offered ones, and the glyphs.
        names = {f"languages/{l}.bin" for l in OFFERED} | {"languages/languagetextures.bin"}
        return "R" if r in names else "N"
    if top == "global":
        # `tuning_menu::BUNDLE`, InGamePerformanceTuning.bun, is read.
        if r in ("global/ingamecommon.lzc", "global/globaltexturesrow.bin") \
                or "memoryfile" in r or re.match(r"global/hud_customtextures_\d\d\.bin", r):
            return "N"
        return "R"
    if top == "frontend":
        return "N" if r == "frontend/fronta.bun" else "R"
    if top == "tracks":
        m = re.match(r"tracks/(stream)?l4r([a-z])\.bun", r)
        if m:
            region = m.group(2)
            if region in "abcfg":
                return "R"
            return "D" if region == "d" else "N"
        m = re.match(r"tracks/routesl4r([a-z])/", r)
        if m:
            region = m.group(1)
            if region in "abcfg":
                return "R"
            return "D" if region == "d" else "N"
        return "R"
    if top == "movies":
        if r.endswith(".bak"):
            return "N"
        if r in ("movies/ealogo.vp6", "movies/thx_logo.vp6", "movies/psa.vp6", "movies/movies.tag"):
            return "N"
        if r == "movies/blank.vp6":
            return "R"
        if r == "movies/fmvopening.vp6":
            return "O"
        return "M"
    if top == "sdata":
        return "R"
    if r.startswith("sound/evt_sys/"):
        return "N"
    if top in ("cars", "sound", "nis", "subtitles"):
        return "R"
    return "?"


def sha1(path):
    h = hashlib.sha1()
    with open(path, "rb") as f:
        while True:
            block = f.read(1 << 20)
            if not block:
                break
            h.update(block)
    return h.hexdigest()


def main():
    if len(sys.argv) > 1:
        root = sys.argv[1]
    else:
        root = os.environ.get("NFSU2_DATA") or os.path.join(os.path.dirname(REPO), "nfsu2")
    root = os.path.abspath(root)
    if not os.path.isfile(os.path.join(root, "GLOBAL", "GLOBALB.BUN")):
        sys.exit(f"not a game folder: {root}")
    kept, unused = [], []
    for dirpath, _, files in os.walk(root):
        for name in files:
            path = os.path.join(dirpath, name)
            rel = os.path.relpath(path, root).replace("\\", "/")
            c = classify(rel.lower())
            if c == "?":
                print(f"not a clean install's file, left out: {rel}")
                continue
            if rel.lower() == "movies/fmvopening.vp6.bak":
                # The reference install keeps the opening movie renamed.
                kept.append(("MOVIES/FMVOpening.vp6", os.path.getsize(path), sha1(path), "O"))
            if c in "RMDO":
                kept.append((rel, os.path.getsize(path), sha1(path), c))
            else:
                unused.append(rel)
    kept.sort(key=lambda k: k[0].lower())
    unused.sort(key=str.lower)
    version = [k for k in kept if k[0].lower() == VERSION_FILE.lower()]
    if len(version) != 1:
        sys.exit("FRONTEND/FrontB.lzc not found")
    lines = [
        "//! The files of a clean 1.2 install the port reads: path, size, SHA-1",
        "//! and keep-list class. Generated by `tools/gen_known_files.py`; do not",
        "//! edit by hand.",
        "",
        "/// A known file of the game folder.",
        "pub struct Known {",
        "    pub path: &'static str,",
        "    pub size: u64,",
        "    pub sha1: &'static str,",
        "    /// R read at run time, M a played movie, D Region D, O optional.",
        "    pub class: char,",
        "}",
        "",
        "/// The 1.2 patch's front end; its hash tells 1.2 from other versions.",
        f'pub const VERSION_FILE: &str = "{VERSION_FILE}";',
        f'pub const VERSION_SHA1: &str = "{version[0][2]}";',
        "",
        "/// Files of the reference install the port never reads.",
        "pub static UNUSED: &[&str] = &[",
    ]
    lines += [f'    "{u}",' for u in unused]
    lines += ["];", "", "pub static FILES: &[Known] = &["]
    for rel, size, digest, c in kept:
        lines.append(f'    Known {{ path: "{rel}", size: {size}, sha1: "{digest}", class: \'{c}\' }},')
    lines += ["];", ""]
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines))
    total = {}
    for _, size, _, c in kept:
        n, b = total.get(c, (0, 0))
        total[c] = (n + 1, b + size)
    for c in sorted(total):
        print(f"{c} {total[c][0]:5d} files {total[c][1]:14,d} bytes")
    print(f"unused {len(unused)}; wrote {OUT}")


if __name__ == "__main__":
    main()
