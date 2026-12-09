# PCM samples: descriptor table, playback rate, extraction

Scope: the game's PCM sample bank, its 59-record descriptor table, the 68000
sender and the Z80 playback loop, and the extraction tool.  Every number below
was read from this tree's ROM image and its generated translation
(`build/gen/gen_041.c` for the 68000 side) or from a small Z80 decoder in
`tools/assets/pcm.py`.  No sample bytes are reproduced here.

State: `./dev check-assets-pcm` passes:

```
table records=59 reserved_zero=59
coverage bytes=248682 area=248682 gaps=0 overlaps=0
playback loops=3 tstates=429 rate=8343.93 Hz
wav files=59 headers=ok payload=ok wav_writer=ok
manifest samples=59
PASS: check-assets-pcm samples=59 bytes=248682
```

The WAV files and the manifest are in **`build/assets/pcm/`** (59 files
`pcm_001.wav`..`pcm_059.wav` plus `manifest.json`).  They are build products
and stay out of git.

## 1. Where the bank is

| item | value |
|---|---|
| descriptor table | `0x000CC100`, 59 records of 16 bytes, ends at `0x000CC4AF` |
| sample data | `0x000DDB7A`..`0x0011A6E4`, 248,682 bytes (`0x3CB6A`) |
| Z80 driver image | `0x000CC599`..`0x000CDBF3`, 5,723 bytes, copied raw to `0xA00000` |
| record index | 1-based: record `n` at `0x000CC100 + (n-1)*16` |
| who reads the table | 68000 sender at `0x000C8720` (SFX) and `0x000C88AE` (stream) |

The table is indexed at `0xC875C`-`0xC876C`: `lea $CC100`, `subq.b #1,d0`,
four `add.w d0,d0` for a 16-byte stride.  The index is the sample number
(1..59) taken from the per-sound or per-instrument table (section 6).

The 59 ranges are contiguous and tile the whole bank exactly: first start
`0x0DDB7A`, last end `0x11A6E4`, no gap, no overlap.  This is why record 1
begins at the bank start and every later record begins where the previous one
ends.

## 2. The 16-byte descriptor and the 10-byte mailbox record

The 16-byte ROM record is not what the Z80 sees.  The 68000 derives a
10-byte mailbox record from it (address and length are split and reordered)
and drops the last six bytes.

### 2.1 The 16-byte ROM record

| offset | size | field | proof |
|---|---|---|---|
| 0 | 4 | ROM start address, big-endian | `move.l (a0)+,d0` at `0x0C876E` (SFX) and `0x0C894A` (stream); `a0` is set to `0xCC100 + (n-1)*16` at `0x0C875C`/`0x0C8938` |
| 4 | 4 | length in bytes, big-endian | second `move.l (a0)+,d1` at `0x0C8792`/`0x0C896E`; used as `sub.l d0,d1` |
| 8 | 8 | reserved, zero | never read by either sender; all 59 records are zero, and the check asserts it |

There is **no rate, delay, loop, or volume field** in the 16-byte record, and
no field after byte 7 is nonzero in this ROM.  Playback rate is fixed by the
Z80 loop (section 3); playback is one-shot (section 5).  Bytes 8..15 are
reserved.

### 2.2 The 10-byte mailbox record

The 68000 builds the record in its sound structure (`a5+0x16`..`a5+0x1D`) and
copies it to the mailbox at Z80 `0x1FEA` (slot A) or `0x1FF4` (slot B).  The
copy order is `0,2,4,3,6,5,9,8,7` with byte 1 first (`0x0C87D4`-`0x0C880A`
and `0x0C89BE`-`0x0C89F4`).

