# YM2612 behaviour specification

Clean-room description of the Yamaha YM2612 FM sound generator as it behaves in a
Mega Drive model 1, written for a fresh implementation of the platform layer.  It
contains no code and no copied identifiers.  It was written from the reference's
observable behaviour (measured with `build/oracle/ymref`, see
`docs/notes/ym_oracle.md`) and from the public register map; where the reference
emulator and the printed documentation are known to differ, the text says which one
a statement describes.

Tags used below:

- **D** = DOCUMENTED: documented chip behaviour, i.e. what the YM2612 data book and
  the widely repeated public register map and hardware notes say.
- **R**: how the reference used to check this port models it.  These statements are
  the ones to follow when the goal is to match the oracle sample for sample.  Every
  **R** statement in sections 1-12 was checked by rendering (so it is also MEASURED).
- **M** = MEASURED: measured from the oracle by black-box rendering (numbers that are
  chip constants rather than choices).

Statements without a tag are common to both or are definitions.

**Status (2026-12-09).**  `src/platform/ym2612.c` built from this text is
sample-identical to `ymref` on all 47 FM vectors in both the enhanced and the discrete
configuration (`./dev ym-compare`), on the 21 SSG-EG logs of
`tests/ym/measure_ssg_eg.py` and on 32 of the 33 LFO-PM logs of
`tests/ym/measure_lfo_pm.py` (the remaining one is described in 7.3).  The
corrections of that date replace earlier text in 1.1, 1.4, 3.3-3.6, 4, 5, 7.3, 10 and
12; `docs/notes/ym_compare.md` lists the defects (YM-D1..D11) they came from.

## 0. Conventions

- Times are master clock cycles.  The NTSC Mega Drive master clock is 53,693,175 Hz.
  One 68000 cycle is 7 master clocks; one scanline is 3420; one NTSC frame is 262
  lines.
- The chip produces one output sample every 1008 master clocks:
  `53,693,175 / 1008 = 53,267.038... Hz` for NTSC.  This is the chip's native rate
  and the rate the oracle writes.  (A PAL machine is 53,203,424 / 1008 = 52,781.2 Hz.)
- **R**: the reference binary for this port compiles the Nuked OPN2 core but does
  not select it; its default Mega Drive configuration is the MAME-derived OPN2 core
  with the **discrete** YM2612 chip type.  That is the model this document follows
  unless a paragraph is marked otherwise.
