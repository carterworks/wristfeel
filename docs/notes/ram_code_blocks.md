# Code reached through RAM

Two mechanisms take code addresses out of the reach of recursive-descent disassembly:

- (A) the horizontal-interrupt handler is reached through the 6-byte trampoline at
  work RAM `FFEA70` (`JMP <abs.l>`; the target lives at `FFEA72`), and the game
  overwrites that target at run time;
- (B) a block of code is stored compressed in the ROM, decompressed to work RAM and
  executed there.

This note enumerates every instance found by searching the whole 2 MiB ROM image.

Method: every byte occurrence of the encodings that can name `FFEA70`/`FFEA72`
(`EA70`, `EA72`, `FFEA70`, `00FFEA70`, and the same for `EA72`) was decoded at every
possible instruction start with `build/oracle/m68k_dasm`, so data hits are rejected;
a full sweep looked for `4EF8`/`4EB8`/`4EF9`/`4EB9` with a RAM target and for
PC-relative `bsr`/`jsr`/`jmp` reaching the decompressor or the RAM loader.
Scratch scripts live in `build/diag/` (`find_ea3.py`, `find_ramjmp.py`,
`find_4bbe.py`, `find_ind.py`, `lz.py`, `handlers.py`, `ctx*.py`).

## H-interrupt handlers

The ROM vector table already points vector `0x70` (level 4) at `00FFEA70`, so every
horizontal interrupt runs the trampoline. Boot code at `0x4A2`/`0x4A8` builds it:

```
0004A2  31FC 4EF9 EA70   move.w  #$4ef9, $ea70.w
0004A8  21FC 0000 44B0 EA72   move.l  #$44b0, $ea72.w
```

No other instruction in the ROM writes `EA70`; `EA70`/`EA71` hold the `JMP` opcode
and `EA74`/`EA75` are only ever written as the high half of a `move.l` whose
destination is `EA72`.

There are 31 stores to `FFEA72`; 29 are immediates and 2 are table lookups
(`0x5613E`, `0x8F42`). They install 18 distinct handler addresses. All are even,
inside the ROM, and end in `rte`; "length" below is the byte count from the entry to
the first `rte` on the fall-through path.

| handler | installed by (ROM address) | source | length | notes |
|---|---|---|---|---|
| 0044B0 | 0x4A8 (boot), 0x6D08, 0x8588, 0xBC10, 0xD4FA, 0xE150, 0xE4F0, 0xEA5A, 0xF1D8, 0x619A4, 0x61A0E, 0x61AC2 | immediate `#$000044B0`; also table `0x56174` entry `0x00` | 2 | lone `rte` - the "ignore the interrupt" state |
| 006173E | 0x5612C (table 1) | `0x56174` + byte at `0x56150+2*RAM[0xE57D]` | 34 | writes the vertical-scroll port (`$40000010`) from `RAM[0xF024]`, then VDP register `$0A` = `$FF`; only byte-table entry 0 selects it |
| 0061982 | 0x61972 | immediate | 8 | `subq.w #4,RAM[0xE6F0]`, falls through to 0x6198A when it reaches zero, else `rte` |
| 00619F2 | 0x619B8 | immediate | 42 | VDP scroll write, same `0xF024`/`0xE6F2` sources |
| 0061B96 | 0x61AEA | immediate | 34 | counts `RAM[0xE6D6]` toward `RAM[0xE6D8]`, writes the VDP data port |
| 0061BD0 | 0x61BAA | immediate | 58 | continuation of 0x61B96 (installed when the counter passes the target) |
| 0061C40 | 0x61C28 | immediate | 36 | count-up variant, writes the VDP data/scroll ports |
| 0061C64 | 0x61B42 | immediate | 34 | counts `RAM[0xE6D6]` toward `RAM[0xE6D8]` |
| 0061C9E | 0x61C78 | immediate | 58 | continuation of 0x61C64 |
| 0061D0E | 0x61CF6 | immediate | 36 | continuation variant |
| 00BDFA | 0xBDF0 | immediate | 26 | starts a palette fade: VDP register `$0A` = 7 (horizontal interrupt every 8 lines), then installs 0xBE14 |
| 00BE14 | 0xBE08 | immediate | 54 | fade step, writes CRAM |
| 00BE9A | 0xBE8A | immediate | 2 | lone `rte`, ends the fade |
| 00E142 | 0xD3C8, 0xF258, 0x11804 (table 2 rows 1 and 7) | immediate and table | 142 | deferred upload: if `RAM[0xEA92]` is set, clears it, restores 0x44B0 and copies `RAM[0xFA00]` onward to the VDP data port |
| 00E1D2 | table 2 row 2 | table only | 126 | same deferred upload from `RAM[0xFA00]`, restores 0x44B0 |
| 00E250 | 0x11646 | immediate | 80 | deferred upload from ROM table 0xE3FE to CRAM (VDP address `$C0200000`) |
| 00E2A0 | 0x11758 | immediate | 110 | deferred upload from ROM table 0xE37E |
| 00E30E | 0x1179E | immediate | 112 | deferred upload from ROM table 0xE3DE |

