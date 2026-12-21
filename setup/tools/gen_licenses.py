"""Writes setup/licenses/setup-third-party.txt: every crate compiled into
NFSU2-Vita-Setup.exe for Windows, its licence, and the licence texts the
crates ship (identical texts printed once).

Usage: py -3 setup/tools/gen_licenses.py
Run it after changing the setup's dependencies.
"""

import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
SETUP = os.path.dirname(HERE)
OUT = os.path.join(SETUP, "licenses", "setup-third-party.txt")
NAMES = ("license", "licence", "copying", "notice", "copyright", "unlicense")


def main():
    meta = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--locked",
         "--filter-platform", "x86_64-pc-windows-msvc",
         "--manifest-path", os.path.join(SETUP, "Cargo.toml")]))
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    root = meta["resolve"]["root"]
    seen, stack = set(), [root]
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        seen.add(pid)
        for dep in nodes[pid]["deps"]:
            if any(k["kind"] is None for k in dep["dep_kinds"]):
                stack.append(dep["pkg"])
    seen.discard(root)
    crates = sorted((packages[p] for p in seen), key=lambda p: (p["name"].lower(), p["version"]))
    texts = {}
    rows = []
    for p in crates:
        folder = os.path.dirname(p["manifest_path"])
        files = []
        for name in sorted(os.listdir(folder)):
            path = os.path.join(folder, name)
            if os.path.isfile(path) and name.lower().startswith(NAMES):
                files.append(path)
        # A crate of a git workspace keeps its licence at the repository's root.
        up = folder
        for _ in range(3):
            if files or not (p.get("source") or "").startswith("git+"):
                break
            up = os.path.dirname(up)
            for name in sorted(os.listdir(up)):
                path = os.path.join(up, name)
                if os.path.isfile(path) and name.lower().startswith(NAMES):
                    files.append(path)
        # zstd-sys carries the zstd C library's own licence.
        for sub in ("zstd",):
            inner = os.path.join(folder, sub, "LICENSE")
            if os.path.isfile(inner):
                files.append(inner)
        for path in files:
            with open(path, encoding="utf-8", errors="replace") as f:
                text = f.read().replace("\r\n", "\n").strip() + "\n"
            texts.setdefault(text, []).append(f'{p["name"]} {p["version"]} ({os.path.basename(path)})')
        rows.append(f'{p["name"]} {p["version"]}  {p.get("license") or "see its licence file"}'
                    f'  {p.get("repository") or ""}'.rstrip())
    out = [
        "NFSU2-Vita-Setup.exe: third-party software",
        "==========================================",
        "",
        "The setup program is built with Rust and the crates below. Each is",
        "used under its licence; the licence texts the crates ship follow the",
        "list, each text once with the crates it came with. The Rust standard",
        "library is MIT OR Apache-2.0 (https://github.com/rust-lang/rust).",
        "",
        f"{len(crates)} crates:",
        "",
    ]
    out += rows
    for text, owners in texts.items():
        out += ["", "-" * 76, "From: " + ", ".join(owners), "-" * 76, "", text.rstrip()]
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(out) + "\n")
    print(f"{len(crates)} crates, {len(texts)} distinct texts, {os.path.getsize(OUT):,} bytes -> {OUT}")


if __name__ == "__main__":
    sys.exit(main())
