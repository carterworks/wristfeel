# Licence inventory: evidence

Companion to `THIRD_PARTY.md` at the repository root.  This note holds the proof: the files read,
the commands run and their output, the answers to the open questions of
`docs/notes/third_party_licences.md`, and everything that could not be checked.

No build was run and nothing under `src/` was touched.  Only licence texts and file headers of
third-party code were read (AGENTS.md rule 11).  Every light command went through `./dev --`.

The build tree is shared (`AGENTS.md` rule 12) and changed underneath this audit: `build/ristar`
(mtime 07:19) was present at the first check and gone at the 07:44 listing; `build/ristar-headless`
did not exist at 07:38 and did at 07:44.  Each `ldd`/`nm` result below is stamped with the time it
was taken.

Two paths are used throughout:

- `$GPGX_SRC` = `/nix/store/gihp2wrk7zbwsh0mqaqvb03grdz6f54w-source` (Genesis Plus GX, libretro rev
  `099c962e7374eb84cae9bba180c9e0e49e767b40` per `flake.lock`),
- `$MUSASHI_SRC` = `/nix/store/5pivsk4hpvdh09bcbvg6j74mrxv4s66d-source` (Musashi, rev
  `313ebf1bd9f4d0d93341eb5ce21fd8a119e9dbdd` per `flake.lock`).

Both were printed by the shell itself:

```
$ ./dev -- sh -c 'echo GPGX_SRC=$GPGX_SRC; echo MUSASHI_SRC=$MUSASHI_SRC'
GPGX_SRC=/nix/store/gihp2wrk7zbwsh0mqaqvb03grdz6f54w-source
MUSASHI_SRC=/nix/store/5pivsk4hpvdh09bcbvg6j74mrxv4s66d-source
```

## 1. What is really linked into the game

`mk/game.mk:3-33` builds the object lists from `src/platform/*.c`, `src/game/*.c` and
`build/gen/gen_*.c` only, and the three link rules are `mk/game.mk:78-85`:

```
$(HEADLESS_BIN): $(HEADLESS_OBJS)
	$(CC) -g $^ -lm -o $@
$(SDL_BIN): $(SDL_OBJS)
	$(CC) -g $^ $(SDL2_LIBS) -lm -o $@
$(TRACE_BIN): $(TRACE_OBJS)
	$(CC) -g $^ -lm -o $@
```

`GAME_LIBS := $(SDL2_LIBS)` (`mk/game.mk:33`), and `mk/backend_sdl.mk:2-3` sets those flags from
`pkg-config`:

```
$ ./dev -- sh -c 'pkg-config --modversion sdl2; pkg-config --libs sdl2'
2.32.74
-L/nix/store/ajwjgfw4jyx4idmylwyag0kl91wgckjr-sdl2-compat-2.32.74/lib -lSDL2
```

`ldd` at 07:39 (`build/ristar`, `build/ristar-trace`) and 07:44 (`build/ristar-headless`):

```
$ ./dev -- sh -c 'ldd build/ristar; ldd build/ristar-trace'
	linux-vdso.so.1
	libSDL2-2.0.so.0 => /nix/store/ajwjgfw4jyx4idmylwyag0kl91wgckjr-sdl2-compat-2.32.74/lib/libSDL2-2.0.so.0
	libm.so.6 => /nix/store/754mnxiiif3q5jm5qvczm0a0d50bp9zf-glibc-2.44-57/lib/libm.so.6
	libc.so.6 => /nix/store/754mnxiiif3q5jm5qvczm0a0d50bp9zf-glibc-2.44-57/lib/libc.so.6
	libdl.so.2 => /nix/store/754mnxiiif3q5jm5qvczm0a0d50bp9zf-glibc-2.44-57/lib/libdl.so.2
	/nix/store/754mnxiiif3q5jm5qvczm0a0d50bp9zf-glibc-2.44-57/lib/ld-linux-x86-64.so.2 => .../lib64/ld-linux-x86-64.so.2
---
	linux-vdso.so.1
	libm.so.6 => /nix/store/754mnxiiif3q5jm5qvczm0a0d50bp9zf-glibc-2.44-57/lib/libm.so.6
	libc.so.6 => /nix/store/754mnxiiif3q5jm5qvczm0a0d50bp9zf-glibc-2.44-57/lib/libc.so.6
	/nix/store/754mnxiiif3q5jm5qvczm0a0d50bp9zf-glibc-2.44-57/lib/ld-linux-x86-64.so.2 => .../lib64/ld-linux-x86-64.so.2
```

`build/ristar-headless` at 07:44 has the same list as `build/ristar-trace` (libm, libc,
ld-linux).

Nothing of the oracle is in them:

```
$ ./dev -- sh -c 'nm build/ristar-headless | grep -E "m68k_execute|m68ki_|m68k_pulse_reset|z80_run|YM2612|genesis_|vdp_ctrl_w|render_line_m5"'
(no output)
```

The compiler runtime archive is passed to every link but contributes no symbol.  On `build/ristar`,
before it was rebuilt away:

```
$ ./dev -- sh -c 'nm build/ristar | grep -cE " (T|t|W|w) __"'
0
```

`build/ristar-headless` defines only the C-runtime stub:

```
$ ./dev -- sh -c 'nm build/ristar-headless | grep -E " (T|t|W|w) __"'
                 w __cxa_finalize@GLIBC_2.2.5
000000000001f270 t __do_global_dtors_aux
                 w __gmon_start__
```

