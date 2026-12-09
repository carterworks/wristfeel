# Wiring sound into the native game

Status: **reviewed design, implemented up to the hooks.**  `src/platform/sound.c`
(`sound.h`) contains everything below except the hooks in section 6: the Z80
running the translated driver, its bus, the YM2612, the PSG and the 48 kHz mixer.
It is not linked into the game yet.  The design was reviewed against that code
and against the replay of the reference captures (`./dev check-sound`, section 7);
every statement tagged **MEASURED** comes from that replay.  Review: the design was
drafted by earlier workers and re-checked on 2026-12-09 by a worker that did not write
it, against `io.c`, `sched.c`, `hw.h`, `run.c`, `run.h`, `bus.h`, `mk/game.mk`,
`mk/web.mk` and `mk/sched.mk` as they stand after the FM busy-bit commit, with the
shared names of section 6 confirmed by `nm` on `check_sound` and
`build/movies/bin/refemu`.  The integrator's review at the component boundary is
still due.

Sources: `docs/hw/{ym2612_spec,psg_spec,timing_spec_2,platform_spec}.md`,
`docs/notes/{ref_sound_capture,z80_driver,assets_pcm,ym_compare}.md`,
`docs/z80_translator.md`, the `src/platform` sources named below, the outputs of
`./dev check-sound` and `./dev ym-compare`.  No file under `oracle/` or `$GPGX_SRC`
was read; the rig's source list is known only from the single
`RIG_PLATFORM_SRCS` line of `oracle/rig.mk`.

Constants: master clock 53,693,175 Hz; 15 mclk per Z80 T-state; 3420 mclk per line;
262 lines; **896,040 mclk per frame**; 59,736 T-states per frame; one YM sample per
1008 mclk; one PSG step per 240 mclk; 48,000 Hz output.

## 1. Time and scheduling

### 1.1 One absolute time

Every time handed to `sound_*` is an absolute master-clock count whose origin is the
start of frame 0:

```c
hw_time() = (int64_t)hw_frame * HW_FRAME_MCLK + g_cpu.cycles
```

This is monotonic across `sched.c frame_end` (which rebases `g_cpu.cycles`) and has
the origin of the reference logs (`ref_sound_capture.md` 2): the 68000 starts at
784,464, so frame 0's first logged access is 791,154.  `sound.c` keeps no
frame-relative clock, so `io_rebase_clock` disappears.

### 1.2 Who advances the Z80

The Z80 is advanced lazily, only at the moments the 68000 can observe it:

| event | call | Z80 action |
|---|---|---|
| bus request asserted (`0xA11100` = 1) | `sound_bus_request(1, t)` | run to `t`, then frozen |
| bus request released | `sound_bus_request(0, t)` | resume at `t` (1.3) |
| reset asserted (`0xA11200` = 0) | `sound_reset_line(0, t)` | run to `t`, then reset; frozen |
| reset released | `sound_reset_line(1, t)` | start at `t` if the bus is free (2.4) |
| end of each frame | `sound_frame_end(end, ...)` | run to `end`, synthesise, mix |

The Z80 runs only while the reset line is released, the bus is not requested and the
translated image is loaded (`z80_running`).  The 68000 can only reach Z80 RAM and the
YM through the bus, which it must request first, so at every 68000 access the Z80 has
already run up to the request time and is frozen; no catch-up is needed in the
access path.  The PSG is the exception: it is not on the Z80 bus, the 68000 writes
it without a request, and the driver never writes it, so there is no Z80 write to
order against.  `hw_sync` never touches sound.

### 1.3 Grid and overshoot

`z80_run` stops at the first instruction boundary at or after its budget, so the Z80
may run past a target by at most one instruction (23 T, 345 mclk).  The Z80's own
clock is `z80_base + cycles * 15`.  On a release, the clock resumes at the first
point of the absolute 15-mclk grid at or after the release time, unless the Z80 is
already past it (overshoot).  **MEASURED**: with this rule every Z80 FM write of 14
captures has the reference's time to the master clock (section 7: min = max = 0
mclk over 7,032,514 writes).

