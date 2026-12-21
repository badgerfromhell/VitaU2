# Contributing

Thank you for helping. This file says how the project works and what a change
needs. The [README](README.md) says how to build and test.

## The ground rules

### Game content is never hand-made

The game's content comes from the original files and from nowhere else. If a
piece of geometry, a car, a texture, a handling value, a route, a sound or a
line of text is missing or wrong, the fix is to decode the original file
correctly, not to write a replacement. A paint swatch, a body dimension, a gear
ratio and a lap's route are content. A lighting model, a fallback colour and a
frame-time budget are not.

The repository and its releases hold no game content, and must not:

- never commit the game's files, or anything extracted from them (models,
  textures, sounds, music, movies, text tables, save files from the PC game);
- never commit the executable, or disassembly or decompilation listings of it;
- the game's files are read at run time from the player's own copy, in
  `ux0:data/nfsu2/`.

### Behaviour is the original's

The engine is reimplemented to behave as the PC game does. When it is not
known how the original does something, find out from the original rather than
inventing a behaviour that looks close enough. A change in how something
behaves should be a step towards the original.

Where the port has to differ, for the Vita's controls, screen, memory or frame
time, say so in a comment at that place, keep the original's behaviour as the
reference, and prefer a setting over a silent change.

### Cite the addresses a change rests on

A change that rests on how the original works names the places in the PC
game's version 1.2 executable it was read from: function or data addresses
such as `0x5B4DC0`, as virtual addresses of that executable's image. Put them
in the code comment beside what they explain and in the pull request's
description. They are how the next person checks the code against the
original.

Values the engine needs from the executable (compiled constants and tables)
are decoded offline and committed as small tables in the source, each with its
address: the app reads only the game's data files at run time.

## Code

### Where things are

- `src/main.rs`: the app's entry point and frame loop. It builds only for the
  Vita (`armv7-sony-vita-newlibeabihf`).
- `src/*.rs`: the modules, split by system, not by car or by screen:
  `car_materials`, `car_suspension`, `traffic`, `ai_*`, `world_*`, the sound,
  the front end and so on. That mirrors the data, which is global with a
  per-object index.
- `src/*.c`: the parts that talk to the Vita's graphics library through the
  VitaSDK.
- `shaders/*.cg`: the graphics programs, compiled on the Vita by the system's
  shader compiler.
- `src/bin/`: the host binaries the tests run through, and small probes.
- `setup/`: the Windows setup program and its lean ffmpeg build.
- `licenses/`: third-party notices and the script that makes the app's.

### Tests

`src/main.rs` builds only for the Vita, so tests inside it never run. **Logic
that deserves a test belongs in a module, not in `main.rs`.** Shared modules
are included in the host binaries with the `#[path = "../x.rs"] mod x;`
pattern, so `cargo test --release --bin pcdrive --bin worldaudit` runs their
tests on the PC.

Tests that compare against the original files read them from a 1.2 install
beside the clone (`../nfsu2/`). Such a test must skip cleanly when the files
are not there: the continuous integration has no game files, and most
contributors' machines will not either. Never copy game data into the
repository to make a test pass.

Before a pull request:

```sh
cargo fmt
cargo test --release --bin pcdrive --bin worldaudit
cargo vita build eboot --release --bin nfsu2-vita
```

The last one compile-checks the Vita build without packaging it; run it after
any change that touches `main.rs` or a shared module.

### Probes

A claim about the data is checked against the data. A probe is a small binary
in `src/bin/` that answers one question about the original files ("do all
these records have that field?", "what values does this table hold?"). Each
starts with a `//!` header saying what question it answers, and a `Usage:`
line. Keep a probe that pins down a finding; delete one that was only
scaffolding. A probe prints what it finds and writes nothing into the game's
folder.

When a change touches how the world is parsed or streamed, run the full-map
check over the original Bayview files:

```sh
cargo run --release --bin topologycheck -- <game>/TRACKS/L4RA.BUN <game>/TRACKS/STREAML4RA.BUN
```

The baseline is 255 of 255 records, 153,625 polygons, 246,175 triangles and
no failures. A change that moves those numbers is a regression until shown
otherwise.

### The cook

The setup prepares ("cooks") the world for the Vita ahead of time. A change to
what the cook produces must bump `COOKED_SCHEMA_VERSION` in `region_cook.rs`
and the cooked directory's version (`cooked/vN`) in `record_cook.rs`, so a
stale cook on a memory card is never read as current.

### Style

- `cargo fmt` before every commit; the continuous integration checks it.
- Comments say what the code does and why, and cite the original's addresses
  where they apply.
- Keep pull requests to one subject. Say in the description what changed, how
  it was checked, and, for a change in behaviour, what in the original it
  follows.

## Licence of contributions

The project is under the GNU General Public License, version 3 or later. By
sending a contribution you agree that it is under the same licence.

Third-party code needs a licence compatible with GPL-3.0-or-later and a notice:
add it to `licenses/` (for the app, run `licenses/gen_vpk_licenses.py`, which
lists everything the linked app holds) and keep the original copyright
notices.

## Reporting issues

Use the repository's Issues page. The [README](README.md#reporting-a-bug) says
what to include; most of all the version, the hardware, the steps, and
`ux0:data/NFSU2PORT/log.csv` copied off the card right after the problem
(the game writes it over at each start from the home screen).

- One problem per issue.
- Say whether the install is the PC version 1.2, unmodded.
- Screenshots and videos help. Game files, save files with your names in them,
  and anything else personal do not belong in an issue.
- Requests for game files, or for help getting the game other than by owning
  it, will be closed.
