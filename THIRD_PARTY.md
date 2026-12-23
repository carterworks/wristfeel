# Third-party code

- The web page contains Blood's standard library (MIT, with parts under the licences in Blood's
  `THIRD-PARTY-NOTICES.md`), the packages of Blood that its programs name in their manifests, and the scripts of
  the package `ui.web`, which the build copies to the site.
  `tools/dev/notices.blood` writes their notices to `licenses.txt` beside the page, and the build fails if one is missing.
- The native binaries link glibc (LGPL-2.1-or-later) and SDL2 (zlib) dynamically, and contain the crates `libc`
  (MIT or Apache-2.0) and `sdl2-sys` (MIT and zlib). They hold the translated game, so they are never distributed.
  The launcher also links wgpu-native, HarfBuzz, FreeType, Fontconfig, Wayland, libxkbcommon and libxcb dynamically.
- Commits before 044e741 hold versions of some `src/platform` functions (among them `vdp_dma_update`,
  `vdp_read_status`, `fifo_schedule_write`, `fifo_timing_h32` and `fifo_timing_h40`) that came from
  Genesis Plus GX. Those versions are under `LICENSES/Genesis-Plus-GX.txt`: non-commercial use only, with its
  notice kept. They were rewritten since, and the current code is GPL-3.0-or-later.
- Older commits also hold `oracle/m68k/m68kconf.h`, which is under the licence in its header.
