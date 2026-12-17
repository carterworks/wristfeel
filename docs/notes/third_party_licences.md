# Third-party components and their licences

Facts, with the file or command each fact comes from.  No build was run for this note; the binary
facts come from the existing `build/` outputs, from `ldd`/`nm`/`pkg-config` inside `./dev`, and
from the makefiles.

## What the three game binaries are made of

`mk/game.mk` defines the object lists:

- `GAME_PLATFORM_SRCS` = every `src/platform/*.c` except `backend_sdl.c`;
- `GAME_SHARED_SRCS` = that list minus `backend_headless.c`;
- `GAME_GAME_SRCS` = `src/game/ram_trampoline.c` (the hand-written functions in `src/game/hand/`
  are linked into the decompiled build only), `GAME_GEN_SRCS` = `build/gen/gen_*.c` (this project's
  translated game);
- `GAME_GAME_OBJS` + `GAME_SHARED_OBJS` + `GAME_GEN_OBJS` plus `HEADLESS_BACKEND_OBJ`
  (`build/ristar-headless`), `SDL_BACKEND_OBJ` (`build/ristar`) or `TRACE_BACKEND_OBJ` +
  `-DM68K_TRACE` objects (`build/ristar-trace`);
- `GAME_LIBS := $(SDL2_LIBS)` and the link rules: `ristar-headless` and `ristar-trace` link `-lm`
  only, `ristar` links `$(SDL2_LIBS) -lm`.

No object in those lists is outside `src/`, `build/gen/` or `build/game-obj*/`.  The
`check-game-objects` target (same file) enforces it: it fails if any object or any `-L` path is
under `oracle/`, `$(BUILD)/oracle/`, `$GPGX_SRC` or `$MUSASHI_SRC`; it fails if `nm` finds
`m68k_execute`, `m68ki_*`, `m68k_pulse_reset`, `z80_run`, `YM2612`, `genesis_*`, `vdp_ctrl_w` or
`render_line_m5` in the binaries; and it fails if any file other than `src/platform/backend_sdl.c`
includes an `SDL`/`SDL2` header.

`ldd` on the existing binaries: `build/ristar` loads `libSDL2-2.0.so.0`, `libm.so.6`, `libc.so.6`,
`libdl.so.2`; `build/ristar-headless` and `build/ristar-trace` load `libm.so.6` and `libc.so.6`
only.

So: **no third-party application code is compiled into any of the three binaries.**  The only
third-party code that ends up in them is the C library, the maths library and - for `build/ristar`
- the SDL2 runtime loaded at start-up.  Everything else third-party is in `build/oracle/*`
(reference emulator, 68000 core) or is a build-time tool.

## Components

