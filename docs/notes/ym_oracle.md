# YM2612 / PSG oracle

`build/oracle/ym/ymref` turns a register-write log for the Mega Drive's YM2612 FM
chip and SN76489 PSG into signed 16-bit stereo samples.  It is a **test oracle**:
it is built from the reference emulator's own sound cores, compiled in place from
`$GPGX_SRC`, and it is never linked into the game (the `check-game-objects` rule
covers the whole `oracle/` tree).  The clean-room specification it checks is
`docs/hw/ym2612_spec.md`; the PSG is in `docs/hw/psg_spec.md`.

## Which reference core this is

The reference frontend (`oracle/refemu/main.c`) sets `config.ym2612 =
YM2612_DISCRETE` and leaves `config.ym3438` at its zero default.  At `sound_init`,
`config.ym3438 == 0` selects the **MAME-derived OPN2 core** in
`$GPGX_SRC/core/sound/ym2612.c`; the Nuked OPN2 core in
`$GPGX_SRC/core/sound/ym3438.c` is compiled into the reference binary (the build
defines `HAVE_YM3438_CORE`) but is **not selected** at run time.  This is the
configuration the oracle uses (the evidence is `$GPGX_SRC/core/sound/sound.c`,
which branches on `config.ym3438`; `$GPGX_SRC/sdl/config.c` sets that field to 0,
and `oracle/refemu/main.c` never changes it):

| item | value |
|---|---|
| FM core | `$GPGX_SRC/core/sound/ym2612.c` (MAME OPN2 derivative) |
| chip type | discrete YM2612 (Mega Drive model 1: 9-bit DAC carrier mask plus the ladder effect) |
| FM preamp | 100 % (reference front end) |
| FM rate | one sample per 1008 master clocks, the chip's native rate |
| PSG core | `$GPGX_SRC/core/sound/psg.c`, integrated ASIC variant |
| PSG preamp | 150 % (reference front end), panning 0xff |
| PSG synthesis | `$GPGX_SRC/core/sound/blip_buf.c`, band-limited |

This corrects the expectation in `docs/notes/third_party_licences.md` that the
Nuked core is the YM2612 path: it is compiled in, but the frontend's default
configuration does not select it.  The oracle's output therefore has the discrete
chip's constant ladder floor (768 per side in silence), not the Nuked core's
behaviour.

## Build and use

```
./dev check-ym-oracle                 # build, run the self-test, check the specs exist
./dev ym-vectors                      # render every vector, print a hash, check .expect files
./dev -- build/oracle/ym/ymref --help
```

By hand:

```
./dev -- build/oracle/ym/ymref --log tests/ym_vectors/algo0_chain.log \
       --out /tmp/algo0.raw --wav /tmp/algo0.wav --status-log /tmp/algo0.status
```

The tool prints one line per run:

```
<log name> samples=<n> rate=53267 hash=<16 hex digits>
```

The hash is FNV-1a 64 over the raw bytes (little-endian signed 16-bit interleaved
stereo, left first).  `--chip-type enhanced` gives the 14-bit model (no ladder,
zero in silence); `--chip-type integrated` gives the 9-bit model without the
ladder.  The default is the reference's discrete model.

### Log format and time mapping

```
<time> ym <port 0-3> <value 0-255>
<time> psg <value 0-255>
<time> status                 (oracle extension: read the status byte)
end <time>
```

Times are master clock cycles, non-decreasing.  `port` 0/2 are the address ports
of part 0/1; `port` 1/3 are the data ports.  A line starting with `#` is a comment
(the vectors use the first line for their description).  A write at time `t` is
applied after the `ceil(t / 1008)` samples that start before `t`, so it affects the
sample at index `ceil(t / 1008)` and later.  A write exactly at a sample boundary
affects that boundary's sample.  The output has `ceil(end / 1008)` samples.

`status` writes `<time> <hex byte>` to the `--status-log` file (or is ignored if no
file is given).  It models a status read at address port 0, including the reference
front end's busy bit: a data-port write at `t` sets busy until
`(ceil(t / 1008) + 32) * 1008`, and the read returns bit 7 = 1 while
`t < busy_until`.  This extension is not part of the required write-log grammar;
the vectors that use it also ship a hand-written `.expect` file with the status
bytes.

