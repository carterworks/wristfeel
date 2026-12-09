# RAM code in the level-1 reference run

Scope: `build/oracle/refemu --rom rom/ristar.md --out build/diag/ramexec_run
--movie movies/level1.txt --frames 3600 --coverage --ram-exec-dir build/diag/ramexec`.
New refemu option `--ram-exec-dir` records every entry into work RAM (`pc >= 0xE00000`)
together with the last executed instruction, dumps work RAM on the first entry to each
distinct pc, and records the return to ROM. `build/oracle/m68k_dasm` is the new standalone
Musashi disassembler used below.

## Summary

- Two RAM code sites: a 6-byte level-4 (horizontal interrupt) trampoline at FFEA70
  (`4EF9 000044B0`, i.e. `jmp $44B0`) and one 2218-byte block decompressed to
  FF9000-FF98AA whose executed code is FF9000-FF9073, FF9384-FF93BD and FF955E-FF958D
  (60 instructions, 222 code bytes).
- The trampoline is built once by boot code at ROM 0x4A2/0x4A8 from immediates; the ROM
  vector table already points vector 0x70 (level 4) at FFEA70. Target 0x44B0 (`rte`)
  except 0x6173E (a VDP scroll handler) executed in frames 621-710.
- The FF9000 block is not verbatim: ROM 0x8A82 loads A0 = 0x8A96, A1 = FF9000 and calls
  the LZ-style decompressor at ROM 0x4BBE; 1079 compressed bytes expand to the 2218.
- FFEA70 runs 5381 times (frames 169-3599, once per H interrupt); FF9000 runs once
  (frame 1714, 60 instructions, returns to ROM 0x7CE0).

## FFEA70 trampoline

Stub bytes (6): `4E F9 00 00 44 B0`. Target is the long at RAM offset 0xEA72.

Distinct target values seen over the run:

| target | evidence | frames |
|---|---|---|
| `0044B0` | all `ram_*.bin` dumps; `build/ref/level1/state/*.bin` (except frame 0, still zero) | 169-620, 1362-3599 (executed) |
| `06173E` | probe states `000621.bin`..`000711.bin`; 90 `leave ... pc=06173e` lines | installed 621-711, executed 621-710 |

The reference states are every 300 frames, so they only show 0x44B0 (frames 600 and 900
are both 0x44B0). The one-frame probe run shows the transient. The next trampoline
visit after frame 710 is at frame 1362 (no horizontal interrupt is taken in between)
and it already sees 0x44B0 again, so the restore happened somewhere between 711 and 1362.

Writer: ROM 0x4A2 `move.w #$4EF9,$EA70.w` and 0x4A8 `move.l #$44B0,$EA72.w`. The
replacement is installed by ROM 0x5612C-0x5614E: it indexes the byte table at 0x56150
with RAM byte 0xE57D, then loads a long from the table at 0x56174 and stores it to
0xEA72 (and a second one to 0xEA8C). Entry 0x56178 of that table is 0x0006173E.
The ROM vector table at offset 0x70 contains `00FFEA70` from the start.

Visits: 5381, frames 169-3599, exactly one instruction per visit (the `jmp`); the
next executed address is the target (0x44B0 for 5291 visits, 0x6173E for 90).

The `from` field is the interrupted instruction's address, because the level-4
interrupt pushes the current PC and jumps through the vector. There are 234 distinct
`from` addresses. The two-instruction wait loop dominates:

| from | visits | frame range |
|---|---|---|
| 006C6C `tst.w $EA08` | 2487 | 170-3599 |
| 006C70 `bne $6C6C` | 2077 | 171-3599 |
| 015146 | 32 | 260-1789 |
| 004980 | 22 | 175-1430 |
| 00497A | 22 | 184-1437 |
| 015142 | 21 | 289-505 |

The complete list (234 rows: count, first frame, last frame) is in
`build/diag/ramexec/from_summary.txt`. The `j`/`c`/`r`/`e` edges into FFEA70 in
`edges.txt` (from 0x4982, 0x75D6, 0x491CC, 0x5010, 0x54EAA, 0x4A66, 0x4A7A, 0x50D2,
0x760C, 0x5571A, 0x42E8) are interrupt boundaries that happened to follow those
instruction kinds, not direct transfers to FFEA70.