| offset | field | proof | status |
|---|---|---|---|
| 0 | priority | `cmp.b (a1),d5` / `bcs skip` at `0x0C87C6`-`0x0C87CA` and `0x0C89B0`-`0x0C89B4`; a request whose priority is lower than the current owner's is dropped.  `d5` is byte 1 of the per-sound table entry. | proven |
| 1 | control byte: bit 7 set, low 7 bits select direct or preset | Z80 `0x01F4`: zero means inactive; `and 0x7F`; nonzero goes to the preset path `0x020E`, zero goes to the direct path `0x01FE`.  The sender sets `0x80` for a direct ROM stream (`move.b #$80,d6` at `0x0C8758`/`0x0C8934`) or copies the per-sound byte with bit 7 set. | proven |
| 2 | bank byte = `(address >> 15) \| 0x80` | `0x0C8770`-`0x0C877A`: `move.l d0,d1`, `swap d1`, `rol.l #1,d1`, `ori.b #$80,d1`, `move.b d1,(0x16,a5)`.  The Z80 rotates this byte into the nine writes at `0x6000` (`0x0260` and the patched operands at `0x006E`..`0x0093`, `0x0117`..`0x0123`, `0x0171`..`0x017D`). | proven |
| 3-4 | 16-bit window pointer = `(address & 0x7FFF) \| 0x8000`, high byte then low | `ori.w #$8000,d0` then low byte to `0x18(a5)` and high byte to `0x17(a5)` at `0x0C877E`-`0x0C8788`; Z80 `0x01FE`-`0x020A` loads it into `BC`. | proven |
| 5-6 | this chunk's length = `min(0x8000 - (address & 0x7FFF), length)`, high then low | `neg.w d0` / `ext.l d0` makes the bytes left in the current 32 KiB bank, `cmp.l d1,d0` clamps it to the total length, then the low/high bytes go to `0x1A`/`0x19` (`0x0C878E`-`0x0C87A2`); Z80 `0x0201`/`0x0204` loads `DE` from `ix+5`/`ix+6`. | proven |
| 7-9 | bytes remaining after this chunk, 24-bit big-endian (7 high, 8 middle, 9 low) | `sub.l d0,d1`, then `move.b d1,(0x1D,a5)`, `lsr.l #8`, `move.b d1,(0x1C,a5)`, `lsr.w #8`, `move.b d1,(0x1B,a5)` at `0x0C879A`-`0x0C87B2`; Z80 `0x022C`-`0x025F` subtracts a bank and refills `DE`. | proven |

The mailbox is exactly 10 bytes; offsets 10..15 of the 16-byte record are
never sent.

Every field above is proven by the cited 68000 or Z80 code; none of the
record layout is a guess.  The only unresolved item near the table is the
meaning of the per-sound entry's third byte, which the sender loads and never
uses (section 9).

Eight records cross a 32 KiB boundary, so their initial chunk is the space left
in the first bank and the remaining field is nonzero: samples 3 (288 + 5032),
13 (3811 + 2382), 21 (818 + 1322), 36 (1739 + 2837), 41 (12098 + 3860),
46 (9763 + 8541), 50 (6031 + 513) and 57 (822 + 7354).  The other 51 records
have a chunk equal to the length and a zero remaining field.  The bank stepper
`0x022C` therefore runs on this bank; it is not a dormant path.

### 2.3 The Z80-side reader

`0x01F4` is the per-slot setup routine:

- `ld a,(ix+1)`; zero means the slot is idle, return.
- `and 0x7F`; nonzero means preset sample `(byte & 0x7F) - 1`; it is read
  from the 8-byte group table at Z80 `0x02DC`, giving `BC` = address in Z80
  RAM and `DE` = length.
- zero means a direct ROM stream; `BC` = window pointer (record bytes 3/4),
  `DE` = chunk length (record bytes 5/6), and the bank byte (record byte 2)
  is patched into the loop's nine `ld (hl),n` operands by `0x0274` / `0x02A8`.

`0x022C` is the bank stepper called when `DE` reaches zero: increment the bank
byte, set `BC = 0x8000`, and set `DE = min(0x8000, remaining)`.  If the
remaining 24-bit value is zero, the slot deactivates instead.

## 3. Playback rate

### 3.1 The loop

One byte per active slot is read per iteration, and one byte is written to the
YM2612 DAC data register per iteration.  Three near-identical loops exist:
`0x0064` (two slots active, mixed), `0x00F4` (one slot), `0x0167` (one slot).
All three cost the same number of T-states by construction.