The PSG is rendered through the reference's band-limited synthesiser with the same
1008-master-clock sample period as the FM chip.  The tool mixes the PSG's samples
with the FM core's raw samples; it does not resample the FM path through the
reference's 48 kHz output stage, which is why the FM ladder DC is visible in the
raw output.

## Vectors

All 53 logs live in `tests/ym_vectors/`, each at most 1.7 s.  Hashes are from
`./dev ym-vectors` on this tree; the `.expect` files for `timer_a`, `timer_b` and
`busy_flag` are checked by the same target.

| vector | samples | hash | exercises |
|---|---:|---|---|
| algo0_chain | 53267 | 5db7fceea8214d43 | algorithm 0 chain |
| algo1_stack | 53267 | a414e6df9a72f01b | algorithm 1 |
| algo2_stack | 53267 | 64dbb7c6c2b54523 | algorithm 2 |
| algo3_stack | 53267 | e4b3b5939f29a2a3 | algorithm 3 |
| algo4_dual | 53267 | ff0912aa46990313 | algorithm 4 |
| algo5_fanout | 53267 | b0fe01a1ba2385eb | algorithm 5 |
| algo6_carriers | 53267 | 7ffe9e59275ace8b | algorithm 6 |
| algo7_additive | 53267 | 1d3c1a3ac8e9b343 | algorithm 7 |
| attack_fast | 47941 | e270fb74009e5fab | attack, fast rate, unblocked |
| attack_slow | 85227 | ad2b6a3c608cc4a3 | attack, slow rate |
| both_parts | 53267 | fcd4b031ec0f489b | channel 1 on part 0, channel 4 on part 1 |
| busy_flag | 100 | 93da10eb221f0c23 | busy bit lifetime (with .expect) |
| channel3_special | 63921 | 22e39595abbb7d43 | 3-slot mode, four channel-3 frequencies |
| csm | 63921 | 7c550d490e5061b3 | CSM retrigger |
| dac_and_fm_ch6 | 74574 | 15c1c13e547ea40b | DAC replaces channel 6 FM |
| dac_enable_and_data | 47941 | 884f1c2365fe9093 | DAC enable, four data values |
| dac_stream | 26634 | e27ae5247ed4d47b | 256-step DAC sine at ~8 kHz |
| decay_fast | 37287 | fd4fa234d443f833 | decay, fast, SL 15 |
| decay_slow | 85227 | 0c138026874bf06b | decay, slow |
| detune_sweep | 79901 | 214c5e9583cbd99b | detune 0..7 |
| feedback_0 | 53267 | cf07f96d03aaa7f3 | feedback off |
| feedback_1 | 53267 | 71337108ba9ad74b | feedback 1 |
| feedback_3 | 53267 | 6318610fac1a5973 | feedback 3 |
| feedback_7 | 53267 | bfab26cd71c20cb3 | feedback 7 |
| feedback_sweep | 66584 | 1ee8892991ba34bb | feedback swept while sounding |
| key_on_while_sounding | 74574 | e5b92c121ed8bf6b | key-on in release and sustain |
| keyoff_all_operators | 69247 | 5ab268de9777a07b | all-operator key-off |
| ladder_9bit | 79901 | bbb7b7a1655291f3 | low TL, 9-bit carrier quantisation |
| lfo_am_and_pm | 74574 | 7bcdf5cda499c97b | AMS 3 with PMS 7 |
| lfo_am_depths | 79901 | fa0afbf0b2e9758b | AM depth 0..3 |
| lfo_off_am_enable | 74574 | 92a07b967a738f33 | AM-enabled operator with LFO off |
| lfo_pm_depths | 79901 | 19cff322bf486b93 | PM depth 0..7 |
| multiple_sweep | 90554 | 6d96ea7797069793 | multiple 0..15 |
| operator_key_control | 79901 | f8d0936cbe34f5d3 | per-operator key on/off |
| panning | 69247 | 8fc13e37db38333d | left, right, both, muted |
| psg_channel3_noise | 42614 | 3b2c07570fbc4863 | PSG noise clocked from tone 3 |
| psg_noise_white_fast | 42614 | ffd94f7a39c4acd3 | PSG white noise, rate 0 |
| psg_noise_white_mid | 42614 | 2d2b07492bb502df | PSG white noise, rate 1 |
| psg_noise_white_slow | 42614 | 923da05e8fa7051f | PSG white noise, rate 2 |
| psg_periodic_noise | 42614 | cf71cc87ad06001f | PSG periodic noise |
| psg_tone_volume | 85227 | 52e92b537b8564e7 | three PSG tones and volume steps |
| rate_scaling | 74574 | d0cb7a54e3a3b5ab | KS 0 vs KS 3 |
| release_fast | 47941 | 39076650df2e173b | release rate 15 |
| release_slow | 85227 | 72c839346a8dd2fb | release rate 3 |
| silence_baseline | 53267 | c5955f7eba18357b | idle floor, no writes |
| ssg_eg_hold | 85227 | 7d2967d5c065afa3 | SSG-EG hold/loop shapes |
| ssg_eg_shapes | 90554 | 84e5ba6170913c2b | SSG-EG shapes 8..15 |
| sustain_fast | 74574 | 238cbee991b15f73 | sustain drift, SR 31 |
| sustain_levels | 79901 | 7e684212025223db | SL register swept |
| sustain_slow | 85227 | 5748ffe394bed44b | sustain drift, SR 2 |
| timer_a | 2183 | 44cbf0b703bb9a9b | timer A flag and reset (with .expect) |
| timer_b | 4465 | 8e85b6a01b1aebab | timer B periods (with .expect) |
| total_level_steps | 85227 | d36fe43c56ab6deb | TL 0..127 |

