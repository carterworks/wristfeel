# Third-party components

What the project uses from other people, and what that asks of us.  The evidence — commands,
outputs and every licence text read — is in `docs/notes/licence_inventory.md`.  Read that before
changing a licence conclusion here.

The source and the web page (`build/site`, "GAME: the published web page" below) are published.
The ROM and everything derived from it, including the translated C in `build/gen/`, the native
binaries and the headless WebAssembly bundle, are local build products that are never committed or
published (`docs/DESIGN.md:168`), so for the native binaries the distribution column is a condition
to meet *if* one is ever published.

`$GPGX_SRC` = `/nix/store/gihp2wrk7zbwsh0mqaqvb03grdz6f54w-source` (Genesis Plus GX, libretro rev
`099c962e7374eb84cae9bba180c9e0e49e767b40`).  `$MUSASHI_SRC` =
`/nix/store/5pivsk4hpvdh09bcbvg6j74mrxv4s66d-source` (Musashi, rev `313ebf1bd9f4d0d93341eb5ce21fd8a119e9dbdd`).

## GAME: linked into `build/ristar`, `build/ristar-headless`, `build/ristar-trace`

| component | version | where it comes from | how it is linked | licence | licence text | what publishing a binary requires |
|---|---|---|---|---|---|---|
| glibc (libc, libm, libdl, loader) | 2.44-57 | nixpkgs, through `clangStdenv` (`flake.nix:23`) | dynamic in all three binaries (`ldd`) | LGPL-2.0-or-later per nixpkgs; LGPL-2.1-or-later upstream (text not installed) | not on this machine | reproduce the LGPL notice and text; because it is linked dynamically the library stays replaceable, so no source of ours is involved |
| glibc startup files `crt1.o`, `crti.o`, `crtn.o` | same glibc | same | static in all three (`cc -print-file-name=crt1.o`) | same LGPL | not on this machine | same notice; these are unmodified startup files, so no source of ours is involved |
| GCC startup files `crtbegin.o`, `crtend.o` | gcc 16.2.0 | nixpkgs gcc, found through the clang wrapper | static in all three: `__do_global_dtors_aux` is theirs (`mk/game.mk:108-112`) | GPL-3.0-or-later per nixpkgs, whose note calls the runtime support libraries "typically LGPLv3+"; the GCC Runtime Library Exception is the usual cover, its text was not read here | not on this machine | open item: confirm the runtime files' terms before publishing a binary, and keep the GPL notice with the others |
| clang/LLVM compiler-rt builtins | 21.1.8 | `clang-wrapper-21.1.8/resource-root/lib/linux/libclang_rt.builtins-x86_64.a` | passed to the link; no symbol survives (`nm` shows none) | NCSA AND Apache-2.0 WITH LLVM-exception | clang's own text is not installed; the same Apache/exception text is in Emscripten's `compiler-rt/LICENSE.TXT` | nothing today, because nothing is kept; if a builtin ever survives, add both notices |
| SDL2, shipped as `sdl2-compat` | 2.32.74 | nixpkgs `pkgs.SDL2` (`flake.nix:27`) | dynamic, `build/ristar` only (`mk/game.mk:81-82`) | zlib | `/nix/store/ajwjgfw4jyx4idmylwyag0kl91wgckjr-sdl2-compat-2.32.74/share/licenses/sdl2-compat/LICENSE.txt` | if we ship the library, keep its notice, do not claim we wrote it, mark any change; a binary that just links the user's copy needs no acknowledgement |
| SDL3, loaded by sdl2-compat | 3.4.20 | nixpkgs `sdl3`, pulled in by SDL2 | loaded at run time by `build/ristar` (`libSDL3.so.0` is named inside `libSDL2`) | zlib per nixpkgs; text not installed | not on this machine | same as SDL2 if it is ever shipped alongside; today it is the user's own copy |

No other third-party code is in these binaries: the object lists are `src/platform/`, `src/game/` and
`build/gen/` only (`mk/game.mk:3-33`), `nm` finds no oracle symbol in them, and
`./dev check-game-objects` fails the build if an oracle object, an oracle `-L` path or an oracle
symbol ever appears.

## GAME: the published web page and the local WebAssembly bundle (`mk/web.mk`)

`build/site/licenses.txt`, linked from the page, carries the notices of everything in this table
and of every Rust crate linked into `ristar-translator.wasm`.  `tools/web_notices.py` writes it at
build time from the licence files of the versions really used, and fails if a crate has none.