The two-slot loop, with the static instruction operands (the nine `ld (hl),n`
operands are patched at run time with the rotated bank byte):

| address | instruction | T-states |
|---|---|---|
| `0x0064` | `ld a,e` | 4 |
| `0x0065` | `or d` | 4 |
| `0x0066` | `jr z,0x00BC` (not taken) | 7 |
| `0x0068` | `ld a,(bc)` | 7 |
| `0x0069` | `ld l,a` | 4 |
| `0x006A` | `dec de` | 6 |
| `0x006B` | `inc bc` | 6 |
| `0x006C` | `exx` | 4 |
| `0x006D`-`0x007D` | `ld (hl),n`, 9 times | 90 |
| `0x007F` | `ld a,e` | 4 |
| `0x0080` | `or d` | 4 |
| `0x0081` | `jr z,0x00D7` (not taken) | 7 |
| `0x0083` | `ld a,(bc)` | 7 |
| `0x0084` | `dec de` | 6 |
| `0x0085` | `inc bc` | 6 |
| `0x0086`-`0x0096` | `ld (hl),n`, 9 times | 90 |
| `0x0098` | `exx` | 4 |
| `0x0099` | `add a,l` | 4 |
| `0x009A` | `rra` | 4 |
| `0x009B` | `ex af,af'` | 4 |
| `0x009C` | `ld l,n` | 7 |
| `0x009E` | `ld (0x1FFF),a` | 13 |
| `0x00A1` | `bit 7,(hl)` | 12 |
| `0x00A3` | `jr nz,0x00A1` (not busy) | 7 |
| `0x00A5` | `ld (hl),a` | 7 |
| `0x00A6` | `ex af,af'` | 4 |
| `0x00A7` | `inc hl` | 6 |
| `0x00A8` | `ld (hl),a` (DAC data, YM 0x2A) | 7 |
| `0x00A9` | `xor a` | 4 |
| `0x00AA` | `ld (0x1FFF),a` | 13 |
| `0x00AD` | `ld a,3` | 7 |
| `0x00AF` | `dec a`, 3 iterations | 12 |
| `0x00B0` | `jr nz,0x00AF`, 2 taken + 1 not | 31 |
| `0x00B2` | `ld a,(0x1FFE)` | 13 |
| `0x00B5` | `or a` | 4 |
| `0x00B6` | `jp p,0x0064` | 10 |

Sum: **429 T-states per iteration**.

The per-instruction costs were cross-checked against the translator's own
decoder, `tools/z80/decode.py`: its costs are identical and its linear sum is
397, then the fixed delay loop adds the 32 repeat extra, giving 429.

The fixed delay loop `ld a,3` / `dec a` / `jr nz` costs 50 T-states
(`7 + 3*4 + 2*12 + 7`), not the 18 the linear listing shows.

The single-slot loops substitute the constant `0x80` for the inactive stream
and average it with the active byte (`add a,l` / `rra` with the other operand
held at `0x80`), so they also total 429 T-states.  `tools/assets/pcm.py`
decodes each loop independently and fails if the three totals differ.

### 3.2 Formula

```
f_master   = 53,693,175 Hz
f_z80      = 53,693,175 / 15 = 3,579,545 Hz
T_loop     = 429 T-states per emitted sample
f_sample   = 3,579,545 / 429 = 8,343.927738... Hz  (WAV header: 8344)
```

The rate is the same for every sample because the loop has no per-record
delay.  The tool reports `8343.93 Hz` in the manifest and writes `8344` into
each WAV header.  As a check: 3,579,545 is not divisible by 429
(`429 * 8343 = 3,579,147`, remainder 398), so the exact value is the fraction
above.

### 3.3 What the rate assumes

- The YM2612 status bit 7 read at `0x00A1` is clear, so `jr nz` is not taken.
  Each busy poll adds 12 (the `bit`) plus 12 (the taken `jr`) = 24 T-states.
- The `0x1FFE` kick byte stays `0x80`, so `jp p,0x0064` repeats.  `jp` is
  10 T-states either way.
- Both slot counters are nonzero, so the two `jr z` reload branches are not
  taken.  The last iteration before a reload is 5 T-states longer.
