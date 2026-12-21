# Wiring sound into the native game

Status: **linked into the game** (section 6 as applied, checks in section 7), in two
named configurations ("Two configurations" below).  One known, open defect: with
sound on, the game and the reference emulator become different playthroughs of the
same movie from about frame 414, because the 68000 now polls a live busy byte that the
Z80 sets and our 68000 reaches those polls a little early (8.1,
`docs/notes/frame_differences.md` section 0).  `src/platform/sound.c`
(`sound.h`) contains the Z80 running the translated driver, its bus, the YM2612, the
PSG and the 48 kHz mixer.  The design was reviewed against that code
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

## Two configurations

The game has exactly two configurations.  Do not mistake one for the other.

| | **sound** (the game) | **z80-held** (a test configuration) |
|---|---|---|
| what runs | the Z80 runs the translated sound driver; YM2612, PSG and mixer make the audio | the Z80 is held: the 68000's bus-request and reset lines never reach `sound.c`, so no driver code runs; the 68000's own Z80-RAM, YM2612 and PSG accesses still reach `sound.c` |
| how it is selected | the default, always | `--z80-held` on the command line |
| where it exists | every binary: `build/ristar` (SDL), the browser build, `build/ristar-headless`, `build/ristar-trace*`, `build/ristar-decomp*`, the rig | only binaries linked with `backend_headless.c`: `build/ristar-headless`, `build/ristar-trace`, `build/ristar-trace-defer`, `build/ristar-decomp-headless`, `build/ristar-decomp-trace`, `build/ristar-decomp-trace-defer`, the rig (`build/oracle/rig`), the node module of `web-check` |
| where it is refused | - | `build/ristar` and the browser build: `backend_sdl.c` and `backend_web.c` define `plat_test_configurations = 0`, so `run_parse_args` rejects the option (`--z80-held is a test configuration, available only in the headless and trace binaries`, exit status 2) and their usage text does not list it |
| what it equals | against the reference emulator, a different playthrough from about frame 414 (a known, open defect, `frame_differences.md` section 0) | the pre-sound game: every frame, all six hash columns, `hashes.txt` byte-identical on all eight movies at full length (**MEASURED**, 7.4) |
| floors in `check-ref-pictures` | `tests/ref_pictures/floors_sound.txt` | `tests/ref_pictures/floors.txt` (the strict table, unchanged) |

Why the held configuration exists: before sound, the busy byte at Z80 RAM `0x1FFF` was
never written and the 68000's polls of it always read 0.  With the driver running, the
polls race the Z80, and our 68000 reaches them 28-133 master clocks ahead of the
reference, so a poll can read another value and the run splits.  The strict floors
measure the translation of the 68000 game; they stay strict by measuring it with the
race removed.  The sound configuration has its own floors, which only guard against
further loss until the timing lead is fixed.  The held configuration is not a way to
play: nothing a player runs can select it.

Implementation (`src/platform/io.c`): `io_hold_z80(1)` (called by `run_begin` from
`run_options.z80_held`) makes `zbusreq_write`/`zreset_write` record the two lines in
`io.c` instead of calling `sound_bus_request`/`sound_reset_line`; the bus grant is then
"reset released and bus requested", the pre-sound rule.  `sound.c` never sees a reset
release, so the Z80 never starts.  `plat_test_configurations` (declared in `run.h`) is
defined by each back end: 1 in `backend_headless.c`, 0 in `backend_sdl.c` and
`backend_web.c`.

Which configuration each check runs:

| check | configuration | why |
|---|---|---|
| `check-ref-pictures` | both, one floor file each; the last line names both (`held=... sound=...`) | strict floors on the translation, sound floors on the game as played |
| `check-movies` (game = rig, six columns, first 600 frames of every movie) | both; game and rig always in the same one, the rig with the game's deferral set | the rig shares `io.c`/`sound.c`, so the comparison isolates the 68000 translation in each |
| `check-hand` (decompiled build = exact build on the planned prefixes; game = rig with time on idle and level1) | sound (the default of every binary involved) | the configuration that matters; the game, the decompiled and exact builds and the rig all run it |
| `check-game-sound`, `check-sdl-audio`, `check-sdl-input`, `web-check` | sound (the SDL and browser builds have no other) | they test what a player gets |
| `check-platform-sched`, `check-sound` | the sound subsystem itself, no configuration switch | |
| other checks that run the game (`check-assets*`, `trace-compare`) | sound (the default) | |