- `t` is the master clock at which a register write happens.  A write at `t` is
  applied after the samples whose start time is before `t`, i.e. after
  `ceil(t / 1008)` samples; it affects the sample at index `ceil(t / 1008)` and all
  later ones.  A write exactly at a sample boundary affects that boundary's sample.
  **R** (this is the reference front end's synchronisation rule).
- A write to an address port (part 0 ports 0 and 2) only changes that part's address
  latch.  A write to a data port (ports 1 and 3) applies the value to the register
  selected by the same part's latch.
- The chip has two independent register banks selected by the port: part 0 (ports 0
  and 1) and part 1 (ports 2 and 3).  They are the same chip; the split exists so
  that six channels fit into one 8-bit register address.  Channels 1-3 live in part
  0, channels 4-6 in part 1, with the same offsets.

## 1. Register map

### 1.1 Global registers (part 0 only)

| address | bits | meaning |
|---|---|---|
| 0x21 | | test register; **R** ignored |
| 0x22 | 7-4 reserved | |
| | 3 | LFO enable: 1 = running, 0 = held |
| | 2-0 | LFO rate 0..7 |
| 0x24 | 7-0 | timer A period bits 9-2 |
| 0x25 | 1-0 | timer A period bits 1-0 |
| 0x26 | 7-0 | timer B period |
| 0x27 | 7-6 | 00 normal, 01 channel-3 special (3-slot), 10 CSM, 11 CSM plus 3-slot |
| | 5 | reset timer B flag |
| | 4 | reset timer A flag |
| | 3 | enable timer B status flag |
| | 2 | enable timer A status flag |
| | 1 | load timer B counter |
| | 0 | load and enable timer A counter |
| 0x28 | 7-4 | key on for operators 4,3,2,1 (bit 7 = operator 4, bit 4 = operator 1) |
| | 3 | ignored (**M**) |
| | 2 | 0 = channels 1-3, 1 = channels 4-6 (**M**) |
| | 1-0 | channel 0-2 inside the selected group; 3 is ignored (**M**) |
| 0x2A | 7-0 | DAC data byte (part 0 only, **R**) |
| 0x2B | 7 | DAC enable (part 0 only, **R**); other bits ignored |

**R** decodes these addresses only through part 0.  The part-1 page starts at 0x30,
so a write to 0x21-0x2B through part 1 changes the latch but has no effect on the
chip.  **D** documents the timer, LFO, key-on and DAC registers in the low page;
this specification does not claim that the real chip mirrors them in the high page.
**M**: the key-on value selects channels 4-6 with its bit 2 (0xF4 keys channel 4,
0xF6 channel 6); bit 3 has no effect (`both_parts`, `dac_and_fm_ch6`, YM-D3).

### 1.2 Per-channel frequency and control

For a channel 1-3 use part 0 and the offsets below; for channels 4-6 use part 1 and
the same offsets (the latch value has bit 8 set internally; the log format simply
names the part).  `n` is the channel number inside the part (0, 1, 2).

| address | bits | meaning |
|---|---|---|
| 0xA0+n | 7-0 | frequency number low 8 bits |
| 0xA4+n | 5-3 | block 0..7 |
| | 2-0 | frequency number bits 9-7 |
| 0xB0+n | 5-3 | feedback 0..7 |
| | 2-0 | algorithm 0..7 |
| 0xB4+n | 7 | left output enable |
| | 6 | right output enable |
| | 5-4 | amplitude modulation sensitivity 0..3 |
| | 3 | reserved |
| | 2-0 | phase modulation sensitivity 0..7 |

**D**: writing only the low or only the high frequency byte uses the last value of
the other byte; the chip keeps a 10-bit frequency number and a 3-bit block.  **R**:
both bytes participate; writing either recomputes the channel increment.

Channel 3 (part 0, n = 2) has extra registers for the 3-slot mode (section 8):

| address | meaning |
|---|---|
| 0xA8, 0xA9, 0xAA | 3-slot frequency number low bytes, slots 0, 1, 2 |
| 0xAC, 0xAD, 0xAE | 3-slot block and frequency high bits; all three addresses write one shared latch (**R**) |

### 1.3 Operator registers

There are four operators per channel.  The register block order for one operator
group is **OP1, OP3, OP2, OP4**, i.e. within a 16-byte group the offsets 0x0, 0x4,
0x8, 0xC are OP1, OP3, OP2, OP4.  For channel `n` inside a part, add `n`.

| base | register | bits |
|---|---|---|
| 0x30 | detune / multiple | 6-4 detune 0..7; 3-0 multiple 0..15 |
| 0x40 | total level | 6-0 total level 0..127 |
| 0x50 | key scale / attack rate | 7-6 key scale 0..3; 4-0 attack rate 0..31 |
| 0x60 | amplitude mod / decay rate | 7 AM enable; 4-0 decay rate 0..31 |
| 0x70 | sustain rate | 4-0 sustain rate 0..31 |
| 0x80 | sustain level / release rate | 7-4 sustain level 0..15; 3-0 release rate 0..15 |
| 0x90 | SSG-EG | 3 enable; 2 invert; 1 alternate; 0 hold |

Addresses with a low nibble of 3, 7, 0xB or 0xF in these groups are not implemented
and writes are ignored (**D**, and **R**).

### 1.4 Reset state

After reset (**R**, and the values the chip documents where known):

- Every register is 0 after the reset writes, except the pan registers: the reset
  sequence writes pan = 0xC0 (both sides on) for all six channels and algorithm 0 /
  feedback 0 for all six.  Every operator: attenuation 1023 (silent), phase 0, key
  off, envelope off, feedback history 0.
- Timers: timer A reload 1024 samples, timer B reload 4096 samples, both disabled,
  status 0.  LFO off, its amplitude value 126 (maximum), phase modulation 0.
- DAC disabled; DAC data latch **128** (**M**: enabling the DAC before the first 0x2A
  write outputs 0, not -8192; `dac_stream`, YM-D4).
- Envelope counter 0.

The important consequence for a first implementation: an idle chip is **not** zero
in the reference's default configuration.  The discrete chip model adds a constant
ladder offset of `6 * 4 * 32 = +768` to each side (section 11).  With the
"enhanced"/14-bit DAC model the idle output is exactly zero.

## 2. Channel frequency and phase generator

### 2.1 Key code

```
kcode = (block << 2) | top4[fnum >> 7]
top4[16] = {0,0,0,0,0,0,0,1,2,3,3,3,3,3,3,3}
```

`kcode` is a 5-bit value used by the envelope rate scaling.  **M**: the lookup is a
measured chip constant; it is not simply `fnum >> 7`.

### 2.2 Phase increment

```
fc  = (fnum << block) >> 1                     (integer, before detune)
dt  = detune table value for (DT, kcode)
fc' = (fc + dt) & 0x1FFFF                       (17-bit wraparound)
m   = 1 if ML == 0 else 2 * ML
increment = (fc' * m) >> 1
phase += increment                              (32-bit, free running)
```

The multiple register value 0 means "one half", 1 means "one", and `n` means `n`
for `n` = 1..15.  **D**: this is the standard multiple table.

The detune table is a measured chip constant (**M**), in units of the frequency
number LSB:

| DT | values for kcode 0..31 |
|---|---|
| 0 | all 0 |
| 1 | 0,0,0,0, 1,1,1,1, 1,1,1,1, 2,2,2,2, 2,3,3,3, 4,4,4,5, 5,6,6,7, 8,8,8,8 |
| 2 | 1,1,1,1, 2,2,2,2, 2,3,3,3, 4,4,4,5, 5,6,6,7, 8,8,9,10, 11,12,13,14, 16,16,16,16 |
| 3 | 2,2,2,2, 2,3,3,3, 4,4,4,5, 5,6,6,7, 8,8,9,10, 11,12,13,14, 16,17,19,20, 22,22,22,22 |
| 4..7 | negation of rows 0..3 (DT 4 = -DT 0, ...) |

The phase accumulator is not masked; the sine table uses bits 10..19 of it, so one
full sine cycle is `2^20` phase units.  Therefore

```
f = increment * 53267.038 / 2^20  Hz
  = fnum * 2^block * (ML or 0.5) * 53267.038 / 2^21  Hz   (detune 0)
```

**M**: with fnum = 1082, block = 4, ML = 1 the oracle measures 439.65 Hz (0.5 %
tolerance) by zero crossings, matching the formula.

Phases advance after the operator outputs for a sample have been computed.  A
key-on resets the operator's phase to 0 (unless the same operator is already on).

### 2.3 Phase modulation

LFO phase modulation adds a signed offset to a 12-bit copy of the frequency number
(one extra fraction bit), then shifts by the block and applies detune and multiple
exactly as above.  The offset is computed from the 7 most significant frequency
number bits and the LFO step (section 7.3).  **M**: the block and the key code are
not modified by phase modulation: the 12-bit sum wraps without carrying into the
block, and detune uses the unmodulated key code (`tests/ym/measure_lfo_pm.py`).

## 3. Envelope generator

### 3.1 Attenuation scale

Each operator has a 10-bit attenuation value:

- 0 = no attenuation (full output);
- 1023 = maximum attenuation (silent);
- amplitude = `2^(-attenuation / 64)` relative to full scale, approximately.

One attenuation unit is 6.0206/64 = **0.0941 dB**; the whole 10-bit range is about
96.2 dB.  **M**: with the enhanced (14-bit) model, the oracle measures a total-level
step of 0.753 dB between TL 0, 16 and 32 and a peak fall of 11.85 dB when an
AM-enabled operator is heard with the LFO off, which confirms the 8-unit TL step and
the 126-unit AM depth.

### 3.2 Registers

| name | bits | meaning |
|---|---|---|
| TL | 7 | total level, 0.75 dB per step, added to the attenuation |
| AR | 5 | attack rate |
| DR | 5 | decay rate |
| SR | 5 | sustain rate |
| RR | 4 | release rate |
| SL | 4 | sustain level, 3 dB per step; 15 is mute |
| KS | 2 | key scale, rate scaling by key code |
| SSG | 4 | SSG-EG shape (section 3.6) |

The sustain level in attenuation units is `32 * SL` for SL = 0..14 and 992 for
SL = 15.

### 3.3 The global envelope clock

A single 12-bit counter drives all 24 operators.  It is incremented once every
**3 output samples** (i.e. every 3024 master clocks).  The counter wraps at 4096 and
the value 0 is skipped: after 4095 it becomes 1 (**R**; the skip is a measured chip
detail).  In terms of samples, the envelope clock is therefore 3 samples per tick.

Envelope updates happen **after** the sample's audio output, in the same sample in
which the counter reaches the operator's update slot.

### 3.4 Rate computation

**M** (YM-D1, YM-D2): the internal rate of a phase is

```
attack:   base = 2*AR
decay:    base = 2*DR
sustain:  base = 2*SR
release:  base = 4*RR + 2

if base == 0: the phase is frozen (no update at all, whatever the key scale)
effective rate R = min(63, base + (kcode >> (3 - KS)))
```

`KS` 0..3 therefore divides the key code by 8, 4, 2 or 1 before adding it.  A base
of 0 is a freeze, not the slowest rate: an operator with DR = 0 (or SR = 0) holds
its attenuation indefinitely.  (The earlier text of this section used bases
`32 + 2*R` and `34 + 4*RR` and the slowest pattern for rate 0; both were wrong by
measurement.)

The rate selects a counter shift and an 8-step increment pattern.  Define the four
base patterns for the low 6-bit rate `R`:

```
P0 = 0,1,0,1,0,1,0,1
P1 = 0,1,0,1,1,1,0,1
P2 = 0,1,1,1,0,1,1,1
P3 = 0,1,1,1,1,1,1,1
```

Then, with `r = R`:

- `R < 48` (rate classes 0..11): `shift = 11 - (R >> 2)`, and the increments are
  `P[R & 3]`.
- `48 <= R < 60` (rate classes 12..14): `shift = 0`, and the increments are
  `k * P'[R & 3]`, where `k = 1, 2, 4` for classes 12, 13, 14 and
  `P'` is `(1,1,1,1,1,1,1,1)`, `(1,1,1,2,1,1,1,2)`, `(1,2,1,2,1,2,1,2)`,
  `(1,2,2,2,1,2,2,2)`.
- `R >= 60`: `shift = 0`, increments are 8 on every step.

**M**: this compact rule reproduces the reference's increment table; with the
bases above every envelope vector (`attack_*`, `decay_*`, `sustain_*`, `release_*`,
`rate_scaling`, `csm`) is sample-identical.

The operator updates on an envelope tick when

```
(eg_counter & ((1 << shift) - 1)) == 0
```

and uses `increment[(eg_counter >> shift) & 7]`.  With `shift = 0` it updates on
every tick; with `shift = 11` it updates every 2048 ticks.

Attack is special: if `2*AR + (kcode >> (3 - KS)) >= 62` the attack phase is
blocked, and key-on forces attenuation 0 and goes directly to decay or sustain
(**M**; this is the reference's `>= 94` test expressed with the corrected base).

### 3.5 Phase behaviour

States: off, attack, decay, sustain, release.

- **Key-on** (operator was off): phase = 0; the SSG inversion flag is cleared; if
  the attack is not blocked (3.4), state = attack if attenuation > 0, else decay (or
  sustain when SL = 0); otherwise attenuation = 0 and state = decay (or sustain when
  SL = 0).
- **Attack**: `att += (~att * increment) >> 4`, using 32-bit signed arithmetic.
  When att <= 0 it is clamped to 0 and the state becomes decay (sustain if SL = 0).
  The attack curve is exponential, reaching 0 in a finite number of steps; it is
  not linear.
- **Decay**: `att += increment`; when `att >= SL` (in attenuation units, 3.2),
  state = sustain.
- **Sustain**: `att += increment`, clamped to 1023; the state does not change when
  the maximum is reached (**R**; measured chip behaviour).
- **Release** (key-off): `att += increment`; when `att >= 1023`, att = 1023 and
  state = off.
- **Key-off** only changes an operator that is on and above release; it does not
  restart the phase.

The total attenuation fed to the operator is `att + TL*8`, plus LFO amplitude.

### 3.6 SSG-EG

SSG-EG is enabled by bit 3 of the 0x90 register.  The three shape bits are: bit 2 =
invert, bit 1 = alternate, bit 0 = hold.  The eight documented shapes (**D**;
E = enable, Inv = invert, Alt = alternate, H = hold) are:

| register | E Inv Alt H | shape |
|---|---|---|
| 0x08 | 1 0 0 0 | repeated falling ramp |
| 0x09 | 1 0 0 1 | falling ramp then hold silent |
| 0x0A | 1 0 1 0 | falling and rising, repeated |
| 0x0B | 1 0 1 1 | falling ramp, then hold loud |
| 0x0C | 1 1 0 0 | repeated rising ramp |
| 0x0D | 1 1 0 1 | rising ramp then hold loud |
| 0x0E | 1 1 1 0 | rising and falling, repeated |
| 0x0F | 1 1 1 1 | rising ramp, then hold silent |

**M** (YM-D8; every rule below is needed for `ssg_eg_shapes`, `ssg_eg_hold` and the
21 logs of `tests/ym/measure_ssg_eg.py` to be sample-identical, all eight shapes from
a fresh key-on with fast and slow attacks, mid-note shape changes, key-off and
release, in both chip configurations).  Let `END = 0x200` and let the operator keep
one inversion flag `inv` (cleared at key-on).  The output inversion is active when
SSG is enabled, the operator is in attack, decay or sustain, and
`(Inv bit) XOR inv` is 1.

1. **Increments.**  With SSG enabled, decay, sustain and release add
   `4 * increment`, but only while `att < END`; at or above END the envelope does
   not move.  Attack is normal.
2. **Segment end**, checked for every operator before each sample's audio (12, step
   1): if SSG is enabled, `att >= END`, and the state is attack, decay or sustain:
   - hold set: if alternate is set, `inv = 1`.  Then, if the state is not attack and
     the output inversion is not active, `att = 0x3FF`.
   - hold clear: if alternate is set, toggle `inv`; otherwise reset the phase to 0.
     Then, if the state is not attack: if the attack is blocked (3.4) set `att = 0`
     and go to decay (sustain when SL = 0); otherwise go to attack.
3. **Output.**  While the inversion is active the operator uses
   `(END - att) & 0x3FF` instead of `att` (then adds TL and AM as usual).
4. **Key-off.**  If the inversion is active at key-off, `att = (END - att) & 0x3FF`
   first; the release then runs on the non-inverted value (the inversion is never
   active in release), so the output level is continuous at key-off.
5. **Release end.**  With SSG enabled the release ends at `att >= END` (instead of
   1023): `att = 1023`, state off.

The earlier text of this section placed the segment end at 1024 and inverted with
`1024 - att`; both were wrong by measurement.

## 4. Operator output

Each operator computes a sine whose amplitude is scaled by the envelope and total
level.  The implementation is a table pair, not a floating-point sine:

- The sine index is 10 bits taken from accumulator bits 19..10, so one cycle is
  `2^20` phase units.  The table's sample points are `sin((2i + 1) * pi / 1024)` for
  i = 0..1023; the half-step offset is a measured chip property.
- The sine's attenuation (in the same units as the envelope) is
  `256 * log2(1 / |sin|)`, rounded to an integer, with the sign in the low bit.
- The amplitude table is indexed by `q = 4 * attenuation + sine_attenuation`,
  where `attenuation` is the envelope value plus `8 * TL` plus the shifted AM value.
  **M** (YM-D10): the 256 fine entries are

  ```
  m        = floor(65536 / 2^((i + 1) / 256)) >> 4      (i = 0..255, a 12-bit value)
  fine[i]  = ((m >> 1) + (m & 1)) << 2                    (rounded to 11 bits, times 4)
  table[q] = fine[q & 255] >> (q >> 8)                    (q = 0..3327)
  ```

  so the maximum is **8168**.  The plain `8192 * 2^(-(q+1)/256)` curve differs from
  this by up to 2 LSB in 46 of the 256 fine entries, and a 2-LSB modulator error
  decorrelates feedback-heavy patches completely (`feedback_7`), so the rounding
  chain above is the specification, not an approximation of it.
- `q >= 3328` returns 0 (silence).  The sign comes from bit 9 of the sine index
  (the second half-cycle is negative).

The operator output is therefore a 13-bit signed value.  With **R**, for the
discrete and integrated chip types the low 5 bits of every *carrier* output are
cleared (the 9-bit DAC, section 11); modulators are not masked.  The enhanced model
keeps all 13 bits.

### 4.1 Feedback

Operator 1 has a feedback path from its own output.  Let `f` be the feedback
register value 0..7.  If `f = 0` the feedback input is 0.  Otherwise the input is

```
(op1_previous[0] + op1_previous[1]) >> (10 - f)
```

so the shift is 9 for f = 1 and 3 for f = 7, i.e. the feedback gain rises with the
register value.  The two stored values are the last two operator-1 outputs.
**R**: the feedback input is added to the sine index at full scale (it is not
halved like inter-operator modulation).

### 4.2 Inter-operator modulation

Operator outputs used as modulators are added to the target operator's 10-bit sine
index after `>> 1`, i.e. one modulator unit shifts the target phase by half a sine
table step.  The sum is masked to 10 bits.  The modulator output is the 13-bit
signed carrier value before the 9-bit mask; the mask applies only to carriers.

## 5. Algorithms

The four operators are OP1..OP4 in Yamaha numbering.  Their register offsets are
OP1 = 0x30 block, OP3 = 0x34 block, OP2 = 0x38 block, OP4 = 0x3C block (the odd
register order above).  Feedback is always on OP1.

**M** (YM-D5, YM-D6): one table for all eight algorithms.  "now" is the source
operator's output computed earlier in the same sample; "prev" is its output from the
previous sample (a one-sample delay).  A modulation input is the listed sum shifted
right by one (arithmetic), added to the target's 10-bit sine index; OP1's input is
its feedback (4.1).  Operators are evaluated in the order OP1, OP3, OP2, OP4 within
the sample where a column needs it; the inputs below fix the result regardless.

| algorithm | OP2 input | OP3 input | OP4 input | carriers (channel output) |
|---|---|---|---|---|
| 0 | OP1 now | OP2 prev | OP3 now | OP4 |
| 1 | none | (OP1 + OP2) prev, one sum | OP3 now | OP4 |
| 2 | none | OP2 prev | OP1 now + OP3 now | OP4 |
| 3 | OP1 now | none | OP2 prev + OP3 now | OP4 |
| 4 | OP1 now | none | OP3 now | OP2 + OP4 |
| 5 | OP1 now | OP1 prev | OP1 now | OP2 + OP3 + OP4 |
| 6 | OP1 now | none | none | OP2 + OP3 + OP4 |
| 7 | none | none | none | OP1 + OP2 + OP3 + OP4 |

Notes:

- The delayed values are the unmasked 13-bit operator outputs of the previous
  sample (for algorithm 1 the stored value is the sum OP1 + OP2 of that sample).
  Algorithm 5's OP1-to-OP3 path is the only delayed path from OP1; its OP1-to-OP2 and
  OP1-to-OP4 paths are direct (the earlier text had no delay there: YM-D6).
  Algorithm 2 adds OP1 at OP4, not at OP3 (YM-D5).
- All four operators advance their phase every sample whether or not they reach
  the output; the phases advance after all four outputs are computed.
- The channel output is the sum of the carriers, each carrier masked as in 4 for
  the 9-bit models, then clipped to `-8192..8191` (section 6).
- The feedback history (4.1) stores OP1's output; with algorithm 7, where OP1 is a
  carrier, it stores the masked carrier value in the 9-bit models.

## 6. Panning and the stereo mix

Each channel has independent left and right enables (0xB4 bits 7 and 6).  A disabled
side contributes nothing from that channel.  The reference's pan mask is all ones
or zero, not a volume.

The mix is the sum of six channels, each already clipped to a 14-bit signed range
(`-8192..8191`) after the carrier sum.  The reference's accumulator is 32-bit; the
tool clamps the final value to signed 16-bit when writing samples.  The reference's
sound front end also sends the FM samples through its resampler, which removes the
DC component; the oracle deliberately keeps the core's raw output (section 11).

## 7. LFO

### 7.1 Enable and rate

Register 0x22: bit 3 enables the LFO; bits 2-0 select the rate.  One LFO step lasts
a whole number of output samples (**M**):

| rate | samples per LFO step |
|---|---|
| 0 | 108 |
| 1 | 77 |
| 2 | 71 |
| 3 | 67 |
| 4 | 62 |
| 5 | 44 |
| 6 | 8 |
| 7 | 5 |

The LFO has 128 steps per cycle.  Amplitude modulation updates every step; phase
modulation updates every fourth step (32 phase-modulation steps per cycle).

### 7.2 Amplitude modulation

The AM waveform is a triangle over the 128 steps: it starts at 126 (maximum
attenuation), falls by 2 per step to 0 at step 63, then rises by 2 per step back to
126 at step 127:

```
step 0..63:   AM = (step XOR 63) * 2      126, 124, ..., 2, 0
step 64..127: AM = (step AND 63) * 2        0,   2, ..., 124, 126
```

`AM` is an attenuation in envelope units.  It is added to the operator's envelope
only when the operator's AM-enable bit (0x60 bit 7) is set, after a right shift
selected by the channel's AMS field:

| AMS | shift | peak depth |
|---|---|---|
| 0 | 8 | 0 dB (no modulation) |
| 1 | 3 | 1.4 dB |
| 2 | 1 | 5.9 dB |
| 3 | 0 | 11.8 dB |

**R**: when the LFO is disabled, the AM value is held at 126 (the maximum), so an
AM-enabled operator is attenuated by its AMS depth even with the LFO off.  When the
LFO is switched off the reference also resets the LFO phase and the PM value.  This
quirk is audible only for patches that enable AM; **M**: the oracle's
`lfo_off_am_enable` vector measures a peak of 2088 instead of 8168 (11.85 dB) while
the LFO is off, and the full 8168 once it runs.

### 7.3 Phase modulation

PM depth 0..7 corresponds to 0, 3.4, 6.7, 10, 14, 20, 40 and 80 cents (**D**,
nominal values).  **M** (YM-D9): the exact rule, sample-identical on `lfo_pm_depths`,
`lfo_am_and_pm` and 32 of the 33 sweeps of `tests/ym/measure_lfo_pm.py` (eight
frequency numbers from 0x010 to 0x7FF, blocks 0, 3 and 7, detunes 0, 3 and 5, all
eight LFO rates, PMS 0..7):

- The PM step is the LFO step (7.1) divided by 4: 32 steps per LFO cycle.  Step `s`
  uses the quarter index `l = s & 7` for `s & 8 == 0` and `l = 7 - (s & 7)`
  otherwise; steps 16..31 negate the result of steps 0..15.
- Let `h` be frequency-number bits 10..4 (7 bits).  For depth `p` and quarter index
  `l`, two shift amounts are read from these tables (7 means "contributes nothing"):

  ```
  A[p][l]:  p=0: 7 7 7 7 7 7 7 7     B[p][l]:  p=0: 7 7 7 7 7 7 7 7
            p=1: 7 7 7 7 7 7 7 7               p=1: 7 7 7 7 2 2 2 2
            p=2: 7 7 7 7 7 7 1 1               p=2: 7 7 7 2 2 2 7 7
            p=3: 7 7 7 7 1 1 1 1               p=3: 7 7 2 2 7 7 2 2
            p=4: 7 7 7 1 1 1 1 0               p=4: 7 7 2 7 7 7 2 7
            p=5: 7 7 1 1 0 0 0 0               p=5: 7 7 7 2 7 7 2 1
            p=6: 7 7 1 1 0 0 0 0               p=6: 7 7 7 2 7 7 2 1
            p=7: 7 7 1 1 0 0 0 0               p=7: 7 7 7 2 7 7 2 1
  ```

- The offset is a sum over the set bits of `h`, each truncated on its own: for each
  bit weight `w` (1, 2, ..., 64) present in `h`,
  `part = (w >> A[p][l]) + (w >> B[p][l])`, then `part <<= p - 5` when `p > 5`,
  then `part >>= 2`; the offset is the sum of the parts (negated for PM steps
  16..31).  Truncating the whole sum once instead differs by one at depth 5
  (measured: 24, not 25, for `h` = 67 at the peak), and that is audible as phase
  drift within 100 samples.
- The offset is added to `fnum << 1` (a 12-bit value), the sum is masked to 12 bits
  (no carry into the block), shifted by the block as in 2.2 (`(value << block) >> 2`
  replaces `(fnum << block) >> 1`), and detune and multiple follow with the
  unmodulated key code.

Residual (**M**, not resolved): in channel-3 special mode (8.1), with PM active and a
non-zero detune, OP3 (the slot written through 0xA8/0xAC) differs from this rule
after the first non-zero PM offset (`pm_3ff_b2_dt6_r6_ch3`: -35 dB, max 341).  OP1 in
the same log, every operator in normal mode, and special mode with detune 0 or at
block 7 are exact; no constant key code for OP3's detune reproduces the reference.
The game never selects special mode or a non-zero PMS (`ref_sound_capture.md`: 0x27
is only written with 0, and no capture writes a non-zero PMS), so this does not
reach the game.

## 8. Channel 3 special mode and CSM

### 8.1 3-slot mode

When bits 7-6 of 0x27 are 01 (value 0x40), channel 3's four operators take their
frequencies from separate registers:

| operator | frequency source |
|---|---|
| OP1 | 3-slot slot 1 (0xA9 low, 0xAC-0xAE high latch) |
| OP2 | 3-slot slot 2 (0xAA low) |
| OP3 | 3-slot slot 0 (0xA8 low) |
| OP4 | the normal channel-3 registers (0xA2 low, 0xA6 high) |

**M**: this operator-to-slot mapping is the reference's, and it is not the same as
the register order.  The high byte is a single latch: to set three different slots,
write the high byte, then the low byte, for each slot in turn.  The 3-slot registers
are only honoured on part 0.

The block and key code of each slot are derived from its own frequency value.  The
channel's algorithm, feedback and pan are the normal channel-3 values.

### 8.2 CSM

When bits 7-6 of 0x27 are 10 (value 0x80), a timer A overflow performs a key-on of
all four channel-3 operators (without resetting an operator that is already on).
On the following sample the reference keys them off again; if timer A overflows
again at that moment, the key-on wins.  The result is a periodic retrigger at the
timer A rate.  In CSM mode the channel also uses the 3-slot frequency registers, as
in 8.1 (**R**).

Mode 11 (0xC0) combines CSM with the 3-slot frequencies but does not perform the
automatic key-on (the reference only triggers CSM for `mode & 0xC0 == 0x80`).

## 9. Timers, status and busy

### 9.1 Timer A

- Period register `TA` (10 bits) is formed from 0x24 (bits 9-2) and 0x25 (bits 1-0).
- Reload value in samples: `1024 - TA`.
- When mode bit 0 is set, the counter decrements once per output sample.
- On reaching zero: set status bit 0 if mode bit 2 is set; reload; if CSM is
  selected, key on channel 3.
- Writing mode bit 0 from 0 to 1 loads the counter.  Writing bit 4 = 1 clears
  status bit 0.  Bit 4 does not stop the counter; the counter runs while bit 0 is
  set.  **R**

### 9.2 Timer B

- Period register `TB` is 0x26.
- Reload value in samples: `(256 - TB) * 16`.
- Decrements once per output sample while mode bit 1 is set.
- On reaching zero: set status bit 1 if mode bit 3 is set; reload by adding the
  reload value until positive.
- Bit 1 loads the counter on a 0-to-1 transition; bit 5 clears the flag.

**R**: timer B is decremented by the number of samples in the chip update batch
rather than one at a time.  The counter's value is the same modulo the reload
period, and the status flag is sticky, so this is observationally equivalent except
that the flag becomes visible at the end of the update batch.  The oracle's status
reads trigger an update to their own timestamp, so a read at time `t` sees a
timer-A or timer-B overflow that happened in a sample starting before `t`.

### 9.3 Status register

The status byte has:

| bit | meaning |
|---|---|
| 7 | busy (not part of the chip core; see 9.4) |
| 6-2 | 0 |
| 1 | timer B overflow flag |
| 0 | timer A overflow flag |

The flags are set by the timers and stay set until a mode write clears them.  There
is no interrupt output in this model (**R**: the core has no IRQ line; the game never
enables the timers).

**D**: the discrete YM2612 only returns the status on address port 0; the integrated
and enhanced variants return it on any port.  **R**: the front end implements exactly
that rule.  The oracle's `status` event models a read at address port 0.

### 9.4 Busy

Two rules exist and the game uses the second one.

- **R** (the reference *renderer* `ymref`, used by the audio vectors): every write
  to a data port (1 or 3) sets `busy_until = (ceil(t / 1008) + 32) * 1008`; a status
  read at `t'` has bit 7 set while `t' < busy_until`.  `-DYM2612_BUSY_VECTORS=1`
  selects it (tests/ym only).
- **M** (the reference *game*, `docs/hw/timing_spec_2.md` 3.7): a data-port write at
  `t` sets `busy_until = s + ceil((t - s) / 42) * 42 + 1344`, where `s` is the start
  of the video frame that contains `t` (the 42-mclk grid is anchored to the frame,
  and 896,040 is not a multiple of 42).  This is the default build and the rule
  `src/platform/sound.c` applies to reads from both processors; it reproduces all
  68000 status reads of every reference capture (`./dev check-sound`).

The core itself has no busy flag.  The translated Z80 driver polls it after every
register write, so its timing sets the driver's loop rate and the DAC pitch.

### 9.5 Write timing and order

The platform feeds the chip from two processors, so the write path is a contract
(YM-D11 in `docs/notes/ym_compare.md`):

1. A write at master clock `t` belongs to sample `n = ceil(t / 1008)` (section 0,
   **R**).
2. Writes are applied in the order they are given, each with its own time.  None is
   queued, merged, reordered or dropped, whatever the number per sample or per
   frame; the last of several writes to one register within a sample is the one that
   sample sees.  **M**: `burst_200_same_sample`, `burst_400_same_sample` and
   `burst_400_one_frame` (`./dev ym-compare`, extra logs) are sample-identical to the
   reference.
3. Before applying a write (or answering a status read) whose sample `n` is ahead of
   the next unsynthesised sample, the chip synthesises every sample before `n` and
   keeps it for the consumer.  The consumer drains once per frame (888 or 889
   samples); `src/platform/ym2612.c` keeps 8,192 such samples and, if a consumer
   fails to drain, discards the oldest and counts them, the chip state staying exact.
4. A time that is behind the synthesis position (its sample `n` is already
   produced) applies the write to the next unsynthesised sample; a produced sample is
   never changed.  In the platform this happens only by less than one sample: the
   Z80 may run up to one instruction (at most 23 T-states, 345 master clocks) past the
   time at which the 68000 takes the bus, and a 68000 write right after the request
   then carries an earlier time than the Z80's last write.  This is a platform rule,
   not a chip measurement; `tests/ym/test_ym.c` ("backwards write ...") tests it.

## 10. DAC

- Register 0x2A (part 0 only, **R**) holds an unsigned 8-bit DAC sample; its reset
  value is 128 (**M**, 1.4).
- The analog-equivalent value is `(v - 128) * 64`, a 14-bit signed number in
  `-8192..8128`.
- Register 0x2B bit 7 enables DAC mode.  While enabled, the sixth channel's FM
  output is replaced by the DAC value and the channel's operators do not contribute
  to the mix.  Disabling returns the channel to normal FM; the operators keep their
  phase and envelope but are not advanced while the DAC is enabled (the channel-6
  FM evaluation is skipped; only its output slot is filled).  **R**
- A DAC write takes effect on the next sample and does not reset the phase.
- The DAC value is not masked by the 9-bit carrier quantisation; it is a full
  14-bit value.
- Each DAC write to a data port also triggers the busy model above.
- In the mix the DAC replaces channel 6 *before* panning, so channel 6's pan setting
  still applies and the ladder offset still depends on the DAC sign (section 11).

## 11. Output accumulation, 9-bit DAC and the discrete ladder

The reference has three chip models selected at reset:

| model | carrier precision | ladder |
|---|---|---|
| discrete (model 1, **the default**) | 9-bit: low 5 bits of each carrier cleared | yes |
| integrated (model 2 ASIC) | 9-bit | no |
| enhanced | 14-bit | no |

The discrete ladder is the measured non-linearity of the YM2612's 9-bit DAC:

1. Compute each channel's 14-bit signed sum of carriers and clip it to
   `-8192..8191`.
2. Apply the channel's pan mask: a disabled side gets 0 from the channel.
3. Add a per-channel, per-side offset:
   - if the channel's pre-pan sum is >= 0: `+4 * 32 = +128` to **both** sides;
   - if it is negative: `-(4 - pan_bit) * 32` to each side, where `pan_bit` is 1
     for an enabled side and 0 for a muted one.  So an enabled side gets -96 and a
     muted side gets -128.
4. Sum the six channels into the 32-bit left and right accumulators.

Consequences that are easy to miss:

- A fully muted channel still contributes the ladder offset, because the offset
  depends on the channel's internal sum, not on its pan mask.
- With every channel silent and the reset pan (both sides on for all six), the
  output is a constant `6 * 128 = +768` on each side.  **M**: the oracle's
  `silence_baseline` vector and the self-test see exactly 768.
- The offsets make the ladder a sign-dependent step on every channel.  On a single
  sine channel this adds a +128/-96 square wave to the 768 floor, so the waveform's
  midpoint is 640 while the silent level is 768; the oracle's zero-crossing
  measurement uses the observed midpoint, not the silent level.
- The core's accumulator can exceed signed 16-bit for loud six-channel material
  (the per-channel clip is 8191 and the sum of six can reach about 49,900).  The
  oracle clamps to signed 16-bit on output; the reference resampler also clamps.

The reference's front end sends the FM output through a band-limited resampler,
which removes this DC offset; the oracle keeps the raw core output so tests can
see the ladder.  A platform implementation that produces 48 kHz output should
either model the ladder and accept the DC (the real chip has it), or model the
"integrated" variant and avoid it.

## 12. Order of operations within one sample

**R**: the reference's core does, for each output sample:

1. For every operator with SSG-EG enabled, apply the shape rules
   (section 3.6), before the audio calculation.
2. If DAC mode is enabled, set channel 6's output to the DAC value; otherwise
   evaluate the six channels.  Each channel evaluates OP1, OP3, OP2, OP4 in that
   register order, using the connection graph, with OP1's feedback and the
   one-sample delays; after the four outputs, advance all four phases.
3. Advance the LFO: increment its sample counter and, when the rate period expires,
   advance its step, the AM value and the PM value.
4. Every third sample, increment the envelope counter (skipping 0 after 4095) and
   update every operator's envelope.
5. Clip each channel; apply pan and ladder; sum the six channels into left/right.
6. Shift the CSM key flag left by one; decrement timer A once (a timer A overflow
   may key channel 3 on); if the shifted flag's bit 1 is set, key channel 3 off.
   Timer B is handled at the end of the update batch.

The sample written is the accumulator after step 5; key state changes from step 6
affect the next sample.

## 13. What a first implementation may simplify

Ordered by decreasing audible benefit:

1. **Skip the discrete DAC ladder** (use the enhanced 14-bit model).  It removes a
   constant DC offset of 768 in silence, removes the +128/-96 sign steps, and removes
   the low-level 9-bit quantisation.  The difference is small for loud music but
   obvious for quiet passages and for any test that expects zero in silence.  If
   bit-exactness to the oracle matters, keep it; if only pleasant music matters,
   skip it.
2. **Use closed-form sine and exponential functions** instead of the two measured
   tables.  `8192 * 2^(-q/256)` is within 2 LSB of the table (4), which is
   inaudible on simple patches but decorrelates feedback patches from the oracle;
   the rounding chain in 4 costs nothing, so prefer it.
3. **Approximate LFO phase modulation with a sine** at the rated cents depth.
   This was measured at up to 15 cents of error against the reference at PMS 5-7;
   the exact rule (7.3) is a 16 KiB table built at reset, so prefer it.  No capture
   of this game uses PM.
4. **Approximate the envelope increment patterns** by the average increment per
   rate.  This shifts fast attack and release times by a sample or two and changes
   short transient shapes; it is inaudible for sustained notes.  Keep the 3-sample
   envelope tick and the exponential attack; the latter is very audible.
5. **Omit the one-sample pipeline delays** in algorithms 0-3.  They add a
   frequency-dependent phase shift at 53 kHz and do not change the pitch or the
   algorithm's timbre materially.
6. **Skip SSG-EG** if the game's patches do not set the register.  **M**: no
   reference capture of this game (idle, level1, options, pause, random,
   sound_test, attract, explore, round1_long) writes a 0x90-0x9F value with bit 3
   set.  The exact rule (3.6) is implemented anyway.
7. **Skip CSM and 3-slot mode.**  The game writes register 0x27 only with data 0
   (per `docs/notes/z80_driver.md`), so these modes are not used by this game.
8. **Skip the timers and the busy flag.**  The game never writes the timer period
   registers and only needs the status to read "not busy".  Implement a constant
   0 status and busy=0 if the Z80 driver is not translated; if it is, model busy as
   in 9.4 because the driver's DAC loop timing depends on it.
9. **Keep feedback and panning.**  They are used by the game and are cheap.
10. **Skip the DAC if the Z80 is not translated.**  It is the whole sample path for
    drums and voices; without it the game is silent except FM music.