| component | version | where it comes from | how it is linked | licence | licence text | what publishing a bundle requires |
|---|---|---|---|---|---|---|
| musl libc | as bundled with Emscripten 6.0.9 | Emscripten sysroot | static in `ristar-headless.wasm` (`__funcs_on_exit` and `fflush` are exported) | MIT | `.../emscripten-6.0.9/share/emscripten/system/lib/libc/musl/COPYRIGHT` | reproduce the copyright and permission notice in the bundle |
| Emscripten runtime (wasm runtime and JS glue) | 6.0.9 | `flake.nix:36` | static in the `.wasm` and in `ristar-headless.js` | MIT or NCSA, dual | `.../emscripten-6.0.9/share/emscripten/LICENSE` | include one of the two notices; the generated JS has none, so it must be added |
| Rust standard library | rustc 1.99.1 | nixpkgs `rustc` | static in `ristar-translator.wasm` | MIT OR Apache-2.0 | not installed with rustc; used under Apache-2.0 | copyright line and the Apache-2.0 text |
| Rust crates | `translator/Cargo.lock` | crates.io | static in `ristar-translator.wasm` | MIT OR Apache-2.0 for most; `foldhash` Zlib; `unicode-ident` also Unicode-3.0 | in each crate | their notices |
| compiler-rt builtins | with Emscripten's LLVM | Emscripten sysroot | added by `emcc`; not checked which builtins survive | Apache-2.0 WITH LLVM-exception | `.../system/lib/compiler-rt/LICENSE.TXT` | if any survive, include the Apache-2.0 text and the exception |

The bundle contains no SDL (`mk/web.mk:16-19` excludes `backend_sdl.c`) and no oracle code
(`mk/web.mk:64-74` runs the same object check as the native build).

## ORACLE and TOOLS: used by tests and build tools only

Every row here is **not distributed with the game**.  `./dev check-game-objects`
(`mk/game.mk:105-147`) is the enforcement: it makes the build fail if any object, `-L` path or symbol
from these sources reaches one of the three game binaries, and `web-check-objects` (`mk/web.mk:64-74`)
does the same for the wasm module.  The script's own header (`tools/check_game_objects.sh:1-14`)
states it as proof that the binaries contain game code only, by matching every defined symbol against
the objects actually linked.

| component | version | where it comes from | used by | licence | licence text | distributed? |
|---|---|---|---|---|---|---|
| Genesis Plus GX (libretro fork) | rev `099c962e...`; `HISTORY.txt` calls it 1.7.5 | `flake.nix:6-7` (`GPGX_SRC`) | `refemu`, `libz80oracle.a`, `ymref` | custom: non-commercial, may not be sold, modified redistributions must publish complete source, notice kept | `$GPGX_SRC/LICENSE.txt` | no; if ever published, non-commercial only and with the modified source |
| GPGX's own 68000 core (`core/m68k`) | in the same tree | same | `refemu` | no statement in its files; `LICENSE.txt` says it covers all GPGX code unless stated otherwise | `$GPGX_SRC/LICENSE.txt` | no |
| GPGX Z80 core | "Portable Z80 emulator V3.9" | same | `libz80oracle.a`, `refemu` | freeware, non-commercial, credit the author, mark modified files, notice stays | `$GPGX_SRC/core/z80/z80.c:1-31` | no |
| GPGX PSG (SN76489) | in the same tree | same | `refemu`, `ymref` | GPGX non-commercial terms | `$GPGX_SRC/core/sound/psg.c:1-24` | no |
| GPGX YM2612 (MAME lineage) | 1.4 | same | `refemu`, `ymref` | no grant in the file; GPGX umbrella applies | `$GPGX_SRC/core/sound/ym2612.c:1-16` | no |
| Nuked OPN2 (ym3438) | in the same tree | same | `refemu` | LGPL-2.1-or-later | `$GPGX_SRC/core/sound/ym3438.c:3-18` and the full LGPL in `LICENSE.txt` | no |
| OPLL (opll.c) | 2019 | same | `refemu` | non-commercial, may not be sold, source on modification | `$GPGX_SRC/core/sound/opll.c:3-20` | no |
| ym2413.c | 1.0, 2002 | same | `refemu` | copyright line only, no grant (open question) | `$GPGX_SRC/core/sound/ym2413.c` | no |
| blip_buf | in the same tree | same | `refemu`, `ymref` | LGPL-2.1-or-later | `$GPGX_SRC/core/sound/blip_buf.c:19-28` and `LICENSE.txt` | no |
| md_ntsc | 0.1.2 | same | `refemu` | LGPL-2.1-or-later | `$GPGX_SRC/core/ntsc/md_ntsc.c:8-19` | no |
| Musashi 68000 core | rev `313ebf1b...`; the tree says 4.10 in `readme.txt` and 4.60 in `m68kcpu.c` | `flake.nix:10-11` (`MUSASHI_SRC`) | `rig`, the difftest binaries, `m68k_dasm`, `m68k_cycles_dump` | MIT-style permissive | `$MUSASHI_SRC/m68kcpu.c:1-25` | no; if published, keep the notice |
| SoftFloat, Release 2b | 2b | `$MUSASHI_SRC/softfloat` | every Musashi link | free, commercial derivatives allowed, keep the four paragraphs, mark derivatives | `$MUSASHI_SRC/softfloat/softfloat.c:1-24` | no |
| repository `oracle/m68k/m68kconf.h` | header says Musashi 3.32 | in-tree copy, edited | all Musashi builds | MIT-style, header intact | `oracle/m68k/m68kconf.h:1-28` | it is in the repository; keep the header |
| clang / LLVM | 21.1.8 | `flake.nix:23`, `pkgs.clang` | compiles every object | NCSA AND Apache-2.0 WITH LLVM-exception | not installed | no, build tool |
| GNU ld / binutils | 2.46 | nixpkgs stdenv | links every binary | GPL-3.0-or-later (nixpkgs) | not installed | no, build tool |
| GNU Make | 4.4.1 | `flake.nix:24` | every target | GPL-3.0-or-later (nixpkgs) | not installed | no, build tool |
| pkg-config | 0.29.2 | `flake.nix:25` | SDL flags | GPL-2.0-or-later (nixpkgs) | not installed | no, build tool |
| Python | 3.14.10 | `flake.nix:28` | `tools/*.py`, `tests/*.py` | PSF-2.0 | `.../python3-3.14.10/lib/python3.14/LICENSE.txt` | no, build tool |
| Pillow | 13.0.0 | `flake.nix:28` | `tools/frame_diff.py`, `tools/sheet.py` | MIT-CMU | `.../pillow-13.0.0.dist-info/licenses/LICENSE` | no, build tool |
| numpy | 2.5.4 | `flake.nix:28` | `tools/frame_diff.py` | BSD-3-Clause AND 0BSD AND MIT AND Zlib AND CC0-1.0 | `.../numpy-2.5.4.dist-info/licenses/LICENSE.txt` | no, build tool |
| Emscripten | 6.0.9 | `flake.nix:36` | compiles the web bundle (its runtime is compiled in — see the web table) | MIT / NCSA | `.../emscripten-6.0.9/share/emscripten/LICENSE` | compiler only; not shipped |
| Node.js | 24.22.3 | `flake.nix:36` | runs the web smoke test | MIT | not installed | no |
| LLVM tools (wasm) | 22.1.8 | `flake.nix:36` | `tests/web/llvm-nm.sh`, `web-check-objects` | NCSA AND Apache-2.0 WITH LLVM-exception | not installed | no |
| ffmpeg | 9.0.2 | not in the flake; the host's `/run/current-system/sw/bin/ffmpeg` | optional video in `tools/frame_pictures.py` | not determined | not located | no |