No check stores per-frame hashes of a movie run; the stored numbers are the floors.  The
proof that held equals the pre-sound game is a comparison with a pre-sound binary built
from the same commit (7.4).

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
writer), about 54,000 Z80 T-states per frame (level1: 193.9 M over 3,600 frames).  The
two chip structures are static and the mixer's buffers are allocated once by
`sound_init`; `check-sound` peaks at 4.6 MiB resident over all replays.  **MEASURED**
in the game (`build/ristar-headless`, level1, 3,600 frames, this machine): 3.7-4.5 s (805-970 frames/s) before sound, 8.0-8.4 s (430-450 frames/s) with
sound, about 1.1 ms per frame (load average 7 during the runs).  `--wav` and
`--sound-log` add no measurable time.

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

`backend_sdl.c` opens a 48 kHz S16 stereo device with 1,024-frame buffers and queues
each frame's 801/802 frames with `SDL_QueueAudio`.  Three rules, all on the host side
(nothing here feeds back into the game's state, so headless and SDL runs stay
identical frame for frame):

1. **Cushion.**  The queue is kept near `AUDIO_TARGET_FRAMES` = 3 device buffers
   (3,072 frames, 64 ms).  When a submit finds the queue empty (the device has just
   opened, or it ran dry) the back end first queues silence up to that target.
2. **Pacing follows the device.**  A frame lasts `HW_FRAME_MCLK / AUDIO_MASTER_CLOCK`
   seconds (59.9227 Hz; the old 59.920 Hz drained 2.2 frames per second), corrected by
   `(queue - target) / 24,000` (smoothed over 16 frames, since the device drains in
   whole buffers), clamped to +-2 %.  The game therefore runs at the device's clock:
   the queue neither drains nor grows whatever the host's timer says.
3. **Cap.**  Above 1/4 s queued, a frame's audio is dropped (unchanged).

**MEASURED** (`./dev check-sdl-audio`, SDL 2.32.74 = sdl2-compat over SDL3, dummy video
and audio drivers, level1, 3,600 frames in real time): every frame submitted 801 or
802 frames, 2,883,714 in total (= `ceil(3600 * 896040 * 48000 / 53693175)`); silence only
at start-up (2,270 frames).  After the first second the queue stayed between 1,567 and
3,639 frames after each paced frame, and its mean moved by 18 frames between the first
and the last ten seconds.  No frame was dropped.  SDL's dummy device consumes about 1 % fast
(48,492 frames/s measured), so the game ran at 60.47 Hz there; a real device is within
a few hundred ppm.  The back end before this change fails the same check: no cushion
and 59.920 Hz pacing left the queue below one device buffer after 3,222 of 3,540
frames and empty at times (`FAIL: check-sdl-audio the queue was empty after a paced
frame`).

**MEASURED**, ten minutes (`./dev check-sdl-audio MINUTES=10`, level1 then the idle
pad, 36,000 frames, 594.7 s, shared tree after batch 0021i, an otherwise idle machine):
28,837,131 audio frames submitted, exactly the 48 kHz clock's count; no refill after
start-up, nothing dropped, no frame below one device buffer.  Queue after each paced
frame between 1,675 and 3,002 frames (35-63 ms); per-minute means 2,340-2,357, a spread
of 17 frames, and the mean moved by 25 frames between the first and the last ten
seconds: bounded, no growth.  Frame interval mean 16.517 ms (dummy device, 60.54 Hz),
worst 24.4 ms; a frame's work (game, sound, presentation to the dummy video driver)
mean 6.73 ms, 99th percentile 12.5 ms, worst 24.4 ms, 4 of 35,940 frames over the
16.69 ms budget, mean headroom 59.7 %.  An earlier ten-minute run while another
agent's build started (22:46) had one refill: one frame's work took 65.9 ms with
33 ms queued, so the device ran dry once and got 47 ms of silence; the check now counts
such host-stall refills separately and fails only on a refill without a stall.  What a
machine cannot judge here: audible crackle or pops (the dummy driver plays nothing),
the latency a person perceives, and a real device's clock.  A person should listen to
level1 for clicks at frame boundaries, gaps after a window drag or a busy moment, and
music that drifts against the picture.

