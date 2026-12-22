# WebAssembly output (step 2 of rust_translator.md)

## Goal

The Rust translator, running in the browser on the player's ROM, produces the
game's code as WebAssembly; the browser compiles it to native code. Nothing
ROM-derived is ever served. The ROM-free parts (the platform layer in
`src/platform`, the hand-written functions, the page) are compiled ahead of time
and published.

Accepted when a build whose translated code comes from the translator's own
WebAssembly runs the movie corpus frame for frame like the native exact build
(the same comparison `check-web-exact` makes for today's Emscripten build).

## Design

**Two modules, one ABI.** The platform layer is an Emscripten main module
(`-sMAIN_MODULE=2`); the translated game is a side module in Emscripten's
dynamic-linking ABI (a `dylink.0` section; it imports `env.memory`,
`env.__indirect_function_table`, `env.__memory_base`, `env.__table_base` and its
symbols through `GOT.mem`/`GOT.func`; WebAssembly tool-conventions,
DynamicLinking.md). The main module loads the side module from bytes at run time
(`loadWebAssemblyModule`/`dlopen` on a file the page writes into the in-memory
file system). The ABI is documented, and `emcc -sSIDE_MODULE` produces reference
modules from the same C, which is what makes the work splittable:

- **Track L (linking):** the platform as main module and the generated C, compiled
  by `emcc -sSIDE_MODULE=2`, as the side module, loaded at run time, frame-exact in
  node against the native build. This proves the ABI and the loader with a side
  module we did not write.
- **Track E (emitting):** a Rust crate that turns the translator's C into a side
  module with the same imports and exports, so it replaces emcc's side module in
  track L's harness without any other change.

**Lowering source: the generated C itself.** The translator's C emitter stays the
one source of truth. Track E compiles exactly the C subset the translator writes
(after the `INSN` macro and the `rd`/`wr` and flag helpers of `m68k.h`/`bus.h`):
labels and `goto`, blocks with `uint32_t`/`int64_t` locals, integer arithmetic and
casts, the bus and runtime calls, `musttail` returns, `if`/`while`, and refuses
anything else with an error naming the function and line (a refusal is missing
knowledge, as a trap is: rule 13). No second emitter has to be kept in step with
the first, and the C and the WebAssembly cannot disagree about what an instruction
does. Control flow: a function's labels become a `loop` with a `br_table`
dispatch on the next label first (correct for any goto graph), structured
blocks for the common forward-only shapes later, when measurement says so.
`musttail` calls become `return_call`/`return_call_indirect` (tail-call proposal,
already required by today's web build's `-mtail-call`).

**Where it runs.** The translator crate gains a WebAssembly output beside the C
output: in the browser `ristar-translate` (compiled to wasm32) returns the side
module's bytes directly. The C text exists only in memory there.

## Checks

- `check-web-side-emcc` (track L): main module plus emcc side module, frame for
  frame against native on the `web-check` movies.
- `check-web-side-rust` (track E): the same with the translator's side module.
- `check-web-wasm-emit`: every function of the emitter's module against emcc's
  module of the same C, from random states; `check-web-wasm-emit-rom-free` is its
  part for CI, on a crafted image and a file of C constructs.
- `check-web-translator`: the translator as WebAssembly returns that same module
  from the ROM bytes alone.

`./dev test-web-module` runs all but the whole-game `check-web-wasm-emit`, which is
its own suite, `./dev test-web-emit`.

## Track L result

Status (2026-12-19): done. The platform main module loads the emcc-compiled game
side module at start-up and runs headless in node frame for frame like the native
exact build: `./dev check-web-side-emcc` (the check this note called
`check-wasm-side-emcc`; the `web-` prefix makes `./dev` run it in the Emscripten
shell). Files: `mk/wasm_side.mk` (`web-side-build`, `check-web-side-emcc`),
`src/platform/game_module_abi.c` (the boundary in C), `tests/web/side_run.mjs`
(the node loader), `tests/web/check_web_side_emcc.py`, `tests/web/wasm_abi.py`
(reads imports, exports and `dylink.0` of a module; names and types only). No
existing platform or page file changed; the native build is untouched.

### What goes where

- Main module (ROM-free): the platform (`GAME_SHARED_SRCS`), the headless backend,
  `src/game/ram_trampoline.c`, and `build/gen/gen_cycles.c`. The translator writes
  `gen_cycles.c`, but it is the 68000 opcode timing table, the same for every ROM,
  and only `ram_trampoline.c` reads it, so it never crosses the boundary.
- Side module (everything generated from the ROM): `build/gen/gen_NNN.c`,
  `gen_functab.c`, `build/gen/z80/z80_driver.c`. This is exactly what the
  translator's WebAssembly output has to replace.

### Link flags (emcc 6.0.9)

- Every object: `emcc -O2 -mtail-call -fPIC` plus the warnings and include paths of
  `WEB_CFLAGS`. Side objects add `-fvisibility=hidden`, which binds the game's own
  functions inside the module; without it every `fn_` is exported and its table
  slot comes back in as a `GOT.func` import (5857 of them).
- Side module: `emcc -O2 -mtail-call -sSIDE_MODULE=2
  -sEXPORTED_FUNCTIONS=_m68k_functab,_m68k_functab_len,_z80_driver_image`.
- ABI stand-in: `emcc -O2 -sSIDE_MODULE=1 game_module_abi.o -o
  ristar-game-abi.wasm`. It defines the three symbols the platform takes from the
  game and takes the address of every symbol the game imports.
- Main module: `emcc -O2 -mtail-call -sMAIN_MODULE=2 -sAUTOLOAD_DYLIBS=0
  -sENVIRONMENT=node -sNODERAWFS=1 -sMODULARIZE=1 -sEXPORT_ES6=1
  -sEXPORT_NAME=createRistarMain -sALLOW_MEMORY_GROWTH=1 -sSTACK_SIZE=1048576
  -sEXIT_RUNTIME=1 -sERROR_ON_UNDEFINED_SYMBOLS=1 <objects> ristar-game-abi.wasm`.
  Linking against the stand-in is what lets `MAIN_MODULE=2` export exactly what the
  game imports and lets `ERROR_ON_UNDEFINED_SYMBOLS=1` stay on: the platform's
  references to `m68k_functab`, `m68k_functab_len` and `z80_driver_image` become
  `GOT.mem` imports instead of link errors. `AUTOLOAD_DYLIBS=0` keeps the stand-in
  (named in the main module's `dylink.0` needed list) from being loaded.

Tail calls survive the boundary: `llvm-objdump -d` counts 4684 `return_call` in
the side module, including the tail calls into the main module's `m68k_jump`.

### How the loader gets the module

`tests/web/side_run.mjs` calls `createRistarMain({arguments, dynamicLibraries:
["ristar-game.wasm"], locateFile})`; `locateFile` maps that name to the module.
Emscripten loads `dynamicLibraries` inside the main module's instantiation
(`loadDylibs` in `libdylink.js`), before `preRun`, the file system and `main`, and
it must: the main module's `GOT.mem` imports of the three game symbols are strong,
so `reportUndefinedSymbols` throws at the end of `loadDylibs` if the game is not
there, and a later `dlopen`/`loadDynamicLibrary` cannot fill them (`updateGOT`
never replaces an entry that already has a value). For the same reason the
in-memory file system is not a source at that point: `findLibraryFS` returns
nothing before `runtimeInitialized`. So the bytes reach the loader through
`locateFile` and `readAsync`: in node a path (`fs.readFileSync`); in a browser
or worker build `readAsync` is `fetch`, so the page hands over the translator's
bytes as `URL.createObjectURL(new Blob([bytes]))`. The browser path is not
exercised by this check. Loading the game after `main` has started would need the
platform to look the three symbols up with `dlsym` instead of referencing them;
nothing needs that today.

### The boundary

Game module to main module (what the side module imports):

| Kind | Symbols |
| --- | --- |
| loader-provided | `env.memory`, `env.__indirect_function_table`, `env.__stack_pointer` (mut i32), `env.__memory_base` (i32), `env.__table_base` (i32) |
| data address, `GOT.mem` (mut i32 holding an absolute address) | `ram`, `rom`, `rom_size` |
| function, `env` | `m68k_sync`, `m68k_irq_in_insn`, `m68k_resume`, `m68k_set_sr`, `m68k_jump`, `m68k_trap`, `io_read8`, `io_read16`, `io_write8`, `io_write16`, `z80_read8`, `z80_write8`, `z80_trap`, `memcmp`, `ram_FFEA70` |
| table entry, `GOT.func` | none |

Main module to game module (what the side module exports, and the main module
imports through `GOT.mem`): `m68k_functab`, `m68k_functab_len`,
`z80_driver_image`, each an immutable i32 global holding an offset from
`__memory_base` (the loader adds the base). The side module also exports
`__wasm_apply_data_relocs` and `__wasm_call_ctors`, which the loader runs in that
order.

What the Rust emitter has to reproduce besides the code:

- a `dylink.0` section with `MEM_INFO` (data size and alignment, table size and
  alignment); no needed libraries;
- one active data segment at `global.get __memory_base` and one active element
  segment at `global.get __table_base` holding every function whose address is
  taken: each `m68k_functab` entry and `z80_driver_run` (5857 + 1 for this ROM;
  `ram_FFEA70` is only called, through its `env` import, so it needs no slot);
- `__wasm_apply_data_relocs`, which writes `__table_base + slot` into each
  `m68k_functab` entry and into `z80_driver_image.run`, and `__memory_base +
  offset` into the image's `bytes` and `mutable_ranges` pointers: the data segment
  cannot hold them because both bases are only known at load time;
- the game's calls between its own functions as direct `call`/`return_call`, the
  calls into the platform as calls to the `env` imports above, and RAM and ROM
  accesses as `global.get GOT.mem.ram` (or `rom`) plus the offset.

Reference ABI, `tests/web/wasm_abi.py build/web-side/ristar-game.wasm` (for this
ROM `dylink.0` says mem_size=55072 table_size=5858):

```
import env.memory memory pages min=1
import env.__indirect_function_table table funcref min=5858
import env.__stack_pointer global mut i32
import env.__memory_base global i32
import env.__table_base global i32
import GOT.mem.ram global mut i32
import GOT.mem.rom_size global mut i32
import GOT.mem.rom global mut i32
import env.m68k_sync func (i32, i32) -> (i32)
import env.io_read16 func (i32) -> (i32)
import env.io_read8 func (i32) -> (i32)
import env.io_write16 func (i32, i32) -> ()
import env.m68k_set_sr func (i32, i32) -> ()
import env.m68k_irq_in_insn func (i32, i32) -> (i32)
import env.m68k_resume func (i32) -> (i32)
import env.io_write8 func (i32, i32) -> ()
import env.m68k_jump func (i32) -> ()
import env.m68k_trap func (i32, i32, i32) -> ()
import env.memcmp func (i32, i32, i32) -> (i32)
import env.ram_FFEA70 func (i32) -> ()
import env.z80_trap func (i32, i32, i32) -> ()
import env.z80_write8 func (i32, i32, i32) -> ()
import env.z80_read8 func (i32, i32) -> (i32)
export __wasm_call_ctors func () -> ()
export m68k_functab global i32
export m68k_functab_len global i32
export z80_driver_image global i32
export __wasm_apply_data_relocs func () -> ()
```

The main module's side of it: imports `GOT.mem.m68k_functab`,
`GOT.mem.m68k_functab_len`, `GOT.mem.z80_driver_image` (mut i32), and exports the
18 symbols above plus `memory`, `__indirect_function_table`, `__stack_pointer` and
`__memory_base`. Section layout of the side module: type, import, function (5875),
global (3), export, elem (1 segment), datacount, code, data (1 segment); no name
or `target_features` section. Sizes: side module 15.9 MB, main module 183 KB of
wasm and 95 KB of JS.

### The check

`check-web-side-emcc` first proves the boundary from the two binaries (every side
import that is not loader-provided is a main export, every main `GOT` import is a
side export), then runs `build/ristar-headless` and the two-module build on the
movies and frame counts `web-check` takes its native references from (`idle` 1600
frames, `level1` 2100 frames) and requires every frame's six hashes (picture,
RAM, VRAM, CRAM, VSRAM, registers) to be equal, through
`tools/compare_runs.py --require fb,ram,vram,cram,vsram,regs`. (`check-web-exact`
itself replays no frame: it guards the web link records against hand-written
objects.) It fails if `build/gen` changed after the side module was linked.
Controls run by hand: a side module linked without `z80_driver_image` fails the
boundary step ("main module needs what the side module does not export:
z80_driver_image"); the side module fed `level1` against a native `idle` reference
fails at frame 420 (RAM).

Measured cost, on a machine shared with other agents (`RISTAR_MEM_REPORT=1`):

| Run | Wall | CPU (user+sys) | Peak memory |
| --- | --- | --- | --- |
| from no `build/web-side*` (both modules built, `-j2`, then the check) | 178 s | 349 s | 670 MB |
| check alone, build up to date | 36 s | 37 s | 107 MB |

Most of the check's 36 s is the two node runs (7.5 to 10 s per movie in these
runs); the rest is the native reference runs and the start of the dev shell.

## Track E result

Status (2026-12-21): done. `translator/wasm-emit` compiles the generated C to a side
module with the ABI above, and the game runs on it frame for frame like native.

- It is a small C compiler for exactly the subset the translators write and the three
  headers `m68k.h`, `bus.h` and `z80.h` use. The headers are compiled from their own
  text, so their semantics are not written down twice. Anything else is refused with
  the file, line and function.
- It parses each unit twice, once for linking and once for code, so only the units in
  flight are held. The bytes do not depend on the thread count.
- A function's labels become one `loop` around a `br_table`. The module is 16.6 MB
  against emcc's 15.9 MB. Node runs 2100 frames of `level1` in 7.2 s on it and in
  7.1 s on emcc's (start-up included), about five times real time.
- `ristar-wasm-emit` is the command line form; it takes 5.4 s on one thread and
  1.6 s on four.

## The translator in the browser

`translator/game-module` joins the steps for the page: the block unpacked to RAM
(`ramcode`), the 68000 translation, the Z80 driver and the emitter, with the
database files and the three headers embedded. `ristar_module(rom)` checks the SHA-1
and returns the side module. Compiled to `wasm32-unknown-unknown` it is one file
without imports; the page calls four functions on plain integers (`rom_buffer`,
`translate_rom`, `output_pointer`, `output_length`), so there is no generated glue
code and no `wasm-bindgen`.

Measured in node on this machine: 7.2 s and 266 MB of memory for the ROM, one thread,
and a 1.8 MB translator to download. The result is byte for byte the module of the
command line tools. `check-web-translator` also scans the translator for runs of ROM
bytes and requires a ROM with one changed bit to be refused.

## The page

`./dev web-site` builds `build/site`, the folder to host: 2.1 MB, eleven files, none with
anything from the ROM (`check-web-site`). `build/web` keeps the node build and the
screenshots and is not for hosting.

- `web/worker.js` runs the translator, hands the module to the platform's main module as
  a `blob:` URL through `dynamicLibraries`, and then runs the game. The module can only
  be given before `main`, so the platform is loaded after the ROM is chosen.
- The ROM and the module are kept in the browser's Cache storage. The module's name has
  the translator's hash (`version.js`), so a new translator replaces an old module. The
  page offers Play and a button that deletes both.
- Sound: the game writes a ring of 16384 frames in shared memory and `web/audio.js`, an
  AudioWorklet, plays it at 48 kHz. As in `backend_sdl.c` the frame time follows the
  queue (target 3072 frames, 64 ms), at most 2% either way. Browsers allow sound only
  after a click or key press, so the page tries again at each one.
- Gamepads with the browser's standard layout use the native mapping. There is no touch
  input.
- The page needs `SharedArrayBuffer`, so its responses must carry the COOP and COEP
  headers. `tools/web_serve.py` sends them. For a host that cannot (GitHub Pages),
  `web/isolate.js` is a service worker that adds them; the first visit reloads once.
  `web-check` plays the journey on such a host too (`web_serve.py --plain-host`).
- `web-site` needs no ROM and no translation, so CI builds it
  (`.github/workflows/site.yml`). The opcode timing table comes from
  `ristar-opcode-cycles`; `check-web-site` compares it with the translation's.

`web-check` in headless Chromium: hashes equal to native at the five frames it compares,
and a player's journey on a clean profile: a wrong file is refused, the ROM plays 7.6 s
after it is chosen, sound plays at 47992 samples a second with the game at 59.96 frames
a second, the second visit plays 0.8 s after Play, and deleting leaves nothing saved.
Other browsers and a real sound device are untested.