### 1.4 Determinism and back-end independence

The sample stream is a function of the 68000's access times and values only.  The
68000 timeline is the same in every back end (held to the rig by `trace-compare`),
total Z80 T-states do not depend on how the run is sliced (`z80_translator.md` 6,
`check-z80` resume test at all 31 boundaries), and nothing in `sound.c` reads a wall
clock, a thread or a host buffer state.  **MEASURED**: every replay runs twice and the
output hash is equal both times; the same holds for the stand-alone boot and PCM tests.

### 1.5 Cost

**MEASURED** (`check-sound`, `-O2`, this machine, 2026-12-09): 0.87-1.13 ms per frame
for the Z80, FM, PSG and mixer together (level1: 1.02 ms, 1.12 ms with the WAV
writer), about 54,000 Z80 T-states per frame (level1: 193.9 M over 3,600 frames).  The subsystem holds no heap memory beyond
two chip structures allocated once; `check-sound` peaks at 4.6 MiB resident over
all replays.

## 2. The bus, address by address

`sound.c` owns all state; `io.c` becomes a decoder that adds the 68000's Z80-bus
latency and forwards.

| address (68000 / Z80) | what | current game (`io.c`) | required (`sound.c`) |
|---|---|---|---|
| `0xA00000-0xA03FFF` (mirrored to `0xA0FFFF`) / `0x0000-0x3FFF` | 8 KiB Z80 RAM, mirrored every 8 KiB | `z80_ram[addr & 0x1FFF]`, gated by `zstate == 3`, +7 mclk; no Z80 ever runs, so the driver's busy byte `0x1FFF` always reads 0 | one array in `sound.c`; 68000: `sound_m68k_read/write(addr & 0x7FFF, t)` while granted; Z80: `z80_read8/z80_write8`; every changing store goes through `z80_code_write` (2.1) |
| `0xA04000-0xA04003` / `0x4000-0x4003` (mirrored to `0x5FFF`) | YM address/data ports, parts 0 and 1 | latch-free; data-port writes set a busy deadline; reads of offset 0 return bit 7 | one `struct ym2612` for both processors; writes `ym2612_write(port, v, t)`; status on offset 0 (busy rule 3.4 plus timer bits); offsets 1-3 read 0x00, the rest of the page 0xFF |
| `0xA06000` / `0x6000-0x60FF` | 9-bit bank latch | ignored | `bank = (bank >> 1) | ((v & 1) << 8)`; reads 0xFF (2.3) |
| `0x6100-0x7EFF`, other `0x7Fxx` (Z80) | unmapped / VDP | - | trap (`z80_trap`): the driver never uses them |
| `0x8000-0xFFFF` (Z80) | banked 68000 window | - | `rom[(bank << 15) | (addr & 0x7FFF)]`, 0xFF past the ROM size, trap at 68000 addresses >= `0x400000`; +3 T per access (2.3) |
| `0xC00011` (68000) / `0x7F11-0x7F17` odd (Z80) | PSG | 68000: matched by `vdp_port`, dropped in `vdp_write`'s default case | 68000: `sound_psg_write(v, t)`, no +7; Z80: `psg_write` at the Z80's time |
| `0xA11100` | bus request, read-back | `zstate` bit 1; reads 0 when `zstate == 3`, else 1 (word 0x0000 / 0x0100) | `sound_bus_request(bit, t)`; read-back `sound_bus_granted() ? 0 : 1` (same values) |
| `0xA11200` | Z80 reset line: **0 asserts, 1 releases** | `zstate` bit 0 under the inverted name `asserted` (it really is "released") | `sound_reset_line(bit, t)` with the bit as written |
| `0x1FEA-0x1FFF` (RAM) | mailbox: command slots, kick byte, busy byte | plain RAM, nobody answers | plain RAM; the translated driver reads and answers it; no side effect on any byte |
| Z80 `IN`/`OUT`, IM 2 acknowledge | - | - | trap: the driver has none (`z80_driver.md` 3) and runs with interrupts disabled (`di` at `0x0000`, no `ei` in the image), so no Z80 interrupt is wired |

