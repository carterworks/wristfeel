# WebAssembly build of the headless game (step 1)

Since 2026-12-21 the page is no longer linked with the translated game: the browser
translates the ROM itself. `docs/notes/wasm_output.md`, "The page", replaces what this
note says about the browser bundle; the node build below is unchanged.

This note records the first end-to-end proof of the browser goal: the same C that
builds the native headless game is compiled to WebAssembly with Emscripten, run
under node, and produces the same per-frame hashes as the native binary. Nothing
in `src/`, no oracle object and no interpreter is involved. The wasm bundle lives
under `build/` only and is not committed.

## 1. Result

| item | result |
|---|---|
| wasm links the native headless source list | yes, no C source change needed (`src/` untouched by this task) |
| `node build/web/ristar-headless.js --rom rom/ristar.md --movie movies/idle.txt --frames 300 --out ...` | exit 0, writes the same `hashes.txt` as `build/ristar-headless` |
| comparison, six columns (`fb ram vram cram vsram regs`) | `equal=compared` on idle 300, idle 3000 and level1 1400 |
| oracle objects in the wasm build | none (`tools/check_game_objects.sh` passes with the wasm objects and module) |
| guaranteed tail calls | `-mtail-call`; the module contains `return_call` and node 24 runs a 1,000,000-deep mutual `musttail` recursion |
| build products | `build/web/ristar-headless.js` (70,601 bytes) and `.wasm` (14,332,641 bytes) |

## 2. Toolchain and flake

`flake.nix` now has two dev shells per system. `devShells.<system>.default` has
exactly the packages it had before (the shell definition was factored into a
`shellFor` function only). `devShells.<system>.web` adds:

- `pkgs.emscripten` 6.0.9 (nixpkgs rev `81aaf405385a4a2b475fa9983647adf5e057f87b`)
- `pkgs.nodejs` 24.22.3
- `pkgs.llvm_22` 22.1.8, for `llvm-nm`

`flake.lock` is unchanged (no new inputs). `dev` routes any target whose name
starts with `web` to `nix develop "$root#web"`; every other target and
`./dev -- <cmd>` still uses the default shell. The flake change was first tested
as a path flake in `build/web/flake-test/` (`nix develop path:$PWD/build/web/flake-test#web -c emcc --version`)
and only copied into place after it evaluated and the default shell still ran
`./dev -- clang --version`.

Versions measured in the web shell:

| tool | version |
|---|---|
| emcc | `6.0.9-git` (nixpkgs emscripten 6.0.9) |
| clang / LLVM used by emcc | 22.1.8, target `wasm32-unknown-emscripten`, thread model posix |
| wasm-ld | 22.1.8 (from `emscripten-llvm-6.0.9`) |
| Binaryen | 133 (emcc prints `warning: unexpected binaryen version: 133 (expected 132)`; the build and the produced module work) |
| node | v24.22.3, V8 13.6.233.17-node.63 |
| llvm-nm | 22.1.8 (`pkgs.llvm_22`) |
| default shell, unchanged | clang 21.1.8, Python 3.14.10, SDL2 2.32.74; no `emcc`, no `llvm-nm` added |

The emscripten sysroot libraries are built on first use into
`/tmp/1g4sqna81xagsjp24jxpb7480g5smj3p-emscripten-6.0.9_cache` (about 11 s once).

## 3. Build rule: `./dev web-build`

`mk/web.mk` takes the source lists from the variables `mk/game.mk` uses for the
native headless link, so the two builds cannot disagree about what is game code:

- generated translation: `GAME_GEN_SRCS` (`build/gen/gen_*.c`)
- shared platform: `GAME_SHARED_SRCS` (all of `src/platform/*.c` except
  `backend_sdl.c` and `backend_headless.c`)
- game code: `GAME_GAME_SRCS` (`src/game/ram_trampoline.c`; no hand-written function: the browser build is the exact, pure translation)
- headless backend: derived from `HEADLESS_BACKEND_OBJ`, i.e. `src/platform/backend_headless.c`