## FF9000 area

Visits: one, frame 1714, entry pc FF9000, `from` = ROM 0x008A92 (`4EF8 9000`,
`jmp $9000.w`), a7 = 00FFFDF8, 60 instructions, return pc ROM 0x007CE0 (the
instruction after `bsr $8A82` at ROM 0x7CDC).

The loader at ROM 0x8A82 is four instructions:

```
008A82: 41F9 0000 8A96  lea $8a96.l, A0
008A88: 43F8 9000      lea $9000.w, A1
008A8C: 4EB9 0000 4BBE  jsr $4bbe.l
008A92: 4EF8 9000      jmp $9000.w
```

(`lea $9000.w` sign-extends to FF9000; `jmp $9000.w` does the same.)

Executed ranges and sizes:

| range | instructions | bytes |
|---|---|---|
| FF9000-FF9073 | 33 | 116 |
| FF9384-FF93BD | 14 | 58 |
| FF955E-FF958D | 13 | 48 |
| total | 60 | 222 |

The gaps are data tables read by the code: FF9074 (via `lea ($5e,PC)`), FF92E4,
FF9318, FF93BE, FF9574/FF958E. The routine is table-driven: it reads the level/act
bytes at RAM 0xE57D and 0xE5A2, multiplies them by 12/4 or 8, and copies words from
those tables into RAM buffers at 0xC000, 0xF000 and 0xF080; it also stores words at
0xE502-0xE508 and 0xE5AE. (Reading it as VDP sprite/scroll staging buffers is a guess;
the trace only proves the writes.) It ends with `rts` at FF958C. Full listing:
`build/diag/ramexec/listing_ff9000.txt`.

### Where the bytes come from

Not a verbatim copy. None of the three executed ranges occurs verbatim in the ROM
(longest matching prefix in the whole ROM: 8 bytes). The block is decompressed by the
ROM routine at 0x4BBE from the compressed stream at ROM 0x8A96. Re-implementing that
decompressor and running it with source 0x8A96 and destination 0xFFFF9000 reproduces
1079 consumed compressed bytes (ROM 0x8A96-0x8ECC) and 2218 output bytes, all 2218
identical to `ram_1612_ff9000.bin`. Therefore every executed byte and every table byte
used by this routine is covered by that one decompressed block. The decompressor is a
byte-oriented LZSS variant (literal runs plus back-references with an 8-bit signed
offset, or a 13-bit negative offset; a zero word terminates the stream).

CONFIRMED: ROM 0x8A82-0x8A94 loads 0x8A96 into FF9000 with 0x4BBE; the entry dump
matches the decompressed result byte for byte.
GUESS: what the destination buffers at 0xC000/0xF000/0xF080 are used for later.

## Other RAM execution

None. The only entry pcs in `entries.txt` are FFEA70 and FF9000; the three clusters
above are one visit to FF9000 joined by `bra $FF9384` and `bra $FF955E`.

## Raw data locations

- `build/diag/ramexec/entries.txt` - every RAM entry and return (`seq` numbers match the dump names).
- `build/diag/ramexec/ram_0001_ffea70.bin` - 64 KiB work RAM at first trampoline entry (big-endian bytes).
- `build/diag/ramexec/ram_1612_ff9000.bin` - 64 KiB work RAM at the FF9000 entry.
- `build/diag/ramexec/listing_ff9000.txt` - disassembly of the RAM block FF9000-FF958D.
- `build/diag/ramexec/from_summary.txt` - 234 distinct FFEA70 `from` addresses with counts and frame ranges.
- `build/diag/ramexec/decompress_check.txt` and `decomp_ff9000.bin` - decompressor cross-check figures and output.
- `build/diag/ramexec_probe/state/*.bin` - one-frame states for frames 0-711 (shows the 0x6173E window).
- `build/diag/ramexec_run/edges.txt`, `coverage.bin`, `hashes.txt` - coverage and edge data for this run.
- `build/ref/level1/state/*.bin` - the original 300-frame reference states.