- The 68000's bus-hold stalls for mailbox writes are ignored.
- The 429 comes from the documented Z80 T-state table, as used by
  `tools/z80/decode.py`.  `docs/z80_translator.md` records that this table has
  not yet been compared with a reference core, so the rate inherits that
  caveat; the count itself is two independent decoders agreeing.

## 4. How the bytes are stored

The bytes are **unsigned 8-bit DAC codes with 0x80 as the centre**, not signed
two's complement.

Evidence:

- Mean of all 248,682 bytes is **128.37**; per-sample means are 127.2..128.6.
- Record 35 is 8 bytes, all `0x80`: a silence marker.  Under a signed
  interpretation `0x80` is -128, a full negative DC level, which no sample
  would use as a rest.
- The loop's only arithmetic before the DAC write is `add a,l` / `rra`
  (two-slot) or the same average with the inactive operand held at `0x80`
  (single-slot): an average around `0x80`.  It never subtracts or XORs
  `0x80`, which a signed-to-unsigned conversion would require.  `0x80` is the
  neutral value by construction.

So the stored byte is used directly as the DAC code: single-slot playback
writes the sample averaged with the neutral `0x80`, and two-slot playback
writes the average of two codes.  No signed-to-unsigned bias is applied
anywhere.  An 8-bit unsigned WAV, whose silence is also `0x80`, is a
byte-for-byte copy of the sample; that is what the tool writes.

The catalogue row in `docs/notes/data_formats.md` calls the bank "raw signed
8-bit PCM".  The code and the statistics say unsigned-with-0x80-centre, which
is the same signal as signed two's complement offset by 128, but the bytes in
the ROM are the unsigned form.  This note supersedes that one word.

## 5. Loop / one-shot

Every playback is one-shot.  When `DE` reaches zero and the 24-bit remaining
value is zero, the driver writes zero to record byte 0 (`0x00D1`, `0x00ED`,
`0x0161`, `0x01D5`), and the slot is idle.  No path reloads the start pointer
or the length.  The mailbox record has no loop flag, and re-triggering a sound
sends a fresh record.  The manifest therefore has `"loop": false` for all 59
samples.

## 6. The samples

Rate is 8,343.93 Hz for every row (WAV header 8344).  "SFX" is the `d7` sound
number that selects this record through the table at `0x000C849A`;
"instrument" is the 1-based entry in the table at `0x000C83E2` that selects
it.  A dash means that table does not reference the record.

