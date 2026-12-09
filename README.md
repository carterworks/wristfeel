# Ristar (Sega Genesis) as a native program

The game's 68000 machine code is statically translated ahead of time to C and compiled with clang.
Translated functions are replaced one by one with readable hand-written C; each replacement is checked against the translated version.
The game contains no interpreter of game code.
The only emulator in the repository is a test oracle under `oracle/`; it is never linked into the game.

## How to build and play

You need:

- Nix with flakes enabled.
- Your own dump of the ROM at `rom/ristar.md`.
  It must have SHA-1 `cf0215feddd38f19cd2d27bfa96dd4d742ba8bf7` (`rom/SHA1SUMS`); `./dev build` checks this.
  Nothing taken from the ROM is in the repository: `rom/` and `build/` are ignored by git, and the translated C in `build/gen/` is a local build product.

Build and run:

```
./dev build
./dev -- build/ristar --rom rom/ristar.md
```

The first build statically translates the ROM and writes generated C to `build/gen/`.
The same command also builds `build/ristar-headless` and `build/ristar-trace`, which take an input movie instead of a keyboard.

Keys (the table in `src/platform/backend_sdl.c`):

| Pad button | Key |
|---|---|
| Up | Up arrow |
| Down | Down arrow |
| Left | Left arrow |
| Right | Right arrow |
| A | A or Z |
| B | S or X |
| C | D or C |
| Start | Return |

F11 or Alt+Return toggles fullscreen.
Escape, or closing the window, quits.
Only player 1 is mapped: the keyboard and the first SDL game controller feed controller port A; port B always reads no buttons.

Known not to work:

- No sound.
  The Z80 sample player is not translated and the 68000 music code's YM2612 writes are dropped: "the platform drops every one of those writes and has no YM2612 model, so the FM side is silent" (docs/STATUS.md section 10).
- Nothing records a run in a real window with a person watching, so "playable" is not claimed (docs/STATUS.md section 3).

Checks:

```
./dev test
```

builds the game and runs the checks that are expected to pass.
`./dev check-sdl-input` is not part of `./dev test`.
It replays `movies/level1.txt` as SDL keyboard events through the real SDL backend and compares every frame hash with the headless binary; it also checks every key bit at the controller port and that Escape and window close end the run with exit status 0.

## Play in the browser

The same C game also compiles to WebAssembly and runs in a browser; sound is not implemented yet.
You need Nix, your own `rom/ristar.md` (the SHA-1 above), and a browser tested with Chromium 158.

```
./dev web-build
./dev web-serve
```

Open `http://127.0.0.1:8123/`, then choose or drop `rom/ristar.md`.
The page checks the size and SHA-1, warns when they differ, and starts anyway.
The ROM is read in the page, written into the game's in-memory file system and never uploaded; nothing from it is in `build/web/`.

Keys are the native SDL ones: arrows, A or Z, S or X, D or C, Return.
Escape stops the game and F11 or Alt+Return toggles fullscreen.
`./dev web-check` runs the headless-browser tests and writes screenshots to `build/web/shots/`.

To host it yourself, serve the files in `build/web/` with `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: require-corp`; SharedArrayBuffer needs cross-origin isolation.
`./dev web-serve` uses Python's standard library, binds 127.0.0.1 and sends those headers.