`mk/game.mk:108-112` names that stub family and where it comes from: "the C runtime start and exit
stubs from crt1.o/crti.o/crtbegin.o".  The startup objects clang actually uses here:

```
$ ./dev -- sh -c 'for o in crt1.o crti.o crtn.o crtbegin.o crtend.o; do echo "$o: $(cc -print-file-name=$o)"; done'
crt1.o: /nix/store/754mnxiiif3q5jm5qvczm0a0d50bp9zf-glibc-2.44-57/lib/crt1.o
crti.o: /nix/store/754mnxiiif3q5jm5qvczm0a0d50bp9zf-glibc-2.44-57/lib/crti.o
crtn.o: /nix/store/754mnxiiif3q5jm5qvczm0a0d50bp9zf-glibc-2.44-57/lib/crtn.o
crtbegin.o: /nix/store/rad3vm43l3zqnyzz9szga2gf0i09f2px-gcc-16.2.0/lib/gcc/x86_64-unknown-linux-gnu/16.2.0/crtbegin.o
crtend.o: /nix/store/rad3vm43l3zqnyzz9szga2gf0i09f2px-gcc-16.2.0/lib/gcc/x86_64-unknown-linux-gnu/16.2.0/crtend.o
```

So each native binary carries glibc startup code (`crt1.o`, `crti.o`, `crtn.o`) and GCC 16.2.0's
`crtbegin.o`/`crtend.o`.  That is static third-party code, small but real, and it is the one thing
the earlier note (`docs/notes/third_party_licences.md:46`) did not list.

The linker is GNU ld from binutils, and the driver is clang:

```
$ ./dev -- sh -c 'cc --version | head -1; ld --version | head -1; cc -print-prog-name=ld'
clang version 21.1.8
GNU ld (GNU Binutils) 2.46
/nix/store/p2dhvl5gcqyzhrac35srp8l8gd0a9za1-binutils-wrapper-2.46/bin/ld
```

### The web bundle

`mk/web.mk:16-19` compiles the shared platform sources, the game sources and the headless backend
with `emcc`; `backend_sdl.c` is excluded, so no SDL is in the wasm.  The module built at 07:37 is
`build/web/ristar-headless.wasm` (14,332,641 bytes) with its `ristar-headless.js`.  `llvm-nm` shows
the module exports only these names (locals are stripped, `mk/web.mk:56-60`):

```
$ /nix/store/0qkx8c79kgmbapw5prghnds6sv817i14-llvm-22.1.8/bin/llvm-nm build/web/ristar-headless.wasm
00d934f4 T __funcs_on_exit
00000000 D __indirect_function_table
00d87190 T __main_argc_argv
00003f86 T __wasm_call_ctors
00d934de T _emscripten_stack_alloc
00d934d7 T _emscripten_stack_restore
00d934ef T emscripten_stack_get_current
00d8be84 T fflush
```

`__funcs_on_exit` and `fflush` are musl functions, so Emscripten's musl libc is compiled into the
module.  The generated `.js` is minified and carries no copyright notice:

```
$ grep -a -i -m5 "copyright" build/web/ristar-headless.js
(no output)
```

`WEB_RUNTIME_SYMBOLS` (`mk/web.mk:61-62`) already treats those names as the Emscripten runtime, and
`web-check-objects` (`mk/web.mk:64-74`) runs the same object/symbol check on the wasm.

## 2. What the oracle builds

`oracle/oracle.mk:8-19` (`REFEMU_CORE`) compiles, in place from `$GPGX_SRC/core`, the reference
emulator plus the Z80, 68000, YM2612/PSG/OPLL/YM3438/ym2413/blip_buf and NTSC modules; the link is
`-lm` only (`oracle/oracle.mk:36-37`).  `oracle/m68k.mk:9-13` builds Musashi's `m68kcpu`,
generated `m68kops`, `m68kdasm` and `softfloat`; `oracle/z80.mk` builds `libz80oracle.a` from
`$GPGX_SRC/core/z80/z80.c`; `oracle/ym.mk:7` builds `ymref` from `ym2612.c`, `psg.c`, `blip_buf.c`;
`oracle/rig.mk`, `oracle/difftest.mk` and `oracle/dasm_tool.mk` link the Musashi objects again.
`REFEMU_CFLAGS` (`oracle/oracle.mk:25-26`) and `Z80_ORACLE_CFLAGS` (`oracle/z80.mk:12-13`) select
`-DHAVE_YM3438_CORE -DHAVE_OPLL_CORE`.

At the time of writing only `build/oracle/m68k_dasm`, `m68k_dasm_dump`, `m68k_cycles_dump`,
`libz80oracle.a` and `dasm_all.txt` existed; `refemu`, `rig`, `ymref` and the difftest binaries were
not built, so no `ldd` of them could be taken.

The header of `tools/check_game_objects.sh:1-14` says it is "proof that the game binaries contain
game code only": every function symbol a binary defines must be defined by one of its linked objects
(C-runtime stubs excepted), every object and `-L` path must be outside `oracle/`, `$GPGX_SRC` and
`$MUSASHI_SRC`, and every symbol an oracle object defines is forbidden in the game binaries.  It is
wired in at `mk/game.mk:105-147` and mirrored for wasm at `mk/web.mk:64-74`.

## 3. Licence texts on this machine

