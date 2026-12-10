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
                F11 or Alt+Return = fullscreen    Ctrl+Q or closing the window = quit    Escape does nothing
   Controller:  D-pad or left stick = D-pad    X = A    A = B    B = C    Start = Start
                (SDL GameController button names; the first controller SDL maps is player 1)
   play: display: Wayland wayland-1 (found in /run/user/1000; WAYLAND_DISPLAY and DISPLAY were unset) | audio: PipeWire (/run/user/1000/pipewire-0)
   ```
5. Starts `build/ristar --rom rom/ristar.md` through `./dev --`, passing every argument of `./play` after that, so `./play --scale 4` or `./play --frames 600` work (an unknown option such as `--help` makes the game print its option list).
   The game's own lines follow: which controller SDL opened, and which file records the session, for example
   ```
   ristar: no controller seen by SDL (keyboard only)
   ristar: session: recording inputs to /home/you/ristar/build/sessions/20261210-022626-3068312.movie
   ```
6. When the game has stopped, repeats its exit line (below) as the last line on the terminal.
   When the exit status is not 0 it first prints the session file's path and how to report the problem:
   ```
   ristar: exit: signal SIGSEGV at frame 122; inputs recorded in /…/build/sessions/20261210-022704-3069960.movie
   play: the inputs of this session are in /…/build/sessions/20261210-022704-3069960.movie
   play: to report it, send that file and the lines above; it replays exactly with: ./dev -- build/ristar-headless --rom rom/ristar.md --movie /…/build/sessions/20261210-022704-3069960.movie
   ristar: exit: signal SIGSEGV at frame 122; inputs recorded in /…/build/sessions/20261210-022704-3069960.movie
   ```
   After a SIGKILL the game cannot say anything; the last line is then `play: the game ended without an exit line: killed by SIGKILL (status 137)`.
   Its exit status is the game's.

## Keys and controllers

The key map is the table `key_bindings[]` in `src/platform/backend_sdl.c` and the controller map is `pad_bindings[]` beside it; `./dev check-play` fails if what `./play` prints and those tables disagree.

- Ctrl+Q or closing the window quits. Escape does nothing (see "Steam controllers"). F11 or Alt+Return toggles fullscreen.
- Controller, in SDL GameController button names: D-pad or left stick = D-pad (the stick counts past 40% of its travel, 13107 of 32767), X = A, A = B, B = C, Start = Start. Other buttons, the right stick and the triggers do nothing. The keyboard and the controller add up.
- Only player 1 is mapped; port B always reads no buttons. The first controller SDL maps is player 1 (at start the lowest SDL device index, later the one plugged in first). Any other controller is not used, and the controller line says so. When player 1's controller is unplugged the next mapped one takes over; buttons held on an unplugged controller are released.
- A device SDL knows only as a joystick (no GameController mapping) is not used. Guessing which of its buttons is Start would make it unusable in another way, and on this machine SDL lists a wireless keyboard's system-control interface ("NuPhy Air75 V3 Dongle System Control") as such a joystick, so it must not be called the controller. The line names it; a mapping in `SDL_GAMECONTROLLERCONFIG` (SDL's own mechanism) makes a real pad a controller.

At start the game prints one line about controllers, and one more each time one is plugged in or out (`hot-plug:`):

```
ristar: no controller seen by SDL (keyboard only)
ristar: controller: Steam Controller (GameController mapping) is player 1
ristar: controller: Ristar Test Pad 1 (GameController mapping) is player 1; 1 more not used
ristar: no controller seen by SDL (keyboard only); 1 joystick(s) without a GameController mapping not used, first: NuPhy Air75 V3 Dongle System Control (SDL_GAMECONTROLLERCONFIG can map one)
ristar: hot-plug: controller: Ristar Test Pad 2 (GameController mapping) is player 1
ristar: hot-plug: no controller seen by SDL (keyboard only)
```

The name is the device's own (`SDL_JoystickName`), not the mapping's.

## Steam controllers

Unverified by us: nobody pressed a real pad for this.
While Steam runs, a pad in Steam's desktop configuration (what Steam applies outside Steam games; this game is not one) types keys: B types Escape, A types Return.
The game reads typed keys like any keyboard: Return is Start, and Escape does nothing. Until 2026-12-10 Escape quit the game silently with exit status 0, which is how pressing B "crashed" it.
To use the pad as a pad, add `./play` to Steam as a non-Steam game (Steam then applies a gamepad configuration while it runs), or take the pad out of the desktop configuration in Steam's controller settings.

What we saw on this machine on 2026-12-10 (Steam running, a Steam Controller connected, SDL 3.4.20 through sdl2-compat 2.32.74): SDL's HIDAPI driver opened the Steam Controller itself, and the game printed `ristar: controller: Steam Controller (GameController mapping) is player 1`. So SDL does not necessarily see "no controller" under Steam; if Steam's desktop configuration also types keys at the same time, every press would arrive twice (pad A = Genesis B, and the typed Return = Start). Whether it does is not verified. If it happens, `SDL_JOYSTICK_HIDAPI_STEAM=0 ./play` (an SDL hint) leaves the pad to Steam.
SDL's Steam Controller driver may also change the pad's mode while the game holds it open; for that reason every check that runs SDL hides the real input devices (`tests/sdl/without_devices.sh`; check-play does the same in its own namespace).

## Exit line and exit status

The last line the game prints always says why it stopped:

| Why | Exit line | Status |
|---|---|---|
| window closed | `ristar: exit: window closed` | 0 |
| Ctrl+Q | `ristar: exit: Ctrl+Q` | 0 |
| SDL_QUIT without a window close | `ristar: exit: the desktop asked the game to quit (SDL_QUIT)` | 0 |
| `--frames N` reached | `ristar: exit: reached --frames N` | 0 |
| unknown option | `ristar: exit: bad command line (the option list is above)` | 2 |
| start-up failure (ROM, window, files) | `ristar: exit: start-up failed: cannot initialise the platform backend` (or the file it could not use) | 2 |
| trap (missing knowledge, AGENTS.md rule 13) | `ristar: exit: TRAP pc=XXXXXX: ...`, `ristar: exit: TRAP UNKNOWN TARGET 03469C from 03467C kind j`, `ristar: exit: TRAP z80 pc=...` | 3 |
| SIGINT (Ctrl+C in the terminal) | `ristar: exit: signal SIGINT at frame N` | 130 |
| SIGTERM | `ristar: exit: signal SIGTERM at frame N` | 143 |
| SIGSEGV, SIGBUS, SIGFPE, SIGILL, SIGABRT | `ristar: exit: signal SIGSEGV at frame N`, or `during start-up` before the first frame | dies of that signal, so a core is still dumped (shell status 128+n: 139 for SIGSEGV) |
| SIGKILL | none possible | 137 |

Every exit whose status is not 0 adds `; inputs recorded in <session file>` once a session file exists.
The traps' own lines (`TRAP pc=...`, `UNKNOWN TARGET ...`, `TRAP z80 pc=...`) are unchanged and come first. The 68000 and Z80 runtimes call `exit(3)` themselves, so the SDL binary keeps a copy of what is written to stderr to name the trap in its exit line.
SIGINT and SIGTERM during play end the run at the end of the current frame, through the same shutdown as a quit, so the session file and `--out` are complete; during start-up (SDL can wait forever on a Wayland socket that never answers), or on a second signal, the game stops at once. SDL's own SIGINT/SIGTERM handlers, which would turn both into an SDL_QUIT event, are switched off (`SDL_HINT_NO_SIGNAL_HANDLERS`).
Only the SDL binary (`build/ristar`, `plat_interactive` in its backend) does any of this; the headless, trace and web binaries print and exit exactly as before.

## Sessions

Every run of `build/ristar` that does not replay a movie (`--movie`) records player 1's pad, exactly as the game latched it at the start of each frame (`run_pad`), in the project's movie format (`src/platform/movie.h`: one line `<frame> <buttons>` per change, buttons from `UDLRABCS` or `.`), to `build/sessions/<YYYYMMDD-HHMMSS>-<pid>.movie` (`sessions/` next to the binary; `--session-dir DIR` puts it elsewhere, which every check does so that checks never touch your sessions).
Each change is one unbuffered `write`, so a crash, a trap or a kill keeps every change up to the last frame the game ran; the file ends with `# exit: <reason>` and `# frames: N` unless the game was killed with SIGKILL.
At start the game deletes all but the newest 19 sessions, so with the new one there are at most 20.