Objects go to `build/web-obj/` with the same relative layout as
`build/game-obj/`, so dependency files and source mapping can be checked.
The sub-make runs with `-j2` (`WEB_JOBS ?= 2`) because this machine is memory
tight and other workers build at the same time.

Compile flags (given to every object):

```
-O2 -mtail-call -Wall -Wextra -Wno-unused-label -Wno-unused-variable
-Wno-unused-but-set-variable -Isrc/platform -Ibuild/gen
```

Link flags:

```
-O2 -mtail-call -sENVIRONMENT=node -sNODERAWFS=1 -sALLOW_MEMORY_GROWTH=1
-sSTACK_SIZE=1048576 -sEXIT_RUNTIME=1 -sERROR_ON_UNDEFINED_SYMBOLS=1
```

Why each one:

- `-mtail-call`: the translated C uses `__attribute__((musttail))` for its
  guaranteed tail calls; without the wasm tail-call feature clang refuses the
  attribute. Review 0001 F5 and review 0002 section E.
- `-sENVIRONMENT=node`: the smoke test is node-only; no browser glue is emitted.
- `-sNODERAWFS=1`: node's real file system, so `bus_load_rom`, the movie loader
  and the run directory use the same paths as the native binary. The ROM is not
  embedded or copied into a virtual FS for this test.
- `-sALLOW_MEMORY_GROWTH=1`: the game's static buffers plus the ROM image grow the
  default heap.
- `-sSTACK_SIZE=1048576`: 1 MiB, 1024x the measured worst native depth of 1,128
  bytes (`docs/notes/c_stack_depth.md` section 3). 64 KiB would already leave a
  wide margin; 1 MiB was chosen as the starting value for this step.
- `-sEXIT_RUNTIME=1`: `exit(0)`/`exit(3)` from `run_frame_done` and the Z80 trap
  path and main's `return 2` reach node as process exit codes; stderr messages
  appear as written. Measured: unknown option exits 2 with
  `unknown option --bogus`, a missing ROM exits 2 with `cannot read ROM image ...`.
- `-sERROR_ON_UNDEFINED_SYMBOLS=1`: the module must not import a game function
  that the link happen to drop. This flag is necessary but not sufficient:
  wasm-ld's `--gc-sections` removes an entire unreferenced source, including its
  undefined references, below the linker's notice (see section 7).
- no Asyncify, no JSPI and no stack switching in this step: the headless backend's
  `plat_pace_frame()` returns immediately, so the game simply runs to `--frames`.

Outputs and measured times:

| item | value |
|---|---|
| full build, cold objects, `-j2` | 1 m 31.1 s wall, 3 m 19.4 s user |
| relink only (objects current) | 6.8 s wall, 41.5 s user |
| `build/web/ristar-headless.wasm` | 14,332,641 bytes (13.7 MiB) |
| `build/web/ristar-headless.js` | 70,601 bytes (69 KiB) |
| `build/web-obj/` | 59 objects, 4.0 MiB (`du`) |

The module contains 4,111 `return_call`/`return_call_indirect` instructions and
7 function symbols in its name section (the six Emscripten runtime exports plus
`__main_argc_argv` from `main.c`).

## 4. Smoke test: `./dev web-smoke`

`tests/web/smoke.sh` runs the native binary and the wasm module with the same
arguments and compares both run directories with `tools/compare_runs.py`:

```
MOVIE=<m> FRAMES=<n> [./dev web-smoke]
```

Defaults are `idle` and 300 frames. `oracle/trace.mk` sets `MOVIE ?= idle` and
`FRAMES ?= 600` for the trace targets; `mk/web.mk` therefore treats a file-origin
value as that unrelated default and only honours command-line or environment
values, so `./dev web-smoke` really is 300 frames.

For a run it executes:

```
build/ristar-headless --rom rom/ristar.md --movie movies/<m>.txt \
  --frames <n> --out build/web-run/native-<m>-<n>
node build/web/ristar-headless.js --rom rom/ristar.md --movie movies/<m>.txt \
  --frames <n> --out build/web-run/wasm-<m>-<n>
python3 tools/compare_runs.py <native-dir> <wasm-dir> --name web-<m>-<n>
```