| component | licence text read |
|---|---|
| Genesis Plus GX | `$GPGX_SRC/LICENSE.txt` (whole file read: umbrella terms, then per-library sections for Nuked OPN2, Tremor, minimp3, libchdr, NTSC filter, blip buffer, libOGC, ...) |
| GPGX Z80 core | `$GPGX_SRC/core/z80/z80.c:1-31` (freeware, non-commercial, credit, mark modifications, notice stays) |
| GPGX PSG | `$GPGX_SRC/core/sound/psg.c:1-24` (same non-commercial terms as `LICENSE.txt`) |
| GPGX YM2612 | `$GPGX_SRC/core/sound/ym2612.c:1-16` (copyright 1998-2003 MAME/Jarek Burczynski only; no grant paragraph; no licence word anywhere in the file) |
| Nuked OPN2 (ym3438) | `$GPGX_SRC/core/sound/ym3438.c:3-18` (LGPL-2.1-or-later), and the "Nuked OPN2 core" section of `LICENSE.txt` with the full LGPL-2.1 text |
| OPLL (opll.c) | `$GPGX_SRC/core/sound/opll.c:3-20` (non-commercial "Redistributions may not be sold ...") |
| ym2413.c | `$GPGX_SRC/core/sound/ym2413.c:1-13` (copyright 2002 Jarek Burczynski only; a case-insensitive search for grant words — "free software", "permission is hereby", "license", "licence", "redistribute" — returns nothing) |
| md_ntsc | `$GPGX_SRC/core/ntsc/md_ntsc.c:8-19` (LGPL-2.1-or-later), plus `LICENSE.txt` NTSC FILTER LIBRARY section |
| blip_buf | `$GPGX_SRC/core/sound/blip_buf.c:19-28` (LGPL-2.1-or-later), plus `LICENSE.txt` BLIP BUFFER LIBRARY section |
| Musashi | `$MUSASHI_SRC/m68kcpu.c:1-25` and `$MUSASHI_SRC/readme.txt:26-45` (MIT-style: permission granted, notice retained); no separate licence file in the tree |
| SoftFloat 2b | `$MUSASHI_SRC/softfloat/softfloat.c:1-24` (free distribution, commercial derivatives allowed, keep the four paragraphs, mark derivatives) |
| repository `oracle/m68k/m68kconf.h` | `oracle/m68k/m68kconf.h:1-28` (Musashi "Version 3.32" MIT header) |
| SDL2 (sdl2-compat) | `/nix/store/ajwjgfw4jyx4idmylwyag0kl91wgckjr-sdl2-compat-2.32.74/share/licenses/sdl2-compat/LICENSE.txt` (zlib text, "Copyright (C) 2026 Sam Lantinga") |
| Python | `/nix/store/b27pfnr0b9d0xqjfasrh6nr0lwpfp4zl-python3-3.14.10/lib/python3.14/LICENSE.txt` |
| Pillow | `/nix/store/sf6h3x9b9znba579l4bq669wwznvdv6g-python3-3.14.10-env/lib/python3.14/site-packages/pillow-13.0.0.dist-info/licenses/LICENSE`; `METADATA` says `License-Expression: MIT-CMU` |
| numpy | `.../numpy-2.5.4.dist-info/licenses/LICENSE.txt`; `METADATA` says `License-Expression: BSD-3-Clause AND 0BSD AND MIT AND Zlib AND CC0-1.0` |
| Emscripten | `/nix/store/1g4sqna81xagsjp24jxpb7480g5smj3p-emscripten-6.0.9/share/emscripten/LICENSE` ("2 licenses, the MIT license and the University of Illinois/NCSA") |
| musl (inside Emscripten) | `/nix/store/1g4sqna81xagsjp24jxpb7480g5smj3p-emscripten-6.0.9/share/emscripten/system/lib/libc/musl/COPYRIGHT` (MIT, "Copyright (c) 2005-2020 Rich Felker, et al.") |
| compiler-rt (inside Emscripten) | `/nix/store/1g4sqna81xagsjp24jxpb7480g5smj3p-emscripten-6.0.9/share/emscripten/system/lib/compiler-rt/LICENSE.TXT` ("The LLVM Project is under the Apache License v2.0 with LLVM Exceptions") |

No licence file exists for SDL3, GNU ld/binutils, gcc, clang/LLVM, glibc, GNU Make or pkg-config in
their store outputs.  The searches:

```
$ ls /nix/store/s42kqky3v2k5z4fagg4p5hfr19yyd305-sdl3-3.4.20-lib
lib
$ ls /nix/store/0qkx8c79kgmbapw5prghnds6sv817i14-llvm-22.1.8
bin share            # share/ is empty
$ ls /nix/store/jk1gs3v3ykcn4k7kdwrl5i20gpf6g7nj-clang-wrapper-21.1.8
bin nix-support resource-root
$ ls /nix/store/754mnxiiif3q5jm5qvczm0a0d50bp9zf-glibc-2.44-57
etc lib lib64 libexec share   # share/ holds only i18n and locale
$ ls /nix/store/k9pmppn7xcyvnbd4i5n54sgdljc88da9-gnumake-4.4.1
bin include share
$ ls /nix/store/pwb58krz8i9lh9dhgi3nzp046abawapl-pkg-config-wrapper-0.29.2
bin nix-support share
$ find -L <each of the above> -maxdepth 4 \( -iname 'LICENSE*' -o -iname 'COPYING*' \)
(no output)
```

`find` on the glibc `-dev` output and on gcc 16.2.0 and binutils 2.46 finds no `COPYING` either.

## 4. Licence names from nixpkgs