All 18 are recorded in `db/entries.txt` with a `handler via FFEA70 trampoline` note.

### The two handler tables

Table 1, installed by the routine at `0x5612C` (index = `RAM[0xE57D]`): the 2-byte
entries at `0x56150` hold *byte offsets* into the long table at `0x56174` (written to
`EA72`) and into `0x5617C` (written to `EA8C`). The 18 entries (`h`/`e` = first/second
byte):

| idx | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| h | 04 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 00 |
| e | 04 | 00 | 00 | 08 | 00 | 00 | 00 | 0C | 10 | 14 | 00 | 00 | 00 | 1C | 1C | 1C | 1C | 1C |

The long table at `0x56174` (9 entries, offsets `0x00..0x20`): `44B0`, `6173E`,
`6166C`, `61760`, `6176A`, `61A1C`, `619B4`, `61774`, `61944`.
Only offsets `0x00` and `0x04` ever appear in the `h` column, so this routine can only
install `44B0` or `6173E` into `EA72`. The second byte reaches entries
`0x5617C..0x56198` (`6166C`, `61760`, `6176A`, `61A1C`, `619B4`, `61774`, `61944`,
`D1C0`), which go to the separate `EA8C` callback pointer, not to `FFEA70`.

Table 2, installed by the routine at `0x8F2E` (index = byte at `0x8F50 + RAM[0xE57D]`):
14 rows of 8 bytes at `0x8F78`, first long to `EA72`, second to `EA8C`:

| row | 0 | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|---|
| EA72 | 44B0 | E142 | E1D2 | 44B0 | 44B0 | 44B0 | 44B0 |
| EA8C | D1C0 | D3BA | D5C8 | D5D8 | D63A | D5BC | D89C |

| row | 7 | 8 | 9 | 10 | 11 | 12 | 13 |
|---|---|---|---|---|---|---|---|
| EA72 | E142 | 44B0 | 44B0 | 44B0 | 44B0 | 44B0 | 44B0 |
| EA8C | DA92 | DC90 | DCA8 | DEA6 | E0CC | DC9C | DA9E |

The index bytes at `0x8F50` take every value `0..13`, so every row is reachable;
`E1D2` is installed only through this table.

## Code executed from RAM

Exactly one RAM code block exists: a `jmp $9000.w` at ROM `0x8A92` - the only
jump or call to RAM in the whole ROM. It is the tail of the loader at `0x8A82`:

```
008A82  41F9 0000 8A96   lea $8a96.l, A0
008A88  43F8 9000        lea $9000.w, A1
008A8C  4EB9 0000 4BBE   jsr $4bbe.l
008A92  4EF8 9000        jmp $9000.w
```

| loader ROM address | compressed source | decompressor | RAM destination | decompressed length | what it does |
|---|---|---|---|---|---|
| 008A82 (entered from 0x7CDC `bsr`, 0xEE4A `bsr`, 0x135E8 `jsr`; jump at 0x8A92) | 0x8A96, 1079 compressed bytes (0x8A96-0x8ECC) | 0x4BBE | FF9000 | 2218 bytes (FF9000-FF98A9) | level/act setup: reads `RAM[0xE57D]` and `RAM[0xE5A2]`, indexes word tables inside the block and writes `RAM[0xC000]`, `RAM[0xF000]`, `RAM[0xF080]`, `RAM[0xE502]`-`RAM[0xE508]` and `RAM[0xE5AE]`; has a separate branch for `RAM[0xE57D]==4` (FF97FE); returns with `rts` at FF958C (FF9830 on the level-4 path). It never calls back into ROM - the block contains no `jsr`/`bsr`, only `bra` between its three code ranges |