### 2.1 Code writes and the 28 self-modified operand bytes

The translated image covers Z80 RAM `0x0000-0x02DB` (732 bytes).  Every store from
either processor that changes a byte calls `z80_code_write` first; once the image is
loaded, a change in that range outside the mutable ranges traps (`TRAP z80 ...
write into translated code`).  The mutable ranges are the 28 operand bytes the driver
patches itself (`db/z80/selfmod.txt`, `check-z80` `selfmod=28`): the translator makes
each owning instruction read its operand from RAM, so a patch is honoured and a
patch of an opcode byte traps.  The 68000's driver uploads happen while the image is
not loaded (2.4), so they are never checked against it.  A store that does not change
the byte is not a code write (the loader re-copies an identical image).

### 2.2 Reset, release and the Z80 clock

Asserting reset first runs the Z80 to the assert time, then resets the core
(`z80_reset`: PC 0, image unloaded) and sets its clock base to that time.  Releasing
reset while the bus is free, or releasing the bus while reset is released, calls
`z80_start` at the release time: the clock resumes on the 15-mclk grid (1.3), then the
image check of 2.4 runs.  The loader (`0x0C979A`: release reset, request the bus, copy
732 + 4991 bytes, assert reset, release reset, release the bus) therefore starts the
Z80 at PC 0 on the full image, at the time of the final bus release.  **MEASURED**:
`check-sound` boot test: 300 idle frames without a trap at exactly 59,736 T-states
per frame; every capture: two driver loads, one park.

### 2.3 Bank latch, banked window, DAC cadence

The 68000-side bank byte is `(address >> 15) | 0x80` (`assets_pcm.md` 2.2), shifted out
LSB first by the driver's nine writes to `0x6000`; a shift-right latch inserting bit
0 at bit 8 rebuilds the 9-bit bank.  A Z80 access through the window costs **3 extra
T-states**: the reference's DAC loop takes 429, 432 or 435 T for 0, 1 or 2 window reads
per sample.  **MEASURED**: `check-sound` PCM test, sample 3 at `0x0DFEE0` (5,320 bytes
crossing a bank): all 5,320 DAC bytes equal the ROM, every period is 435 T, the two
bank-crossing periods are 6,480 and 14,520 mclk; and the DAC write times of all 14
replays equal the reference's.

### 2.4 Image check and parking

At every start (2.2) the 732 + 4991 image bytes in RAM are compared with the
translated image.  Equal: the image is marked loaded and the Z80 runs.  Not equal, and
RAM holds only the boot leftovers (the 38-byte Sega clear stub copied from ROM
`0x0002CA` at frame 0 followed by zeros, or all zeros): the Z80 is **parked** until the
next reset assert, because nothing it could do there is observable before the 68000
clears and reloads the RAM.  Anything else traps (`reset released with a Z80 RAM image
that is not the driver`): a second driver image (command 2, `sound_driver_68k.md`
4.2.1) would be missing knowledge, and a trap is the honest result.

### 2.5 The mailbox and the busy byte

Plain RAM.  The 68000 writes a command into `0x1FEA-0x1FFD`, writes the kick byte
`0x1FFE`, releases the bus; the driver picks it up and sets/clears `0x1FFF` while busy.
Today the game always reads `0x1FFF` = 0; after the hooks it reads the driver's live
value.  **MEASURED**: every 68000 read of Z80 RAM in the 14 replays (16,320-29,541 per
capture) returns the reference's value, so the 68000 will take the same wait paths as
on the reference.

## 3. Write times, merging and the FM busy bit

### 3.1 Time of a Z80 write

`z80_now()` at the moment the translated instruction calls `z80_write8`.  **MEASURED**:
equal to the reference's logged time for every Z80 FM write in 14 captures.

### 3.2 Time of a 68000 access

`io.c` adds the 7-mclk Z80-bus access cost to `g_cpu.cycles` before decoding, exactly
as today, and then passes `hw_time()`.  Status reads therefore keep today's rule "busy
if `t + 7 < busy_end`".  The PSG and `0xA11100`/`0xA11200` accesses get no +7 (not on
the Z80 bus; `io.c` adds none today).