| component | version / revision | origin | licence | licence text | used by | in the game binaries? |
|---|---|---|---|---|---|---|
| Genesis Plus GX (libretro fork) | rev `099c962e7374eb84cae9bba180c9e0e49e767b40`; `HISTORY.txt` calls it 1.7.5 | `flake.nix:6-7` (github:libretro/Genesis-Plus-GX), `flake.lock` `gpgx` | custom, non-commercial, source publication on modification | `$GPGX_SRC/LICENSE.txt` (= `/nix/store/gihp2wrk7zbwsh0mqaqvb03grdz6f54w-source/LICENSE.txt`), plus a header at the top of each core file (e.g. `core/hvc.h`) | ORACLE only (`oracle/oracle.mk` `REFEMU_CORE` -> `build/oracle/refemu`) | no |
| Musashi 68000 core | 4.60; rev `313ebf1bd9f4d0d93341eb5ce21fd8a119e9dbdd` | `flake.nix:10-11` (github:kstenerud/Musashi; the revision is pinned by `flake.lock` `musashi`, not by `flake.nix`), `/nix/store/5pivsk4hpvdh09bcbvg6j74mrxv4s66d-source` | MIT-style permissive | licence header of every source file, e.g. `$MUSASHI_SRC/m68kcpu.c:1-28`; no separate licence file in the store tree | ORACLE only (`oracle/m68k.mk` -> `build/oracle/musashi/*.o` -> `build/oracle/m68k_dasm_dump`, `m68k_cycles_dump`, `build/oracle/rig`, `build/oracle/difftest/*.bin`) | no |
| this repository's `oracle/m68k/` | not versioned | project copy: `m68kconf.h` plus three dumper/tool sources | `m68kconf.h` carries the Musashi copyright and permission header and says "Version 3.32" | `oracle/m68k/m68kconf.h:1-28` | ORACLE only (`-Ioracle/m68k` in `oracle/m68k.mk`, `oracle/rig.mk`, `oracle/difftest.mk`) | no |
| SDL2 (as `sdl2-compat`) | 2.32.74 | nixpkgs `pkgs.SDL2` (`flake.nix:26`); resolves to `/nix/store/ajwjgfw4jyx4idmylwyag0kl91wgckjr-sdl2-compat-2.32.74` (`pkg-config --modversion sdl2`) | zlib-style | `/nix/store/ajwjgfw4jyx4idmylwyag0kl91wgckjr-sdl2-compat-2.32.74/share/licenses/sdl2-compat/LICENSE.txt` | build/ristar at run time (`mk/game.mk` link rule; `ldd build/ristar`) | dynamically linked into `build/ristar` only; no source compiled in |
| SDL3 (behind sdl2-compat) | 3.4.20 | `/nix/store/7rzhnzz5wmw4143w8r790d4r3635ks1j-sdl3-3.4.20-lib`, a reference of the sdl2-compat store path (`nix-store -q --references`) | zlib (upstream; not verifiable from the installed files) | none installed in that store output (see Open questions) | loaded by sdl2-compat at run time (`strings libSDL2-2.0.so.0.3200.74` shows `libSDL3.so.0` and a capability block naming SDL3) | loaded at run time by `build/ristar` only |
| clang / LLVM | 21.1.8 | `flake.nix:22` (`stdenv = pkgs.clangStdenv`), `CC=clang`; `/nix/store/76zhb5b9w51f67rggvyx08qsgmq42sh5-clang-21.1.8`, wrapper `/nix/store/jk1gs3v3ykcn4k7kdwrl5i20gpf6g7nj-clang-wrapper-21.1.8` | Apache-2.0 WITH LLVM-exception | no licence file installed in either store output (see Open questions) | build tool: compiles every object | the driver's runtime archive is `.../clang-wrapper-21.1.8/resource-root/lib/linux/libclang_rt.builtins-x86_64.a` (`clang -print-file-name`), and it contributes no symbol to the output: `nm build/ristar-headless` defines only `__do_global_dtors_aux` under `__*`; no C++ is used, so no libc++ |
| glibc | 2.44-57 | `/nix/store/754mnxiiif3q5jm5qvczm0a0d50bp9zf-glibc-2.44-57` | LGPL-2.1-or-later (upstream) | no licence file installed in that store output | runtime (`libc.so.6`, `libm.so.6` in `ldd` of all three binaries) | dynamically linked into all three |
| Python | 3.14.10 | `flake.nix:27`; `/nix/store/sf6h3x9b9znba579l4bq669wwznvdv6g-python3-3.14.10-env` | PSF-2.0 | `.../python3-3.14.10-env/lib/python3.14/LICENSE.txt` | build tool only: `tools/*.py` | no |
| Pillow | 13.0.0 | `flake.nix:27` (`p.pillow`) | MIT-CMU (`License-Expression` in METADATA) | `.../site-packages/pillow-13.0.0.dist-info/licenses/LICENSE` | build tool only (`tools/frame_diff.py` and `tools/sheet.py` import `PIL`) | no |
| numpy | 2.5.4 | `flake.nix:27` (`p.numpy`) | `BSD-3-Clause AND 0BSD AND MIT AND Zlib AND CC0-1.0` (`License-Expression` in METADATA) | `.../site-packages/numpy-2.5.4.dist-info/licenses/numpy/...` (per vendored part) | build tool only (`tools/frame_diff.py` and `tools/sheet.py` import `numpy`) | no |
| GNU Make | 4.4.1 | `flake.nix:24`; `make --version` in `./dev` | GPL-3.0-or-later (upstream; text not located here) | see Open questions | build tool only | no |
| pkg-config | 0.29.2 | `flake.nix:25`; `pkg-config --version` in `./dev` | GPL-2.0-or-later (upstream; text not located here) | see Open questions | build tool only (SDL2 flags) | no |