Measured (program wall time as printed by the script; node startup included):

| movie | frames | fb/ram/vram/cram/vsram/regs | native | wasm | PASS line |
|---|---|---|---|---|---|
| idle | 300 | equal=compared (300) | 0.406 s | 0.635 s | `PASS: web-smoke movie=idle frames=300` |
| level1 | 1400 | equal=compared (1400) | 2.514 s | 3.078 s | `PASS: web-smoke movie=level1 frames=1400` |
| idle | 3000 | equal=compared (3000) | 5.776 s | 6.846 s | `PASS: web-smoke movie=idle frames=3000` |

`level1` covers the level load; the first `first_diff` column was `-` on every
run, i.e. no column ever differed. node is roughly 1.2-1.4x the native time for
the same frame count, plus a fixed node startup of about 0.1 s.

## 5. No-oracle proof: `./dev web-check-objects`

The same `tools/check_game_objects.sh` used by the native build is pointed at the
wasm objects and module:

```
tools/check_game_objects.sh \
  --binary build/web/ristar-headless.wasm <all wasm objects> \
  --object-root build/web-obj/gen/=build/gen/ \
  --object-root build/web-obj/= \
  --source-tree src --source-tree build/gen \
  --nm tests/web/llvm-nm.sh \
  --allow-symbol __funcs_on_exit --allow-symbol __wasm_call_ctors \
  --allow-symbol _emscripten_stack_alloc --allow-symbol _emscripten_stack_restore \
  --allow-symbol emscripten_stack_get_current --allow-symbol fflush \
  --shared-symbol ... (same list as mk/game.mk) \
  --oracle-object ... (same oracle core objects as mk/game.mk)
```

Result:

```
PASS: check-game-objects binaries=1 objects=59 symbols=7
```

What this proves and what it does not:

- Every linked wasm object maps to a source under `src/` or `build/gen/`, its
  dependency file mentions no oracle path, and the module exports no function
  that is not defined by one of those objects except the six Emscripten runtime
  exports. This is the same proof the native build gets, carried through the
  same script.
- The module side is limited by wasm-ld: without `-g` the output name section
  contains only the exports (here 7 symbols). With `-g` the section names every
  function, but wasm-ld gives local static functions names like
  `rd16_1003` (`name_<function index>`) and Binaryen inlining adds more, so
  `llvm-nm` reports hundreds of names that no object symbol can match; that mode
  is unusable by the script as written. The release build therefore keeps the
  default export-only name section and the object side carries the proof.

`llvm-nm` 22 rejects the GNU-style `--` end-of-options marker that
`check_game_objects.sh` always passes (`llvm-nm: error: : unknown argument '--'`).
`tests/web/llvm-nm.sh` drops that one marker and execs `llvm-nm`; the check
script itself was not modified.

## 6. Tail-call evidence

- A two-function mutual recursion with `__attribute__((musttail))`, compiled
  `emcc -O2 -mtail-call -sENVIRONMENT=node -sEXIT_RUNTIME=1`, ran
  `f(1000000)` in node 24 and printed `tail 3` (`build/web/probe/tail.c`). A lack
  of real tail calls would overflow the wasm stack long before that.
- `wasm-dis build/web/ristar-headless.wasm` contains 4,111 `return_call` or
  `return_call_indirect` instructions.
- Node/V8 accepted and ran the module: node 24.22.3 / V8 13.6.233.17-node.63. No
  flag beyond the normal `node <js>` invocation was needed.

## 7. Gotchas and facts for a successor

- **The wasm build drops unreferenced sources.** wasm-ld `--gc-sections` (used
  by emcc) removed `src/platform/z80_rt.c` from the final module while the Z80
  worker was still adding the `z80_read8`/`z80_write8`/`z80_int_ack` definitions:
  the object was linked into the module command but its section was unreferenced,
  so neither its code nor its undefined references reached the output.
  `-sERROR_ON_UNDEFINED_SYMBOLS=1` therefore cannot catch undefined references
  inside dead sections. The native ELF link does not use `--gc-sections` and
  failed on those same symbols; a plain native `build/ristar-headless` was not
  linkable during part of this task. The native reference used for the smoke
  numbers above was linked from the same sources with
  `GAME_PLATFORM_SRCS` filtered to leave out `src/platform/z80_rt.c`; no game
  code calls it and the wasm module drops the same section, so the compared
  programs are the same. Once that worker lands the definitions, plain
  `./dev build` plus `./dev web-smoke` needs no override.