### 3.3 Merging the two processors' writes

Writes are applied when they happen, never queued and never reordered.  Each chip
synthesises up to the time of a write, then applies it (`ym2612_spec.md` 9.5, D11):

1. writes are applied in call order with their master-clock times;
2. a write first synthesises every sample before its time;
3. nothing is dropped or reordered;
4. a write whose time is behind the chip's synthesised time (possible only by less than
   one sample) is applied at the next unsynthesised sample.

Because the Z80 is frozen whenever the 68000 holds the bus, call order equals time
order except within one Z80 overshoot (1.3), which never contains a 68000 FM access.
The write log (3.5) sorts its buffered events by (time, call order) before writing.
**MEASURED**: the merged write sequence of every replay equals the reference's.

### 3.4 FM status and busy

One rule for both processors: a data-port write at time `t` makes bit 7 busy until
`frame_start + ceil((t - frame_start) / 42) * 42 + 1344`, where `frame_start` is the
start of the current frame (`timing_spec_2.md` 3.7).  This is the frame-anchored grid
`io.c` uses today (`ym_busy_deadline` on the frame-relative `g_cpu.cycles`), so the
68000's busy polls see the same deadlines as now; the Z80's polls (`bit 7,(hl)` at
`0x00A1`, `0x0131`, `0x01A4`, `ld a,(0x4000)` at `0x01DE`) read the same bit.  Bits 1-0
are the YM timer flags (the game never starts the timers).  The vectors' rule
(`YM2612_BUSY_VECTORS`) is for `ymref` tests only.  **MEASURED**: all 68000 status reads
(235 per capture) equal the reference's, and the DAC periods (which include the Z80's
busy waits) are exact.

### 3.5 Sound log

`--sound-log FILE` (via `sound_log_open`) writes the reference format
(`ref_sound_capture.md` 2): `<time> ym <port> <hex> m68k|z80`, `<time> psg <hex> m68k|z80`,
`frame <n> <time>` markers at each frame start, `end <time>`.  Events are buffered in a
fixed 8,192-entry array and flushed at each frame end (and early, up to both
processors' current times, if a frame ever fills it); memory is bounded.

## 4. The audio path

### 4.1 Rates, counts and mixing

| stage | rate | per frame |
|---|---|---|
| YM2612 | 53,267.04 Hz (master / 1008) | 888 or 889 stereo samples |
| PSG | 223,721.56 Hz (master / 240) | 3,733 or 3,734 mono samples |
| output | 48,000 Hz | 801 or 802 stereo frames |

`sound_frame_end(end)` runs the Z80 to `end`, drains both chips up to `end` in fixed
chunks (FM 1,024, PSG 4,096), and `audio_mixer_render` resamples to 48 kHz with the
cumulative count `ceil(total_mclk * 48000 / 53693175)`, so the count per frame is 801
or 802 and never drifts: 3,000 frames give exactly 2,403,095 frames (the reference
WAV has 2,403,094: it truncates; tolerated, not "fixed").  Mixing: output = FM + PSG
at unity gain, saturated to 16 bits.  **MEASURED**: the reference's game audio is that
plain sum scaled by 0.98 (-0.18 dB); our replays come out +0.10 to +0.25 dB against
the reference WAVs, with waveform correlation 0.959-0.975 and per-second level
correlation 0.9988-0.9997 (section 7).  **MEASURED**: every reference WAV starts
with the same power-on click (output samples 2-3,701, peak 768, equal on both sides:
the output stage settling), and is exactly zero after it until the driver plays.
`sound.c` does not model the click; our output is exactly zero there.

### 4.2 Per frame

At the top of `run.c run_frame_done()` (before the snapshot, so a `--frames` exit
cannot lose a frame of audio):

```c
int16_t audio[2 * SOUND_MAX_FRAME_OUTPUT];
size_t n = sound_frame_end((int64_t)(hw_frame + 1) * HW_FRAME_MCLK, audio,
                           SOUND_MAX_FRAME_OUTPUT);
plat_audio_submit(audio, (int)n);
```

`sound_frame_end` also feeds the output hash and the WAV writer and flushes the sound
log.  The subsystem always runs, also headless: the Z80 must run for the 68000's
mailbox reads, and the hash needs the samples.

### 4.3 Headless WAV

`--wav FILE` calls `sound_wav_open` after `sound_init`; `sound_frame_end` appends each
frame's 801/802 stereo frames; `run_end` closes it via `sound_shutdown` (which fixes
the RIFF sizes).  The WAV is the buffer the back end receives.  Headless
`plat_audio_submit` stays a no-op.