Evaluated offline against the locked nixpkgs input.  `builtins.getFlake` on the working tree races
with other agents' builds (the git tree is dirty and objects appear under `build/`), so the two flake
files were copied to `/tmp/opencode/licence-flake` first; the lock pins the same inputs:

```
$ ./dev -- nix eval --impure --json --expr '
let f = builtins.getFlake "path:/tmp/opencode/licence-flake";
    pkgs = f.inputs.nixpkgs.legacyPackages.x86_64-linux;
    spdx = l: if l ? spdxId then l.spdxId else if l ? licenses then map spdx l.licenses else "compound";
    licOf = p: let m = p.meta.license or null; in if m == null then [] else if builtins.isList m then map spdx m else [ (spdx m) ];
    q = n: { name = n; version = pkgs.${n}.version or null; out = pkgs.${n}.outPath or null; lic = licOf pkgs.${n}; };
in map q [ "SDL2" "sdl3" "python3" "gnumake" "pkg-config" "emscripten" "nodejs" "llvm_22" "glibc" "clang" "clangStdenv" "gcc" "binutils" ]'
{"results":[
 {"lic":["Zlib"],"name":"SDL2","out":"/nix/store/ajwjgfw4jyx4idmylwyag0kl91wgckjr-sdl2-compat-2.32.74","version":"2.32.74"},
 {"lic":["Zlib"],"name":"sdl3","out":"/nix/store/s42kqky3v2k5z4fagg4p5hfr19yyd305-sdl3-3.4.20-lib","version":"3.4.20"},
 {"lic":["Python-2.0"],"name":"python3","out":"/nix/store/b27pfnr0b9d0xqjfasrh6nr0lwpfp4zl-python3-3.14.10","version":"3.14.10"},
 {"lic":["GPL-3.0-or-later"],"name":"gnumake","out":"/nix/store/k9pmppn7xcyvnbd4i5n54sgdljc88da9-gnumake-4.4.1","version":"4.4.1"},
 {"lic":["GPL-2.0-or-later"],"name":"pkg-config","out":"/nix/store/pwb58krz8i9lh9dhgi3nzp046abawapl-pkg-config-wrapper-0.29.2","version":"0.29.2"},
 {"lic":["NCSA"],"name":"emscripten","out":"/nix/store/1g4sqna81xagsjp24jxpb7480g5smj3p-emscripten-6.0.9","version":"6.0.9"},
 {"lic":["MIT"],"name":"nodejs","out":"/nix/store/b71pp6v8i9v6cjv6d3qnhbsb29p73bcz-nodejs-24.22.3","version":"24.22.3"},
 {"lic":[["NCSA","compound"]],"name":"llvm_22","out":"/nix/store/0qkx8c79kgmbapw5prghnds6sv817i14-llvm-22.1.8","version":"22.1.8"},
 {"lic":["LGPL-2.0-or-later"],"name":"glibc","out":"/nix/store/754mnxiiif3q5jm5qvczm0a0d50bp9zf-glibc-2.44-57","version":"2.44"},
 {"lic":[["NCSA","compound"]],"name":"clang","out":"/nix/store/jk1gs3v3ykcn4k7kdwrl5i20gpf6g7nj-clang-wrapper-21.1.8","version":"21.1.8"},
 {"lic":["MIT"],"name":"clangStdenv","out":"/nix/store/vqbwy15yil8jk55j2ii7bv12nxn08fmp-stdenv-linux","version":"26.05pre-git"},
 {"lic":["GPL-3.0-or-later"],"name":"gcc","out":"/nix/store/ifybrwbk9v444cbc1nw2w40l7dfkxpjd-gcc-wrapper-16.2.0","version":"16.2.0"},
 {"lic":["GPL-3.0-or-later"],"name":"binutils","out":"/nix/store/xp6bgs9fzbdy5xxqp6dfxnpv89rgald7-binutils-wrapper-2.46","version":"2.46"}]}
```

The nixpkgs source those declarations come from is
`/nix/store/zny2ijhx8l2d7b514li42rahj2l1qrv6-source`:

- `pkgs/by-name/sd/sdl2-compat/package.nix:118` — `license = lib.licenses.zlib;`
- `pkgs/by-name/sd/sdl3/package.nix:283` — `license = lib.licenses.zlib;`
- `pkgs/development/libraries/glibc/common.nix:365` — `license = lib.licenses.lgpl2Plus;`
- `pkgs/by-name/gn/gnumake/package.nix:101` — `license = lib.licenses.gpl3Plus;`
- `pkgs/by-name/pk/pkg-config-unwrapped/package.nix:86` — `license = lib.licenses.gpl2Plus;`
- `pkgs/development/compilers/emscripten/default.nix:237` — `license = lib.licenses.ncsa;`
- `pkgs/development/web/nodejs/nodejs.nix:648` — `license = lib.licenses.mit;`
- `pkgs/development/compilers/llvm/common/common-let.nix:12-23` — LLVM 19 and later:
  `ncsa AND (WITH asl20 llvm-exception)`.
- `pkgs/development/compilers/gcc/common/meta.nix:18` — `license = licenses.gpl3Plus;` with the
  comment "runtime support libraries are typically LGPLv3+".
- `pkgs/development/tools/misc/binutils/default.nix:374` — `license = lib.licenses.gpl3Plus;`.

Versions printed inside the shell:

```
$ ./dev -- sh -c 'python3 --version; make --version | head -1; pkg-config --version'
Python 3.14.10
GNU Make 4.4.1
0.29.2
```