| # | ROM range | bytes | rate | duration (s) | SFX | instrument |
|---|---|---|---|---|---|---|
| 1 | `0x0DDB7A`-`0x0DE265` | 1771 | 8344 | 0.212 | - | 5 |
| 2 | `0x0DE265`-`0x0DFEE0` | 7291 | 8344 | 0.874 | - | 6 |
| 3 | `0x0DFEE0`-`0x0E13A8` | 5320 | 8344 | 0.638 | 0x92 | 28 |
| 4 | `0x0E13A8`-`0x0E1C84` | 2268 | 8344 | 0.272 | 0x93 | 29 |
| 5 | `0x0E1C84`-`0x0E2633` | 2479 | 8344 | 0.297 | 0x94 | 30 |
| 6 | `0x0E2633`-`0x0E354A` | 3863 | 8344 | 0.463 | 0x95 | 31 |
| 7 | `0x0E354A`-`0x0E437F` | 3637 | 8344 | 0.436 | 0x96 | 32 |
| 8 | `0x0E437F`-`0x0E4C7D` | 2302 | 8344 | 0.276 | 0x97 | 33 |
| 9 | `0x0E4C7D`-`0x0E556C` | 2287 | 8344 | 0.274 | - | 7 |
| 10 | `0x0E556C`-`0x0E5973` | 1031 | 8344 | 0.124 | - | 8 |
| 11 | `0x0E5973`-`0x0E5DD4` | 1121 | 8344 | 0.134 | - | 9 |
| 12 | `0x0E5DD4`-`0x0E711D` | 4937 | 8344 | 0.592 | 0x98 | 10 |
| 13 | `0x0E711D`-`0x0E894E` | 6193 | 8344 | 0.742 | 0x99 | 11 |
| 14 | `0x0E894E`-`0x0E9EBA` | 5484 | 8344 | 0.657 | 0x9A | 12 |
| 15 | `0x0E9EBA`-`0x0EB07F` | 4549 | 8344 | 0.545 | 0x9B | 13 |
| 16 | `0x0EB07F`-`0x0EC260` | 4577 | 8344 | 0.549 | 0x9C | 14 |
| 17 | `0x0EC260`-`0x0ED0EB` | 3723 | 8344 | 0.446 | 0x9D | 15 |
| 18 | `0x0ED0EB`-`0x0EE66A` | 5503 | 8344 | 0.660 | 0x9E | 16 |
| 19 | `0x0EE66A`-`0x0EEEDE` | 2164 | 8344 | 0.259 | - | 17 |
| 20 | `0x0EEEDE`-`0x0EFCCE` | 3568 | 8344 | 0.428 | - | 18 |
| 21 | `0x0EFCCE`-`0x0F052A` | 2140 | 8344 | 0.256 | - | 19 |
| 22 | `0x0F052A`-`0x0F09EE` | 1220 | 8344 | 0.146 | - | 21 |
| 23 | `0x0F09EE`-`0x0F0AE2` | 244 | 8344 | 0.029 | - | 22 |
| 24 | `0x0F0AE2`-`0x0F183B` | 3417 | 8344 | 0.410 | - | 23 |
| 25 | `0x0F183B`-`0x0F266B` | 3632 | 8344 | 0.435 | - | 24 |
| 26 | `0x0F266B`-`0x0F3113` | 2728 | 8344 | 0.327 | - | 25 |
| 27 | `0x0F3113`-`0x0F3A0B` | 2296 | 8344 | 0.275 | - | 26 |
| 28 | `0x0F3A0B`-`0x0F41CB` | 1984 | 8344 | 0.238 | - | 27 |
| 29 | `0x0F41CB`-`0x0F458D` | 962 | 8344 | 0.115 | - | 34 |
| 30 | `0x0F458D`-`0x0F4859` | 716 | 8344 | 0.086 | - | 35 |
| 31 | `0x0F4859`-`0x0F4F39` | 1760 | 8344 | 0.211 | - | 36 |
| 32 | `0x0F4F39`-`0x0F52FB` | 962 | 8344 | 0.115 | - | 37 |
| 33 | `0x0F52FB`-`0x0F5C17` | 2332 | 8344 | 0.279 | - | 38 |
| 34 | `0x0F5C17`-`0x0F792D` | 7446 | 8344 | 0.892 | 0xA2 | 39 |
| 35 | `0x0F792D`-`0x0F7935` | 8 | 8344 | 0.001 | - | 40 |
| 36 | `0x0F7935`-`0x0F8B15` | 4576 | 8344 | 0.548 | 0x9F | 41 |
| 37 | `0x0F8B15`-`0x0F9915` | 3584 | 8344 | 0.430 | - | 42 |
| 38 | `0x0F9915`-`0x0FB289` | 6516 | 8344 | 0.781 | - | 43 |
| 39 | `0x0FB289`-`0x0FBB75` | 2284 | 8344 | 0.274 | 0xA0 | 44 |
| 40 | `0x0FBB75`-`0x0FD0BE` | 5449 | 8344 | 0.653 | 0xA1 | 45 |
| 41 | `0x0FD0BE`-`0x100F14` | 15958 | 8344 | 1.913 | 0xA3 | - |
| 42 | `0x100F14`-`0x10285A` | 6470 | 8344 | 0.775 | 0xA4 | - |
| 43 | `0x10285A`-`0x1037D6` | 3964 | 8344 | 0.475 | 0xA5 | - |
| 44 | `0x1037D6`-`0x104576` | 3488 | 8344 | 0.418 | 0xA6 | - |
| 45 | `0x104576`-`0x1059DD` | 5223 | 8344 | 0.626 | 0xA7 | - |
| 46 | `0x1059DD`-`0x10A15D` | 18304 | 8344 | 2.194 | 0xA8 | - |
| 47 | `0x10A15D`-`0x10BB23` | 6598 | 8344 | 0.791 | 0xA9 | - |
| 48 | `0x10BB23`-`0x10D231` | 5902 | 8344 | 0.707 | 0xAA | - |
| 49 | `0x10D231`-`0x10E871` | 5696 | 8344 | 0.683 | 0xAB | - |
| 50 | `0x10E871`-`0x110201` | 6544 | 8344 | 0.784 | 0xAC | - |
| 51 | `0x110201`-`0x111241` | 4160 | 8344 | 0.499 | 0xAD | 46 |
| 52 | `0x111241`-`0x1129E9` | 6056 | 8344 | 0.726 | 0xAE | - |
| 53 | `0x1129E9`-`0x113FC9` | 5600 | 8344 | 0.671 | 0xAF | - |
| 54 | `0x113FC9`-`0x1161DB` | 8722 | 8344 | 1.045 | 0xB0 | - |
| 55 | `0x1161DB`-`0x116C32` | 2647 | 8344 | 0.317 | 0xB1 | - |
| 56 | `0x116C32`-`0x117CCA` | 4248 | 8344 | 0.509 | 0xB2 | - |
| 57 | `0x117CCA`-`0x119CBA` | 8176 | 8344 | 0.980 | 0xB3 | - |
| 58 | `0x119CBA`-`0x11A1B5` | 1275 | 8344 | 0.153 | 0xB4 | - |
| 59 | `0x11A1B5`-`0x11A6E4` | 1327 | 8344 | 0.159 | 0xB5 | - |