- `build/gen` is a shared, regenerated directory. `mk/web.mk` re-globs the
  generated sources on every make run, so a file that disappears simply stops
  being linked; a changed file recompiles through the normal header/source
  dependency rule. If `build/gen` is empty, `./dev web-build` fails with
  `FAIL: web-build build/gen has no generated C; run ./dev translate first`
  rather than linking nothing.
- The wasm build spends about 7 s relinking; the first build also compiled 45
  generated files (25 MB of C) and the platform sources, hence 1 m 31 s.
- `-g` is deliberately not used: the module is 1.4 MB larger, and (section 5)
  its local names are still unusable for the object check.
- The module is built for `ENVIRONMENT=node` with `NODERAWFS`; it is not a
  browser artifact yet. Nothing was embedded from the ROM: the ROM path is a
  run-time argument and the ROM stays in `rom/` (gitignored).
- The `.js` file is only Emscripten's node loader/glue; there is no HTML page.
- Emscripten's Binaryen 133/expected 132 warning is a nixpkgs packaging
  mismatch; it did not change the result.
- `tests/web/smoke.sh` requires `build/ristar-headless` to exist and reports
  `FAIL: web-smoke missing native binary ...` if it does not. It deliberately
  does not build or rebuild the native binary, because that binary belongs to
  the shared build tree and other workers were rebuilding it concurrently.

## 8. Not done in this step

- Browser page and a file picker for the user's ROM (write it into MEMFS or pass
  a blob path), plus any HTML/JS shell.
- SDL/canvas video presentation, keyboard/gamepad input and audio output in the
  browser; `backend_headless.c` is used for this smoke test and draws nothing.
- Frame pacing back to the browser once per frame. `plat_pace_frame()` still
  returns immediately in this backend. Review 0002 section E describes the
  intended JSPI stack switching or the worker + `Atomics.wait` fallback
  (COOP/COEP headers); Asyncify is not a fallback because of the guaranteed tail
  calls.
- Sound is not wired into the game on any platform at this point.
- `mk/test.mk` does not run the web checks yet, by the task's instruction.
- No aarch64 wasm run was attempted (the flake declares the web shell for both
  systems; only x86_64-linux was exercised).
- Nothing is pushed or committed; `build/` remains gitignored.

## 9. Reproduce

```
./dev web-build
./dev web-smoke
./dev web-smoke MOVIE=level1 FRAMES=1400
./dev web-smoke FRAMES=3000
./dev web-check-objects
```

Manual run:

```
./dev -- nix develop "path:$PWD#web" -c \
  node build/web/ristar-headless.js --rom rom/ristar.md \
    --movie movies/idle.txt --frames 300 --out build/web-run/manual
```

The comparison target prints the six `compare_runs.py` columns followed by
`PASS: web-smoke movie=... frames=...` (or `FAIL: web-smoke <reason>`).

# Browser page and worker backend (step 2)

Step 1 stopped at a node-only module. This step adds the page, a browser backend and the
checks that prove it runs in a real browser. Sections 1-9 above are unchanged; the
numbers in this part were measured after the build in section 19.

## 10. Result