`SDL3` is reached at run time, not at link time: `libSDL2-2.0.so.0` contains the string
`libSDL3.so.0` (found with `grep -a -o "libSDL3\.so[^\"]*"` on the library), and `sdl2-compat` is a
shim that loads SDL3.  Both `sdl3-3.4.20-lib` store paths (`7rzhnzz5wmw4143w8r790d4r3635ks1j-...` and
`s42kqky3v2k5z4fagg4p5hfr19yyd305-...`) contain only `lib/`, no licence text.

## 5. Inventory: GAME (linked into or shipped with the game binaries)

`build/ristar` = SDL build; `build/ristar-headless`, `build/ristar-trace` = the same code with the
headless backend.  Everything else in them is `src/` and `build/gen/` (`mk/game.mk:3-33`).

| component | version | origin | linked how | licence | licence text path | what shipping requires |
|---|---|---|---|---|---|---|
| glibc (`libc.so.6`, `libm.so.6`, `libdl.so.2`, `ld-linux`) | 2.44-57 | nixpkgs stdenv, via `clangStdenv` (`flake.nix:23`) | dynamic (all three binaries) | LGPL-2.0-or-later per nixpkgs (`glibc/common.nix:365`); upstream is LGPL-2.1-or-later, text not installed | none on disk (see open question 2) | notice + LGPL text; dynamic linking keeps the library replaceable, and no source of ours is involved |
| glibc startup objects `crt1.o`, `crti.o`, `crtn.o` | same glibc | same | static, every binary | same LGPL | as above | same notice; these are unmodified startup files; no source obligation for our code |
| GCC runtime startup objects `crtbegin.o`, `crtend.o` | 16.2.0 | nixpkgs gcc, found through the clang wrapper's search path | static, every binary (`__do_global_dtors_aux` is theirs, `mk/game.mk:108-112`) | GPL-3.0-or-later per nixpkgs (`gcc/common/meta.nix:18`, whose comment says the runtime support libraries are "typically LGPLv3+"); the GCC Runtime Library Exception is the usual cover, its text is not installed | none on disk | open item until the runtime files' terms are confirmed; reproduce the GPL notice with the others |
| clang/LLVM compiler-rt builtins archive | 21.1.8 | `clang-wrapper-21.1.8/resource-root/lib/linux/libclang_rt.builtins-x86_64.a` | passed at link, no symbol survives (`nm` count 0) | NCSA AND Apache-2.0 WITH LLVM-exception (nixpkgs `common-let.nix:12-23`) | none for clang; the same Apache/LLVM exception text is present in `.../emscripten-6.0.9/share/emscripten/system/lib/compiler-rt/LICENSE.TXT` | nothing today, because nothing is linked in; if a build ever keeps a builtin, add the NCSA and Apache/exception notices |
| SDL2, packaged as `sdl2-compat` | 2.32.74 | nixpkgs `pkgs.SDL2` (`flake.nix:27`) | dynamic, `build/ristar` only (`mk/game.mk:81-82`, `ldd`) | zlib | `/nix/store/ajwjgfw4jyx4idmylwyag0kl91wgckjr-sdl2-compat-2.32.74/share/licenses/sdl2-compat/LICENSE.txt` | if the library is redistributed with the binary: keep its notice, do not misrepresent its origin, mark modifications; a binary that only links it against the user's copy needs no acknowledgement, though a credit is polite |
| SDL3, loaded by sdl2-compat | 3.4.20 | nixpkgs `sdl3`, pulled in by `SDL2` | dynamic at run time (`libSDL3.so.0` string in `libSDL2`), `build/ristar` only | zlib per nixpkgs (`sdl3/package.nix:283`); text not installed | none on disk | same as SDL2 if it is ever shipped alongside; today it is whatever the user's system provides |
| the Ristar ROM image | user's own dump, SHA-1 `cf0215fe...` (`README.md:13-15`) | `rom/ristar.md`, gitignored (`.gitignore:1-2`) | read at run time, never linked | Sega's copyright, no licence | not applicable | never distribute the ROM or anything derived from it (`docs/DESIGN.md:168`) |

Not in any game binary: SDL headers outside `src/platform/backend_sdl.c`
(`mk/game.mk:124-133`), and every oracle object and symbol (`tools/check_game_objects.sh`).

## 6. Inventory: GAME, planned WebAssembly bundle

`mk/web.mk` is the only definition; the module is built by `emcc`, which adds its own C runtime.

| component | version | origin | linked how | licence | licence text path | what shipping a bundle requires |
|---|---|---|---|---|---|---|
| musl libc | as bundled with Emscripten 6.0.9 | Emscripten sysroot | static in `ristar-headless.wasm` (proved by `__funcs_on_exit` and `fflush` in the exports) | MIT | `.../emscripten-6.0.9/share/emscripten/system/lib/libc/musl/COPYRIGHT` | reproduce the copyright and permission notice in the bundle |
| Emscripten runtime (wasm runtime functions + JS glue) | 6.0.9 | `flake.nix:36` (`pkgs.emscripten`) | static in the `.wasm` and in `ristar-headless.js` | MIT or NCSA (dual) | `.../emscripten-6.0.9/share/emscripten/LICENSE` | include one of the two notices; the generated JS carries none, so it has to be added |
| compiler-rt builtins | LLVM 22.1.8 era, from the Emscripten sysroot | Emscripten | linked by `emcc`; not verified which builtins survive | Apache-2.0 WITH LLVM-exception, NCSA for the rest of LLVM | `.../system/lib/compiler-rt/LICENSE.TXT` | if any survive: include the Apache-2.0 + exception text and the NCSA notice |
| Node.js | 24.22.3 | `flake.nix:36` (`pkgs.nodejs`) | not linked; runs the module for the smoke test (`mk/web.mk:12`, `tests/web/smoke.sh`) | MIT | none on disk | nothing: not part of the bundle |