Replay one exactly:

```
./dev -- build/ristar-headless --rom rom/ristar.md --movie build/sessions/20261210-022626-3068312.movie --frames N --out /tmp/replay
```

with `N` from the `# frames:` line; after a SIGKILL any `N` up to the kill is right, because past the last line the pad holds its last state, which is what the game saw.
Nothing but the pad reaches game state: frame pacing, the audio queue, window events (resize, hide, expose) and focus only change timing, except that focus loss releases held keys, and that release is recorded like any other change. `./dev check-session` shows it.
Only player 1 is recorded: this backend never sets port B, and the movie format has no second pad.

## The SIGSEGV of 2026-12-09 22:34 (pid 2729214)

`build/ristar --rom ... --frames 240 --out build/play-check-dev/g_retry_next.run`, a run of an earlier version of check-play's retry case, crashed inside SDL, not in the game (from `coredumpctl info 2729214` and the core's registers and notes):

```
#0 wl_proxy_create_wrapper (libwayland-client.so.0 + 0xa531)  mov 0x18(%r12),%rax with r12 = 0; SIGSEGV SEGV_MAPERR at address 0x18
#1 Wayland_InitMouse (libSDL3.so.0.4.20 + 0x2b489c)           the argument was loaded from VideoData->shm (offset 0x10): NULL
#2 Wayland_VideoInit  #3 SDL_VideoInit  #4 SDL_InitSubSystem (SDL3)  #5 InitSubsystemInternal (sdl2-compat 2.32.74)
#6 plat_init  #7 run_begin  #8 main
environment: SDL_VIDEODRIVER=wayland WAYLAND_DISPLAY=wayland-0 XDG_RUNTIME_DIR=/tmp/runtime.QGRzUG
```