## Components inside the Genesis Plus GX tree (ORACLE only)

`oracle/oracle.mk`'s `REFEMU_CORE` list compiles these along with the emulator core.  They are
third-party in their own right, with their own terms:

| file | stated terms (quoted name and the identifying sentence only) |
|---|---|
| `core/z80/z80.c` | Juergen Buchmueller: "This source code is released as freeware for non-commercial purposes." |
| `core/sound/ym3438.c` | Nuked OPN2, Alexey Khokholov: "This library is free software; you can redistribute it and/or modify it under the terms of the GNU Lesser General Public License ... version 2.1" |
| `core/sound/opll.c` | Nuke.YKT: the same non-commercial/no-sale text as Genesis Plus GX ("Redistributions may not be sold ...") |
| `core/ntsc/md_ntsc.c` | Shay Green: "This module is free software; you can redistribute it and/or modify it under the terms of the GNU Lesser General Public License ... either version 2.1" |
| `core/sound/blip_buf.c`, `blip_buf.h` | no licence statement in this tree; the file begins with the author's URL and a list of Genesis Plus GX modifications |
| `core/sound/ym2413.c` | Jarek Burczynski, 2002: copyright line only, no grant paragraph; no licence words in the file |

`REFEMU_CFLAGS` in `oracle/oracle.mk` sets `-DHAVE_YM3438_CORE -DHAVE_OPLL_CORE`, so the YM2612
path is Nuked OPN2 and the OPLL path is `opll.c`.  `ym2413.c` is in the object list as well; its
contents under that configuration were not checked (no build), so whether it contributes code is
unknown.

## Where the licence texts are, in short

- Genesis Plus GX: `$GPGX_SRC/LICENSE.txt` (store path above) and the header of each core file.
- Musashi: header of each file in `$MUSASHI_SRC`; the repository copy of the configuration keeps
  that header at `oracle/m68k/m68kconf.h:1-28`.
- SDL2 (sdl2-compat): `.../share/licenses/sdl2-compat/LICENSE.txt` in its store path.
- Python / Pillow / numpy: licence files inside the Python environment's store path, listed above.
- clang, glibc, SDL3, GNU Make, pkg-config: no licence text found in the installed store outputs
  (Open questions).  None of them contributes compiled code to the game binaries except the
  dynamic glibc.

## Open questions

1. **SDL3 licence text.**  Both `sdl3-3.4.20-lib` outputs contain only `lib/`; there is no
   `share/licenses` or `LICENSE.txt`.  The licence name (zlib) is upstream knowledge, not a fact
   read from this machine.
2. **clang/LLVM and glibc licence texts.**  The `clang-21.1.8`, `clang-wrapper-21.1.8` and
   `glibc-2.44-57` outputs contain no licence files; only binary directories and `share/man`,
   `share/clang`.  Licence names are upstream knowledge.
3. **GNU Make and pkg-config.**  Their `--version` output identifies the versions but no licence
   file was located in the store; the names given are upstream.
4. **blip_buf and ym2413 licence grants.**  The downloaded Genesis Plus GX tree contains no
   licence paragraph for either.  Upstream blip_buf is LGPL-2.1+ per its own distribution and
   `ym2413.c` is MAME-derived, but neither can be confirmed from this copy.
5. **`oracle/m68k/m68kconf.h` origin.**  Its header says Musashi "Version 3.32" while the core
   actually built is 4.60.  If it is a verbatim copy of an older upstream file it is third-party
   code in the repository (permissively licensed, header intact); if it was edited for the 68000-
   only configuration, the edit history is not recorded anywhere in the repository.
6. **Musashi pin.**  `flake.nix:10-11` gives no revision; only `flake.lock` pins
   `313ebf1bd9f4d0d93341eb5ce21fd8a119e9dbdd`.  Anyone re-locking gets whatever the branch head is.
7. **ym2413 object.**  Not checked whether it is empty under `HAVE_YM3438_CORE` (would need a
   build).
8. **No licence inventory in the repository.**  There is no `LICENSES/`, `NOTICE` or SPDX file;
   the only licence text that ships with the project is `$GPGX_SRC/LICENSE.txt` in the nix store,
   i.e. nothing is redistributed with the binaries today because nothing is published.