| item | result |
|---|---|
| page | `build/web/index.html`, plain HTML/CSS/JS, no framework, no external request |
| ROM input | file picker and drag-and-drop; size 2,097,152 and SHA-1 `cf0215feddd38f19cd2d27bfa96dd4d742ba8bf7` checked, mismatch warns and still runs |
| ROM handling | `File.arrayBuffer()` → worker → MEMFS `/rom/ristar.md`; never uploaded, copied into `build/web/` or committed |
| video | 320x224 XRGB framebuffer → SharedArrayBuffer → canvas 2D, integer scaling, `image-rendering: pixelated` |
| input | keyboard events in the page write a pad word in SharedArrayBuffer; the worker reads it at the start of each game frame |
| pacing | 59.92 Hz deadline with `Atomics.wait` in the worker; measured 59.87 fps over 10 s |
| test mode | `?frames=N&hash=1` runs N frames without pacing; last `hashes.txt` line goes to `#result` and the console |
| hash equality | idle 600 and level1 1400 equal native; also 900, 1200 and 2000 |
| browser objects | `PASS: check-game-objects binaries=2 objects=60 symbols=14` (`./dev web-check-objects`) |
| bundle | 7 hosting files, 14,635,940 bytes total (14.0 MiB) |

## 11. Design chosen: dedicated browser backend in a plain Web Worker

Design B was chosen. `src/platform/backend_web.c` implements the same `platform.h`
interface as the SDL and headless backends and the module runs in a page-created
`Worker`, not on the page's main thread.

Why not the alternatives:

- **Asyncify** cannot be used: the frame end is inside translated code and reached through
  `__attribute__((musttail))` tail calls (`-mtail-call`), which the Asyncify transform does
  not handle.
- **JSPI** was not needed. It would suspend the wasm stack from the main thread, but the
  browser support and the Emscripten flag still need a fallback. The worker gives the same
  "block where blocking is legal" property today with no new runtime.
- **SDL2 + `-pthread` + `-sPROXY_TO_PTHREAD`** (design A) was not used. It would need the
  Emscripten SDL2 port to be fetched and built, `OffscreenCanvas` plumbing in a pthread,
  and Emscripten's proxied keyboard/audio paths. It is more moving parts for the same
  result, and `backend_sdl.c` belongs to another worker. No patch to `backend_sdl.c` was
  needed or written.
- **`-pthread` itself** was not used. The module is a single-threaded wasm build. The
  SharedArrayBuffer is ordinary JS memory shared by the page and the worker; wasm shared
  memory and Emscripten's pthread runtime are not involved. The worker is the place where
  a blocking call is allowed, which is the property the frame loop needs.

`main()` still never returns between frames: `Module.callMain()` is called once in the
worker and the game stays inside it until `exit(0)`/`exit(3)`. While the worker is blocked
inside `plat_pace_frame()`, the page's main thread keeps running its animation frame loop
and drawing the latest published frame.

## 12. Structure and frame path

Files:

| file | role |
|---|---|
| `web/index.html` | picker, drop zone, canvas, key table, FPS and result elements |
| `web/style.css` | plain stylesheet; `image-rendering: pixelated` |
| `web/shared.js` | constants shared by page and worker: SAB slots, pad bits, key map, ROM SHA-1 |
| `web/main.js` | page: ROM check, file picker/drop, keyboard, pause, rAF drawing, FPS, test-mode result |
| `web/worker.js` | worker: loads the module, installs the JS imports, MEMFS ROM, movie schedule, `callMain` |
| `src/platform/backend_web.c` | C backend; only `EM_JS` imports, no SDL |
| `tools/web_serve.py` | static server with COOP/COEP; optional 127.0.0.1-only test routes |
| `tests/web/check.sh` | `./dev web-check` orchestration |
| `tests/web/browser_check.mjs` | headless Chromium driver over the DevTools protocol |

The C side is four imports:

```
plat_present      → web_present   → Module.webPresent
plat_poll_pad     → web_poll_pad  → Module.webPollPad
plat_quit_requested → web_quit    → Module.webQuitRequested
plat_pace_frame   → web_pace      → Module.webPace
```

Per frame:

1. `run_frame_done()` calls `plat_present(vdp.fb, width, 224)`.
   `Module.webPresent` copies the full 320x224 framebuffer into the pixel SAB, zeroes the
   columns beyond `width` for H32 modes, stores the display width and the frame number and
   notifies the page. The page's `requestAnimationFrame` loop converts XRGB to RGBA and
   `putImageData()`s it, then draws it at an integer scale.
2. `plat_pace_frame()` calls `Module.webPace`. In play mode it adds 1,000,000/59,920 ms to
   a deadline and waits with `Atomics.wait` until `performance.now()` passes it. In test
   mode it returns immediately.
