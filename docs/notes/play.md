# Playing: `./play`

## Use

From the repository root:

```
./play
```

or, equivalently, `nix run` in the repository root (the flake app runs `./play` from the directory it was started in, because `rom/` and `build/` never enter the Nix store).

`./play` does, in order:

1. Checks that `rom/ristar.md` exists and has SHA-1 `cf0215feddd38f19cd2d27bfa96dd4d742ba8bf7` (`rom/SHA1SUMS`).
   When it is missing or different it says where the file goes and what SHA-1 it must have, and exits with status 4. Nothing is ever downloaded.
2. Builds when needed: when `build/ristar` is missing, or `make -q translate` / `make -q build/ristar` in the dev shell says it is out of date, it prints one line and runs `./dev build` (which waits for the shared build lock like every other build).
3. Picks a display (below) and an audio route (below).
4. Prints the key map and one line with the display and audio it chose, for example
   ```
   Ristar keys: arrows = D-pad    A or Z = A    S or X = B    D or C = C    Return = Start
                F11 or Alt+Return = fullscreen    Escape or closing the window = quit
                Player 1 only; the first game controller SDL finds also works.
   play: display: Wayland wayland-1 (found in /run/user/1000; WAYLAND_DISPLAY and DISPLAY were unset) | audio: PipeWire (/run/user/1000/pipewire-0)
   ```
5. Starts `build/ristar --rom rom/ristar.md` through `./dev --`, passing every argument of `./play` after that, so `./play --scale 4` or `./play --frames 600` work (an unknown option such as `--help` makes the game print its option list).
   Its exit status is the game's.

The key map is the table in `src/platform/backend_sdl.c`; `./dev check-play` fails if the printed map and that table disagree.

## Display

An explicit setting always wins: when `WAYLAND_DISPLAY`, `DISPLAY` or `SDL_VIDEODRIVER` is set, `./play` passes it through untouched and says `display: set by you: ...`.
If SDL then cannot open it, `./play` says so and stops; it never replaces a value you gave.

Otherwise it looks for the desktop session's sockets, because terminals started outside the desktop session (agent terminals, some IDE terminals, ssh, cron) do not inherit `WAYLAND_DISPLAY` or `DISPLAY` even while the desktop runs:

1. `XDG_RUNTIME_DIR`; when it is unset, `/run/user/$(id -u)` if that directory exists and is yours (it is then exported for the game too).
2. Wayland sockets `$XDG_RUNTIME_DIR/wayland-*` (ignoring `*.lock`), in order, then X sockets `/tmp/.X11-unix/X<n>` (`X0` is `DISPLAY=:0`).
3. A path counts only if it is a socket and `ss -xl` lists something listening on it. Sockets with no listener are reported, and tried only when nothing better exists.
4. It sets `WAYLAND_DISPLAY` (with `SDL_VIDEODRIVER=wayland`) or `DISPLAY` (with `SDL_VIDEODRIVER=x11`) for the game, so the printed choice is the one SDL uses.
5. If SDL fails to start on the first choice and there is another candidate, it says so and tries the next one, once.

When nothing usable is found it prints which variables it checked, which socket paths it looked at and what was there, what SDL said about any socket it tried, and the command to run instead; it exits with status 3.

## Audio

- `SDL_AUDIODRIVER` set by you: used as given.
- `PULSE_SERVER` set by you: used as given.
- Otherwise `$XDG_RUNTIME_DIR/pipewire-0`, then `$XDG_RUNTIME_DIR/pulse/native` (then `PULSE_SERVER=unix:...` is set). SDL finds both through `XDG_RUNTIME_DIR`, which is why deriving that variable matters.
- Nothing found: the line says so; SDL then tries ALSA.

The game keeps running without sound when SDL cannot open an audio device (`plat_init: audio unavailable: ...`); `./play` then adds `play: no sound: the game could not open audio (...); it runs with video only`.
When audio fails so early that SDL itself does not start (`SDL_Init` fails, for example with a wrong `SDL_AUDIODRIVER`), the current backend exits; `./play` then restarts the game once with `SDL_AUDIODRIVER=dummy` and prints `play: no sound: SDL could not start audio (...); starting again with video only`.
The backend change that would make this restart unnecessary: in `src/platform/backend_sdl.c`, `plat_init` should call `SDL_Init` without `SDL_INIT_AUDIO` and have `open_audio` call `SDL_InitSubSystem(SDL_INIT_AUDIO)` itself, warning and continuing when it fails, as it already does when `SDL_OpenAudioDevice` fails.

## Troubleshooting

- `play: no usable display found`: run in a terminal opened inside the desktop
  `echo "WAYLAND_DISPLAY=$WAYLAND_DISPLAY DISPLAY=$DISPLAY"` (or `ls /run/user/$(id -u)/wayland-* /tmp/.X11-unix/`), then start the game with that value:
  `WAYLAND_DISPLAY=wayland-1 ./play` or `DISPLAY=:0 ./play`.
- The old command still works with an explicit display: `WAYLAND_DISPLAY=wayland-1 ./dev -- build/ristar --rom rom/ristar.md`.
  Without one, SDL reports only `No available video device`.
- `dev: waiting for the heavy lock`: another build or long check is running in this checkout; `./play` waits for it before building.
- `dev: warning: systemd-run --user is unavailable`: `./dev` could not reach the user's systemd (no `XDG_RUNTIME_DIR` or session bus), so the game runs without the memory cap. Harmless for playing.
- `Gdk-CRITICAL ... gdk_seat_get_keyboard` and `libdecor` warnings on Wayland: window-decoration plugins loaded by SDL; harmless.
- To force a display server: `SDL_VIDEODRIVER=x11 DISPLAY=:0 ./play`.

## The check

`./dev check-play` (`mk/play.mk`, `tests/play/check_play.sh`) runs `./play` the way the failing terminal did: `env -i` with only `HOME`, `PATH` and `XDG_RUNTIME_DIR` (plus `RISTAR_HEAVY_LOCK_HELD` when the caller already holds the build lock, without which a nested `./dev build` would wait for its own parent).
`./dev` itself strictly needs only `PATH` (nix, coreutils, flock); `XDG_RUNTIME_DIR` or a session bus lets it apply the memory cap, `HOME` lets nix use its caches.

The displays are headless weston instances (`RISTAR_WESTON`, from the dev shell in `flake.nix`), one plain Wayland and one with Xwayland.
The check runs in its own user, mount and network namespaces with a private `/tmp`, so neither the real `/tmp/.X11-unix` nor the abstract X sockets of the owner's desktop are visible and no window can appear on the real screen.
Evidence that a window opened and frames advanced: the launcher is run with `--frames 240 --out DIR`, exits 0 (SDL created the window, renderer and texture on that display, or `plat_init` would have failed), and `DIR/hashes.txt` lists 240 presented frames whose pictures change (in a headless run the picture first changes at frame 231).

Cases: no display at all (with a socket nobody listens on), Wayland only, the printed key map against the backend's table, no audio route, an audio driver SDL cannot start, an explicit wrong `WAYLAND_DISPLAY` that must not be replaced, a refusing X server on `:0` followed by a working one on `:1` (retry), X only, an explicit `DISPLAY`, ROM missing, ROM wrong.
The check does not build: when `build/ristar` is out of date it fails at once and asks for `./dev build`.

Not checked by any machine: fullscreen, keyboard focus, a real game controller, sound actually reaching speakers.