No SDL and no oracle code are in the wasm (`mk/web.mk:16-19`, `mk/web.mk:64-74`).

## 7. Inventory: ORACLE and TOOLS (never in the game)

Each row of this group is **not distributed with the game**, and `./dev check-game-objects`
(`mk/game.mk:105-147`, script header `tools/check_game_objects.sh:1-14`) fails the build if any
object, `-L` path or symbol of these sources reaches `build/ristar`, `build/ristar-headless` or
`build/ristar-trace`; `web-check-objects` (`mk/web.mk:64-74`) does the same for the wasm.

| component | version | origin | used by | licence | licence text path | distribution |
|---|---|---|---|---|---|---|
| Genesis Plus GX (libretro fork) | rev `099c962e...` (`flake.lock`), `HISTORY.txt:3` says 1.7.5 | `flake.nix:6-7`, `GPGX_SRC` | `build/oracle/refemu`, `libz80oracle.a`, `ymref` | custom, non-commercial, no sale, modified redistributions must publish complete source, notice retained | `$GPGX_SRC/LICENSE.txt` | not distributed; if ever distributed: non-commercial only, and any modified source must be published in full |
| GPGX's own 68000 core (`core/m68k`) | in the same tree | same | `refemu` (`m68k/m68kcpu`, `m68k/s68kcpu`) | no statement in its files (`m68kcpu.c:1-10`, `m68kconf.h:1-16`), so the `LICENSE.txt` umbrella applies | `$GPGX_SRC/LICENSE.txt` | same as GPGX |
| GPGX Z80 core | "Portable Z80 emulator V3.9" (`z80.c:4`) | same | `libz80oracle.a`, `refemu` | freeware, non-commercial, credit, mark modified files, notice stays | `$GPGX_SRC/core/z80/z80.c:1-31` | same as GPGX |
| GPGX PSG (SN76489) | in the same tree | same | `refemu`, `ymref` | GPGX non-commercial terms | `$GPGX_SRC/core/sound/psg.c:1-24` | same as GPGX |
| GPGX YM2612 (MAME fm.c lineage) | 1.4 (`ym2612.c:10`) | same | `refemu`, `ymref` | no grant in the file; GPGX umbrella applies | `$GPGX_SRC/core/sound/ym2612.c:1-16` | same as GPGX |
| Nuked OPN2 (ym3438) | in the same tree | same | `refemu` with `-DHAVE_YM3438_CORE` | LGPL-2.1-or-later | `$GPGX_SRC/core/sound/ym3438.c:3-18`, full text in `LICENSE.txt` | same as GPGX; additionally LGPL notice |
| OPLL (opll.c) | 2019, Nuke.YKT | same | `refemu` with `-DHAVE_OPLL_CORE` | non-commercial, no sale, source on modification | `$GPGX_SRC/core/sound/opll.c:3-20` | same as GPGX |
| ym2413.c | 1.0, 2002 | same | `refemu` (object always in the list) | copyright line only, no grant (`ym2413.c:1-13`) | `$GPGX_SRC/core/sound/ym2413.c` | open (see question 7) |
| blip_buf | in the same tree | same | `refemu`, `ymref` | LGPL-2.1-or-later | `$GPGX_SRC/core/sound/blip_buf.c:19-28`, `LICENSE.txt` | same as GPGX |
| md_ntsc | 0.1.2 | same | `refemu` | LGPL-2.1-or-later | `$GPGX_SRC/core/ntsc/md_ntsc.c:8-19` | same as GPGX |
| Musashi | rev `313ebf1b...`; `readme.txt:4` says 4.10, `m68kcpu.c:5` says 4.60 | `flake.nix:10-11`, `MUSASHI_SRC` | `rig`, difftest binaries, `m68k_dasm`, `m68k_cycles_dump` | MIT-style permissive | `$MUSASHI_SRC/m68kcpu.c:1-25`, `readme.txt:26-45` | not distributed; if distributed, keep the copyright and permission notice |
| SoftFloat, Release 2b | 2b | `$MUSASHI_SRC/softfloat` | every Musashi link (`oracle/m68k.mk:37-39`) | free, commercial derivatives allowed, keep the four paragraphs, mark derivatives | `$MUSASHI_SRC/softfloat/softfloat.c:1-24` | not distributed; if distributed, keep those four paragraphs |
| repository `oracle/m68k/m68kconf.h` | header says Musashi 3.32 | in-tree copy, edited | all Musashi builds | MIT-style (header intact) | `oracle/m68k/m68kconf.h:1-28` | part of the repository; keep the header |
| clang / LLVM | 21.1.8 | `flake.nix:23` (`clangStdenv`), `pkgs.clang` | compiles every object | NCSA AND Apache-2.0 WITH LLVM-exception | none on disk | build tool, not distributed |
| GNU ld (binutils) | 2.46 | nixpkgs stdenv | links every binary | GPL-3.0-or-later (nixpkgs) | none on disk | build tool, not distributed |
| GNU Make | 4.4.1 | `flake.nix:24` (`pkgs.gnumake`) | drives every target | GPL-3.0-or-later (nixpkgs) | none on disk | build tool, not distributed |
| pkg-config | 0.29.2 | `flake.nix:25` (`pkgs.pkg-config`) | SDL flags (`mk/backend_sdl.mk:2-3`) | GPL-2.0-or-later (nixpkgs) | none on disk | build tool, not distributed |
| Python | 3.14.10 | `flake.nix:28` (`pkgs.python3.withPackages`) | `tools/*.py`, `tests/*.py` | PSF-2.0 (nixpkgs `Python-2.0`) | `.../python3-3.14.10/lib/python3.14/LICENSE.txt` | build tool, not distributed |
| Pillow | 13.0.0 | `flake.nix:28` | `tools/frame_diff.py:6`, `tools/sheet.py:6` | MIT-CMU | `.../pillow-13.0.0.dist-info/licenses/LICENSE` | build tool, not distributed |
| numpy | 2.5.4 | `flake.nix:28` | `tools/frame_diff.py:5` | BSD-3-Clause AND 0BSD AND MIT AND Zlib AND CC0-1.0 | `.../numpy-2.5.4.dist-info/licenses/LICENSE.txt` | build tool, not distributed |
| Emscripten | 6.0.9 | `flake.nix:36` | `mk/web.mk` compiles the bundle; its runtime is compiled in | MIT / NCSA | `.../share/emscripten/LICENSE` | compiler only in this row; its runtime is the separate row in section 6 |
| Node.js | 24.22.3 | `flake.nix:36` | runs `tests/web/smoke.sh` | MIT | none on disk | build/test tool, not distributed |
| LLVM tools (wasm) | 22.1.8 | `flake.nix:36` (`pkgs.llvm_22`) | `tests/web/llvm-nm.sh`, `web-check-objects` | NCSA AND Apache-2.0 WITH LLVM-exception | none on disk | build tool, not distributed |
| ffmpeg | 9.0.2 | not in `flake.nix`; host profile `/run/current-system/sw/bin/ffmpeg` | `tools/frame_pictures.py:6,412-416` (optional video of frame dumps) | not determined (no licence file located; an ffmpeg build is LGPL or GPL depending on its configuration, not checked here) | none | not distributed; the tool only makes videos of our own frame dumps |