3. The page's keyboard handlers maintain a `PAD` word in the control SAB. At the start of
   the next game frame `Module.webPollPad(0, hw_frame)` reads it. For the deterministic
   tests an optional movie schedule (`<frame> <buttons>` lines) is applied at exactly the
   same `hw_frame` the native `movie_buttons()` uses; player 2 is always 0, like native.

Pause: `visibilitychange` sets `PAUSE` and notifies; the worker waits in `webPace` and
resets its deadline when the tab is visible again. Escape sets `STOP`; `plat_quit_requested`
then returns 1, `run_frame_done` exits the game, and the page terminates the worker and
returns to the picker.

Test mode: the page passes `--rom /rom/ristar.md`, `--frames N` and `--out /out`. The
snapshot writer writes to MEMFS; after `callMain` returns, the worker reads
`/out/hashes.txt`, takes its last line, logs it and posts it to the page, which puts it in
`#result`. `-sEXIT_RUNTIME=1` makes `exit(0)` return through `callMain` instead of leaving
the worker suspended, which is what lets the hash file be read.

## 13. Hosting and headers

The page and module must be served from the same origin with:

```
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Embedder-Policy: require-corp
```

Those are what make `SharedArrayBuffer` available; without them the page shows a clear
message and does not start. `tools/web_serve.py` sends them on every response, serves only
`build/web/`, binds `127.0.0.1` and (with `--test-rom`) adds two test-only routes:

- `/__test/rom` serves `rom/ristar.md` from the repository, never from `build/web/`
- `/__test/movie/<name>` serves `movies/<name>.txt`

Both are disabled unless `--test-rom` is passed. They exist so the browser check can feed
the page the user's own ROM through the same `startGame(bytes)` path the file picker uses.

## 14. Run it locally

```
./dev web-build
./dev web-serve
```

then open `http://127.0.0.1:8123/`, choose or drop `rom/ristar.md`. `./dev web-serve`
builds first and holds the shared heavy lock while it serves, because every `web-*` target
does; stop it with Ctrl-C.

## 15. Browser versions tested

| item | version |
|---|---|
| browser | Chromium 158.0.8127.107 (`pkgs.chromium` in the `web` dev shell, `--headless`) |
| node (smoke test) | v24.22.3, V8 13.6.233.17-node.63 |
| emcc | 6.0.9-git, LLVM/clang 22.1.8, Binaryen 133 (same warning as step 1) |
| platform | x86_64-linux only |

Firefox was not available and was not tested. The page needs WebAssembly tail calls,
`SharedArrayBuffer`, Web Workers and Canvas 2D; Chromium 158 is the only browser for which
this step has evidence.

## 16. Measurements

Files a user has to host (all under `build/web/`; the node headless module in the
same directory is not needed):

| file | bytes |
|---|---|
| `index.html` | 2,254 |
| `style.css` | 2,476 |
| `shared.js` | 730 |
| `main.js` | 10,965 |
| `worker.js` | 4,513 |
| `ristar-web.js` | 61,147 |
| `ristar-web.wasm` | 14,553,855 |
| **total** | **14,635,940** (14.0 MiB) |

Test-mode times include navigation, module compilation and the frames themselves, measured
by the driver from `location.href` to the result line. They are not a steady-state
frames-per-second figure; the pacing measurement is.

| test | frames | wall time |
|---|---|---|
| idle 600 | 600 | 2.27 s |
| level1 1400 | 1,400 | 3.59 s |
| idle 900 (screenshot `title.png`) | 900 | 2.36 s |
| level1 1200 (screenshot `title-screen.png`) | 1,200 | 3.44 s |
| level1 2000 (screenshot `level1.png`) | 2,000 | 5.46 s |
| paced, no input | 599 in 10.005 s | 59.87 fps |

The paced number is within the required 59-61 fps and matches the native/SDL target of
59.92 Hz. The test-mode numbers are much faster than 60 fps because pacing is off.

