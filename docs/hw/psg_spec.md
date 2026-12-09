# SN76489 PSG behaviour specification

Clean-room description of the PSG inside the Mega Drive's integrated chip (the
SN76489-compatible ASIC variant), written for the platform layer.  It covers only
what a reimplementation needs; the game itself does not use the PSG (see
`docs/notes/z80_driver.md`), so this is for completeness and for a player that
mixes both chips.

Tags: **D** = documented SN76489 behaviour; **R** = how the reference models it;
**M** = measured from the oracle for this document.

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

**R**: all eight registers zero; the register latch is 3 (tone 2 attenuation); the
noise shift register is `1 << 15`; every generator polarity is -1; the internal
clock counter is 0; every tone period is 0, which behaves as period 1 (integrated
variant).  The reference's reset comment says this power-on state was verified on
the integrated ASIC.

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

- The shift register is **15 bits** on the integrated Mega Drive ASIC (the discrete
  SN76489 uses a 14-bit register with different taps).  **R**; the reference selects
  the width from the chip type.
- It shifts right by one on every positive output polarity edge.  The new input bit
  is the XOR of register bit 0 and register bit 3 (taps 0 and 3) for the 15-bit
  variant.  For the 14-bit variant the reference uses taps 1 and 2.  **R**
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
- When noise control selects tone channel 3, the noise generator uses channel 3's
  period increment and its current counter phase.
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

**M**: the reference stores the integer table
`2800, 2224, 1766, 1403, 1114, 885, 703, 558, 443, 352, 280, 222, 176, 140, 111, 0`
(the first value is the reference's full-scale constant; each entry is a truncated
`2800 * 10^(-n/10)`).

The per-channel output amplitude is `gain(n) * preamp / 100`, where the reference's
preamp is 150 for the Mega Drive (so a maximum-volume channel reaches 4200).  This
preamp is a front-end choice, not a chip property.  **R**

A volume write applies immediately to the current output level; if the channel is
currently high, the level change is applied from the next internal cycle (the
reference schedules it as a delta at the current timestamp).

## 6. Mixing

All four channels are summed.  The reference's mixer uses a single band-limited
buffer for the PSG and adds the deltas at the internal clock timestamps; the buffer
has a DC blocker, so a constant level decays instead of producing a DC offset.  The
sum is mono and is copied to both stereo sides.  There is no per-channel panning in
the chip or in the reference's PSG path.

## 7. What a first implementation may simplify

1. **Use a plain square/noise generator at the output rate** instead of the
   band-limited synthesiser.  The aliasing is audible on high notes but the pitch
   and volume are right; a one-pole low-pass at about 10 kHz is a reasonable
   compromise.
2. **Skip the PSG entirely for this game.**  Neither the 68000 nor the uploaded Z80
   driver touches it (`docs/notes/z80_driver.md`), so the first sound milestone can
   leave it out.  The reference still calls it, so tests that compare whole-chip
   output must include it.
3. **Skip the DC blocker** if the output is a plain square wave; a square wave has
   no DC when its duty is exactly 50 %, but the reference's delta mixer removes any
   offset from volume changes anyway.
4. **Treat period 0 as 1** (integrated rule); do not implement the discrete 0x400
   rule unless a discrete machine is emulated.