`bash` and the rest of `stdenv` drive `./dev`/`mk/*.mk` and are not inventoried one by one.

## 8. Answers to the open questions in `docs/notes/third_party_licences.md`

1. **SDL3 licence text.**  Still no text on this machine: both `sdl3-3.4.20-lib` store outputs contain
   only `lib/`.  The *name* is now evidenced: `pkgs/by-name/sd/sdl3/package.nix:283` declares
   `lib.licenses.zlib`.  Missing: the licence file itself.  Open, with the name sourced.
2. **clang/LLVM and glibc licence texts.**  Still no text: the outputs listed in section 3 contain no
   `LICENSE`/`COPYING`.  Names are evidenced from nixpkgs (`common-let.nix:12-23`;
   `glibc/common.nix:365`), and the Apache-2.0-with-LLVM-exception text of the same LLVM licence
   family is present in Emscripten's `compiler-rt/LICENSE.TXT`.  Missing: each package's own file.
3. **GNU Make and pkg-config.**  Names evidenced from nixpkgs (`gnumake/package.nix:101`
   `gpl3Plus`; `pkg-config-unwrapped/package.nix:86` `gpl2Plus`); no licence text in either store
   output.  Missing: the texts.
4. **blip_buf and ym2413.**  blip_buf: **answered** — `$GPGX_SRC/core/sound/blip_buf.c:19-28` carries
   the LGPL-2.1-or-later paragraph, and `LICENSE.txt` has a "BLIP BUFFER LIBRARY" section with the
   full LGPL.  (The earlier note's "no licence statement" was wrong; the statement is 19 lines
   down, after the modification list.)  ym2413.c: still open — `ym2413.c:1-13` is a copyright line and a
   TODO list, and a case-insensitive search for grant words finds nothing; only the
   "unless otherwise explicitly stated" umbrella in `LICENSE.txt` could cover it, and that reading
   is not confirmed by anything in the file.
5. **`oracle/m68k/m68kconf.h` origin.**  **Answered enough to classify it.**  It is not a verbatim copy
   of the pinned 4.60 file: `diff oracle/m68k/m68kconf.h $MUSASHI_SRC/m68kconf.h` shows 14 changed
   lines, all configuration switches (M68K_EMULATE_010/EC020/020/030/040 on→off, INT_ACK and
   INSTRUCTION_HOOK off→on), and the header says "Version 3.32" while the built core says 4.60.  So
   it is an older Musashi config header edited for a 68000-only build, with the MIT header intact;
   who edited it and when is not recorded anywhere in the repository (no history for that file's
   content, only its current state).
6. **Musashi pin.**  **Answered.**  `flake.nix:10-11` gives only `github:kstenerud/Musashi`;
   `flake.lock:20-35` pins rev `313ebf1bd9f4d0d93341eb5ce21fd8a119e9dbdd`.  A re-lock moves to
   whatever the branch head is then.  The tree's own version strings disagree: `readme.txt:4` says
   4.10, `m68kcpu.c:5` says 4.60.