Total 248,682 bytes, 29.80 s of audio at 8,343.93 Hz.

## 7. Which request selects which sample

### 7.1 Sound numbers (SFX)

`0x0C8720` is the SFX trigger: `d7` is the sound number.  It computes
`((d7 - 0x91) & 0x7F) - 1` and reads `0x000C849A + index * 4`; for the valid
range `0x92..0xB5` the entry is `d7 - 0x92` (0x91 would index past the table
and is not used).  The 4-byte entry is
`sample/preset, priority, unused, 0`.  If the sample byte has bit 7 set it is
a preset; otherwise it is a 1-based record number.  The sender then builds the
mailbox record from the descriptor.

| sound | sample | sound | sample | sound | sample | sound | sample |
|---|---|---|---|---|---|---|---|
| 0x92 | 3 | 0x9B | 15 | 0xA4 | 42 | 0xAD | 51 |
| 0x93 | 4 | 0x9C | 16 | 0xA5 | 43 | 0xAE | 52 |
| 0x94 | 5 | 0x9D | 17 | 0xA6 | 44 | 0xAF | 53 |
| 0x95 | 6 | 0x9E | 18 | 0xA7 | 45 | 0xB0 | 54 |
| 0x96 | 7 | 0x9F | 36 | 0xA8 | 46 | 0xB1 | 55 |
| 0x97 | 8 | 0xA0 | 39 | 0xA9 | 47 | 0xB2 | 56 |
| 0x98 | 12 | 0xA1 | 40 | 0xAA | 48 | 0xB3 | 57 |
| 0x99 | 13 | 0xA2 | 34 | 0xAB | 49 | 0xB4 | 58 |
| 0x9A | 14 | 0xA3 | 41 | 0xAC | 50 | 0xB5 | 59 |

That covers 36 sound numbers and 36 distinct samples.  The remaining 23
samples are reached only through the instrument table.

### 7.2 Instrument table

`0x000C83E2` has 46 four-byte entries (`sample/preset, priority, unused, 0`),
selected by a stream command byte `0x81 + i`.  `0x80` is a rest.  The first
four entries (1-based 1..4) are presets `0x81`..`0x84`; entry 20 is preset
`0x85`.  Every other entry is a record number 1..51.  This is the path the
music and the streaming SFX sequencer use, so a record can be selected by
either a sound number or an instrument command.

### 7.3 The five resident presets

