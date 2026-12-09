# Rig: first comparison with the reference emulator

Superseded (2026-12-09): the 518-cycle reset cost below is wrong. The CPU now starts 229 lines + 1004 master clocks into frame 0 and the reset exception itself costs 40 CPU cycles (the start is rounded down to a CPU-cycle multiple); see docs/notes/platform_fixes.md section 1. The comparison numbers below are the first, pre-fix run; the current ones are in docs/STATUS.md section 7.

The rig (`build/oracle/rig`) runs the game ROM on the Musashi 68000 core with every
hardware access routed through our platform layer (`src/platform/`). `refemu` is the
independent reference. This note records the first time the two were run side by side.

## Build

New files:

- `oracle/rig/main.c` - Musashi 68000 + our bus/I/O/VDP/scheduler/run layer.
- `oracle/rig.mk` - rig binary, per-movie rig runs, `rig-run`, `compare-rig`.

The rig defines `g_cpu`, `m68k_trace_state`, an empty `m68k_functab`, and stub
`m68k_*` entry points that exit with status 4; it does not link `src/platform/m68k_rt.c`.
Musashi's `m68k.h` shares its name with ours, so it is included by absolute path
(`MUSASHI_HEADER`), and `oracle/m68k/m68kconf.h` is force-included so the 68000-only
configuration is used (a quoted `#include "m68kconf.h"` from Musashi's own header would
otherwise pick Musashi's default 68010/020 configuration first).

One deliberate detail: after `m68k_pulse_reset()` the rig calls `m68k_execute(1)` once to
eat Musashi's 518-cycle reset-exception debt, so the first real instruction starts at
master clock 0 like it does in the translated game. Without it every trace would begin
with a phantom record and the whole run would be offset by one instruction's cost.

```
$ ./dev oracle
...
clang ... -o build/oracle/rig
$ ls -l build/oracle/rig
-rwxr-xr-x ... build/oracle/rig
```
`./dev oracle` exits 0 and the binary exists.

## How far it runs

Both movies run to their full length and exit 0, no `RIG:` messages, no unsupported
opcode, no hang:

| movie  | frames requested | frames written | exit |
|--------|------------------|----------------|------|
| level1 | 3600 (`# frames: 3600`) | 3600 | 0 |
| idle   | 3000 (default, no `# frames:` line) | 3000 | 0 |

`./dev rig-run` takes about 15 s for both movies and writes `build/rig/{idle,level1}/`
with `hashes.txt`, `frames/` every 60 and `state/` every 300.

`--trace-hash` / `--trace-dump` work (verified with a 2-frame run: the dump starts
`0 000206 2704 ...`, i.e. the reset vector target with the initial supervisor SR).

## Comparison table

`./dev ref` had already been rebuilt by `./dev compare-rig` (the reference runs were
older than `build/oracle/refemu`), so the numbers below are current.

`./dev compare-rig` (shift 0, `fb ram vram cram vsram regs`):

```
level1:
fb:    compared=3600 equal=153  first_diff=75
ram:   compared=3600 equal=3    first_diff=3
vram:  compared=3600 equal=16   first_diff=16
cram:  compared=3600 equal=224  first_diff=69
vsram: compared=3600 equal=756  first_diff=66
regs:  compared=3600 equal=423  first_diff=0
idle:
fb:    compared=3000 equal=76   first_diff=75
ram:   compared=3000 equal=3    first_diff=3
vram:  compared=3000 equal=16   first_diff=16
cram:  compared=3000 equal=858  first_diff=69
vsram: compared=3000 equal=1578 first_diff=66
regs:  compared=3000 equal=2343 first_diff=0
```

`PASS: compare-rig (report only)` is printed, as intended: it reports, it does not require
equality yet.

Frame offsets (`--shift 1` / `--shift -1`, level1):

```
shift  1: fb 151, ram 2, vram 15, cram 222, vsram 755, regs 423 equal
shift -1: fb 154, ram 3, vram 16, cram 224, vsram 755, regs 434 equal
```

Neither is better than shift 0, so the divergence is not a one-frame start-up skew.

There *is* a large constant start-up skew, though, and it is visible in the early RAM
sequence (rig frame -> first reference frame with the same RAM hash):

```
rig 3  -> ref 156      (DPI 153)
rig 6  -> ref 159      (153)
rig 11 -> ref 164      (153)
rig 14 -> ref 167      (153)
rig 15 -> ref 168      (153)
```

The reference spends the first ~153 frames in the 16-bit ROM checksum loop at `$358`,
while the rig is already through RAM init. After that the two runs are not merely shifted:
the rig skipped the boot init block (see below), so its game state is genuinely different
and no single shift matches more than a handful of frames (best shift over 0..399 in the
first 600 frames is 153 with only 12 equal `ram` frames; after frame 600 no shift produces
an exact `ram` match at all).

Contact sheets (same `--every 120`, so the frame numbers line up):

- rig: `build/rig/level1/sheet.png`
- reference: `build/ref/level1/sheet_cmp.png`

Both show the Sega logo, the intro story text, the Ristar title with "GAME START" and the
first level. They differ in ordering and in the background of some intro screens (see
Suspected causes).

## First divergences

For `level1` the first differing frame per column is:

| column | first diff |
|--------|-----------|
| regs   | 0 |
| ram    | 3 |
| vram   | 16 |
| vsram  | 66 |
| cram   | 69 |
| fb     | 75 |

`idle` has the same first diffs except `fb` (75) and no `cram` diff until later
(`cram` first diff is 69 there too).

All of them are the same split seen from different angles. At frame 3 the reference is
still in the ROM checksum loop (`pc=00035A`); the rig is past RAM clear (`pc=000452`) and
has not written a single VDP register. The `ram` diff is just the rig having executed the
`move.l #$696E6974,$FFE0` / table-init block that the reference has not reached yet.

### ram, frame 3

```
$ ./dev -- python3 tools/diff_state.py \
    build/diag/rigdiv_ref/state/000003.bin build/diag/rigdiv_rig/state/000003.bin --limit 40
ram: 53 differing bytes
  0xfffe00: 00 != 02
  0xfffe06: 00 != 20
  0xfffe07: 00 != ff
  0xfffe0a: 00 != 20
  0xfffe0b: 00 != ff
  0xfffe10: 00 != 20
  0xfffe11: 00 != ff
  0xfffe3e: 00 != 27
  0xfffe3f: 00 != 10
  0xfffecd: 00 != 3c
  0xfffefd: 00 != 01
  0xfffefe: 00 != a5
  0xffff02: 00 != 8c
  0xffff03: 00 != a0
  0xffff0e: 00 != 8c
  0xffff0f: 00 != a0
vram: 0 differing bytes
cram: 0 differing bytes
vsram: 0 differing bytes
regs: 14 differing bytes
  0x0000: 04 != 00
  0x0001: 04 != 00
  0x0002: 30 != 00
  0x0003: 3c != 00
  0x0004: 07 != 00
  0x0005: 6c != 00
  0x000a: ff != 00
  0x000c: 81 != 00
  0x000d: 37 != 00
  0x000f: 02 != 00
  0x0010: 01 != 00
  0x0015: ff != 00
  0x0016: ff != 00
  0x0017: 80 != 00
cpu: 16 differing bytes
  d7: 00000000 != 00002d97
  a1: 00000000 != 00ff47a0
  pc: 0000035a != 00000452
  sr: 00002719 != 00002704
```

Note `regs`: the reference's VDP register file has been programmed by the game's init
block (`$23E-$248`); the rig's is still all zero because the rig never executed it.

### vram, frame 16

```
$ ./dev -- python3 tools/diff_state.py \
    build/diag/rigdiv_ref/state/000016.bin build/diag/rigdiv_rig/state/000016.bin --limit 40
ram: 166 differing bytes
  0xffae10: 00 != 01
  0xffe00e: 00 != 40
  0xffea01: 00 != 54
  0xffea44: 00 != 80
  0xffea45: 00 != 14
  0xffea46: 00 != 81
  0xffea47: 00 != 64
  0xffea4c: 00 != 84
  0xffea4d: 00 != 07
  0xffea4e: 00 != 85
  0xffea4f: 00 != 54
vram: 480 differing bytes
  0x0020: 00 != 11
  0x0021: 00 != 11
  0x0022: 00 != 11
  0x0040: 00 != 22
  0x0041: 00 != 22
  0x0042: 00 != 22
cram: 0 differing bytes
vsram: 0 differing bytes
regs: 10 differing bytes
  0x0000: 04 != 14
  0x0001: 04 != 64
  0x0003: 3c != 2c
  0x0005: 6c != 54
  0x000a: ff != 6f
  0x000d: 37 != 2b
  0x0015: ff != c0
  0x0016: ff != f7
  0x0017: 80 != 7f
cpu: 35 differing bytes
  d0: 00005c64 != ffff0400
  a0: 0002d5f2 != 00a01fea
  a1: 00000000 != ffffea6a
  a5: 00000000 != 00c00000
  a6: 00000000 != 00c00004
  a7: 00fffe00 != 00fffde8
  pc: 00000358 != 000048fc
  sr: 00002700 != 00002704
```

Again the reference is inside the checksum loop (`pc=000358`); the rig is running the
game (`pc=00048FC`) and has already put tile data into VRAM.

### cram, frame 69

```
$ ./dev -- python3 tools/diff_state.py \
    build/diag/rigdiv_ref/state/000069.bin build/diag/rigdiv_rig/state/000069.bin --limit 40
ram: 9014 differing bytes
  0xff0000: 00 != 80
  0xff0001: 00 != 05
  0xff0002: 00 != 80
  0xff0003: 00 != 05
  0xff0010: 00 != 80
  0xff0011: 00 != 05
vram: 24305 differing bytes
  0x0020: 00 != 11
  0x0021: 00 != 11
  0x0022: 00 != 11
  0x0040: 00 != 22
  0x0041: 00 != 22
cram: 35 differing bytes
  0x0002: 00 != 02
  0x0003: 00 != 22
  0x0014: 00 != 02
  0x0015: 00 != 22
  0x0016: 00 != 02
  0x0017: 00 != 22
  0x0042: 00 != 02
  0x0043: 00 != 22
  0x004b: 00 != 20
  0x004e: 00 != 02
  0x004f: 00 != 22
vsram: 2 differing bytes
  0x0001: 00 != 20
  0x0003: 00 != 18
regs: 10 differing bytes
  0x0000: 04 != 14
  0x0001: 04 != 64
  0x0003: 3c != 2c
  0x0005: 6c != 54
  0x000a: ff != 6f
  0x000b: 00 != 03
  0x000d: 37 != 2b
  0x0015: ff != 00
  0x0016: ff != fd
  0x0017: 80 != 7f
cpu: 44 differing bytes
  a1: 00000000 != 0008deca
  a5: 00000000 != ffffdfac
  a6: 00000000 != ffffca60
  pc: 00000358 != 00006c70
  sr: 00002713 != 00002000
```

Same story: the reference has still not left the checksum loop at frame 69; the rig is
much further into the game.

## Stuck / unsupported

Nothing. Both runs keep changing until the last frame (`fb` last change at 3599 in both),
no `RIG: unsupported opcode`, no `m68k_trap`, no stuck loop. `RIG_DEBUG=1` (prints the
Musashi PC at every frame boundary) was not needed for a hang but was used to confirm the
early path: frame 1 and 2 both at `pc=0003A4` inside the 64 KiB RAM clear at `$396-$3A4`,
then `pc=000452` at frame 3.

## Suspected causes (guesses, not fixed - reported only)

1. **`src/platform/io.c` - primary suspect.** `io_chip_read8()` handles only I/O offsets
   `0x00`, `0x01`, `0x02`, `0x04`, `0x05`; every other offset returns `0xFF`. The 68k
   side decodes the controller-port registers as `(addr >> 1) & 0x0F`, so both
   `$A1000C` and `$A1000D` are offset `6`. Genesis Plus GX keeps an `io_reg[6]` and
   returns `0x00` there at reset. The game's boot code reads them:
   - `$214 tst.w $A1000C` - reference reads `0000` and falls into the full init block
     (`$216-$2C2`: writes all 24 VDP registers, uploads the Z80 program, resets the Z80).
     The rig reads `FFFF`, takes `bne $292`, and **skips the entire init block**, then
     goes straight to the VDP status wait at `$300` and the RAM clear at `$396`.
   - `$334 btst #6,$A1000D` - reference reads `00` and runs the 16-bit ROM checksum
     (`$338-$36A`, which is what keeps the reference busy for ~153 frames). The rig reads
     `FF`, takes the branch to `$43A`, and skips the checksum via the "already init"
     path. This alone explains the constant ~153-frame start-up skew.
   Both wrong branches come from the same missing I/O register file. This is the first
   thing to fix before any later comparison is meaningful.

2. **`src/platform/vdp_io.c` - `vdp_reset()` memsets the whole `vdp` struct**, so
   `vdp.reg[0..23]` are all zero after reset. The reference's register file is also
   zeroed by VDP reset, but the game programs it in the init block that (1) makes the rig
   skip; that is why the `regs` column differs from frame 0 and why the rig's `regs` are
   all zero at frame 3 while the reference's are `04 04 30 3c 07 6c ...`. Likely a
   consequence of (1) rather than a second bug, but worth re-checking once (1) is fixed,
   together with any hardware-reset defaults.

3. **`src/platform/vdp_io.c` / `vdp_render.c` - possible palette/tilemap issue** for some
   intro screens. On the contact sheets the "4 EVIL GIANTS..." story screen shows a
   purple space background in the rig and green terrain in the reference, while the Ristar
   title screen is pixel-identical (rig frame 2640 has exactly the `fb` hash of reference
   frame 862). That pattern means the renderer and the timing can agree for some screens,
   so this is probably a VRAM/CRAM or plane-selection difference for particular screens,
   not a broken renderer. It may also disappear once (1) is fixed, because the skipped
   init also loads VRAM/palette data.

4. **Not a platform bug, but worth knowing when reading hashes:** the rig and the
   translated game use the same per-opcode cycle table (`--cycles
   build/oracle/musashi_cycles.bin`), while `refemu` uses Genesis Plus GX's own 68000
   cycle accounting. A few cycles per instruction difference is enough to change the
   exact frame on which a VDP event lands, so even a correct platform layer will not give
   identical per-frame hashes for every frame without a start-up phase lock.