The block is code at the front and data tables behind it (tables at FF9074, FF92E4,
FF9318, FF93BE, FF958E). It is decompressed immediately before the jump on
every entry, so the three call sites all execute it.

Decompressed copy: `build/diag/ramcode/8A96.bin` (2218 bytes), produced by
`build/diag/lz.py`, a model of the ROM routine at `0x4BBE`; it reproduces
`build/diag/ramexec/decomp_ff9000.bin` byte for byte (1079 bytes consumed).

## Other decompressor calls (data)

The routine at `0x4BBE` has 42 call sites. All but the one above decompress graphics,
palettes or per-level tables into staging buffers. `A0` is the ROM source, `A1` the
RAM destination. No destination is ever jumped to.

| ROM | source (A0) | destination (A1) |
|---|---|---|
| 007E46 | 1FE8AC | FF0000 |
| 007E76 | 1FE34E | FF0000 |
| 007F14 | 1FE34E | FF0000 |
| 007F8E | 1FE34E | FF0000 |
| 00886E | long from table 163726 + 4*RAM[0xE500] | FF0000 |
| 0088D0 | long from table 188796 + 4*RAM[0xE500] | FF4000 |
| 00990C | 178032 | FF0000 |
| 009CC6 | long from table 1856B4 + 4*RAM[0xE500] | FF4000 |
| 00EE86 | (2,A3), A3 from per-level table 0x52A | FF9000 |
| 00EF52 | 1FE8AC | FF6000 |
| 00EFC6 | 1FE000 | FF6500 |
| 00F03A | 1FE34E | FF7000 |
| 00F42E | long from table 1290B2 + 4*RAM[0xE500] | FF0000 |
| 00F44E | long from table 12910A + 4*RAM[0xE500] | FF1AA0 |
| 00F54E | long from table 163726 + 4*RAM[0xE500] | FF0000 |
| 013F7A | word from table 188ED8 added to 188ED8 | FFB000 (also stored at RAM 0xE528) |
| 013F96 | word from table 18940A added to 18940A | FFB200 |
| 01408C | long from table 1290B2 + 4*RAM[0xE500] | FF0000 |
| 01411A | 129162 | FF0000 |
| 014296 | word from table 163726 + 163726 | FF0000 |
| 0144F4 | caller (helper 0x144F0, adds D0 to each word after decompressing) | caller |
| 042BE4 | (2,A3), A3 from per-level table 0x52A | FF9000 |
| 054EFA | long from table 7FA0E + 4*RAM[0xE500] | FF0000 |
| 054F1A | long from table 7FA36 + 4*RAM[0xE500] | FF4000 |
| 054FD4 | caller (helper 0x54FD0, same word patch as 0x144F0) | caller |
| 055040, 055124, 055286, 0552F6, 055366 | caller (separate entries after `rts`/`jmp`) | FF0000 |
| 0550B4 | 6BF1C | FF0000 |
| 055216 | 6BF1C | FF0000 |
| 056850 | 924C6 | FF1000 |
| 0569E0 | 927D8 | FF1000 |
| 056B0A | 66A52 | FF1000 |
| 05D0D6 | long from (A0,D3.w) pointer array | caller |
| 05D0EE | long from (A2,D3.w) pointer array | FF5000 |
| 05D4C4 | long at (0x24,A0) | `0xFFFF0000 or word at (0x2C,A0)` |
| 061EB0 | 1FE000 | FF6000 |
| 061F60 | 1FE34E | FF6000 |
| 06200C | 1FE8AC | FF6000 |