`tests/ym_vectors/*.log` are generated by `oracle/ym/gen_vectors.py`; the `.log`
files are the committed artefacts, the script only lays them out.

## Self-test

`./dev check-ym-oracle` runs `ymref --selftest`, which prints one line per case and
ends with `PASS: check-ym-oracle cases=10`.  The cases:

1. silence is exactly zero with the enhanced (14-bit) model;
2. silence with the reference's discrete model is a constant +768 (the ladder floor);
3. a single sine note (algorithm 7, fnum 1082, block 4, ML 1) has the expected
   fundamental: 0.5 % tolerance by zero crossings, measured -0.05 %;
4. key-off (RR 15) settles about 5.9 ms after key-off, inside the documented release;
5. DAC values on channel 6 give the expected plateau levels and 2048 steps;
6. a PSG tone (N = 100) measures 1118.4 Hz, within 0.5 %;
7. two renders of the same mixed log are byte-identical;
8. timer A flag and busy timing;
9. timer B flag timing;
10. busy flag lifetime.

## Licence terms of the cores

The oracle is a test tool and is not linked into the game, but the terms matter if
anything here is ever redistributed.  From the files read for this task:

- `$GPGX_SRC/LICENSE.txt` is the blanket Genesis Plus GX licence.  It says
  "Unless otherwise explicitly stated, all code in Genesis Plus GX is released
  under the following license" and includes: "Redistributions may not be sold, nor
  may they be used in a commercial product or activity." and "Redistributions that
  are modified from the original source must include the complete source code,
  including the source code for all components used by a binary built from the
  modified sources."  Copyright is held by Charles MacDonald, Eke-Eke, "some
  portions ... Nicola Salmoria and the MAME team".
- `$GPGX_SRC/core/sound/ym2612.c` has **no licence grant of its own**: its header
  contains only the copyright lines "Copyright (C) 2001, 2002, 2003 Jarek
  Burczynski" and "Copyright (C) 1998 Tatsuyuki Satoh, MultiArcadeMachineEmulator
  development", the version and a changelog.  It is therefore covered by the
  blanket `LICENSE.txt` (non-commercial; source publication on modification), not
  by a permissive MAME licence in this tree.
- `$GPGX_SRC/core/sound/psg.c` carries the same non-commercial Genesis Plus GX
  terms in its own header, beginning "Redistribution and use of this code or any
  derivative works are permitted provided that the following conditions are met:
  - Redistributions may not be sold, nor may they be used in a commercial product
  or activity."  Copyright (C) 2016-2017 Eke-Eke.
- `$GPGX_SRC/core/sound/blip_buf.c` states in its header: "Library Copyright (C)
  2003-2009 Shay Green. This library is free software; you can redistribute it
  and/or modify it under the terms of the GNU Lesser General Public License as
  published by the Free Software Foundation; either version 2.1 of the License, or
  (at your option) any later version."  (`LICENSE.txt` repeats it as the "BLIP
  BUFFER LIBRARY".)  This also corrects the "no licence statement" entry for
  `blip_buf.c` in `docs/notes/third_party_licences.md`: the header in this tree does
  carry the LGPL-2.1-or-later terms.