SDL3 3.4.20 does not check that the compositor announced `wl_shm` before it wraps it for its cursor thread; a Wayland socket that accepts the connection and closes it leaves `shm` NULL.
That is what the check's fake `wayland-0` did at the time; today's check uses a refusing X server for that case instead.
It is not a rebuild race: binaries are linked to a temporary name and renamed, so a running game keeps its file, and the fault is a NULL argument inside SDL with consistent frames in `plat_init`, `run_begin` and `main`.
Today's code can still meet it: a socket that accepts and closes still makes SDL crash the same way (status 139).
What changed: the game's crash handler prints `ristar: exit: signal SIGSEGV during start-up`, and `./play` treats a crash during start-up like a display SDL refused and tries the next display (check-play case `h_sdl_crash_retry` reproduces the crash).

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

The owner's input devices are hidden as well (an empty `/dev/input`, `/dev/null` over every `/dev/hidraw*`), so the controller line is always `no controller seen by SDL (keyboard only)` and no real pad is opened.

Cases: no display at all (with a socket nobody listens on), Wayland only, the start lines and the exit line as the last line, the printed key map against the backend's tables, no audio route, an audio driver SDL cannot start, an explicit wrong `WAYLAND_DISPLAY` that must not be replaced, a refusing X server on `:0` followed by a working one on `:1` (retry), X only, an explicit `DISPLAY`, a Wayland socket that makes SDL crash followed by a working one (retry after the crash), the game terminated (SIGTERM), crashed (SIGSEGV) and killed (SIGKILL) under `./play`, ROM missing, ROM wrong.
The check does not build: when `build/ristar` is out of date it fails at once and asks for `./dev build`.

Other checks of the SDL binary: `./dev check-sdl-input` (keys, Escape ignored, Ctrl+Q, window close, SDL_QUIT, and 45 controller cases on SDL's in-process virtual joysticks, which only the test binary `build/ristar-sdl-controller` links; `build/ristar` does not import `SDL_JoystickAttachVirtual*`) and `./dev check-session` (session files replayed in the headless binary).

Not checked by any machine: fullscreen, keyboard focus, a real game controller, Steam, sound actually reaching speakers.
