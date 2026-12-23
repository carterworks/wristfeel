# Third-party code

- The web page contains Blood's standard library (MIT, with parts under the licences in Blood's
  `THIRD-PARTY-NOTICES.md`), the packages of Blood that its programs name in their manifests, and the scripts of
  the package `ui.web`, which the build copies to the site.
  `tools/dev/notices.blood` writes their notices to `licenses.txt` beside the page, and the build fails if one is missing.
- The Linux download holds the translated game, by the owner's decision, but no data of the ROM: `rom-leaks` checks that.
  It contains the same parts of Blood, with `ui`, and as files of their own SDL2 (zlib) and wgpu-native (MIT or
  Apache-2.0) with its Rust crates. `tools/nix/linux-download.nix` collects the notices of those two, and they are in
  the download's `licenses.txt`. It takes glibc, HarfBuzz, FreeType, Fontconfig, Wayland, libxkbcommon, libxcb,
  libdbus and the Vulkan loader from the player's system, and contains none of them.
- Commits before 044e741 hold versions of some `src/platform` functions (among them `vdp_dma_update`,
  `vdp_read_status`, `fifo_schedule_write`, `fifo_timing_h32` and `fifo_timing_h40`) that came from
  Genesis Plus GX. Those versions are under `LICENSES/Genesis-Plus-GX.txt`: non-commercial use only, with its
  notice kept. They were rewritten since, and the current code is GPL-3.0-or-later.
- Older commits also hold `oracle/m68k/m68kconf.h`, which is under the licence in its header.