The three screenshots were compared pixel by pixel with native PPMs written by
`--frame-every` at the same frames: 0 of 71,680 pixels differ for `title.png` (899),
`title-screen.png` (1199) and `level1.png` (1999). That also checks the XRGB to RGBA
conversion in the page; an earlier version used `pixel >>> 8` without `& 0xff`, and
`Uint8ClampedArray` clamped green and blue to 255, which the screenshots made obvious.

## 17. What is missing

- Sound: `plat_audio_submit` is a no-op and the page says so.
- Gamepad: the native SDL build opens the first controller; the page does not.
- Touch: no on-screen pad; keyboard only.
- Save data: none on any backend.
- Firefox and mobile browsers: not tested.
- H32 display modes are letterboxed to the active width rather than stretched as SDL does;
  the frame hash is unaffected because the test snapshot zeroes those columns on both sides.
- The page test hook `?rom=`/`?movie=` URLs are convenient for the check, not a public API.

## 18. Gotchas found in this step

- **Stale shared `build/gen`.** The first browser run trapped with
  `UNKNOWN TARGET FF9000 from 008A92 kind j`: another worker had regenerated the
  translation (the FF9000 RAM segment entry) after the wasm objects were built, while the
  native binary already had the new table. `./dev web-build` recompiled the changed
  generated files and the same browser run then matched native through frame 2000. If a
  browser hash suddenly differs after another worker's translation run, rebuild the web
  module before debugging the page. `tests/web/check.sh` now fails with "build/gen changed
  after the wasm module; rerun ./dev web-check" if that happens between the build and the
  check, instead of comparing two different translations.
- **`LAST_PAD` for player 1.** `sched.c` polls pad 0 and then pad 1 every frame. Writing the
  "last pad" debug word for both calls made the second call overwrite the first with 0;
  the keyboard looked dead even though the word was correct. The worker now writes it only
  for player 0.
- Worker console messages are not part of the page's DevTools console by default; a trap
  printed only on the worker's stderr is invisible to a page-level CDP session. The worker
  relays `print`/`printErr` to the page, which logs them.
- `-sEXIT_RUNTIME=1` in the browser module makes `callMain` return normally at `exit(0)`;
  the hash file is then readable through `Module.FS`. Without the flag the runtime would
  stay suspended and the page would never show the result.
- The module is `-sMODULARIZE=1 -sINVOKE_RUN=0` with `HEAPU8,FS,callMain` exported, so the
  worker can write the ROM before starting and read the hash file after exit.
- `Atomics.wait` with a millisecond timeout is the only blocking sleep used; the measured
  pacing was 59.87 fps over 10 s, so the 1 ms granularity is good enough here.
- The `change` to `flake.nix` adds `pkgs.ffmpeg` to the default shell and `pkgs.chromium`
  to the web shell. `flake.lock` is unchanged. Both were first evaluated in
  `build/web/flake-test-2/`, and `./dev -- clang --version` still reports 21.1.8.

## 19. Check

```
./dev web-check
```

does, in order: build the browser bundle; run `tests/web/smoke.sh` (node headless, 300
frames); run the native binary for 1,600 idle frames and 2,100 level1 frames; start
`web_serve.py --test-rom` on a free 127.0.0.1 port; drive headless Chromium over the
DevTools protocol; compare the browser's frame lines with native for 600, 1,400, 900,
1,200 and 2,000; press a real DOM ArrowRight in a paced game and wait for the game worker
to consume it; measure 10 seconds of pacing; write the screenshots.

The screenshots are `build/web/shots/title.png` (idle frame 900, the "AN EVIL ALIEN
FORCE" story card), `title-screen.png` (level1 frame 1200, the actual Ristar logo with
GAME START) and `level1.png` (level1 frame 2000, in level 1). All are 640x448, an integer
2x scale of the 320x224 canvas.

Last line when everything passes:

```
PASS: web-check idle600=equal level1_1400=equal fps=59.9
```

## 20. Not done here

- No sound, gamepad or touch (section 17).
- `mk/test.mk` does not run the web checks; they stay explicit `./dev web-check`.
- Nothing is committed: `web/` sources are committed, `build/web/` is a build product and
  stays ignored.
