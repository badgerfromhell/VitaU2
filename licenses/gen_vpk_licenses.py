#!/usr/bin/env python3
"""Writes licenses/vpk-third-party.txt: the third-party software built into
the app (the .vpk), each part's licence, and the licence texts (identical
texts printed once).

What it lists is what the linked program holds, not what the build names:
- the Rust crates the Vita build links, from Cargo.lock;
- the Rust standard library as cargo-vita builds it (std, panic_unwind),
  from the toolchain's rust-src;
- the VitaSDK's C libraries, each counted only when the linked ELF defines
  one of its symbols. vita2d's image and font loaders are never called, so
  libpng, FreeType, libjpeg-turbo and zlib, though named on the link line,
  put no code in the program; they are listed apart. If one of them ever
  does, this script stops and asks for its licence text.

The texts the crates and the toolchain do not ship are kept in
licenses/texts/.

Usage, on Linux or WSL with VITASDK set and the app built
(`cargo +nightly vita build vpk --release --bin nfsu2-vita`):

    python3 licenses/gen_vpk_licenses.py [--toolchain nightly] [--elf PATH] [--check]

--check writes nothing and exits 1 when the file would change.
Run it after changing the dependencies, the toolchain or the VitaSDK.
"""

import argparse
import glob
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
TEXTS = os.path.join(HERE, "texts")
OUT = os.path.join(HERE, "vpk-third-party.txt")
TARGET = "armv7-sony-vita-newlibeabihf"
DEFAULT_ELF = os.path.join("target", TARGET, "release", "nfsu2-vita.elf")
NAMES = ("license", "licence", "copying", "notice", "copyright", "unlicense")
# cargo-vita builds the standard library with `-Z build-std=std,panic_unwind`.
STD_ROOTS = ("std", "panic_unwind")

# The VitaSDK's libraries. `archives` are under $VITASDK/arm-vita-eabi/lib
# unless they start with "gcc/" ($VITASDK/lib/gcc/arm-vita-eabi/<version>/).
# `version` is ("pacman", package), ("info", component of version_info.txt)
# or ("gcc",). `texts` are files in licenses/texts/; None means the text is
# not kept yet, which is only allowed while the program holds none of it.
SDK_LIBS = [
    {
        "name": "libvita2d",
        "archives": ["libvita2d.a"],
        "licence": "MIT",
        "url": "https://github.com/xerpi/libvita2d",
        "version": ("pacman", "libvita2d"),
        "texts": ["libvita2d-LICENSE.txt"],
    },
    {
        "name": "newlib (libc, libm), the VitaSDK's fork",
        "archives": ["libc.a", "libm.a"],
        "licence": "BSD-style licences, as listed in COPYING.NEWLIB",
        "url": "https://github.com/vitasdk/newlib",
        "version": ("info", "newlib"),
        "texts": ["newlib-COPYING.NEWLIB.txt"],
    },
    {
        "name": "pthread-embedded, the VitaSDK's fork",
        "archives": ["libpthread.a"],
        "licence": "LGPL-2.1-or-later",
        "url": "https://github.com/vitasdk/pthread-embedded",
        "version": ("info", "pthread-embedded"),
        "texts": ["pthread-embedded-COPYING.txt", "pthread-embedded-COPYING.LIB.txt"],
        "note": (
            "Statically linked. Its complete source at the commit above is\n"
            "attached to every release of this project, and the program's own\n"
            "complete source is this repository, so the app can be rebuilt and\n"
            "relinked against a modified copy of the library (LGPL-2.1, section 6)."
        ),
    },
    {
        "name": "libgcc, GCC's runtime library",
        "archives": ["gcc/libgcc.a", "gcc/libgcc_eh.a"],
        "licence": "GPL-3.0-or-later WITH GCC-exception-3.1",
        "url": "https://gcc.gnu.org/",
        "version": ("gcc",),
        "texts": ["GCC-exception-3.1.txt"],
        "note": "The GPL-3.0 text is LICENSE at the root of this repository.",
    },
    {
        # Several stub libraries export the same names, so which one a symbol
        # came from cannot be told from the program; they share one licence.
        "name": "the VitaSDK's import stubs (lib*_stub.a), generated from vita-headers",
        "archives": ["*_stub.a"],
        "licence": "MIT",
        "url": "https://github.com/vitasdk/vita-headers",
        "version": ("info", "vita-headers"),
        "texts": ["vita-headers-LICENSE.md.txt"],
    },
    # vita2d's own dependencies, on the link line for its loaders.
    {
        "name": "zlib",
        "archives": ["libz.a"],
        "licence": "Zlib",
        "url": "https://www.zlib.net/",
        "version": ("pacman", "zlib"),
        "texts": None,
    },
    {
        "name": "libpng",
        "archives": ["libpng16.a"],
        "licence": "libpng-2.0",
        "url": "http://www.libpng.org/pub/png/libpng.html",
        "version": ("pacman", "libpng"),
        "texts": None,
    },
    {
        "name": "FreeType",
        "archives": ["libfreetype.a"],
        "licence": "FTL OR GPL-2.0-or-later",
        "url": "https://freetype.org/",
        "version": ("pacman", "freetype"),
        "texts": None,
    },
    {
        "name": "libjpeg-turbo",
        "archives": ["libjpeg.a"],
        "licence": "IJG AND BSD-3-Clause AND Zlib",
        "url": "https://libjpeg-turbo.org/",
        "version": ("pacman", "libjpeg-turbo"),
        "texts": None,
    },
    {
        "name": "bzip2",
        "archives": ["libbz2.a"],
        "licence": "bzip2-1.0.6",
        "url": "https://sourceware.org/bzip2/",
        "version": ("pacman", "bzip2"),
        "texts": None,
    },
]