The destinations are the VDP staging buffers (`FF0000`, `FF1000`, `FF1AA0`,
`FF4000`, `FF5000`, `FF6000`, `FF6500`, `FF7000`, `FFB000`, `FFB200`); the callers
hand them to the DMA queue (`jsr 0x4D10`) or copy them to the VDP. `FF9000` appears
twice more (0xEE86, 0x42BE4) but those two loads put a per-level *data* structure
there and then walk it with the routine at `0x425FE`, which reads `(0x16,A3)`,
`(0x1A,A3)`, ... and stores into `RAM[0xC200]`; the pointer `FF9002` is kept in
`RAM[0xC5FC]` and only read back at 0x5522 as a table pointer. Neither is followed by
a jump into RAM.

## Completeness

Searched:

- every `EA70`/`EA72` byte occurrence (19 and 40 hits) decoded at all candidate
  instruction starts; a long encoding of the address appears only in the vector
  table (`0x70`) and in two data blobs (`0x10F733` for `EA70`, `0x180A55` for `EA72`).
- every `4EF8`/`4EB8` (absolute-short) and `4EF9`/`4EB9` (absolute-long) opcode with
  a RAM target: 9 byte-pattern hits, 8 are data, 1 is real (`0x8A92`).
- every PC-relative `bsr`/`jsr`/`jmp` whose computed target is `0x4BBE` or `0x8A82`;
  this also found the third loader caller (`0x135E8`) that a 6-byte pattern search for
  `jsr $8a82` would have found only by luck of the displacement encoding.
- all 237 `jmp/jsr (An)`, `(d16,An)` and `(d8,An,Xn)` instructions; none is preceded
  (within 8 instructions) by a `lea`/`movea`/`move` that puts a RAM constant in the
  jump register.
- `pea $xxxx.w` and `move.l #$FFxxxx,-(A7)` (the "push a RAM return address, then
  `rts`" trick): none. `movea.w`/`movea.l` immediates that land in RAM all point at
  RAM variables or buffers (`0xE6xx`, `0xFF72xx`-`0xFF7Cxx`, the stack at `0xFFFE00`);
  none points into the `0x9xxx` code area.

Cross-check: running `tools/analyze.py` with the 18 new entries gives 619 functions,
0 overlaps, 0 instructions that fail to decode, and exactly one external target:
`008A92 -> FF9000 jmp $FFFF9000`. Its only unresolved indirect sites are four
`jmp (d8,PC,Dn.w)` byte-table dispatches inside the ROM (0x162E8, 0x191E4, 0x1D4E2,
0x1D5DC), none of which targets RAM.

What could still be missed:

- a store to `FFEA72` whose *base register* is derived at run time (e.g.
  `lea ($EA70).w,A0` then `move.l Dn,2(A0)`). There is no `lea` of `EA70`/`EA72` in
  the ROM and no absolute-long encoding of the address, so the 31 literal/table
  stores are the complete set under that assumption.
- handler addresses computed from a RAM variable other than the two tables above.
  Every store's operand is a literal or one of the two tables, so a handler would have
  to be one of the 18 listed.
- code copied to RAM by a plain `move` loop and entered through a computed jump
  (`jmp (An)` with `An` from a RAM variable or a pointer table). No static instance
  exists, but a table entry that happens to hold a RAM address would be invisible to
  this search; the level-1 reference run in `docs/notes/ram_code.md` saw no such pc.
- other levels: the search covers the whole ROM, but only the level-1 reference run
  was executed, so a per-level block whose entry is computed at run time would not be
  visible. The two per-level loads to `FF9000` at 0xEE86 and 0x42BE4 are data walks,
  and the only `jmp` into RAM is the level block at 0x8A96.
- the `EA8C` pointer is a second indirection: it is called with `jsr (A1)` at `0x42CA`
  and is written by 26 stores (immediate values `43EA`, `44AE`, `D1C0`, `BDB6`,
  `D63A`, `D89C`, `D56E`, `D3BA`, `E0D8`, `F82A`, `F836`, `6166C`, ...; the table at
  `0x5617C` adds `61760`, `6176A`, `61A1C`, `619B4`, `61774`, `61944`). Every value it
  can statically receive is a ROM address, so it is not a code-in-RAM mechanism, but
  the translator has to treat all of them as call targets.
