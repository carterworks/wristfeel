# Ristar (Sega Genesis) as a native program

**Play it in your browser: <https://carterworks.github.io/wristfeel/>**

Bring your own ROM of Ristar (USA, Europe) and drop it on the page; there is nothing to install.
Your browser translates it into a program and runs that. The ROM is never uploaded, and neither the page nor this repository contains any of it.
This is a fan project, not affiliated with or endorsed by Sega. Ristar belongs to Sega.

## What this is

The game's 68000 machine code is statically translated ahead of time to C and compiled with clang.
In the decompiled build, translated functions are replaced one by one with readable hand-written C; each replacement is checked against the translated version, and the exact build is the pure translation.
The game contains no interpreter of game code.
The only emulator in the repository is a test oracle under `oracle/`; it is never linked into the game.

## Progress

As of 2026-12-21; details in docs/STATUS.md.

| Stage | State | Measure |
|---|---|---|
| Static translation of the 68000 code | done | 5,856 of 5,856 functions translated to C; no interpreter |
| Static translation of the Z80 sound driver, YM2612 and PSG | done | sound plays through SDL |
| Exact build (`./play`) equals the reference emulator | done on the test corpus | 251,110 of 251,110 frames of 22 movies picture-identical, sound on; the owner's 90,273-frame session through round 2-2 too |
| Playable | from the start through round 2-2 | played by the owner with `./play`; no trap on any movie |
| Browser build | playable, with sound | published; the page translates the player's ROM in the browser; tested with Chromium 158 only |
| Decompilation: hand-written C in the decompiled build | 10.7% | 627 of 5,856 functions (21,638 of 321,038 code bytes, 6.7%); each checked against the original code |
| Verifier reach for decompilation | 1,425 functions | functions without calls, shared bodies or hardware access; those three come next (docs/notes/verifier_reach.md) |

## How to build and play

You need:

- Nix with flakes enabled.
- Your own dump of the ROM at `rom/ristar.md`.
  It must have SHA-1 `cf0215feddd38f19cd2d27bfa96dd4d742ba8bf7` (`rom/SHA1SUMS`); `./dev build` checks this.
  Nothing taken from the ROM is in the repository: `rom/` and `build/` are ignored by git, and the translated C in `build/gen/` is a local build product.

Play:

```
./play
```

(or `nix run` in the repository root). `./play` checks `rom/ristar.md`, builds the game first when it is missing or out of date, prints the keys and one line naming the display and audio it chose, and starts the game; extra arguments go to the game (`./play --scale 4`). It finds the desktop's display even from a terminal that has no `WAYLAND_DISPLAY` or `DISPLAY` set; a value you set yourself always wins. If it cannot find one it says what it looked for and how to run it instead, for example `WAYLAND_DISPLAY=wayland-1 ./play` or `DISPLAY=:0 ./play`. Without sound it still starts, with video only, and says so. Troubleshooting: docs/notes/play.md.

The first build statically translates the ROM and writes generated C to `build/gen/`.
`./dev build` builds without starting the game; it also builds `build/ristar-headless` and `build/ristar-trace`, which take an input movie instead of a keyboard.

Keys and controller (the tables `key_bindings[]` and `pad_bindings[]` in `src/platform/backend_sdl.c`):

| Pad button | Key | Controller (SDL GameController names) |
|---|---|---|
| Up | Up arrow | D-pad up or left stick up |
| Down | Down arrow | D-pad down or left stick down |
| Left | Left arrow | D-pad left or left stick left |
| Right | Right arrow | D-pad right or left stick right |
| A | A or Z | X |
| B | S or X | A |
| C | D or C | B |
| Start | Return | Start |

F11 or Alt+Return toggles fullscreen.
Ctrl+Q, or closing the window, quits. Escape does nothing.
Only player 1 is mapped: the keyboard and the first controller SDL maps feed controller port A; port B always reads no buttons.
Once the controller has been used, the keyboard's game keys (the table's keys) are ignored until the game ends, and the game says so in one line; Ctrl+Q, F11 and Alt+Return keep working. `./play --keyboard-too` keeps both.
The game prints one line naming the controller it uses (or `no controller seen by SDL (keyboard only)`) at start and again when one is plugged in or out. While Steam runs, its desktop layout also types keys for a Steam Controller and opens Steam's keyboard; the game prints a line pointing to the remedy in Steam's settings (docs/notes/play.md, "Steam controllers").

