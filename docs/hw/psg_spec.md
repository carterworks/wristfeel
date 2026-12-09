# SN76489 PSG behaviour specification

Clean-room description of the PSG inside the Mega Drive's integrated chip (the
SN76489-compatible ASIC variant), written for the platform layer.  It covers only
what a reimplementation needs.  The Z80 driver never writes the PSG, but the 68000
does: level1 logs 8,517 PSG writes from the 68000 side (port 0xC00011), so the PSG is
part of the game's sound.

Tags: **D** = documented SN76489 behaviour; **R** = how the reference models it;
**M** = measured from the reference's output (black box) for this document.  Section
8 lists the measurements and how to repeat them.

## 1. Clock and time base

- The PSG input clock is the master clock divided by 15:
  `53,693,175 / 15 = 3,579,545 Hz` on NTSC.
- The tone counters and the noise generator run at the input clock divided by 16.
  The reference expresses this as one "M-cycle" of 16 input clocks = **240 master
  clocks**.  **R**
- The PSG core is fed register writes with master-clock timestamps.  Before a write
  is applied, the core advances its internal state to the write time, rounding its
  clock up to a 240-master-clock boundary.
- The reference renders the PSG through a band-limited delta synthesiser (the same
  resampler it uses for FM) at the output sample rate.  The chip itself has no
  sample rate.  The oracle uses the same synthesiser with a sample period of 1008
  master clocks, so both chips share one time base.

## 2. Register interface

Writes are one byte at a time, memory-mapped at 0x7F11 in Z80 space (0xC00011 from
the 68000 side).

If bit 7 of the byte is set, bits 6-4 select a register index 0..7 and the low four
bits are the low nibble of the new value; the index is latched.

If bit 7 is clear, the byte updates the latched register:

| index | channel | meaning |
|---|---|---|
| 0 | tone 0 | frequency low nibble (when bit 7 set) |
| 1 | tone 0 | 4-bit attenuation |
| 2 | tone 1 | frequency low nibble |
| 3 | tone 1 | attenuation |
| 4 | tone 2 | frequency low nibble |
| 5 | tone 2 | attenuation |
| 6 | noise | control |
| 7 | noise | attenuation |

For the three frequency registers the 10-bit period is split: a latched write
carries bits 3-0, a non-latched write carries bits 9-4 in its low six bits.  Either
half updates the period; the other half keeps its last value.  **D**

The attenuation nibble is 0 = loudest, 15 = off.  **D**

### 2.1 Reset state

**M**: every attenuation is **15 (muted)**: the reference renders exactly zero from
reset until a volume write (`psg_reset_idle`), and a frequency write alone stays
silent.  The tone periods are 0 (behaves as period 1); the register latch is 3 (tone
2 attenuation); the noise shift register is `1 << 15`; every generator polarity is
low; the internal clock counter is 0.

## 3. Tone channels

Each of the three tone channels has a 10-bit period `N` and a square-wave output.

- The output polarity toggles every `N` M-cycles, i.e. every `N * 240` master clocks.
  A full square-wave period is `2 * N` M-cycles.
- Frequency: `f = 3,579,545 / (32 * N) = 53,693,175 / (480 * N) Hz`.
  **M**: with N = 100 the oracle measures 1118.61 Hz, matching the formula.
- `N = 0` behaves as `N = 1` on the integrated Mega Drive ASIC; on the discrete
  SN76489 it behaves as `0x400`.  **R**; the reference uses the integrated rule for
  the Mega Drive.
- The counter is shared with the noise generator when noise control selects the
  tone-3 rate (section 4).
- A frequency write takes effect immediately; it does not reset the current
  half-period counter.

The output is a square wave with no interpolation; the reference's band-limited
synthesiser removes most of the harmonics above half the output rate.  The chip's
output is mono.  The reference duplicates it to left and right at the configured
pre-amplification.

## 4. Noise generator

- The shift register is **16 bits** (bits 15..0), reset and reloaded to `0x8000`.
  **M**: the reference's white noise repeats every **57,337 shifts** (zero mismatches
  at that lag over 139,824 shifts; not at 32,767 or 65,535), which is the sequence of
  a 16-bit register with taps 0 and 3 started from `0x8000`.
- It shifts right by one on every positive output polarity edge; the new bit 15 is
  `bit0 XOR bit3` for white noise and `bit0` for periodic noise.  Periodic noise
  therefore repeats every **16 shifts** (one high bit in sixteen).  **M**
- The output is bit 0 of the register.
- Noise control bits:
  - bit 2: 1 = white noise (XOR feedback), 0 = periodic noise (feedback = the bit
    shifted out).
  - bits 1-0: frequency select.  0, 1 and 2 give fixed rates; 3 clocks the noise
    generator from tone channel 3's counter.