7. **ym2413 object.**  Still open.  `oracle/oracle.mk:14` lists `sound/ym2413` and
   `-DHAVE_YM3438_CORE -DHAVE_OPLL_CORE` are set (`oracle/oracle.mk:26`), but whether the object is
   empty under those macros is a fact about the code body, which this audit does not read, and no
   `refemu` build exists to look at.  Missing: one build plus `nm` on `build/oracle/refemu-obj/sound/ym2413.o`.
8. **No licence inventory in the repository.**  **Answered by this task**: `THIRD_PARTY.md` at the
   root and this note.  Nothing is redistributed yet: `docs/DESIGN.md:168` says the ROM and
   everything derived from it, including translated C and the wasm bundle, are local build products,
   never committed or published.

## 9. Other corrections and findings (beyond the eight questions)

- **glibc licence name.**  nixpkgs declares `lgpl2Plus` = LGPL-2.0-or-later
  (`glibc/common.nix:365`); `docs/notes/third_party_licences.md:47` said LGPL-2.1-or-later.  No text
  on disk settles it, so both are recorded in `THIRD_PARTY.md` as "LGPL-2.0-or-later (nixpkgs);
  LGPL-2.1-or-later (upstream, not verified here)".
- **GCC startup objects are linked into the game.**  `cc -print-file-name=crtbegin.o` points at gcc
  16.2.0, and `__do_global_dtors_aux` is defined in all binaries.  The earlier note listed only
  clang, glibc and SDL for the game.  nixpkgs declares gcc `gpl3Plus` and notes that the runtime
  support libraries are "typically LGPLv3+"; the GCC Runtime Library Exception is the usual cover for
  `crtbegin`/`crtend`, but its text is not installed, so the exact terms are an open item.
- **GPGX contains its own 68000 core** (`core/m68k`, used by `refemu`), separate from Musashi, with no
  per-file licence statement; it is covered by the `LICENSE.txt` umbrella.
- **SoftFloat is separately licensed** and compiled into every Musashi link, not mentioned before.
- **blip_buf does carry LGPL-2.1+**, in the file and in `LICENSE.txt` (question 4).
- **SDL3** is loaded at run time by sdl2-compat (`libSDL3.so.0` in the library), so it is a runtime
  dependency of `build/ristar`, not a link dependency.
- **ffmpeg** is on `PATH` from the host's NixOS profile (`/run/current-system/sw/bin/ffmpeg`, 9.0.2),
  not from `flake.nix`; `tools/frame_pictures.py:414` says "ffmpeg is not on PATH; run inside the dev
  shell", which is misleading because the dev shell does not provide it.
- **Musashi version strings** disagree inside its own tree (4.10 vs 4.60).
- **Shared build tree churn**: `build/ristar` disappeared and `build/ristar-headless` appeared while
  this note was being written; the `ldd`/`nm` facts are stamped with their times for that reason.

## 10. Constraints for choosing the project's own licence

Input for the owner; not a recommendation and not legal advice.

1. The GAME world statically contains only startup code (glibc crt, GCC crtbegin) and, when built,
   Emscripten's musl and runtime; the LGPL, MIT and NCSA parts are compatible with any licence the
   owner picks, provided those notices are reproduced in any published bundle, and the GPL runtime
   files need their exception terms confirmed first (open item).
2. It dynamically uses glibc and SDL2 (zlib), so publishing a binary needs their notices and a
   replaceable library, and nothing about our source.
3. No GPGX, Z80, YM or Musashi object or symbol is in the game binaries (`nm`, and the check above
   is what enforces it), and the third licence audit found nothing transcribed into `src/`
   (`docs/notes/licence_audit_recheck2.md` section 6), so no non-commercial clause and no
   source-publication clause can reach the game.
4. The ORACLE components are non-commercial and require source publication on modification; they stay
   under their own terms, are never relicensed by the project's licence, and must not be published as
   part of a commercial product.
5. The ROM and everything derived from it (translated C, the wasm bundle, frame dumps) must never be
   distributed, so no licence may be read as granting rights over Sega's work or as an invitation to
   publish those build products.

## 11. Not verified

- The Genesis Plus GX licence carries no SPDX identifier in `LICENSE.txt`; whether its terms would
  qualify as an open-source licence was not researched.  The obligations in `THIRD_PARTY.md` are a
  paraphrase of the text, not a legal reading.
- `LICENSE.txt` also contains terms for components no makefile lists as objects (Tremor, minimp3,
  libchdr, libOGC, libFAT, libPNG, ...); they were read but are not inventoried as components.
- ym2413.c grant, and whether its object is empty in `refemu` (no build).
- Whether `ym2612.c` contributes code under `-DHAVE_YM3438_CORE`, and whether `opll.c` does under
  `-DHAVE_OPLL_CORE` (code-body question, not read).
- Whether any compiler-rt builtin survives in the wasm module.  Native: verified none (`nm`).
- SDL3's licence text, and whether `build/ristar` actually loads SDL3 on the owner's machine (the
  string is there; the library must also be installed).
- The licence texts of SDL3, clang, LLVM, glibc, GNU ld/binutils, gcc, GNU Make, pkg-config and Node.js
  are not installed in their store outputs; only nixpkgs' declarations were read.
- The GCC Runtime Library Exception text is not on disk, so its exact wording was not read.
- ffmpeg's licence (its build configuration decides LGPL vs GPL) and its licence text were not
  located; only its version and path were read.
- `ldd` of `refemu`, `rig`, the difftest binaries and `ymref`: not built at the time of writing.
- The remaining `stdenv` tools (bash, coreutils, sed, patch, ...) are not inventoried individually.
- No legal advice; nothing here was checked with a lawyer.