Every run records player 1's inputs to `local/sessions/<date>-<time>-<pid>.movie` (the newest 20 are kept) and writes an audio log beside it, `<same name>.audio`, with a line for every audio gap and every frame that took longer than its 16.7 ms (docs/notes/play.md, "Audio"); and the game's last line says why it stopped, for example `ristar: exit: window closed` or `ristar: exit: signal SIGSEGV at frame 122; inputs recorded in ...`. `./play` repeats that line last and, when the exit status is not 0, says how to replay and report the session. Exit statuses and the replay command: docs/notes/play.md.
When the game stops at a trap (missing knowledge in the translation) it also writes a report next to the session, `local/sessions/<same name>.trap`, and `./play` prints both paths: send both files to report it.
`local/` (gitignored) holds what must survive a clean: `local/sessions/` (movies, `.audio` logs, `.trap` reports) and `local/evidence/` (`./dev evidence`: side-by-side videos and WAVs made for the owner); no make target removes or writes anything there (`./dev check-local-kept`). `build/` is disposable. Sessions recorded before 2026-12-10 are in `build/sessions/` if no clean has run since; `./play` says so at start and leaves them there.
`./dev trap-to-db REPORT=<file>` turns a report into the missing `db/indirect.txt` edge and a regression movie (nothing is written without `APPLY=1`); docs/notes/play.md, "When the game stops".

Known not to work:

- Nothing records a run in a real window with a person watching, so "playable" is not claimed (docs/STATUS.md section 3).

Checks:

```
./dev test
```

builds the game and runs the checks that are expected to pass.
`./dev check-sdl-input` is not part of `./dev test`.
It replays `movies/level1.txt` as SDL keyboard events through the real SDL backend and compares every frame hash with the headless binary; it also checks every key bit at the controller port, that Escape is ignored, that Ctrl+Q, window close and SDL_QUIT end the run with exit status 0 and the right exit line, and runs the controller cases on SDL's in-process virtual joysticks (a test binary only; `build/ristar` does not link them).
`./dev check-session` records sessions in the SDL binary (a long movie, real pacing, a 300 ms stall in event pumping and a 300 ms sleep in the game's own work, each draining the audio queue, Ctrl+Q, window close, keyboard then controller, SIGINT, SIGTERM, SIGSEGV, SIGKILL) and replays each one in the headless binary frame by frame.
Both hide the machine's own input devices from SDL so that no real controller is opened.

## Sound

Sound works: the Z80 sound driver is statically translated like the 68000 code, and the YM2612 FM chip, the PSG and a 48 kHz stereo mixer are modelled in `src/platform`.
`build/ristar` plays it through SDL; if no audio device can be opened it says so in one line and runs with video only.
To write the audio of a movie to a WAV file (48 kHz stereo):

```
./dev -- build/ristar-headless --rom rom/ristar.md --movie movies/level1.txt --frames 3600 --wav level1.wav
```

`--sound-log FILE` writes every YM2612 and PSG write with its master-clock time; `./dev check-game-sound` compares both with reference captures.
With sound on, the game and the reference emulator become different playthroughs of the same movie (their state parts at frame 414, about seven seconds in; on screen from frame 1,748 in level1); this is a known, open timing defect (docs/notes/frame_differences.md section 0, docs/notes/sound_wiring.md "Two configurations").

## Play in the browser

A page translates your ROM to WebAssembly in your browser and plays it, with sound; nothing on the server comes from the ROM.
It is published at <https://carterworks.github.io/wristfeel/>; you need your own ROM (the SHA-1 above). It is tested with Chromium 158.

To build and serve it yourself you need Nix and `rom/ristar.md`:

```
./dev web-build
./dev web-serve
```

Open `http://127.0.0.1:8123/`, then choose or drop `rom/ristar.md`.
The page refuses any other file. The first start takes some seconds, for the translation; the ROM and the translated game are then kept in the browser, so the next visit only needs Play.
The ROM is never uploaded, and `./dev check-web-site` checks that no file of `build/site/` holds any of it.

Keys are the native SDL ones: arrows, A or Z, S or X, D or C, Return. A gamepad works too.
Escape stops the game and F11 or Alt+Return toggles fullscreen.
`./dev web-check` runs the headless-browser tests and writes screenshots to `build/web/shots/`.

To host it yourself, serve the files in `build/site/` (`./dev web-site` builds them without a ROM) over HTTPS.
If the host can send headers, send `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: require-corp`; if not, the page adds them itself and reloads once on the first visit.
`./dev web-serve` uses Python's standard library, binds 127.0.0.1 and sends those headers.

## Licence

This project's own code is free software under the GNU General Public License, version 3 or later (`LICENSE`).
It gives no rights to the game: Ristar, its ROM and anything translated from it belong to Sega and are not part of this repository.
`oracle/m68k/m68kconf.h` keeps its own licence, and the emulator and 68000 core that the tests download keep theirs.
A few functions in old commits have other terms too: `THIRD_PARTY.md`, "The project's own licence".