- Fixed rate `n` (0..2): the polarity toggles every `(16 << n)` M-cycles, and the
  register shifts on the positive edge, so the shift period is `2 * (16 << n)`
  M-cycles:
  `f_shift = 3,579,545 / (512 * 2^n) = 6991.3 / 2^n Hz`.
  **R**: this is the reference's rate; the audible white-noise character comes from
  this shift rate and the 15-bit polynomial.
- When noise control selects tone channel 3, the register shifts on every rising
  edge of tone channel 3's square (once per `2 * N3` M-cycles), so tone 3 and the
  noise share one counter and phase.  **M** (bit sequence equal to the reference;
  see section 8 for the limits of that comparison)
- A noise-control write forces the shift register to `1 << 15` (output low) and
  resets the channel's pending delta; the next shift starts a new sequence.
  **R**
- The noise output is a two-level square (the LFSR's bit 0), attenuated by the
  noise volume nibble.

## 5. Volume

The 4-bit attenuation `n` maps to a 2 dB-per-step scale:

```
gain(n) = 10^(-n / 10)        (n = 0..14)
gain(15) = 0                  (off)
```

**M**: in the units of the reference's output, where one FM channel at full scale is
+/-8191 (ym2612_spec.md 11), a PSG channel at attenuation 0 is a **+/-2040** square:
measured as the RMS of a long tone (`psg_tone_volume`, steps within 0.05 dB of 2 dB).
The table `psg.c` uses, `round(2040 * 10^(-n/10))`:

```
2040, 1620, 1287, 1022, 812, 645, 512, 407, 323, 257, 204, 162, 129, 102, 81, 0
```

**PSG-to-FM ratio**: one PSG channel at full volume is `2040 / 8191 = 0.249` of one FM
channel at full scale (-12.1 dB).  The mixer adds the PSG sum and the FM sum with the
same gain; there is no other PSG scaling.  **M**

A volume write applies immediately to the current output level; if the channel is
currently high, the level change is applied from the next internal cycle (the
reference schedules it as a delta at the current timestamp).

## 6. Mixing

All four channels are summed into one mono value per M-cycle (240 master clocks),
copied to both stereo sides; there is no per-channel panning.  The reference resamples
the PSG with a band-limited synthesiser and removes DC from its output; `psg.c`
produces the raw two-level squares at the native M-cycle rate and leaves resampling
to `audio.c`.  The DC removal is why the reference's periodic noise has RMS 1001
where the raw square has 2040: one high bit in sixteen has an AC RMS of
`4080 * sqrt(15/256) = 988`.  **M**

## 7. What a first implementation may simplify

1. **Use a plain square/noise generator at the output rate** instead of the
   band-limited synthesiser.  The aliasing is audible on high notes but the pitch
   and volume are right; a one-pole low-pass at about 10 kHz is a reasonable
   compromise.
2. **Do not skip the PSG**: the 68000 writes it during play (section intro).
3. **Skip the DC blocker** if the output is a plain square wave; a square wave has
   no DC when its duty is exactly 50 %, but the reference's delta mixer removes any
   offset from volume changes anyway.
4. **Treat period 0 as 1** (integrated rule); do not implement the discrete 0x400
   rule unless a discrete machine is emulated.

## 8. Measurements and their limits

`./dev -- python3 tests/ym/measure_psg_noise.py` renders the PSG vectors with the
reference and with `psg.c` and compares the noise bit sequences.  It detects each
shift in the reference's 53,267 Hz output from the output's sign and tries 16
sampling phases of our native-rate output, because a shift clock faster than the
reference's sample rate can land between two of its samples.

| vector | shift period | mismatching bits at the best phase | RMS reference / ours |
|---|---|---|---|
| psg_noise_white_fast | 7,680 mclk | 0 / 5,582 | 1979 / 2040 |
| psg_noise_white_mid | 15,360 mclk | 0 / 2,785 (26 at the fixed phase 0.5 that `ym-compare` uses) | 1998 / 2040 |
| psg_noise_white_slow | 30,720 mclk | 0 / 1,387 | 1968 / 2040 |
| psg_periodic_noise | 30,720 mclk | 0 / 1,387 | 1001 / 2040 (DC, section 6) |
| psg_channel3_noise | 1,920 mclk | 106 / 22,358 | 1755 / 2885 |
| ch3 noise, tone 3 muted | 1,920 mclk | 1 / 22,358 | 1737 / 2040 |
| ch3 noise, tone 3 period 64 | 30,720 mclk | 0 / 1,387 | - |

`psg_channel3_noise` shifts every 1.90 reference samples and also plays tone 3 at
27,965 Hz, above the reference's 26.6 kHz Nyquist frequency, where the band-limited
synthesiser removes it (our RMS `sqrt(2) * 2040 = 2885` includes it).  Muting tone 3
leaves 1 mismatch in 22,358, and slowing the same mode to period 64 leaves none, so
the remaining mismatches are the sampling of the reference, not a different
sequence.  The `ym-compare` classification of `psg_noise_white_mid` and
`psg_channel3_noise` as audible comes from those two sampling effects.