### 4.4 SDL

First wiring: no change.  `backend_sdl.c plat_audio_submit` already queues 48 kHz S16
stereo with `SDL_QueueAudio` and drops a frame when more than 1/4 s is queued; 801/802
frames per call fit.  Follow-up (separate task): a callback device reading the tested
lock-free `audio_ring` (capacity 4,096 frames, prebuffer 2 frames, overrun drops the
newest and counts, underrun repeats the last sample and counts), so a slow windowed run
clicks instead of dropping whole frames.  The game never blocks on audio.

### 4.5 Browser

First wiring: no change (`backend_web.c plat_audio_submit` is a no-op, so the web build
computes the same samples and hash and plays nothing).  Follow-up: an `EM_JS` import
copies each frame into a `SharedArrayBuffer` stereo ring (2^14 frames) read by an
`AudioWorklet` in 128-frame quanta at 48 kHz, repeating the last sample on underrun.

### 4.6 What is hashed

`sound_output_hash()`: FNV-1a 64 over the little-endian bytes of every output sample
since reset.  `hashes.txt` keeps its six columns (`compare_runs.py`, `snapshot.h` and
the reference layout must not change).  Exposing the audio hash (a `--audio-hash FILE`
option printing the per-frame value, or a line at `run_end`) is part of the run.c hook
if the integrator wants it in `trace-compare`; it is not needed for the first wiring.

## 5. Interfaces

`sound.h` (implemented): `sound_init(rom, rom_size)`, `sound_shutdown`, `sound_reset`,
`sound_bus_request(requested, t)`, `sound_reset_line(released, t)`, `sound_bus_granted()`,
`sound_m68k_read(zaddr, t)`, `sound_m68k_write(zaddr, v, t)`, `sound_psg_write(v, t)`,
`sound_frame_end(end, out, capacity)`, `sound_z80_ram`, `sound_output_hash`,
`sound_get_stats`, `sound_log_open/close`, `sound_wav_open/close`,
`sound_set_write_hook`.  `sound.c` includes only `audio.h`, `psg.h`, `ym2612.h`,
`z80.h` and libc; it defines the Z80 runtime callbacks (`z80_read8`, `z80_write8`,
`z80_in`, `z80_out`, `z80_int_ack`).

`hw.h` gains:

```c
#define HW_FRAME_MCLK ((int64_t)MCLK_PER_LINE * LINES_PER_FRAME)
int64_t hw_time(void);
```

and loses `io_rebase_clock`.

## 6. Hook list (exact)

Applying this list links sound into the game.  Nothing else in `src/platform` changes.

**`src/platform/io.c`**
1. `#include "sound.h"`.  Delete `uint8_t z80_ram[0x2000];`, `static int zstate;`,
   `YM_BUSY_GRID_MCLK`, `YM_BUSY_MCLK`, `YM_STATUS_BUSY`, `ym_busy_end`,
   `ym_busy_deadline`, `io_rebase_clock`.
2. Add `int64_t hw_time(void) { return (int64_t)hw_frame * HW_FRAME_MCLK + g_cpu.cycles; }`.
3. `io_reset`: replace `zstate = 0; ym_busy_end = 0; memset(z80_ram, ...)` with
   `sound_reset();`.
4. `zbusreq_write(int bit)`: body `sound_bus_request(bit, hw_time());`.
   `zreset_write(int bit)`: body `sound_reset_line(bit, hw_time());` (the bit as
   written: 1 releases).  Rename the parameter from `asserted` to `bit`.
