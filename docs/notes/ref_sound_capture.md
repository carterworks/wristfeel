# Reference sound capture

Golden data from the reference emulator playing the two recorded input movies. Everything
here is produced under `build/ref-sound/<movie>/` and is never committed. The game's own
platform layer does not link any of this; it is oracle-side test data only.

Commands:

```
./dev ref-sound                 # both movies: idle and level1
./dev ref-sound MOVIE=idle      # one movie
./dev check-ref-sound           # runs both movies and checks everything below
```

`ref-sound` uses `build/oracle/refemu-sound`, the same frontend as `build/oracle/refemu`
with one link-time addition (`-Wl,--wrap=z80_run`) for the Z80 instruction trace. No
third-party source file is modified. The plain `build/oracle/refemu` and its outputs are
unchanged. A movie's capture is rebuilt when its movie file or the harness binary changes;
to force a fresh capture, remove `build/ref-sound/<movie>/`.

## 1. Files per movie

| file | content |
|---|---|
| `ym.log` | every YM2612 and PSG write, with the writing CPU, plus frame and end markers |
| `ym_render.log` | the same YM/PSG writes in the renderer format (`<time> ym <port> <value>`, no who/frame lines); accepted by `build/oracle/ym/ymref` |
| `audio.wav` | the emulator's mixed FM+PSG output, 16-bit stereo at 48 kHz |
| `z80_trace.txt` | one line per Z80 instruction, frames 166-172: first execution, init, first YM writes |
| `z80_trace_dac.txt` | one line per Z80 instruction, frames 414-416: the first DAC streaming loop |
| `z80ram_0170.bin` | the 8 KiB of Z80 RAM at the end of frame 170 |
| `z80_bus.log` | 68000 accesses to the Z80 bus request/reset registers and to Z80 RAM |
| `run/` | the ordinary run directory (`hashes.txt`, `frames/`, `state/`) used for the hash check |
| `run-z80trace/` | scratch run directory of the 417-frame DAC-trace pass |

Sizes (bytes, current recordings):

| file | idle | level1 |
|---|---:|---:|
| `ym.log` | 8,375,538 | 13,721,531 |
| `ym_render.log` | 6,957,766 | 11,485,801 |
| `audio.wav` | 9,612,420 | 11,534,896 |
| `z80_trace.txt` | 1,097,440 | 1,097,440 |
| `z80_trace_dac.txt` | 1,154,960 | 1,154,960 |
| `z80_bus.log` | 3,548,670 | 4,171,480 |
| `z80ram_0170.bin` | 8,192 | 8,192 |

The two Z80 traces are byte-identical for both movies: the Z80 side before frame 417 does
not depend on the movie input. They can be copied between the two directories without
changing anything.

## 2. Write log format and time base

`ym.log` lines:

```
<time> ym <port 0-3> <value hex> <who>
<time> psg <value hex> <who>
frame <n> <time>
end <time>
```

`who` is `m68k` or `z80`. Ports 0 and 2 are the address latches of YM parts 0 and 1; ports
1 and 3 are the data ports that apply the latched register. `value` is two lowercase hex
digits. The PSG has no port: `<time> psg <value> <who>`.

Events are sorted by `<time>`; an event whose timestamp falls past the nominal frame
boundary is written under the next frame marker, so the whole file is non-decreasing in
time. Ties keep execution order. The `frame` line is the nominal frame start (the sum of
the previous frame lengths); the first event of a frame can be a few hundred master clocks
after it because the CPUs carry their overshoot across the frame boundary. This matters
for the Z80: its core charges an instruction's T-states before executing it, so a write at
the end of a scanline can be timestamped a few clocks past the nominal frame end and is
then listed under the next frame.

Time unit: **master clock cycles from power-on**, one unit per master clock, 53,693,175 Hz
for NTSC. One 68000 cycle is 7 master clocks, one scanline 3420, one NTSC frame 896,040.
The core gives the harness within-frame counters (`m68k.cycles` and `Z80.cycles`); the
harness accumulates `mcycles_vdp` after every frame into `sound_base` and logs
`sound_base + cycles`. The YM hook receives exactly the cycle value the core passes to
`fm_write` (`m68k.cycles` or `Z80.cycles`, including the 7-mclk Z80 bus latency where the
core adds it). The 68000 PSG hook runs before the write at `m68k.cycles`; the Z80 PSG path
uses `Z80.cycles`. Granularity is therefore one master clock, but the underlying CPU
timing is the core's: 7-mclk 68000 cycles and 15-mclk Z80 T-states.