A mailbox record whose byte 1 is `0x81`..`0x85` plays a sample already in Z80
RAM, at the 8-byte group table `0x02DC`.  The driver ignores mailbox bytes
2..9 on this path; the sender still copies them but they are stale or zero.
Each entry is `offset, length` (little-endian 16-bit) and four zero bytes:

| preset | Z80 address | bytes | duration (s) |
|---|---|---|---|
| 0x81 | `0x0304` | 840 | 0.101 |
| 0x82 | `0x064C` | 704 | 0.084 |
| 0x83 | `0x090C` | 400 | 0.048 |
| 0x84 | `0x0A9C` | 2411 | 0.289 |
| 0x85 | `0x1407` | 596 | 0.071 |

They cover the rest of the 4991-byte driver data area back to back:
`0x0304..0x165A`.  They play through the same loop and therefore at the same
8,343.93 Hz.  This tool extracts the 59 ROM records only; the presets are
available in the driver image at `0xCC599 + offset` if wanted.

## 8. Tools and commands

```
./dev assets-pcm
# or, equivalently:
python3 tools/assets/pcm.py --rom rom/ristar.md --out build/assets/pcm/

python3 tools/assets/pcm.py --rom rom/ristar.md --out build/assets/pcm/ --show-loop
./dev check-assets-pcm
```

`--show-loop` prints each of the three decoded loops with every instruction
and its T-state count.  `tools/assets/pcm.py` decodes the loops from the ROM bytes
with a small Z80 decoder that refuses any opcode it does not know; it does not
copy a hard-coded 429.  The check asserts 429 as a regression value, plus
table count, in-area and non-overlapping ranges, total coverage, the reserved
bytes, every WAV header and payload, the manifest, and an independent unit
test of the WAV writer (even and odd lengths, pad byte, and the Python `wave`
module reading the result).

`manifest.json` per sample: `index`, `file`, `rom_start`, `rom_end`, `length`,
`rate_hz` (exact), `loop`, `duration_s`, `sound_ids`, `instruments`.

To listen: **`build/assets/pcm/`**.

## 9. Uncertainties

- **YM busy wait.** The 429 count assumes the YM2612 never reports busy.  A
  busy status adds 24 T-states per poll, lowering the rate.  No Z80 execution
  exists in this tree to measure it.
- **Bus-hold stalls.** The 68000 holds the Z80 bus for each mailbox write;
  those stalls are not in the 429.  They lower the real rate slightly.
- **PAL clock.** 53,693,175 Hz is the NTSC master clock named in the task.
  A PAL machine (53,203,424 Hz) would give 8,268 Hz.  Which clock the game
  runs on this dump is not tested here.
- **SFX trigger caller.** The routine at `0x0C8720` is the only reader of the
  sound table, but the analysis does not mark it as a function entry and no
  static call to it was found; its caller (a computed dispatch or a jump
  table) is unresolved.  The table-to-sample mapping is proven; which gameplay
  event fires each number is not.
- **SFX table end.** The code masks the sound number to 7 bits, but entries
  after `0xB5` are not sample records (they do not have the record shape), so
  the reachable SFX range is `0x92..0xB5`.  Whether the table is meant to be
  longer is not proven.
- **Bank crossing.** Eight records cross a 32 KiB boundary and exercise the
  chunk and remaining-length path (`0x022C`): samples 3, 13, 21, 36, 41, 46,
  50 and 57.  The stepper's shift test is read from the code and not observed
  executing; a Z80 trace would confirm the second-bank byte count.
- **Instrument table end.** The 46-entry length is the distance to the next
  table at `0x0C849A`.  The stream command range allows indices past entry 46,
  which would read the SFX table as instrument entries; such commands are not
  proven unreachable, only unobserved here.
- **Preset arithmetic.** The preset path uses `(byte & 0x7F) - 1` into a
  5-entry table; a value of `0x86` or more would run past it.  The game never
  writes those values in this dump.
- **Third per-sound byte.** The sender loads `d4` from entry byte 2 at
  `0x0C8744`/`0x0C890E` but never reads it again.  Its meaning (if any) is
  unresolved; it is not a rate.
