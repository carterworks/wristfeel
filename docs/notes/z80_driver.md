# The Z80 sound driver: where it is, what it does, what the platform needs

Scope: prepares the sound milestone. Everything below was measured on this tree
(commit state of 2026-12-09, `build/gen` from the integrator's build). The image,
the trace logs and every script are under `build/diag/z80/` and are not committed.
Nothing from the ROM is reproduced here beyond addresses, sizes, checksums and at most
three quoted instructions.

Files read for this note: `src/platform/io.c`, `run.c`, `sched.c`, `bus.h`, `m68k.h`,
`platform.h`, `backend_sdl.c`, `src/game/ram_trampoline.c`, `mk/game.mk`, `mk/ramcode.mk`,
`oracle/refemu/main.c`, `oracle/rig/main.c`, `tools/m68k/decode.py`, `tools/ramcode.py`,
`docs/hw/platform_spec.md`, `docs/notes/ram_code*.md`, `db/ramcode.txt`.
No file under `$GPGX_SRC` was read (the reference emulator was not run differently; only
our own frontend `oracle/refemu/main.c` was read, which is project code).

## 0. How the evidence was obtained

The run snapshots do **not** contain Z80 RAM: `fill_snapshot()` in `src/platform/run.c`
copies work RAM, VRAM, CRAM, VSRAM, VDP registers and 68000 registers only, and
`oracle/rig/main.c` has the same layout, so neither can answer questions about Z80 RAM.
`oracle/refemu/main.c` has no option that dumps Z80 RAM, the YM register file or
an audio stream (it calls `audio_update()` and discards the buffer).

Therefore a throwaway diagnostic binary was linked from the *game's own objects*
(`build/game-obj/gen/*.o`, `build/game-obj/src/{game,platform}/*.o` minus `main.o`,
`backend_headless.o` and `io.o`) plus a generated copy of `io.c`
(`build/diag/z80/io_traced.c`, produced by `gen_traced.py`: one logging call added in
`z80_write8`/`z80_read8`, one in the `default:` branches for the non-RAM part of the
Z80 area) and a diagnostic `main`/backend that dumps Z80 RAM, a per-frame hash, and
every write with frame, cycle, 68000 PC, address and value. The shipped `src/` is
unchanged. Build line (all under `./dev -- bash -c`):

    clang -O2 -Isrc/platform -Ibuild/gen -Ibuild/diag/z80 -c .../io_traced.c
    clang -O2 -Isrc/platform -Ibuild/gen -c .../main_diag.c
    clang -o build/diag/z80/diag main_diag.o io_traced.o <all gen objects> \
          ram_trampoline.o bus.o m68k_rt.o run.o sched.o vdp_io.o vdp_render.o

Runs used:

    ./dev -- build/diag/z80/diag --movie movies/idle.txt   --frames 3000 --trace
    ./dev -- build/diag/z80/diag --movie movies/level1.txt --frames 900  --trace

Static side: `build/diag/z80/find_z80_refs.py` (decode every analysed 68000 instruction,
report operands in `0xA0xxxx`), `ctx.py` (linear decode around an address),
`cov.py` (executed bytes from `build/ref/*/coverage.bin`), `z80.py` +
`scan.py` (own Z80 decoder, recursive descent over the driver image),
`compare_image.py`, `stats.py`.

Two limits of this method are stated up front because they colour several answers:
the Z80 never runs in this platform, so only *68000* writes into Z80 RAM are seen; and
the translated game traps during `level1` at frame 798 (see §9), so the level-1
observation window ends there.

## 1. Where the driver is and how it gets into Z80 RAM

Boot chain, all found statically and confirmed by executed-byte coverage in both movies:

| step | address | what it does |
|---|---|---|
| sound system init | `0x0004BC` (`bsr`) calls `0x006350` | first call of the sound module during boot |
| sound init | `0x006350` | bus request, Z80 reset pulse, clear Z80 RAM, then `jsr 0x00C8014` (sound command 0) |
| command dispatch | `0x00C8014` | three entries, `bra.w` to `0xC979A` (0), `0xC867E` (1), `0xC981C` (2) |
| driver loader | `0x00C979A` | the actual upload |
| mailbox init | `0x00C9702` | writes the two 10-byte command slots and the kick byte |

Support routines in the boot area, all reached in both movies:

- `0x0063D2` requests the Z80 bus: `move.w #$100,$A11100` then polls bit 0 of the same
  address up to 16 times (`dbeq`).
- `0x0063F8` releases it (`move.w #0,$A11100`).
- `0x006402` pulses Z80 reset: writes 0 to `$A11200`, three `bsr`-to-`rts` delays, then
  `move.w #$100,$A11200`.
- `0x0064DA` clears the 8 KiB: 8192 iterations of "write 0, read back, retry up to 16
  times" (`move.b #0,(a0)`, `tst.b (a0)`, `dbeq`).
- `0x00641A` is a general verified transfer (d0 = count-1, d1 = Z80-RAM offset,
  d2 = bank bitmap, a0 = source; each byte written, read back and retried). **It is
  dead code in both movies**: coverage of `0x00641A` and of its only caller `0x00636C`
  is 0. `0x00636C` would have uploaded a different blob from `0x10C86`, which does not
  look like Z80 code and is not reached; treat it as leftover.

The loader at `0xC979A` does not use any decompressor:

1. `move.w #$100,$A11200` (hold reset), `move.w #$100,$A11100` (request bus), wait.
2. copy 0x2DC bytes from ROM `0x0CC599` to `0x00A00000` (732 bytes, `move.b (a0)+,(a1)+`).
3. copy 0x137F bytes from ROM `0x0CC875` to `0x00A002DC` (4991 bytes).
4. `move.w #0,$A11200`, ten `nop`s, `move.w #$100,$A11200`, `move.w #0,$A11100`.
5. `0xC9702`: bus gate, `move.b #$80,$A01FFE`, then `0x80` at `0x1FF5` with zeros at
   `0x1FF4/0x1FF9/0x1FFA`, and `0x80` at `0x1FEB` with zeros at `0x1FEA/0x1FEF/0x1FF0`,
   then release bus.

The two source ranges are adjacent, so the uploaded image is one contiguous ROM region:

| item | value |
|---|---|
| ROM range of the image | `0x0CC599..0x0CDBF3` |
| size | 5723 bytes (`0x165B`) |
| stored raw or compressed | **raw** (byte-for-byte copy with read-back verify) |
| first copy | code, 732 bytes (`0x0000-0x02DB` in Z80 RAM) |
| second copy | data, 4991 bytes (`0x02DC-0x165A`) |
| SHA-1 of the 5723-byte image | `fef63d6eeb80a73f8d86b6070bc461b44b10d071` |
| SHA-1 of the whole 8 KiB Z80 RAM as loaded (frame 3000, idle) | `58a9c47f6b69cb0dbf940e7583fedb3e766edad5` |

Verification: Z80 RAM in the running game equals ROM `0x0CC599..0x0CDBF3` byte for byte
over all 5723 bytes (`compare_image.py`: `equal over 0x0000..0x165a: True`). The only
writes outside that range are the mailbox bytes from `0xC9702` (`0x1FEA-0x1FF0`,
`0x1FF4-0x1FFA`, `0x1FFE`), of which three are nonzero (`0x1FEB`, `0x1FF5`, `0x1FFE`
receive `0x80`). The 256-byte prefix occurs exactly once in the ROM, at `0x0CC599`.

Unrelated to the driver: at **frame 0** the Sega boot code at `0x000256` writes a
38-byte Z80 program (`moveq #$25,d2` / `move.b (a5)+,(a0)+` / `dbf`) into `0xA00000`.
Its source is `0x0002CA`, unique in the ROM. It is the standard Sega "clear Z80 RAM"
stub (`di`, `ld sp,$1FEA`, `ldir` over `0x26..0x1FD9`). Our platform stores it and
never executes it. It is not part of the sound driver.

## 2. Is the image stable, and what does the 68000 write during play?

Loaded once, never rewritten. From the 3000-frame idle run and the 798-frame level-1
run, writes into Z80 RAM by instruction:

| 68000 PC | what | count | frames |
|---|---|---|---|
| `0x000256` | boot clear-RAM stub (38 bytes) | 38 | 0 |
| `0x0064E6` | clear all 8 KiB (one `move.b` per byte) | 8192 | 164-167 |
| `0x0C97C8` | code copy (732 bytes) | 732 | 167 |
| `0x0C97DE` | data copy (4991 bytes) | 4991 | 167-168 |
| `0x0C9706..0x0C9744` | mailbox init (8 slot bytes + kick), 9 per call | 54 | level 1: 168, 171, 222, 223, 414, 796; idle: 168, 171, 222, 223, 414, 2573 |
| `0x0C87CE..0x0C8806` | one 10-byte record into slot A `0x1FEA` | 11 | 414, 798 (level 1); 414 (idle) |
| `0x0C89B8..0x0C89F0` | one 10-byte record into either slot | 11 | 796 (level 1); 142 records in frames 803-2574 (idle: 89 into slot A, 53 into slot B) |

Total logged Z80-RAM writes for the boot, both movies: 14007 (8192 clear + 732 code +
4991 data + 38 boot stub + 54 mailbox init). After that every command record costs 11
bytes. Idle: 15580 writes over 3000 frames (14007 + 1 record + 142 records); level 1:
14040 over 798 frames (14007 + 3 records).
No dropped writes: every access in `0xA00000..0xA0FFFF` happened while the 68000 held
the bus (`io.c` requires `zstate == 3`), so the counts are complete for the 68000 side.

Ranges, with a reading of what each is for:

| range | who writes | meaning |
|---|---|---|
| `0x0000-0x165A` | loader only (frames 164-168) | driver code and its data, never touched again |
| `0x1FEA-0x1FF3` | game, 10 bytes at a time | command slot A (record) |
| `0x1FF4-0x1FFD` | game, 10 bytes at a time | command slot B (record) |
| `0x1FFE` | game writes `0x80`; driver writes 0 | "wake up / accept command" flag |
| `0x1FFF` | driver only | driver busy flag (mutual exclusion for the YM); the 8 KiB clear also passes over it once at frame 167 |
| everything else | nobody after boot | - |

Record layout, read off `0xC87B6` (a sender that always uses slot A) and `0xC8992`
(the shared sender: it loads `a1 = 0xA01FF4` and, when bit 0 of `(1,a5)` is set, does
`suba.w #$A,a1` to reach `0x1FEA`, so one code path serves both slots): the game writes
`0x1FFE = 0x80` first, then offset 1, 0, 2, 4, 3, 6, 5, 9, 8, 7 of the slot, sourcing the
bytes from a per-sound structure and from the descriptor table at `0x0CC100`. Offset 1
always has bit 7 set (`0x80`, `0x82`, `0x84` seen). Offsets 3/4 receive a 16-bit pointer
with bit 15 forced on (`0x8000-0xFFFF`, the banked window); offsets 7/8/9 receive a
24-bit quantity. Offsets 5/6 receive a second 16-bit value. So a record is a "start a
playback stream at this banked ROM address, for this length/rate" order, one per slot.

The 142 idle records at frames 803-2574 are the game triggering samples/voices (89 into
slot A, 53 into slot B); the single record at 414 in both movies is the first one after
the driver load.

**The 68000 also programs the YM2612 directly, and this is the important part.**
While holding the Z80 bus it writes `0xA04000..0xA04003` (Z80-space `0x4000..0x4003`),
which on the hardware is the YM2612. Measured, from the diagnostic's `WRIO`/`RDIO` lines:

| movie | window | port-0 writes | port-1 writes | status reads of `0xA04000` |
|---|---|---|---|---|
| idle | 0-899 | 1667 | 951 | 5236 |
| level 1 | 0-798 | 3372 | 2030 | 5402 |

Every write is `wait for bit 7`, write register number to `0xA04000` (`0xA04002`),
`nop`, `wait`, write data to `0xA04001` (`0xA04003`); the helpers are `0xC998C` (port 0)
and `0xC99B2` (port 1), reached from the sequencer code that starts at `0xC9A00`
(it walks 5 channel structures of `0x34` bytes). Register numbers written by the 68000:
`0x27` (timer control, always data 0), `0x28` (key on/off, 147 times in 900 idle frames),
`0x2B` (DAC enable: `0x80` then `0x00`), `0x30-0x9F` (operator parameters / patch load),
`0xA0-0xA6` (channel frequency low/high for both ports), `0xB0-0xB6` (feedback,
algorithm, stereo). No `0x22` (LFO) and no `0x24/0x25/0x26` (timer period) writes.

So the music is sequenced by the **68000**, not by the Z80 driver. 5402 register writes
in 632 frames of level 1 is about 8.5 per frame, the shape of a 60 Hz tracker.

Consequence for the current tree: `io.c` has no YM at all. `z80_write8` ignores the
`case 2/3` addresses and `z80_read8` returns `0x00` for the first four bytes, so
**every one of those 5402 music writes per level-1 run is silently dropped**. That is
the direct cause of the silence for the FM side, independently of the missing Z80.

## 3. Which driver family is it?

Observations from the image (own decoder, `scan.py`, full listing in
`build/diag/z80/driver_listing.txt`, not committed):

- `0x0000`: three `di`s as a pad, then `ld sp,$1FEA`; clears `0x1FEA-0x1FFF` and waits
  for `0x1FFE` to become nonzero. Classic "Z80 driver entry stub".
- `0x0038`: a full work loop (`ld ix,$1FF4`, `call` into two per-slot routines, then
  `exx`, `ld ix,$1FEA`, ...). It is the RST 38 vector **and** the fall-through
  continuation of the init path (`0x0030-0x0037` clears `0x1FFF` and `0x1FFE`, and
  `0x0038` follows). The image contains **no `ei` and no `im` instruction**: after the
  boot stub's `di` the driver is never interrupted; it is polled. The `0x38` entry only
  matters if something enables interrupts later.
- YM resident only in `0x4000`/`0x4001` form; busy wait is `bit 7,(hl)` in a two
  instruction loop, and init does `reg 0x2B = 0x80` (DAC on). Register numbers for
  runtime writes arrive through `ld (hl),n` instructions whose operand bytes are
  **patched by the driver itself** (`0x0274`, `0x02A8` write the rotated contents of
  `0x1FF6` / `0x1FEC` into `0x006E..0x007A`, `0x0087..0x0093`, `0x0117..0x0123`,
  `0x0171..0x017D`). Self-modifying code, inside the code region.
- Bank register: `0x0260` writes nine bytes to `0x6000` (`ld hl,$6000` at `0x004D`).
- Three near-identical copies of the streaming loop (`0x0064-0x00B9`, `0x00F4-0x0149`,
  `0x0167-0x01BC`), one per mode/slot.
- 732 bytes of code in total, no sequence, pattern, note or tempo tables anywhere in
  the image, no PSG access at all (`0x7F11` never appears; there is not a single
  `in`/`out` instruction in the code), and no `jp (hl)`.
- The 4991 bytes behind the code behave like signed 8-bit PCM, not like code: no static
  path reaches them, entropy 6.72 bits/byte, mean 0x7F, 46 % of bytes inside
  `0x60..0xA0`, and the last 100 bytes are a flat run of `0x7F/0x80/0x81`
  (silence). The descriptor targets in ROM look the same (smooth waveforms,
  median sample-to-sample step 4-23).
- No text at all: the image contains no version, copyright or "SMPS" string, and no
  alphanumeric run longer than the stray letter runs inside the sample bytes.

Reading: this is a Sega first-party style **PCM/DAC playback driver**, not an SMPS Z80
sequencer. The structural marks of the family are all there (entry stub, RST 38 handler,
YM busy waits, bank register, 10-byte mailbox at the top of RAM, 68000-side sequencer
writing the YM), but the musical intelligence lives in the 68000 module at
`0xC8000-0xC9FFF`. Probable, not proven: the identification rests on structure, not on a
name.

## 4. How the driver gets its data: the banked window

Yes, it reads the 68000 ROM through the Z80's `0x8000-0xFFFF` window:

- `0x022C` is the window stepper: it loads `bc = 0x8000`, tests the 16-bit value at
  `(ix+7)/(ix+8)`, and when it underflows it subtracts `0x80` from the high byte and
  `0` from the low byte - i.e. it steps a 23-bit pointer by `0x8000` (one bank).
- `0x0260` writes derived bytes to `0x6000` (the bank register) every time the handler
  runs; `0x004D` loads `hl = 0x6000` just for this.
- The records the game sends carry the address already split into "bank byte" and
  "window pointer with bit 15 set": `0xC8758..0xC87B2` computes the bank byte as
  "high word of the 32-bit address, rotated", sets `0x8000` on the low word, and
  stores both.

The ROM regions involved can be named from the descriptor table the game indexes:
`0x0CC100..0x0CC4AF` holds 59 records of 16 bytes (`lea $CC100 / subq #1 / *16` at
`0xC875C`), each = 32-bit address, 32-bit length, zero, zero. Decoded with the same
transform the 68000 applies:

| item | value |
|---|---|
| descriptors | 59, 16 bytes each, `0x0CC100-0x0CC4AF` |
| total sample bytes | 248682 (`0x3CB6A`) |
| ROM range covered | `0x0DDB7A..0x11A6E4` |
| Z80 bank numbers (address >> 15) | `0x1B..0x23` |
| bank byte the 68000 puts in the record | address >> 15, OR `0x80` (e.g. `0x9B`) |

The data at those addresses is PCM (see §3), not music. So in this game the banked
window exists to stream ~250 KiB of samples to the DAC; the FM music arrives complete
from the 68000 over the YM ports and never passes through the Z80.

What I could not observe: the *actual* values the driver writes to `0x6000` at run time,
because the Z80 does not execute here. They are derivable from the record fields (§2)
and from the descriptor table (§4), which is enough for a first implementation, but not
an independent check. `refemu` needs a Z80 trace or a Z80 RAM dump for that (§8, step 6).

## 5. Size and character of the job

Own recursive-descent scan (`scan.py`) from the two entry points `0x0000` and `0x0038`:

| item | value |
|---|---|
| image | 5723 bytes |
| code | 732 bytes, one contiguous range `0x0000-0x02DB`, 100 % reached |
| instructions | 360 |
| data | 4991 bytes (`0x02DC-0x165A`), no static path reaches it |
| `jp (hl)` / `jp (ix)` / `jp (iy)` | 0 |
| undocumented opcodes | 0 (no `SLL`, no `IXH/IXL`, no `ED 70/71`) |
| `in`/`out` instructions | 0 (all I/O is memory-mapped) |
| self-modifying writes | 2 routines (`0x0274`, `0x02A8`) patching 28 operand bytes in 4 blocks |
| `call`/`ret` sites | 13 calls, 8 returns |

Timing sensitivity: high, in the places that matter.

- Two busy-wait loops on the YM status port (`bit 7,(hl)` / `jr nz`, and
  `ld a,(0x4000)` / `or a` / `jp m`). If the modelled YM never reports busy they fall
  through, which is what the 68000 side relies on too.
- A 3-iteration delay loop (`ld a,3` / `dec a` / `jr nz`) after each YM write, plus
  `nop`s - a hand-tuned settling delay.
- The streaming loops are the DAC sample clock: the pitch of a played sample is the
  iteration time of `0x0064-0x00B9` (read a byte, patch, nine `ld (hl),n`, YM handshake,
  delay, test `0x1FFE`, branch). It is not a timer-driven rate; it is cycle-count
  driven. Getting it wrong changes the pitch of every sample, and no amount of
  register-file comparison will catch it.

Consequence for the plan: the decoder and the translation are small (732 bytes, 360
instructions, no computed jumps), but cycle accounting for the DAC loop is a real
sub-project. It also means a naive "run the Z80 for one frame in one go" is acceptable
for FM register effects and wrong for sample pitch.

## 6. What the platform layer needs

1. **YM2612 register file and address latches, reachable from both CPUs.**
   The 68000 side is `0xA04000-0xA04003` (port 0 and port 1, each an address latch and a
   data register). The Z80 side is `0x4000-0x4003`, the same latches. Currently
   `io.c` ignores the 68000 side and returns `0x00` on reads, which loses the entire
   music. Two separate latches (port 0, port 1) is what the hardware has; the game uses
   both (1667 writes port 0, 951 port 1 in 900 idle frames).
2. **Status byte.** Bit 7 = busy is polled after every write and before every write
   (5236 reads in 900 frames). The game never enables the timers (`0x27` is written
   only with data 0, and `0x24-0x26` are never written), so timer A/B emulation is not
   needed *for this game* - but the status byte must exist and must be able to say
   "not busy". A constant "not busy" is behaviourally correct here.
3. **DAC.** `0x2A` (data) and `0x2B` (enable/shift). The 68000 writes `0x2B` (`0x80`,
   then `0x00`); the Z80 driver streams `0x2A` at its own cycle rate.
4. **PSG (SN76489).** Not used by this game in either movie, and not referenced
   anywhere in the ROM (`0xA07F10`/`0xA07F11` never appear; the driver has no
   `0x7F11` reference and no `out` instruction). It can be left out of the first
   milestone with that as the stated reason; the platform spec already describes it for
   completeness.
5. **Z80 interrupt: not needed.** The image contains no `ei` and no `im`; the boot stub
   leaves the CPU in `di` / IM 1, and the driver's work loop at `0x38` is reached by
   fall-through after a kick. So the platform runs the driver as a **polled cooperative
   task**, not from an interrupt. If a later driver revision does enable interrupts, the
   vector at `0x38` is already the right code, so IM 1 plus a frame interrupt would be
   enough - but nothing in this image asks for it.
6. **Bus request/reset.** Already specified in `docs/hw/platform_spec.md` §6.4 and
   implemented in `io.c` (including the 7 mclk per byte cost and the mirroring). No
   change needed; the semantics are exercised heavily at frames 164-168 (14007 accesses).
7. **Bank register `0x6000`.** Written by the Z80 only; it selects the 32 KiB ROM bank
   mapped at `0x8000-0xFFFF`. Must be modelled as a 9-bit register next to the Z80 bus,
   not as part of the 8 KiB RAM.
8. **Coupling between the CPUs.** Loose, with one important exception:
   - the 68000 polls Z80 RAM `0x1FFF` (the driver's busy flag) before opening the bus
     to write Z80 RAM: 1295 polls in 900 idle frames, via `0xC99D0`, which requests the
     bus, checks the flag, releases and retries. With no Z80 the flag is always 0, so
     the 68000 never waits.
   - the 68000 kicks `0x1FFE = 0x80` to wake the driver.
   - nothing else couples them. The 68000 never waits for playback to finish, and it
     writes the YM itself.
   This is also the most plausible cause of the first work-RAM divergence from the
   reference at frame 168 (`docs/notes/platform_fixes.md`): from that frame on the
   reference's 68000 sees a driver that is running and setting `0x1FFF`; ours sees a
   constant 0 and therefore never takes the wait path, so its cycle budget and its
   polling count differ. Hypothesis, not proven.
9. **Scheduling granularity.** Z80 and 68000 share no memory except the 8 KiB window and
   the YM; the driver is polled (§6.5), so it never blocks on the 68000, and the only
   cycle-level requirement is the DAC loop. A first implementation can run the Z80 in
   one slice per scanline (488 Z80 cycles per line, from 3420 mclk / 7) inside
   `hw_sync`, which keeps the game loop unchanged and gives ~262 slices per frame. That
   is enough for the DAC loop to be within a line of the hardware rate, and exact enough
   that a later cycle-accurate version is a refinement rather than a rewrite.

## 7. Synthesis options and licences (from general knowledge, unverified here)

I did not fetch or read any of these; licences must be checked before use.

| option | licence (as I recall) | note |
|---|---|---|
| ymfm (Aaron Giles) | BSD-3-Clause | YM2612/YM3438 plus others, C++, cycle-ish accurate, the usual permissive pick |
| Nuked-OPN2 (nukeykt) | LGPL-2.1 | very accurate, well tested against hardware recordings; copyleft, so it needs relink rights or isolation |
| MAME `ym2612`/`fm.cpp` | MAME licence (BSD-3-Clause for most files since the relicensing; verify) | large, C++, needs only a small shim |
| Genesis Plus GX core (in this repo's oracle) | non-commercial, modifications must be published | **unusable in the game**, as the status doc already says |
| BlastEm / Exodus cores | GPL | unusable for a non-GPL game |
| own YM2612 | project code | 6 channels x 4 operators, envelopes, LFO, feedback, DAC, timers; months, and a bit-exact result is unlikely |
| SN76489 | n/a | not needed for this game (§6.4); if ever needed, ~150 lines of our own (3 square + noise, 15-bit LFSR, 4-bit attenuation) |

Two honest options for the milestone, and the owner has to pick:

- **A: vendor ymfm** (BSD-3, attribution kept, single dependency, testable against the
  reference's register state and audio). Fastest route to real music.
- **B: write our own YM2612.** Consistent with "ship silent rather than use a
  third-party core" (docs/STATUS.md §13), but it is the largest single item in the
  milestone and will not match the reference sample for sample.

I recommend A, with the register-file comparison (§8) as the acceptance test so the
licence choice does not become the correctness argument.

## 8. Proposed plan for the sound milestone

Ordered so that every step has a check that fails loudly, and so that the Z80 work is
not blocked on synthesis or vice versa.

**Step 1. YM register file and the 68000 path (no Z80, no synthesis).**
Add the YM state to the platform: two address latches, 512-byte register array
(0x00-0x1FF shared across ports), status byte with bit 7, DAC registers. Route
`0xA04000-0xA04003` from `io.c` into it and give `build/ristar-headless` an option
`--ym-log FILE` writing `frame cycle port reg value` per write.
*Check:* `./dev` target that runs the level-1 movie and counts writes; must report the
same numbers as this note's table (5402 writes in frames 0-798, 3372 on port 0,
2030 on port 1, no writes before frame 168), and the same from `idle` (2618 in 900).
This proves the plumbing and is independent of any sound core. It is also the check
that would have caught the current silent-drop bug.

**Step 2. Z80 decoder and differential tests against a Z80 oracle.**
The repo has no Z80 oracle. Two ways: write a small Z80 core under `oracle/` (test-only,
allowed: "a reference emulator and a 68000 core used ONLY by tests"), or vendor a
permissive Z80 core into `oracle/`. Then a `check-z80-decode`/`difftest` in the style of
the 68000 one: every opcode/length pair, then random state differential tests on the
opcodes the 360-instruction image actually uses, plus every prefix.
*Check:* `PASS: check-z80-decode opcodes=... mismatches=0` and a difftest with
`cases=N failed=0`. Decoder correctness is provable before any translation exists, the
same way `check-decode`/`difftest` prove the 68000 side.

**Step 3. Put the driver image in the tree as a checked build product.**
`db/z80driver.txt` with `source destination size name` (source `0x0CC599`, size 5723),
a `tools/z80driver.py` that extracts it, and a `check-z80-image` that compares the
extracted bytes with the reference emulator's Z80 RAM (this is where the missing
`--z80-ram-dir` option comes in, see step 6). The image stays under `build/`, never
committed. This mirrors `db/ramcode.txt` + `check-ramcode` exactly, including the
"one dump, `equal=yes`" shape.
*Check:* `PASS: check-z80-image size=5723 equal=yes` plus the SHA-1 recorded in this note.

**Step 4. Static translation of the image.**
Translate the 732-byte code region into C as a new segment with the same discipline as
the `0xFF9000` block: one C function per entry (`0x0000`, `0x0038`), a generated jump
table for the 13 call sites, a cheap guard at the two entries (the existing
`ram_FFEA70` guard costs a `memcmp` per call - review F9 - so guard the image hash once
at load and the entry bytes at entry, and keep the cost bounded). Translation is
straightforward because of §5: no computed jumps, no undocumented opcodes, 360
instructions.
*Check:* translate + compile with 0 warnings, and a unit test that runs the translated
`0x0038` handler against the Z80 oracle from a captured state and compares Z80 RAM and
the YM register file. This is the 68000 difftest pattern applied to one function.

**Step 5. Scheduling and the mailbox.**
Run the translated driver as a polled task in Z80-cycle slices at the existing
scanline boundaries: entry `0x0000` once at reset (after the image is loaded and the
bus is released), then entry `0x0038` whenever it is runnable, with the Z80 stalled
while the 68000 holds the bus and resumed when the kick byte `0x1FFE` is set. Keep
`0x1FFF` semantics: the driver sets it around YM accesses, the 68000's `0xC99D0` gate
polls it, and holding the bus must stall the Z80.
*Check:* in a headless run, the sequence of Z80-RAM writes by the 68000 (address,
value, frame) must equal the trace in this note for frames 0-798 of level 1, and the
68000 must take the same number of `0x1FFF` polls as the reference (a new refemu
counter, or the same trace run through the rig). Any divergence points at the
handshake, not at the audio.

**Step 6. Make the reference emulator able to witness the sound side.**
`oracle/refemu/main.c` currently has no such option. Needed additions (frontend only,
no GPGX source changes):
`--z80-ram-dir DIR --z80-ram-every K` (dump 8 KiB of Z80 RAM every K frames, same
big-endian convention as the other dumps) and `--ym-dump DIR --ym-every K` (dump the
emulated YM register array at frame boundaries). If GPGX does not expose the register
array as a plain symbol, a `--ym-log` that hooks `ym2612_write` is the fallback.
*Check:* the dumps exist and the frame-0 Z80 RAM equals the image extracted in step 3
(then the driver image claim is proved against the reference, not just against our own
platform mirror).

**Step 7. Synthesis and mixing.**
One YM2612 instance driven by the shared register file (both CPUs write the same
latches), sampled at 48 kHz into the existing `plat_audio_submit` (the SDL backend
already opens a 48 kHz stereo S16 device; the headless backend discards). Accumulate
audio per frame, submit once per frame, never block.
*Check:* (a) a unit test that writes a known register sequence and compares the
produced buffer against a golden buffer generated once and committed as a hash, not as
audio; (b) `idle` and `level 1` runs still produce identical frame hashes to the current
build (sound must not perturb the 68000 timeline); (c) a WAV dump (`--wav FILE`) whose
spectrum has the expected fundamentals for a known short sequence - a human check, since
audio is not bit-comparable across cores.

**Step 8. DAC sample playback.**
Once steps 4-5 run the driver, the streaming loops play samples. This is where the
cycle count of the loop matters (§5). Measure the loop's T-state count from the
translated code against the oracle, then calibrate the output rate.
*Check:* the Z80 oracle's DAC write timestamps and the translated driver's must match
to within a few T-states over one sample; the audible check is that the 142 idle
triggers (frames 803-2574) sound like the reference recording, not a chipmunk.

**Step 9. Browser backend.** Same code, `plat_audio_submit` implemented with WebAudio;
the wasm smoke test compares frame hashes and (optionally) an audio-block hash with the
native headless build. Nothing new is needed in shared code.

## 9. Two current-tree observations that affect this milestone

Both are outside this task's remit; recorded because the next worker will hit them.

- **The 68000's YM writes are dropped** (`src/platform/io.c`, the `case 2`/`default`
  branches of `z80_write8`/`z80_read8`). See §2. This is the FM half of the silence.
- **The translated game traps in `level1` at frame 798**: `TRAP pc=004C58: interrupt
  handler returned to 006C6C instead` (also `... to 000508` in a second run). The same
  binary reaches 3000 frames in `idle`. `level1` therefore could only be measured to
  frame 798. This looks like the open interrupt-resume item (review F7 / docs/STATUS
  §9) rather than anything sound-related, but it caps every level-1 experiment until
  it is fixed, and the sound milestone will want long level-1 runs.

## Open questions

1. Do the two command slots mean "two simultaneous sample streams" (A and B) or
   different classes of sound? One shared sender fills either slot, and the choice is
   made per sound, so the difference is in the record contents, not in the code path. A
   Z80 execution trace would settle it.
2. Which YM registers the driver itself writes at run time (its own `0x2B`/`0x2A`
   traffic) versus what the 68000 writes. The 68000 side is measured; the Z80 side is
   inferred from patched operands.
3. Whether the driver ever switches banks at run time in a way the descriptor table does
   not predict (depends on the +3/+4 and +7/+8/+9 fields, which are only partly decoded).
4. Whether a third driver (the blob at `0x10C86`, reachable only through the dead
   `0x636C`) is used by any level or mode. It is dead in both movies; a whole-game run
   would answer it.
5. Whether `0x1FFF` is the only handshake, or whether the game also reads `0x1FFE`
   after a kick (we saw one `tst.b` of `0x1FFF` only).
6. What the reference does at the DAC rate: the loop's exact T-state budget, which
   fixes sample pitch.

## What I could not determine

- The Z80's actual execution: no Z80 core runs in this tree, and `refemu` cannot dump
  Z80 RAM or YM state, so every Z80-side statement here comes from static analysis of
  the image plus the 68000's side of the mailbox.
- Which YM addresses and values the streaming loops actually write: the port low byte
  comes from the data stream (`ld l,a` at `0x0069`), and the values come from operands
  the driver patches at `0x006E-0x007A`, `0x0087-0x0093`, `0x0117-0x0123`,
  `0x0171-0x017D`.
- Whether the 4991-byte tail is one sample or a set: byte statistics say PCM, but the
  record boundaries are not visible without running the driver.
- The exact cause of the frame-168 work-RAM divergence; the `0x1FFF` hypothesis in §6.8
  is consistent with the data but not tested.
- Any claim about ymfm/Nuked/MAME licences: those are from memory, unverified in this
  task.