`ym_render.log` is the same event stream without the `who` column and without `frame`
lines, with decimal values and a final `end <time>`; this is the format read by
`oracle/ym/ymref.c` and the logs in `tests/ym_vectors/`. Example:

```
3367910 psg 159
151200479 ym 0 43
end 2688120000
```

## 3. Audio

`audio.wav` is the emulator's own mixed output: 48,000 Hz, 16-bit little-endian stereo,
written from `audio_update()` once per frame. The core is configured by
`oracle/refemu/main.c` as follows:

| setting | value |
|---|---|
| output rate | 48,000 Hz (`audio_init(48000, 0)`) |
| resampler | blip buffer, FM at 53,267 Hz and PSG at its own rate, mixed to 48 kHz |
| FM core | MAME-derived OPN2, `config.ym2612 = YM2612_DISCRETE`; `config.ym3438 = 0`, so the compiled Nuked core is not selected |
| PSG core | `PSG_INTEGRATED` (Mega Drive ASIC clone) |
| FM preamp | `config.fm_preamp = 100` |
| PSG preamp | `config.psg_preamp = 150` |
| high quality | `hq_fm = 1`, `hq_psg = 1` |
| filter | `config.filter = 0` (no low-pass, no 3-band EQ) |
| other audio | no CD, PCM or cartridge audio streams |

The WAV is the mixed, resampled output, not the raw chip stream. A render from
`ym_render.log` through `build/oracle/ym/ymref` runs at 53,267 Hz and has the discrete
YM2612 ladder offset (+768 per side) in silence; the emulator's WAV is 48 kHz and has no
offset in silence. Compare envelopes and timing, not samples, between the two.

## 4. Statistics

Both logs are non-empty and time-ordered. `tools/sound_log.py stats <log>` reproduces these
tables.

| movie | frames | events | YM writes | PSG writes | from 68000 | from Z80 |
|---|---:|---:|---:|---:|---:|---:|
| idle | 3000 | 364,037 | 359,622 | 4,415 | 30,357 | 333,680 |
| level1 | 3600 | 595,749 | 587,232 | 8,517 | 30,919 | 564,830 |

The "from 68000" column includes PSG writes: 25,942 YM + 4,415 PSG for idle, 22,402 YM +
8,517 PSG for level1. The Z80 column is all YM (DAC data/control).

| movie | port 0 | port 1 | port 2 | port 3 | per frame mean / min / max |
|---|---:|---:|---:|---:|---|
| idle | 174,569 | 174,569 | 5,242 | 5,242 | 121.346 / 0 / 472 |
| level1 | 290,608 | 290,608 | 3,008 | 3,008 | 165.486 / 0 / 474 |

| movie | first event | last event | end |
|---|---|---|---|
| idle | 3,367,910 (0.063 s) | 2,687,328,334 (50.050 s) | 2,688,120,000 (50.064 s) |
| level1 | 3,367,910 (0.063 s) | 3,225,738,405 (60.077 s) | 3,225,744,000 (60.077 s) |

### Chip features actually used

| feature | idle | level1 |
|---|---|---|
| distinct resolved YM registers | 148 | 149 |
| LFO register 0x22 | never written | never written |
| timer period registers 0x24/0x25/0x26 | never written | never written |
| timer control 0x27 | 9 writes, all value 0x00 | 15 writes, all value 0x00 |
| channel 3 special / CSM (0x27 bits 7-6) | mode 0 only | mode 0 only |
| SSG-EG (0x90-0x9F with bit 3 set) | never written | never written |
| DAC control 0x2B | 86 writes: 0x80 x43, 0x00 x43 | 253 writes: 0x80 x130, 0x00 x123 |
| DAC data 0x2A | 166,760 writes | 282,174 writes |
| DAC enabled periods | 40, 21.703 s total | 121, 36.527 s total |
| PSG tone 0/1/2, noise | all four channels used | all four channels used |

The YM registers written are the usual operator groups (0x30-0x8E with the unimplemented
low nibbles 3/7/B/F absent), 0xA0-0xA6 and 0xB0-0xB6 on both parts, 0x28 for key-on, and
0x2A/0x2B for the DAC on part 0. Level 1 also writes part-0 register 0xCC six times (data
0x14, 0x18, 0x1C, 0x20, 0x24, 0x10); 0xCC is not in the standard YM2612 map and the
reference core ignores it. A native register file should accept and ignore it (or store it
consistently) so the write sequence still matches.

PSG writes by latched register:

| register | idle | level1 |
|---|---:|---:|
| 0 tone0 | 676 | 1,810 |
| 1 volume0 | 380 | 1,656 |
| 2 tone1 | 668 | 1,578 |
| 3 volume1 | 372 | 544 |
| 4 tone2 | 1,068 | 1,328 |
| 5 volume2 | 158 | 164 |
| 6 noise | 2 | 2 |
| 7 noise-volume | 1,091 | 1,435 |

This contradicts `docs/notes/z80_driver.md` section 6.4 ("PSG not used by this game in
either movie"). The reference shows 4,415 / 8,517 PSG writes, all from the 68000, with tone,
volume and noise registers. The first is a four-channel mute (0x9F, 0xBF, 0xDF, 0xFF) at
frame 3; the music and effects use all four channels afterwards. A native platform that
omits the PSG will not match the reference audio.

## 5. Level-1 FM write count against `z80_driver.md`

`docs/notes/z80_driver.md` reports 5,402 68000-side YM writes for level 1 (3,372 on part 0,
2,030 on part 1; its table also says "5402 status reads", but 3,372 + 2,030 = 5,402, so the
figure is the write count). The reference run over frames 0-798 gives:

```
m68k YM writes: 5,398  (part 0: 3,368, part 1: 2,030)
all sources:   14,324  (the Z80 DAC adds 8,926)
```

Part 1 matches exactly; part 0 is four writes (two register writes) short. The note's
figure came from the translated game, which has no Z80: its `0x1FFF` busy flag is always
zero, while the reference runs a real Z80 that sets the flag and changes the 68000's
bus-gate polling path. The note's "632 frames" is frames 167-798; our count over 0-798 is
the same because there are no 68000 YM writes before frame 168. The capture itself is
consistent with the note's idle measurement: the diagnostic's idle log has 25,942 WRIO
lines and the reference has exactly 25,942 68000 YM writes in idle.

## 6. Z80 RAM and the driver image

`z80ram_0170.bin` is the raw 8 KiB at the end of frame 170 (after the driver load and the
first mailbox traffic). The code part, Z80 RAM 0x0000-0x02DB inclusive (732 bytes), equals
ROM 0x0CC599-0x0CC874 byte for byte:

```
sha1  c0df5739f8cc3b1dec4d376dfe326b1f92d21c47  (both movies, 732 bytes)
```

The full 8 KiB dump has SHA-1 `86736c8ddf2c1a07b00ea841bbcd45a3d162e5aa` for both movies;
it differs from the note's `58a9c47f...` because the note hashed the translated game's Z80
RAM (no Z80 execution), while the reference has run the driver and changed the mailbox and
stack area. The code part is the same in both.

## 7. Listening guide

Play `build/ref-sound/level1/audio.wav` (48 kHz, 16-bit stereo, 60.077 s).

| time | what starts |
|---|---|
| 0.063 s | first sound: the boot code mutes the four PSG channels (0x9F/0xBF/0xDF/0xFF) |
| 2.804 s (frame 168) | first FM writes: the sound driver is loaded and initialised |
| **3.79 s (frame 227)** | **title music**: first sustained 68000 music sequence (first write at 203,463,217 mclk) |
| 8.5-9.0 s | title music ends; the movie presses Start and the screen changes |
| **13.29 s (frame 796)** | **level music**: the 316-write burst with 14 key-ons, then the level sequence and DAC samples (first write at 713,306,656 mclk) |

The WAV envelope confirms it: silence until about 3.5 s, music from 3.79 s to about 8.5 s,
silence from about 9 s to 13 s, and the level music from 13.29 s on. The first DAC sample
stream starts at frame 414 (6.91 s); the title music is the only sustained music in the
first 13 seconds, so the two starts are easy to hear.

## 8. Z80 instruction trace

`z80_trace.txt` covers frames 166-172 (21,933 instruction lines); `z80_trace_dac.txt`
covers frames 414-416 (21,432 lines). The first covers the driver's first execution after
the bus is released, the mailbox init and the first YM writes (0x2B/0x80 and 0x2B/0x00).
The second covers the first DAC stream: the streaming loop writes 0x2A data and 0x4001
values and is the timing-sensitive part the note describes.

Format, one line per instruction, registers **before** execution:

```
<time> <pc> <af> <bc> <de> <hl> <ix> <iy> <sp> [w <addr>:<value> ...]
```

All fields are lowercase hex except the decimal master-clock time; PC and the registers are
four hex digits. `w addr:value` is appended for each memory write to 0x4000-0x7FFF (the YM
window, the bank register at 0x6000) or 0x1FEA-0x1FFF (the mailbox), in execution order,
at most 32 per instruction (`more=N` if an instruction writes more). The first line is a
comment naming the columns. The trace time is the start of the instruction; a write in
`ym.log` is timestamped with the core's cycle counter at the write itself, which for the
Z80 is after the instruction's T-states have been charged. For example the first Z80 YM
write (0x2B) starts at 153,396,405 and is logged at 153,396,600, 195 master clocks
(13 T-states) later.

How it is captured: `oracle/refsound.mk` links `build/oracle/refemu-sound` with
`-Wl,--wrap=z80_run`; `oracle/refemu/main.c` defines `__wrap_z80_run`, which calls
`__real_z80_run(Z80.cycles + 1)` once per instruction while the frame is in the trace
window, and calls the real function once per line outside it. The Z80 core is not modified.
The wrapper does not change the instruction stream: full runs with the trace window active
have the same six frame hashes as the recordings.

What the trace does not contain: instruction fetches and operand reads (the core fetches
through its direct page table), port I/O (the driver has no `IN`/`OUT`), writes outside the
two ranges, interrupt-entry records (the driver never enables interrupts), and frames
outside the windows. For a longer window, rerun with `--z80-trace-from/--z80-trace-to`.

## 9. Z80 bus log

`z80_bus.log` lines:

```
<time> <address> <value> <r|w> <width> frame=<n>
```

It contains every 68000 access to the bus request/reset registers
(0xA11100/0xA11101 and 0xA11200/0xA11201) at all times; every 68000 access to Z80 RAM
(0xA00000-0xA0FFFF) through frame 170 (the boot clear stub, the 8 KiB clear, the code and
data copies, the mailbox init); and after frame 170 only the mailbox range
0x1FEA-0x1FFF (the command slots, the kick byte and the busy-flag polls). Addresses are
24-bit; `value` is masked to the access width; 32-bit accesses are one line with width 4
(the core hook reports them once) while the bus performs two 16-bit writes.

Cap: 200,000 lines. When it is reached the log ends with `capped <n>`. Neither movie
reaches it: idle 98,818 accesses, level1 115,677.

## 10. What was not captured, and why

- **YM/PSG register-file snapshots.** The reference core does not expose the YM2612
  register array or the PSG registers as symbols; the write log is the observable. A
  register file can be reconstructed by applying the log in order.
- **Per-channel audio.** `audio_update()` returns only the mixed stereo buffer. The YM and
  PSG renderers can produce per-chip output from `ym_render.log`, but the emulator's own
  mix is the only golden WAV.
- **Z80 instruction fetches and reads.** The core fetches opcodes through its direct page
  table and has no read hook there; only instruction boundaries and the specified writes
  are captured. The access log in `oracle/z80` has the same limitation.
- **Z80 port I/O.** The driver image contains no `IN`/`OUT`, so there is nothing to capture;
  the Z80 PSG path is instrumented through `z80_writeport` but is unused in these movies.
- **Whole-run Z80 trace.** The trace is a window, not all 3000/3600 frames. A whole run
  would be hundreds of millions of lines; the two windows above are the useful ones.
- **The plain `build/oracle/refemu` and `--z80-trace`.** The instruction trace needs the
  link-time `--wrap`; the plain binary rejects the option with a clear message. All other
  options (`--ym-log`, `--ym-render-log`, `--audio-wav`, `--z80-ram-dump`,
  `--z80-bus-log`) work in both binaries.
- **Bit-identical audio across cores.** The WAV is resampled to 48 kHz and the reference
  uses the MAME-derived OPN2 core with the discrete model. A different FM core will not
  match sample for sample; the log and the six frame hashes are the exact checks.

## 11. Verification

`./dev check-ref-sound` runs both movies and prints `PASS: check-ref-sound` as its
verdict. It checks:

1. `run/hashes.txt` against `build/ref/<movie>/hashes.txt`: all six columns (`fb`, `ram`,
   `vram`, `cram`, `vsram`, `regs`) equal on every frame (3000 / 3600).
2. The write log is non-empty and time-ordered; both Z80 traces are non-empty and
   time-ordered; the bus log is non-empty and time-ordered.
3. The WAV header is 48 kHz, 16-bit stereo and the sample count is within one frame of
   `frames x samples-per-frame` (idle 2,403,094 samples, level1 2,883,713).
4. The 732-byte code part of the frame-170 Z80 RAM dump equals the ROM range by SHA-1.
5. The level-1 68000 YM write count for frames 0-798 is printed next to the note's 5,402
   (see section 5).

The default path was also re-run without any capture option, with the same
`--frame-every 60 --state-every 300 --coverage` arguments as `mk/ref.mk`: all six columns
are equal on all 3000 / 3600 frames. The capture options themselves do not perturb the
emulation; the full runs with every option enabled have the same hashes.