5. Rename the static `z80_read8`/`z80_write8` to `zbus_read8`/`zbus_write8` (the old
   names are the Z80 runtime's callbacks, now defined in `sound.c`).  Bodies: keep
   `g_cpu.cycles += MCLK_PER_CPU_CYCLE;`, then
   `return sound_m68k_read((uint16_t)(addr & 0x7FFF), hw_time());` /
   `sound_m68k_write((uint16_t)(addr & 0x7FFF), value, hw_time());`.
6. In `io_read8`, `io_read16`, `io_write8`, `io_write16`: every `zstate == 3` becomes
   `sound_bus_granted()` and every `zstate != 3` becomes `!sound_bus_granted()` (the
   0xFF/0xFFFF results when not granted, the byte duplication of word reads and the
   high byte of word writes stay).
7. PSG: at the top of the `vdp_port` branch of `io_write8`:
   `if ((off & 0x18) == 0x10) { if (off & 1) sound_psg_write(value, hw_time()); return; }`;
   of `io_write16`: `if ((off & 0x18) == 0x10) { sound_psg_write((uint8_t)value, hw_time()); return; }`.
   (The game writes byte `0xC00011`; the even-byte rule is a choice, not measured.)

**`src/platform/sched.c`**: delete `io_rebase_clock(FRAME_MCLK);` in `frame_end`.
Optionally define `FRAME_MCLK` as `HW_FRAME_MCLK`.

**`src/platform/hw.h`**: add `HW_FRAME_MCLK` and `hw_time` (section 5); delete
`void io_rebase_clock(int64_t delta);`.

**`src/platform/run.h`**: delete `extern uint8_t z80_ram[0x2000];` (no other user);
add `const char *wav, *sound_log;` to `struct run_options`.

**`src/platform/run.c`**
1. `#include "sound.h"`.
2. `run_parse_args`: `--wav FILE` -> `o->wav`, `--sound-log FILE` -> `o->sound_log`;
   two usage lines.
3. `run_begin`, after `bus_load_rom` succeeds and before `hw_reset()`:
   `if (!sound_init(rom, rom_size)) { fprintf(stderr, "cannot initialise sound\n"); return 0; }`
   then `if (o->wav && !sound_wav_open(o->wav)) {...error...}` and the same for
   `sound_log_open(o->sound_log)`.
4. `run_frame_done`: the three lines of 4.2 at the top.
5. `run_end`: `sound_shutdown();` before `plat_shutdown()`.

**`src/platform/main.c`, `bus.c`**: no change (`bus.h` already exports `rom`/`rom_size`).

**Back ends**: no change for the first wiring (4.3-4.5).

**`mk/game.mk`**
1. `GAME_PLATFORM_SRCS` += `src/platform/audio.c src/platform/psg.c src/platform/sound.c
   src/platform/ym2612.c src/platform/z80_rt.c`.
2. `GAME_GEN_SRCS = $(wildcard $(BUILD)/gen/gen_*.c) $(BUILD)/gen/z80/z80_driver.c`
   (generated by the `$(Z80_GEN)` rule in `mk/z80.mk`; the existing
   `$(GAME_OBJDIR)/gen/%.o` pattern compiles it).
3. Link with `-lm` (`ym2612.c` builds its tables with `sin`/`pow`) if the game link
   does not already.
4. `GAME_SHARED_SYMBOLS` += `psg_reset psg_write sound_init sound_reset z80_reset z80_run`:
   the function names the game now defines that the reference emulator also defines
   (from `nm` on `build/movies/bin/refemu`; run `./dev check-game-objects` to confirm
   against the current oracle objects).

**`mk/web.mk`**: nothing; it takes `GAME_SHARED_SRCS` and `GAME_GEN_SRCS`.

**`mk/sched.mk`**: `test_sched` links `io.c`, so add the five sources, the driver and
`-lm` to its prerequisites and link line.

**Rig** (`oracle/rig.mk`, `RIG_PLATFORM_SRCS := bus.c sched.c io.c run.c vdp_io.c
vdp_render.c backend_headless.c`): add `sound.c ym2612.c psg.c audio.c z80_rt.c` and
the object of `$(BUILD)/gen/z80/z80_driver.c`, plus `-lm`.  Without them the rig's
`io.c` does not link; with a different list the game and rig timelines diverge at the
first mailbox poll.

## 7. Verification

Done (this task):

| check | result |
|---|---|
| `./dev check-sound` | boot (300 idle frames, 59,736 T each), PCM stream (2.3), and the replay of every capture under `build/ref-sound` with a complete log: the 68000-side accesses are fed with their logged times, every Z80 FM/PSG write is compared with the reference (value, port, time), every 68000 read of Z80 RAM, YM status and bus grant is compared, the output is correlated with the reference WAV, each replay runs twice for determinism |
| replays | 10 in full (idle, level1, options, pause, random, sound_test and their `.script` variants), 4 up to the bus-log cap (attract, round1_long and `.script`: the reference stops logging after 200,000 bus lines, frames 6,007-6,167), 30 older captures (explore, explore2, probe*) up to frame 170 only: they were captured before the mailbox logging (after frame 170 their bus logs hold only `0xA11100` traffic) and lack the 68000's later commands.  The Z80 writes nothing before frame 171, so those 30 verify the boot (one park, two driver loads, every Z80 RAM and bus-grant read) and silence: our output must be exactly zero where the reference is zero after its power-on click (4.1) |
| result | 7,032,514 Z80 FM writes compared over the 14 replays with writes: 0 differing in port or value, 0 time differences (min = max = 0 mclk); 0 differing 68000 reads (YM status, bus grant, Z80 RAM) in all 44; every replay's output hash equal on a second run |
| bounds | memory: fixed buffers only, peak resident size 4.6 MiB for the whole check (`getrusage`), cgroup cap 2 GiB inside `./dev`'s 5 GiB; time: about 2.5 minutes for all 44 replays twice, limit 1,200 s; the check takes the shared heavy lock itself |

After the hooks (integrator):

1. `./dev check-game-objects` (with the shared names of 6), `./dev build`.
2. `./dev trace-compare` for idle and level1: game and rig identical (they share the
   platform).  The frame hashes against the reference may change from the first
   mailbox poll (frame 168), where the 68000 now reads a live busy byte; the replay's
   zero differing Z80 RAM reads predicts that they move toward the reference.
3. `build/ristar-headless --movie movies/level1.txt --frames 3600 --sound-log L --wav W`:
   L equals `build/ref-sound/level1/ym.log` line for line (times included); W has
   2,883,714 frames.  The `check-sound` comparison code can be pointed at L.
4. Web build: the audio hash equals native (6, risk 3).

## 8. Open questions and risks

1. **Captures for the older movies.**  explore, explore2 and probe* are replayed only to
   frame 170; `movies/explore.txt` is no longer in `movies/`, so they cannot be
   re-captured with the current capture tool from this checkout.  attract and
   round1_long stop at the capture harness's 200,000-line bus-log cap (frame 6,007 /
   6,167 of 9,000 / 14,000); 65,535 of those lines are bus-grant polls.  Raising the
   cap, or not logging grant reads after frame 170, in the oracle's capture harness
   would let `check-sound` replay them in full; that harness is not part of this
   design.
2. **Command 2** (a second driver image) traps by design (2.4); reached in no capture.
3. **Floating-point tables**: `ym2612.c` builds its sine and exponential tables with
   `sin`/`pow`; another libm (wasm) could differ by one unit and change the hash.  If
   the web hash differs, replace them with integer tables (`ym2612_spec.md` 4).
4. **Busy grid across a frame boundary**: a Z80 write in the overshoot after a frame's
   end uses the previous frame's grid origin (896,040 is not a multiple of 42).  It
   matches the reference in every replay; it is a model property, not a measurement.
5. **PSG even-byte writes** (6, io.c 7): not measured.
6. **Cost**: about 1.1 ms per frame on top of the game; a no-audio switch could skip FM
   and PSG synthesis (the busy bit does not depend on it) if headless speed matters.