# Third-party code kept in this repository and built into the app.
IN_TREE = [
    {
        "name": "src/debug/ (the debug screen and its 8x8 font)",
        "origin": "vita-rust/examples, crates/4-vitasdk/src/debug, unchanged",
        "licence": "MIT OR Apache-2.0",
        "url": "https://github.com/vita-rust/examples",
        "texts": ["vita-rust-examples-LICENSE-MIT.txt", "vita-rust-examples-LICENSE-APACHE.txt"],
    },
]


def run(args, cwd=None):
    return subprocess.check_output(args, cwd=cwd, text=True)


def read_text(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        return f.read().replace("\r\n", "\n").strip() + "\n"


def licence_files(folder, stop=None, walk_up=0):
    """The licence files in `folder`, or in up to `walk_up` folders above it
    (a crate of a workspace keeps them at the workspace's root), never
    climbing past `stop`."""
    found = []
    here = folder
    for _ in range(walk_up + 1):
        if stop and not os.path.abspath(here).startswith(os.path.abspath(stop)):
            break
        for name in sorted(os.listdir(here)):
            path = os.path.join(here, name)
            if os.path.isfile(path) and name.lower().startswith(NAMES):
                found.append(path)
        if found:
            break
        up = os.path.dirname(here)
        if up == here:
            break
        here = up
    return found


def walk(meta, roots):
    """Every package the roots depend on as normal (linked) dependencies."""
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    seen, stack = set(), list(roots)
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        seen.add(pid)
        for dep in nodes[pid]["deps"]:
            if any(k["kind"] is None for k in dep["dep_kinds"]):
                stack.append(dep["pkg"])
    return seen


class Texts:
    """Licence texts, each kept once with the parts it came with."""

    def __init__(self):
        self.owners = {}

    def add(self, text, owner):
        owners = self.owners.setdefault(text, [])
        if owner not in owners:
            owners.append(owner)


def rust_crates(toolchain, texts):
    meta = json.loads(run(
        ["cargo", f"+{toolchain}", "metadata", "--format-version", "1", "--locked",
         "--filter-platform", TARGET], cwd=ROOT))
    packages = {p["id"]: p for p in meta["packages"]}
    root = meta["resolve"]["root"]
    ids = walk(meta, [root])
    ids.discard(root)
    rows = []
    for p in sorted((packages[i] for i in ids), key=lambda p: (p["name"].lower(), p["version"])):
        folder = os.path.dirname(p["manifest_path"])
        git = (p.get("source") or "").startswith("git+")
        for path in licence_files(folder, walk_up=3 if git else 0):
            texts.add(read_text(path), f'{p["name"]} {p["version"]} ({os.path.basename(path)})')
        rows.append(f'  {p["name"]} {p["version"]}  {p.get("license") or "see its licence file"}'
                    f'  {p.get("repository") or ""}'.rstrip())
    return rows


def standard_library(toolchain, texts):
    sysroot = run(["rustc", f"+{toolchain}", "--print", "sysroot"]).strip()
    version = run(["rustc", f"+{toolchain}", "-V"]).strip()
    lib = os.path.join(sysroot, "lib", "rustlib", "src", "rust", "library")
    if not os.path.isdir(lib):
        sys.exit(f"no rust-src in {toolchain}: rustup component add rust-src --toolchain {toolchain}")
    args = ["cargo", f"+{toolchain}", "metadata", "--format-version", "1",
            "--manifest-path", os.path.join(lib, "Cargo.toml"), "--filter-platform", TARGET]
    vendor = os.path.join(lib, "vendor")
    if os.path.isdir(vendor):
        args += ["--offline", "--config", 'source.crates-io.replace-with="vendored"',
                 "--config", f'source.vendored.directory="{vendor}"']
    meta = json.loads(run(args))
    packages = {p["id"]: p for p in meta["packages"]}
    roots = [p["id"] for p in meta["packages"] if p["name"] in STD_ROOTS and p.get("source") is None]
    rows = []
    for name in ("rust-COPYRIGHT.txt", "rust-LICENSE-MIT.txt", "rust-LICENSE-APACHE.txt"):
        label = name.removeprefix("rust-").removesuffix(".txt")
        texts.add(read_text(os.path.join(TEXTS, name)), f"the Rust standard library ({label})")
    for p in sorted((packages[i] for i in walk(meta, roots)), key=lambda p: p["name"].lower()):
        folder = os.path.dirname(p["manifest_path"])
        in_tree = p.get("source") is None
        files = licence_files(folder, stop=lib, walk_up=2 if in_tree else 0)
        for path in files:
            texts.add(read_text(path), f'{p["name"]} ({os.path.basename(path)})')
        if p["name"] == "core":
            # core holds core::arch (stdarch), core::simd (portable-simd) and
            # the Unicode tables (Unicode-3.0).
            for sub in ("stdarch", "portable-simd"):
                for path in licence_files(os.path.join(lib, sub)):
                    texts.add(read_text(path), f"core, from library/{sub} ({os.path.basename(path)})")
            texts.add(read_text(os.path.join(TEXTS, "Unicode-3.0.txt")), "core, its Unicode tables")
        where = "" if in_tree else f' {p["version"]}'
        licence = p.get("license") or "MIT OR Apache-2.0"
        if p["name"] == "core":
            licence += ", its Unicode tables Unicode-3.0"
        rows.append(f'  {p["name"]}{where}  {licence}')
    return version, rows


def sdk_version(vitasdk, spec):
    if spec[0] == "pacman":
        for desc in glob.glob(os.path.join(vitasdk, "var", "lib", "pacman", "local", spec[1] + "-*", "desc")):
            lines = read_text(desc).splitlines()
            if lines[lines.index("%NAME%") + 1] == spec[1]:
                return lines[lines.index("%VERSION%") + 1]
        return "version unknown"
    if spec[0] == "info":
        info = os.path.join(vitasdk, "version_info.txt")
        if os.path.isfile(info):
            for line in read_text(info).splitlines():
                parts = line.split()
                if len(parts) == 2 and parts[0] == spec[1]:
                    return "commit " + parts[1]
        return "commit unknown"
    return run([os.path.join(vitasdk, "bin", "arm-vita-eabi-gcc"), "-dumpversion"]).strip()


def defined_symbols(nm, path, globals_only):
    args = [nm, "--defined-only"] + (["-g"] if globals_only else []) + [path]
    out = subprocess.run(args, capture_output=True, text=True).stdout
    names = set()
    for line in out.splitlines():
        parts = line.split()
        if len(parts) == 3:
            names.add(parts[2])
    return names


def sdk_libraries(vitasdk, elf, texts):
    nm = os.path.join(vitasdk, "bin", "arm-vita-eabi-nm")
    program = defined_symbols(nm, elf, globals_only=False)
    lib = os.path.join(vitasdk, "arm-vita-eabi", "lib")
    gcc = os.path.join(vitasdk, "lib", "gcc", "arm-vita-eabi", sdk_version(vitasdk, ("gcc",)))
    present, absent = [], []
    for entry in SDK_LIBS:
        hits = []
        for pattern in entry["archives"]:
            base = gcc if pattern.startswith("gcc/") else lib
            for archive in sorted(glob.glob(os.path.join(base, pattern.removeprefix("gcc/")))):
                if defined_symbols(nm, archive, globals_only=True) & program:
                    hits.append(os.path.basename(archive))
        version = sdk_version(vitasdk, entry["version"])
        row = (f'  {entry["name"]}, {version}\n'
               f'    {entry["licence"]}\n'
               f'    {entry["url"]}')
        if not hits:
            absent.append(row)
            continue
        if entry["texts"] is None:
            sys.exit(f'{entry["name"]} has code in the program ({", ".join(hits)}): '
                     f"keep its licence text in licenses/texts/ and name it in SDK_LIBS")
        if entry.get("note"):
            row += "\n" + "\n".join("    " + line for line in entry["note"].splitlines())
        present.append(row)
        for name in entry["texts"]:
            texts.add(read_text(os.path.join(TEXTS, name)), f'{entry["name"]} ({name.removesuffix(".txt")})')
    core = sdk_version(vitasdk, ("pacman", "vitasdk-core"))
    return core, present, absent


def wrap(text, indent, width=76):
    words, lines, line = text.split(), [], ""
    for word in words:
        if line and len(line) + 1 + len(word) > width:
            lines.append(line)
            line = indent + word
        else:
            line = (line + " " + word) if line else indent + word
    if line:
        lines.append(line)
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--toolchain", default="nightly")
    parser.add_argument("--elf", default=os.path.join(ROOT, DEFAULT_ELF))
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    vitasdk = os.environ.get("VITASDK")
    if not vitasdk:
        sys.exit("VITASDK is not set")
    if not os.path.isfile(args.elf):
        sys.exit(f"no linked program at {args.elf}: build the app first")

    texts = Texts()
    in_tree = []
    for entry in IN_TREE:
        in_tree.append(f'  {entry["name"]}\n    from {entry["origin"]}\n'
                       f'    {entry["licence"]}\n    {entry["url"]}')
        for name in entry["texts"]:
            texts.add(read_text(os.path.join(TEXTS, name)), f'{entry["name"]} ({name.removesuffix(".txt")})')
    crates = rust_crates(args.toolchain, texts)
    rustc, std_rows = standard_library(args.toolchain, texts)
    core, present, absent = sdk_libraries(vitasdk, args.elf, texts)

    out = [
        "VitaU2 (the .vpk): third-party software",
        "===========================================",
        "",
        "The app is this project's own code (GPL-3.0-or-later, see LICENSE),",
        "compiled with Rust for the PS Vita and linked with the software below.",
        "Each part is used under its licence. The licence texts follow the",
        "lists, each text once with the parts it came with.",
        "",
        "Made by licenses/gen_vpk_licenses.py from the build itself: the crates",
        "from Cargo.lock, the standard library from the toolchain's sources and",
        "the VitaSDK libraries from the symbols the linked program defines.",
        "",
        f"  Toolchain: {rustc}",
        f"  VitaSDK:   vitasdk-core {core}",
        "",
        f"Third-party code kept in this repository ({len(in_tree)}):",
        "",
    ] + in_tree + [
        "",
        f"Rust crates ({len(crates)}):",
        "",
    ] + crates + [
        "",
        f"The Rust standard library, built for the Vita ({len(std_rows)} crates):",
        "",
    ] + std_rows + [
        "",
        f"VitaSDK libraries with code in the program ({len(present)}):",
        "",
    ] + present
    if absent:
        out += [
            "",
            f"Named on the link line, with no code in the program ({len(absent)}):",
            "",
        ] + absent
    out += [
        "",
        "Need for Speed Underground 2 is (c) Electronic Arts Inc. None of its",
        "files are included with the app.",
    ]
    for text, owners in texts.owners.items():
        out += ["", "-" * 76, wrap("From: " + ", ".join(owners), "      "), "-" * 76, "", text.rstrip()]
    body = "\n".join(out) + "\n"

    old = read_text(OUT) if os.path.isfile(OUT) else ""
    if args.check:
        if old != body:
            print(f"{OUT} is out of date: run licenses/gen_vpk_licenses.py", file=sys.stderr)
            return 1
        print("up to date")
        return 0
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write(body)
    print(f"{len(crates)} crates, {len(std_rows)} standard library crates, {len(present)} SDK "
          f"libraries in the program, {len(texts.owners)} distinct texts, "
          f"{os.path.getsize(OUT):,} bytes -> {OUT}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