- `$GPGX_SRC/core/sound/ym3438.c` (compiled in, not selected) is Nuked OPN2,
  "Copyright (C) 2017-2022 Alexey Khokholov", LGPL-2.1-or-later.

So the FM and PSG cores are **not** usable in the game under these terms; the
platform layer needs its own synthesis, which is what the specifications in
`docs/hw/` are for.  The oracle may keep using them because it is a test-only
binary.

## Limits

- **No per-channel output.**  The MAME core accumulates all six channels into two
  stereo values before returning, so `--channels` is rejected with an explanation.
  Producing per-channel output would require modifying the core, which this task
  does not do.  The compiled-in Nuked core exposes per-slot accumulators, but it is
  not the reference's default and is not used.
- **FM path is not the reference's 48 kHz path.**  The reference runs FM and PSG
  into a blip buffer at 48 kHz.  The oracle runs FM at the chip's native rate and
  mixes the PSG's band-limited output at the same 1008-master-clock grid.  The
  waveforms are the same signal at a different rate; the reference's 48 kHz
  resampling and DC blocker are not reproduced.
- **PSG rate is an integer 53267 Hz** in the WAV header (the true rate is
  53267.038 Hz); the duration error is 0.00007 %, inaudible but not bit-exact
  against a 48 kHz render.
- **The tool is NTSC-only.**  The event times are master clocks, so a PAL log could
  be rendered by scaling times, but the self-test and the vector headers assume
  53,693,175 Hz.
- **FM tables are built at start-up with libm** (`pow`, `sin`, `log` in the core's
  table initialisation).  Within one build the output is deterministic (the
  self-test renders twice and compares); bit-exactness across different libm
  versions is not guaranteed.
- **Timers and status are only visible through `status` events.**  A status read
  triggers the chip update to the read time; the busy bit is the front end's
  coarse model, not the chip's.  There is no interrupt line, matching the
  reference core.
- **The log contains writes only.**  Reads other than `status` (for example the
  game's polling of a register) cannot be represented; they do not change the chip
  state, so a log of writes is sufficient for audio.
- **DAC writes are 0x2A/0x2B on part 0 only** in the reference; the oracle follows
  that, not a real-chip claim that both parts respond.
- **No Z80 execution.**  The oracle renders whatever DAC stream the log provides;
  the timing of that stream is the log's responsibility, as it is for the game's
  translated driver.

## What the specification could not pin down

- **Whether Ristar's patches enable SSG-EG.**  `docs/notes/z80_driver.md` records
  that the 68000 writes the 0x90-0x9F register range during patch loads, so the
  game *can* use SSG-EG; the values of those writes were not captured.  The
  specification therefore describes SSG-EG but a first implementation may omit it.
- **The real chip's busy duration per register.**  The reference uses a single
  33-sample model for every data write; the real chip's busy time depends on the
  register.  The oracle follows the reference.
- **The exact LFO PM table's hardware meaning.**  The reference has a measured
  7*8*8 quarter table (frequency-number bits by depth by step); the depth in cents
  is documented, but the exact table values are a chip measurement and the
  specification offers both the table description and a sinusoidal
  approximation.
- **Timer B's real decrement granularity.**  The reference decrements by the
  update batch size and reloads modulo the period; a per-sample decrement is
  equivalent for the sticky status flag but not for a cycle-exact interrupt (which
  the core does not model).
- **The 9-bit DAC and the ladder.**  The reference's ladder is a model
  (+128 for non-negative channel outputs, -96 on an enabled negative side, -128 on
  a muted negative side).  The real chip's DAC is a resistor ladder whose exact
  transfer function is not reproduced here; the specification marks the model as
  reference behaviour.
- **The game's actual DAC emulation rate.**  The Z80 driver's loop timing is the
  sample clock (see `docs/notes/z80_driver.md` §5); the oracle has no Z80, so the
  pitch of a rendered DAC stream is only as good as the log's event times.
- **The PSG's use by this game.**  The docs note says neither CPU touches the PSG
  and the ROM contains no PSG write; the oracle implements it only for
  completeness and for tests.