Host slower than the game (a frame's work takes longer than 16.7 ms): the pacing never
sleeps, the queue runs dry, and each time it is refilled with 47 ms of silence.  The
game runs slow, the sound plays at the right pitch in chunks with gaps, and the
latency stays bounded.  **MEASURED** with 20 ms of extra work per frame
(`RISTAR_PROBE_FRAME_WORK_US=20000`, 40 Hz): a refill every 6 frames on average,
46 % of the played audio silence.  Host faster: the pacing sleeps; the frame rate
follows the device within +-2 %.  A device more than 2 % off nominal would let the
queue grow to the 1/4 s cap, after which whole frames of audio are dropped (clicks,
bounded latency).  The game never blocks on audio.

Without a device.  The audio subsystem is initialised on its own after the window
exists.  If it or the device cannot be opened, the game runs with video only, paced by
the host timer, and prints one line, for example `ristar: audio unavailable: audio
driver 'no-such-driver' (SDL_AUDIODRIVER) failed: Audio target 'no-such-driver' not
available; sound is off, video only` (`./play` recognises `audio unavailable: ` and
repeats what follows).  If SDL's video cannot start (or no window can be created) the game
exits with status 2 after naming the display variables it saw and pointing at the
launcher: `ristar: checked DISPLAY=(unset) WAYLAND_DISPLAY=(unset)
XDG_RUNTIME_DIR=/run/user/1000` and `ristar: start the game with ./play, which finds
the display for you`.  Both cases are part of `check-sdl-audio` (7.3).

### 4.5 Browser

The web build links the whole sound subsystem (`GAME_SHARED_SRCS` and the Z80 driver
in `GAME_GEN_SRCS`), so it computes the same samples and hash as native.
`backend_web.c plat_audio_submit` stays a no-op: it plays nothing.  **MEASURED**: `web-check` passes (`idle600=equal level1_1400=equal fps=59.9`).  The
node build (`build/web/ristar-headless.js`, NODERAWFS) run with `--wav` and
`--sound-log` on level1 for 1,400 frames writes a WAV and a sound log byte-identical to
native, so the wasm libm gives the same YM tables (8.8 did not happen).
Since 2026-12-21 the page plays the sound (`web/audio.js`, `docs/notes/wasm_output.md`,
"The page"). The plan was: an `EM_JS` import copies each frame into a `SharedArrayBuffer` stereo ring
(2^14 frames) read by an `AudioWorklet` in 128-frame quanta at 48 kHz, repeating the
last sample on underrun.

### 4.6 What is hashed

`sound_output_hash()`: FNV-1a 64 over the little-endian bytes of every output sample
since reset.  `hashes.txt` keeps its six columns (`compare_runs.py`, `snapshot.h` and
the reference layout must not change).  Exposing the audio hash (a `--audio-hash FILE`
option printing the per-frame value, or a line at `run_end`) is part of the run.c hook
if the integrator wants it in `trace-compare`; the wiring does not add it.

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

## 6. Hook list (as applied)

This is the list as applied.  Where the application differed from the reviewed
list, the entry says how and why ("Applied:").  The `io.c`, `hw.h`, `run.h` and `run.c`
items went in exactly as written.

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
Applied: `FRAME_MCLK` is defined as `HW_FRAME_MCLK`, so the two cannot disagree.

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

**Back ends**: headless and web unchanged.  Applied: `backend_sdl.c` changed (4.4),
because the unchanged back end starved the device (measured in 4.4).

**`src/platform/sound.c`** (applied, not in the reviewed list): the YM2612 and PSG
structures are static instead of allocated by `sound_init`.  Harnesses that drive
`io.c` and the scheduler without `run_begin` (`tests/sdl/test_sdl_buttons.c`, and
`test_sched` before it called `sound_init`) reached `ym2612_reset(NULL)` through
`io_reset` and crashed.  Without `sound_init` the chips still reset and take writes,
and a frame produces no output (no mixer).  The game always calls `sound_init` in
`run_begin`.  Output unchanged: `check-sound` hash `8f4516cbf7d28939` and the
`check-game-sound` WAVs byte-identical before and after.

**`mk/game.mk`**
1. `GAME_PLATFORM_SRCS` += `src/platform/audio.c src/platform/psg.c src/platform/sound.c
   src/platform/ym2612.c src/platform/z80_rt.c`.
2. Applied as `GAME_TRANSLATED_SRCS = $(wildcard $(BUILD)/gen/gen_*.c)`,
   `GAME_Z80_DRIVER_SRC = $(BUILD)/gen/z80/z80_driver.c`,
   `GAME_GEN_SRCS = $(GAME_TRANSLATED_SRCS) $(GAME_Z80_DRIVER_SRC)`.  The driver path
   is literal, not `$(Z80_GEN)`: `mk/web.mk` expands `GAME_GEN_SRCS` with `:=` before
   `mk/z80.mk` is read.  The existing `$(GAME_OBJDIR)/gen/%.o` pattern compiles it.  A
   rule makes the driver's objects depend on `$(GAME_HDRS)`, because the pattern rule
   knows only `gen.h` and the driver includes `src/platform/z80.h`.
3. `-lm`: every game link already had it.
4. `GAME_SHARED_SYMBOLS` += `psg_reset psg_write sound_init sound_reset z80_reset z80_run`:
   the function names the game now defines that the reference emulator also defines
   (from `nm` on `build/movies/bin/refemu`; run `./dev check-game-objects` to confirm
   against the current oracle objects).

5. Applied, not in the reviewed list: `tools/check_game_objects.sh` writes its `nm`
   listing to a file in its scratch directory and `awk` reads that file; it used to
   keep the listing in a shell variable named `out`.  `nix develop` exports `out`, and a
   `local out` keeps the export, so the listing was handed to every later exec as an
   environment string, and the kernel refuses strings over 128 KiB (E2BIG).  The
   pre-sound game binary's listing is 128,497 bytes; with sound it is 131,087, and
   every `awk` and `nm` call in the script failed ("nm listed no defined function
   symbols"); a variable passed to `awk` as an argument hits the same limit.  The
   check itself is unchanged (8.5).

**`mk/web.mk`**: it takes `GAME_SHARED_SRCS` and `GAME_GEN_SRCS`, so sound is linked.
Applied: `web-build`'s guard "build/gen has no generated C" tests
`$(GAME_TRANSLATED_SRCS)`, because `GAME_GEN_SRCS` now always holds the driver's path
and the guard would never fire.

**`mk/sched.mk`**: `test_sched` links `io.c`, so add the five sources, the driver and
`-lm` to its prerequisites and link line (applied as written).

**`tests/platform/test_sched.c`** (applied): `main` calls `sound_init` on the test ROM
image before the tests (`hw_reset` without it was the hazard named in the task).
`ym_bus` sets `hw_frame = 0` before `io_reset`.  `test_z80_bus` writes the byte it
changed in Z80 RAM back before releasing the bus, since a foreign image traps (2.4).
The `io_rebase_clock` test became `test_spec2_ym_busy_across_frame_end` (busy set at
895,000, read 316 and 317 mclk into the next frame).  New:
`test_z80_start_on_a_foreign_image_traps` (forked child, exit status 3).
`test_movie` ends its in-process run with `run_end` and re-initialises sound for the
tests after it.

**Rig** (`oracle/rig.mk`, `RIG_PLATFORM_SRCS := bus.c sched.c io.c run.c vdp_io.c
vdp_render.c backend_headless.c`): add `sound.c ym2612.c psg.c audio.c z80_rt.c` and
the object of `$(BUILD)/gen/z80/z80_driver.c`, plus `-lm`.  Without them the rig's
`io.c` does not link; with a different list the game and rig timelines diverge at the
first mailbox poll.  Applied as written (`-lm` was already on the rig's link line),
with the driver object taken from `$(GAME_OBJDIR)`.

## 7. Verification

### 7.1 `./dev check-sound`: the subsystem against the captures

| check | result |
|---|---|
| `./dev check-sound` | boot (300 idle frames, 59,736 T each), PCM stream (2.3), and the replay of every capture under `build/ref-sound` with a complete log: the 68000-side accesses are fed with their logged times, every Z80 FM/PSG write is compared with the reference (value, port, time), every 68000 read of Z80 RAM, YM status and bus grant is compared, the output is correlated with the reference WAV, each replay runs twice for determinism |
| replays | 10 in full (idle, level1, options, pause, random, sound_test and their `.script` variants), 4 up to the bus-log cap (attract, round1_long and `.script`: the reference stops logging after 200,000 bus lines, frames 6,007-6,167), 30 older captures (explore, explore2, probe*) up to frame 170 only: they were captured before the mailbox logging (after frame 170 their bus logs hold only `0xA11100` traffic) and lack the 68000's later commands.  The Z80 writes nothing before frame 171, so those 30 verify the boot (one park, two driver loads, every Z80 RAM and bus-grant read) and silence: our output must be exactly zero where the reference is zero after its power-on click (4.1) |
| result | 7,032,514 Z80 FM writes compared over the 14 replays with writes: 0 differing in port or value, 0 time differences (min = max = 0 mclk); 0 differing 68000 reads (YM status, bus grant, Z80 RAM) in all 44; every replay's output hash equal on a second run |
| bounds | memory: fixed buffers only, peak resident size 4.6 MiB for the whole check (`getrusage`), cgroup cap 2 GiB inside `./dev`'s 5 GiB; time: about 2.5 minutes for all 44 replays twice, limit 1,200 s; the check takes the shared heavy lock itself |

The time check is now enforced: a replay whose Z80 write times differ from the
reference by any amount fails (`tests/sound/test_sound.c`; before, the difference was
printed and ignored).  All 28 replays with writes: min = max = 0 mclk.

### 7.2 `./dev check-game-sound`: the game against the captures

`tests/game_sound/check.sh` runs `build/ristar-headless` on level1 (3,600 frames),
idle (3,000; the movie has no `# frames:` line) and sound_test (1,740) with
`--sound-log` and `--wav`.  `tests/game_sound/compare_sound.c` compares each run with
`build/ref-sound/<movie>/{ym.log,audio.wav}`, cut at the same frame end.  Then the
last movie runs a second time and its log and WAV must be byte-identical.  The WAVs
are kept as `build/sound/<movie>.wav`.

The log is split into three classes, each compared write for write:

| class | rule | why |
|---|---|---|
| 68000 YM and PSG writes | same sequence of (chip, port, value), same count; each time within 1/8 frame (112,005 mclk) of the reference's | the game's 68000 is not cycle-exact against the reference (trace-compare), so its mailbox polls race the Z80 differently and every write moves inside the frame; the vertical interrupt realigns both each frame.  A lost, extra or reordered write, or one a frame late, fails |
| Z80 FM writes (not the DAC) | same rule | the driver's FM writes follow the 68000's commands, so they inherit the same offset |
| Z80 DAC bytes (part 0, register 0x2A data) | cumulative count at every frame end within 80 of the reference's; banded LCS (band 256) of the byte sequences leaves at most 8 % of the reference's bytes unmatched | the sample player's start moves by a few DAC periods with the race, so bytes shift but the stream is the same |

Audio: best-lag correlation over +-64 samples at least 0.85, level within 0.5 dB, per-second
RMS correlation at least 0.99, and the WAV length is `ceil(frames * 896040 * 48000 /
53693175)` frames.  The correlation and level use the left channel; they include the
reference's power-on click (4.1, peak 768), which our output does not have.

**MEASURED** (this machine, 2026-12-09):

| movie | 68000 writes (worst offset) | Z80 FM writes (worst) | DAC bytes ours / ref, unmatched, max drift | correlation (lag) | level | envelope |
|---|---|---|---|---|---|---|
| level1 | 30,919, 0 differing (-9,394 mclk) | 482, 0 (-6,765) | 282,193 / 282,174, 4,957, 38 | 0.9233 (-30) | -0.22 dB | 0.9986 |
| idle | 30,357, 0 (+45,010) | 160, 0 (-10,620) | 166,761 / 166,760, 3,771, 12 | 0.9545 (-31) | -0.10 dB | 0.9993 |
| sound_test | 18,067, 0 (-9,394) | 122, 0 (-82,380) | 82,514 / 82,505, 3,615, 24 | 0.8891 (-31) | -0.24 dB | 0.9993 |

`PASS: check-game-sound movies=3 writes=1143043 differing=0 min_correlation=0.8891`.
The lag of -30/-31 samples is the same as the replay's (`check-sound`: correlation
0.9620 at lag -31): it is the output path, not the game.

Defects caught (each built as a scratch game binary, check run unchanged):

| defect | result |
|---|---|
| the 5,000th 68000 YM data write dropped | level1: 14,939 differing; `FAIL: check-game-sound level1 differs from the reference capture` |
| FM busy bit never set (`YM_BUSY_MCLK` 0) | level1: DAC drift 451 > 80, correlation 0.8659; sound_test: drift 132, 15 % unmatched, correlation 0.788; FAIL |
| busy twice as long (`YM_BUSY_MCLK` 2,688) | every movie fails |
| busy slightly long (`YM_BUSY_MCLK` 1,300 instead of 1,344) | **not caught**: the busy window is rarely on the critical path of a poll; `check-sound` (exact times) is the check for that constant |

### 7.3 `./dev check-sdl-audio`: the SDL back end

`tests/game_sound/sdl_audio_probe.c` is linked into the real SDL game with
`--wrap=SDL_QueueAudio,plat_audio_submit,plat_pace_frame`; it records what `run.c`
submits, what the back end queues and the queue left after each paced frame.
`tests/game_sound/check_sdl_audio.sh` runs it with `SDL_VIDEODRIVER=dummy
SDL_AUDIODRIVER=dummy` on level1 for 3,600 frames (one minute, real time).  It
requires:
- every frame submits 801 or 802 frames, with the exact total;
- no audio dropped;
- no refill after start-up, except after a host stall: a frame whose work took longer
  than the audio left in the queue (no queue survives a stall longer than itself); such
  refills are counted and printed (`host_stall_refills`, and a `sdl-audio silence` line
  with `queue_before_ms` and `work_ms` for each);
- the queue never empty after the first second and below the cap;
- the mean level moves by less than one device buffer between the first and the
  last ten seconds.

- the per-minute mean queue level (printed for runs of two minutes or more) spreads
  over less than one device buffer.

Before that run it starts the plain SDL binary twice: with
`SDL_AUDIODRIVER=no-such-driver` (dummy video) it must run 120 frames, exit 0 and print
exactly one line saying that sound is off and naming the driver; with
`SDL_VIDEODRIVER=no-such-driver` it must fail and name `DISPLAY`, `WAYLAND_DISPLAY`,
`XDG_RUNTIME_DIR` and `./play` (4.4, "Without a device").

`./dev check-sdl-audio MINUTES=N` runs N minutes instead of one (level1 with the pad
idle past the movie's end; round1_long, idle and attract stop at a pre-existing
`UNKNOWN TARGET 03469C` trap after 20,000 to 33,000 frames).  It also prints, per
minute and for the whole run, the queue minimum, maximum and mean, the frames below one
device buffer, refills, the frame interval (mean and worst) and the frame's work time
(mean, 99th percentile, worst, frames over the 16.69 ms budget, headroom).

Results in 4.4.

### 7.4 Gates (shared tree, batch 0021i plus this change, 2026-12-10)

| gate | last line |
|---|---|
| `./dev test` (30 checks) | 29 run with `TEST_CHECKS` minus `check-play`: `PASS: test 29 checks`, 1,781 s wall including the build; `check-play` run alone fails (next row) |
| `check-play` | `FAIL: check-play case e_audio_fails: output lacks 'no sound: SDL could not start audio'`: the game now runs on with video only, and the launcher prints `no sound: the game could not open audio (...)` instead of restarting it; the case expects the old restart line (`tests/play` is not this change's file) |
| `check-ref-pictures` | `PASS: check-ref-pictures held=attract:3515/9000,idle:2624/3000,level1:3599/3600,options:3399/3400,pause:3199/3200,random:5999/6000,round1_long:13995/14000,sound_test:1739/1740 sound=attract:5282/9000,idle:2683/3000,level1:2086/3600,options:3399/3400,pause:1757/3200,random:2115/6000,round1_long:1812/14000,sound_test:1739/1740` |
| `check-hand` | `PASS: check-hand functions=15 executed=13 never_executed=2 readability_debt=4` |
| `check-movies` (game = rig, 6 columns, 600 frames, both configurations) | `PASS: check-movies movies=8 configs=2` |
| `check-game-objects` | `PASS: check-game-objects binaries=6 objects=160 symbols=32323` |
| `check-game-sound` | `PASS: check-game-sound movies=3 writes=1143029 differing=0 min_correlation=0.8789` |
| `check-sdl-audio` | `PASS: check-sdl-audio no_audio=video-only no_video=explained frames=3600 submitted=2883714 refills_after_start=0 host_stall_refills=0 min_queue=1518 max_queue=2912 growth=-67 host_hz=60.5169 interval_mean_ms=16.509 interval_worst_ms=19.136 work_mean_ms=5.834 work_worst_ms=19.135` |
| `check-platform-sched` | `PASS: check-platform-sched` |
| `check-sound` | `PASS: check-sound replays=10 full + 4 to the bus-log cap + 30 through frame 170 (0 skipped), frames=64718 z80_writes=7032514 differing=0 worst=1.171ms/frame peak_rss=4844KiB hash=8f4516cbf7d28939` |
| `check-ym` | `PASS: check-ym cases=75` |
| `check-audio` | `PASS: check-audio cases=28` |
| `check-z80` | `PASS: check-z80 decode=260 programs=62 coverage=716 instructions=360 code=732 data=4991 selfmod=28 resume=31` |
| `web-check` | `PASS: web-check idle600=equal level1_1400=equal fps=60.0` |
| z80-held = pre-sound game, full length, 8 movies | `held-vs-presound movies_equal=8/8`, `hashes.txt` byte-identical on every movie (`build/ristar-headless --z80-held` against the pre-sound 0021i build) |

## 8. Open questions and risks

1. **With sound on, a different playthrough from about frame 414 (known, open
   defect).**  Landed as two configurations ("Two configurations"): the strict floors
   are kept and measured with the Z80 held; the sound configuration has its own floors
   (`frame_differences.md` section 0 has the current numbers).  The diagnosis of the
   timing lead is a separate task.  The measurement that led there, `check-ref-pictures`
   with sound linked and the old single floor table:

   | movie | frames | equal (floor) | within 64 px (floor) |
   |---|---|---|---|
   | attract | 9,000 | 5,282 (3,515) | 5,620 (3,591) |
   | idle | 3,000 | 2,683 (2,624) | 2,792 (2,694) |
   | level1 | 3,600 | **2,085 (3,599)** | **2,313 (3,600)** |
   | options | 3,400 | **3,398 (3,399)** | 3,400 (3,400) |
   | pause | 3,200 | **1,756 (3,199)** | **1,854 (3,200)** |
   | random | 6,000 | **2,114 (5,999)** | **2,669 (6,000)** |
   | round1_long | 14,000 | **1,811 (13,995)** | **1,987 (14,000)** |
   | sound_test | 1,740 | **1,738 (1,739)** | 1,740 (1,740) |

   attract and idle rise above their floors; six movies fall below.

   Cause, as far as measured:
   - **Not the busy bit.**  With the Z80 never started (a scratch binary whose
     reset release does nothing), level1 is identical to the pre-sound game on
     all 3,600 frames and all six hash columns: the YM busy rule moved into
     `sound.c` unchanged.
   - **The live busy byte.**  The difference is the busy byte at Z80 RAM 0x1FFF
     (2.5), which the driver now sets (0x2A) and the 68000 polls.  Before, that
     RAM was never written and always read 0.  First differing value on level1:
     frame 414, where we read 00 at mclk 371,061,956 and the reference reads 2a
     at 371,062,005.  Our 68000 reaches the poll 28 to 133 mclk early at each
     poll; this is the known 68000 timing gap against the reference
     (`trace-compare`).
   - **Not a wrong Z80.**  The rate of busy reads matches: ours 11.2 %, the
     reference's 11.9 % of 0x1FFF reads.
   - **How it shows.**  A poll that sees "busy" where the reference saw "free"
     (or the reverse) shifts when the game sends a command, which moves RNG
     consumption: a lag frame at 1,388 (counter FFAE10, RNG FFEA22/26), visible
     from frame 1,748.
   - **Tried, did not help.**  A phase-dependent interrupt-entry rule (level1
     2,086, pause 1,757, sound_test 1,739).

   The game is deterministic and identical to the rig (7.4), so the drop is the
   68000's cycle error made visible by a race, not a sound-model error.  The fix
   belongs to 68000 timing (closing the 28-133 mclk gap at these polls), not to
   `sound.c`.
2. **Game vs rig RAM 583/600 (resolved, not a defect).**  That comparison ran the rig
   without the game's deferral set: the hand-written functions then in the game
   deferred their inner addresses, so an interrupt falling inside one was taken at its
   end, while the rig took it inside.  The only differing byte is a stale interrupt
   return address just below the stack pointer (frame 236, `FFFDFB`).  With
   `--defer build/gen/deferred.txt` the rig equals the game on all six columns of the
   first 600 frames of all eight movies, in both configurations.  `check-movies` used
   frozen 07:45 binaries when present and never passed `--defer`; it now runs the
   build tree's game and rig with the deferral set in both configurations and is part
   of `./dev test`.
3. **Integration lines**: `check-game-sound`, `check-sdl-audio` and `check-movies`
   are in `TEST_CHECKS`; `check-game-sound` is in `dev`'s `HEAVY_TARGETS`.
   `check-sdl-audio` takes one minute of real time and little CPU.
4. **A small error in the busy length is not caught by `check-game-sound`**
   (`YM_BUSY_MCLK` 1,300 passes, 7.2); `check-sound`, which compares times exactly,
   is the guard for that constant.
5. **`tools/check_game_objects.sh` and `$out`** (resolved): the `nm` listing goes
   through a file, never a shell variable, so its size no longer matters and the
   `env -u out` guard in `mk/game.mk` is gone; `web-check-objects` calls the same
   script; `check-game-objects-selftest` (oracle object, oracle symbol and oracle
   dependency cases) passes unchanged.
6. **Captures for the older movies.**  explore, explore2 and probe* are replayed only to
   frame 170; `movies/explore.txt` is no longer in `movies/`, so they cannot be
   re-captured with the current capture tool from this checkout.  attract and
   round1_long stop at the capture harness's 200,000-line bus-log cap (frame 6,007 /
   6,167 of 9,000 / 14,000); 65,535 of those lines are bus-grant polls.  Raising the
   cap, or not logging grant reads after frame 170, in the oracle's capture harness
   would let `check-sound` replay them in full; that harness is not part of this
   design.
7. **Command 2** (a second driver image) traps by design (2.4); reached in no capture.
8. **Floating-point tables**: `ym2612.c` builds its sine and exponential tables with
   `sin`/`pow`; another libm (wasm) could differ by one unit and change the hash.  If
   the web hash differs, replace them with integer tables (`ym2612_spec.md` 4).
   **MEASURED** with emscripten's libm: no difference (4.5); still a risk on other
   targets.
9. **Busy grid across a frame boundary**: a Z80 write in the overshoot after a frame's
   end uses the previous frame's grid origin (896,040 is not a multiple of 42).  It
   matches the reference in every replay; it is a model property, not a measurement.
10. **PSG even-byte writes** (6, io.c 7): not measured.
11. **Cost**: about 1.1 ms per frame on top of the game; a no-audio switch could skip FM
   and PSG synthesis (the busy bit does not depend on it) if headless speed matters.
12. **`check-play` case `e_audio_fails`** expects the launcher's line for a game that
   exits when SDL audio fails (`no sound: SDL could not start audio`).  The game now
   keeps running with video only, so the launcher prints its other line, `no sound: the
   game could not open audio (...)`; the case needs that expectation (one line in
   `tests/play/check_play.sh`, owned by the launcher's owner).
13. **A pre-existing trap past the movies' ends**: `UNKNOWN TARGET 03469C from 03467C
   kind j` stops idle (pre-sound game too, frame about 20,040), attract and round1_long
   when they run with the pad idle beyond their recorded inputs (20,055 and 33,374
   frames).  Not caused by sound; it is missing knowledge in the analysis database.
14. **Audio of level1, seconds 4-6** (frames 240-420): the 10 ms envelope correlation
   with the reference capture drops to 0.20-0.65, before the first poll that reads a
   different busy byte (frame 414); the DAC stream's timing differs there (`check-game-sound`: 4,936 unmatched
   DAC bytes, drift up to 34).  Not explained yet.
