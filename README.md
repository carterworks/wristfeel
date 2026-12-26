# Ristar (Sega Genesis) as a native program

**Play it in your browser: <https://carterworks.github.io/wristfeel/>**

Bring your own ROM of Ristar (USA, Europe) and drop it on the page. Your browser translates it into a program and
runs that. The ROM is never uploaded, and nothing in this repository or on the page is taken from it.

## Status on 26 December 2026

- **Interface: works.** A web page and a Linux window take your ROM, check it and start the game, with keyboard or
  controller. Missing: touch controls, Windows and macOS builds, a published Linux download, and tests of the page
  in browsers other than Chromium.
- **Recompilation: complete.** All 5,856 known functions and the sound driver are translated ahead of time to C, or to
  WebAssembly in the browser, with no emulator. This is what you play. Code we missed stops the game with a report.
- **Decompilation: 5,623 of the 5,856 functions (96%) are rewritten in Blood**, in `src/game/hand/`. So far only the
  developers' build runs them. 948 have real parameters and results; the other 4,675 still use the console's registers.
- **Validation.** `./dev verify` runs a rewritten function and the original from the same random states, 20,000 by
  default. `./dev test-movies ALL=1` replays 84 recordings, 770,983 frames, and compares picture, memory, video chip and
  sound: the translation with recorded checksums, the rewritten code with the original (except the 32 unused bytes
  below the stack). `./dev test` replays the 12 shortest and checks types, speed, the window, the page and that nothing
  published holds ROM data. All 84 recordings and `./dev test` pass. The translation's pictures matched an emulator's on
  22 recordings, before the emulator was removed.
- **Blockers.** Of the 233 functions left, 54 have a branch that no test state takes and 38 take minutes to compare;
  the drafting tool or a check refuses the rest. About half of the 4,675 would read badly if converted now, with too
  many or nameless parameters and results. Common causes for the others are values that can come from two places, and
  jumps through tables. With some seeds `verify` fails on `0132D2` and `02263E`: no state reaches one of their lines.

## Play it natively

You need Nix with flakes, and your dump at `rom/ristar.md` (its SHA-1 is in `rom/SHA1SUMS`). `./play` builds the game,
prints the keys and starts it; any controller SDL knows works. `./dev linux-download` makes the finished game without
its ROM, `build/ristar-linux-x86_64.tar.gz`: unpack it and open `Ristar`. It needs glibc 2.34 or newer (Ubuntu 22.04,
Debian 12, Fedora 35) and a graphics driver with Vulkan. Runs are recorded in `local/sessions/`, or by the download
in `~/.local/share/ristar/sessions/`; if the game stops, the files there reproduce it. Developers: see `AGENTS.md`.

## Licence

GPL-3.0-or-later, except as `THIRD_PARTY.md` says. This is a fan project, not affiliated with or endorsed by Sega.
Ristar, its ROM and anything translated from it, which the Linux download holds, belong to Sega and are not part of
this repository.