## Open items

Still missing, each with its evidence in `docs/notes/licence_inventory.md`: the grant for
`ym2413.c` (copyright line only); the licence texts of SDL3, clang/LLVM, glibc, GNU ld, gcc's
runtime exception, GNU Make, pkg-config and Node.js, none of which are installed in their store
outputs (their names come from nixpkgs' own declarations); whether compiler-rt keeps any code in the
wasm module; and ffmpeg's licence, which depends on its build configuration and was not located.

## The project's own licence

The project's own code is under the GNU General Public License, version 3 or later: `LICENSE`, chosen
by the owner on 2026-12-21.  Two things in the repository are not covered by it:

- `oracle/m68k/m68kconf.h`, which keeps the licence in its header.
- Commits before 044e741 hold earlier versions of some `src/platform` functions and tables that the
  first audit found transcribed from or similar to Genesis Plus GX (`docs/notes/licence_audit.md`):
  among them `vdp_dma_update`, `vdp_read_status`, `fifo_schedule_write`, `fifo_timing_h32` and
  `fifo_timing_h40`.  Those versions are under the Genesis Plus GX licence, reproduced in
  `LICENSES/Genesis-Plus-GX.txt`: non-commercial use only, with its notice kept.  They were
  rewritten from the behaviour specification, and the third audit found nothing left of them.

The licence respects five constraints:

1. The game statically contains only startup files (glibc's crt, GCC's crtbegin) and, in the web
   build, musl and the Emscripten runtime: LGPL, MIT and NCSA, which are compatible with any licence
   as long as their notices are reproduced in a published bundle; the GPL runtime files need their
   exception terms confirmed first (open item).
2. The game dynamically uses glibc and SDL2 (zlib), so publishing a binary needs their notices and a
   replaceable library, and nothing about our source.
3. No GPGX, Z80, YM or Musashi object or symbol is in the game binaries, and the licence audit found
   nothing transcribed into `src/`, so their non-commercial and source-publication clauses do not
   reach the game.
4. The ORACLE components are non-commercial and must publish source on modification; they stay under
   their own terms, are never relicensed by our licence, and cannot be part of a commercial release.
5. The ROM and everything derived from it — translated C, a wasm module that holds the game, frame dumps — must never
   be distributed, so no licence may be read as a grant over Sega's work or as an invitation to
   publish those build products.
