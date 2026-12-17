# Level data and the stage load chain

Scope: how a stage is selected and every table the level loader reads, with
ROM addresses, index formulas, formats, consuming functions and proof status.
The extractor writes only under `build/assets/levels/`; no ROM bytes or decoded
level data belong in the repository.

State: `./dev check-assets-levels` passes.  It compares the extractor with the
translated game routines for 267 jobs, and compares level 0 with RAM and VRAM
dumps of a private binary copy at three frames of `movies/level1.txt`.

## 1. Method and proof

The code was read from the translated C in `build/gen/`.  The source of truth
for each format is the translated routine, called from
`tests/assets_levels/level_runner.c` in a private link of the generated files
that define the routines it calls.  The translator moves functions between
`gen_NNN.c` files, so `tests/assets_levels/gen_sources.py` finds those files at
make time: it collects the runner's `fn_XXXXXX` calls, follows the calls of the
translated bodies, and fails with `FAIL: check-assets-levels function fn_XXXXXX
not found in build/gen` when one is missing.  On the exact translation a hand-replaced function has no wrapper: its
`fn_XXXXXX` in `build/gen/` is the translated body. The `orig_XXXXXX` body and
the `hand_XXXXXX` wrapper are in the decompiled translation `build/gen-decomp/`
after `./dev decomp` (`docs/notes/side_build.md`). The runner always exercises
the translation.  `./dev check-assets-levels LEVELS_REQUIRE=0DEAD0` shows the
failure.  The runner is the game's own code: it has the game's bus, RAM and
register setup.

Three levels of proof are used:

- **proven (routine)**: the extractor output is byte-identical to the
  translated routine's output for every table entry that was tested.
- **proven (state)**: the routine output is also visible unchanged in a work
  RAM or VRAM dump of the running game at a frame after the level loaded.
- **code only**: the table and its consumer were read from the code, but no
  byte-for-byte comparison was made.

## 2. Stage selection: round, act and the two IDs

The stage index is the byte at work RAM `FFE57D`:

| value | meaning | evidence |
|---|---|---|
| 0..20 | main stages, `ROUND 1-1` .. `LAST BOSS` | name table `0005C17E`, 21 records of 14 bytes (12 characters, `FF 00`); `007B44` clamps and loads them |
| 21..36 | bonus stages, `BONUS STAGE 1`..`16` | `013582` sets `E57D = E62A + 15`; the 37-entry bonus graphics table ends at 36 |
| 37..39 | object lists exist but no bonus graphics entry references them | table `001856B4` entry 37 is not a pointer |

`0005C17E` contains the 21 main names in order.  `0x25` and `0xFE` are spaces
in this text encoding.  The 40 object-list entries in `0000052A` therefore are
21 main stages + 16 bonus stages + 3 extra lists.

Round and act are derived from the name order:

- stage `(round-1)*3 + (act-1)` for rounds 1..6, acts 1..2, boss = act 3;
- 18 = `ROUND 7-1`, 19 = `ROUND 7 BOSS`, 20 = `LAST BOSS`.

`00794C`/`00795C` advance `E57E` and copy it to `E57D`.  `005BC46`/`005BC4A`
(the level select) keep the chosen stage in `FFE5BE` and move it to `E57D`.
`007B44` restores `E57D` from `E5BE` when it is 0x28 or above, which is why the
level-select value is a separate variable.

The second ID is `FFE500`, written by `007938` and `007B44`:

```
E500 = word[00008124 + 2*E57D]      ; 0100*n for n = 0..20
```

The word is stored big-endian, so byte `FFE500` is the stage id and byte
`FFE501` is a variant.  All per-stage tables are indexed by the byte
`FFE500`.  For the main stages `E500 == E57D`; `013582` overrides it for bonus
stages from the word table `0001355C`.

## 3. The load chain

Entries are listed in the order the loaders run.  "index" is the table index
formula; "consumer" is the function that reads the table.

| item | table in ROM | index | format | consumer | proof |
|---|---|---|---|---|---|
| object placement list | `0000052A` | `2*E57D` signed word offset; blob at `00052A+offset+2` | 2 header bytes + Enigma; 0x1A-byte records | `042BAE` (main and bonus), walker `0425FE`, spawner `00551E` | proven (routine, all 40) |
| stage palette | `0011C000` | `word[0011C000+2*E500]`, address `0011C000+offset` | 0x40 bytes, 32 big-endian CRAM words | `014260` -> `FFEF00`; `00E142` uploads | proven (routine all 21; state level 0) |
| object palette | `00003084` | `0x20 * header[0]` | 0x20 bytes, 16 CRAM words | `042BAE` -> `005F64` -> `FFEF60` | proven (routine, all 40) |
| block index map | `00188796` | `4*E500` long pointer | one row-run group: `(count-1, rows-1, count*rows bytes)` into 64x8 bytes | `008854` -> `01430A` -> `FFFAA400`; reader `01429C` | proven (routine, 37 stages; state level 0) |
| block definitions | `00163726` | `4*E500` long pointer | Enigma; 0x200-byte blocks, each 16x16 16-bit tile words | `008854` -> `004BBE` -> `FF0000`; reader `01429C` | proven (routine, 37; state level 0) |
| tile collision bytes | `00188ED8` | `word[00188ED8+2*E500] + 00188ED8` | Enigma; one byte per tile attribute index 0..0x1FF | `013F60` -> `004BBE` -> `FFFFB000`; reader `01FC94` | proven (routine, 37; state level 0) |
| tile attribute words | `0018940A` | `word[0018940A+2*E500] + 0018940A` | Enigma; one 16-bit word per tile index | `013F80` -> `004BBE` -> `FFFFB200`; reader `01FC94` | proven (routine, 37; state level 0) |
| stage tile graphics (title-card art in the 0..1 entries per `tiles.py`) | `001290B2` | `4*E500` long pointer | Enigma for stages 0..1; `004916` 4bpp stream for 2..20 | `014058`; VRAM 0x3860 (0..1) or 0x2400 (2..20) | proven (routine all 21; state level 0) |
| streamed level tile banks | `0008A418` | byte `FFE80E`; `4*index` signed word offset | Enigma; deferred start `004C24` to `FFFF7000` | `055E3E`; VRAM 0xF000 | code; `tiles.py` frame match for entries 6..9 |
| secondary graphics | `00129162` | fixed | Enigma | `014058`, stages 0..1 | routine output only |
| background tile graphics | `0012910A` | `4*E500` long pointer | `004916` 4bpp stream | `014216`; VRAM `((0x120+001402C[E500])*32)&FFFF` | proven (routine all 21; state level 0 at 0x6480) |
| VRAM address table | `001402C` | `2*E500` word | word | `014216` | proven by state (level 0) |
| foreground tilemap chunk | `0011C5AC` | 8-byte record `[4*E500]`: pointer, word count, padding | Enigma tilemap, 32 words wide; tile base +0x120 | `013FBA` -> `0144F0` -> `FFFF8000` | proven (routine, state level 0) |
| background tilemap chunk | `0011C65C` | 8-byte record `[4*E500]` | Enigma tilemap; tile base +0x120+`001402C[E500]` | `013FEA` -> `0144F0` -> `FFFFB600` | proven (routine, state level 0) |
| start position and bounds | inside the `0008A96` RAM code, blob offset `0x3C6` | 8 bytes per stage | start x (16px), right bound (px), start y (16px), bottom bound (px) | `FF9000` code writes `FFE504`, `FFE5AE`, `FFE506`, `FFE508`, `FFE502` | proven (state level 0) |
| level pixel size | `00089B2` | 4 bytes per stage | width, height in pixels | `00890C` -> `FFF000` +0 and +8 | proven (state level 0) |
| sound command | `0008F1C` | byte per stage | sound queue byte | `008ECE` -> `006474` | code only |
| vblank callback group | `0008F50` (byte) + `0008F78` (8-byte records) | `group = byte[0008F50+stage]` | two 32-bit callbacks | `008F32` -> `FFEA72`/`FFEA8C` | code only |
| stage setup jump | `000902A` | word offset from `000902A` | code target | `008FE8` | code only |
| bonus tile graphics | `001856B4` | `4*E500` long pointer | Enigma, 0x400 or 0x1000 bytes | `013582` -> `004BBE` -> `FF4000` | routine output only |
| Greedy mini-game levels | `0007FA0E`, `0007FA36`, `00064000`, `00064050` | `4*E500` or 8-byte records | Enigma + 10-entry chunk tables | `054EB2` | not part of the 40 stage ids |

Two tables are deliberately in the same block: `0011C5AC`/`0011C65C` are the
scrolling foreground/background tilemap strips (32 tiles wide, variable
height); `00163726`/`00188796` are the collision/layout blocks.  The stage
layout a player sees is the block map expanded by `01429C`:

```
block = FFFFA400[(y>>8)*64 + (x>>8)]      ; one byte per 256x256 px
if block == 0 or block >= 0x80: empty
base = FF0000 + (block-1)*0x200
word = base[(y>>3 & 0xF)*16 + (x>>3 & 0xF)]
```

## 4. Formats

### 4.1 Object placement list (`0000052A`)

Each entry is a signed big-endian 16-bit offset from `0000052A`; the blob
starts at `0000052A + offset + 2`.  The two bytes at `00052A+offset` are a
header:

| byte | meaning | evidence |
|---|---|---|
| 0 | palette group; `003084 + 0x20*byte` is a 16-colour CRAM palette | `042BAE` |
| 1 | unused by the loader, value 0x00..0xFF | no reader found |

The blob is Enigma LZSS (`decompress.py enigma`).  The decompressed data has a
leading word at +0 (not read by `0425FE`; meaning unknown) and then records
from +2.  A record is 26 bytes:

| offset | size | field | destination in the object slot | evidence |
|---|---|---|---|---|
| +0x00 | 2 | routine offset into `0003B84` (`& 0x7FFC`) | +0 | `00551E` |
| +0x02 | 2 | flags | +2 | `00551E` |
| +0x04 | 2 | x position | +0x20 | `00551E` |
| +0x06 | 2 | y position | +0x24 | `00551E` |
| +0x08 | 2 | parameter 0 | +0x2C | `00551E` |
| +0x0A | 2 | parameter 1 | +0x2E | `00551E` |
| +0x0C | 2 | parameter 2 | +0x30 | `00551E` |
| +0x0E | 2 | parameter 3 | +0x32 | `00551E` |
| +0x10 | 2 | subtype | +0x0E | `00551E` |
| +0x12 | 2 | horizontal cull distance | not copied | `00551E` |
| +0x14 | 2 | vertical cull distance | not copied | `00551E` |
| +0x16 | 2 | initial spawn state | +0x36 | `0425FE`, `00551E` |
| +0x18 | 1 | repeat count minus one | allocation count | `00551E` |
| +0x19 | 1 | bits 0..3: list byte offset 0,2,4,6,8; bit 7: flag | list head | `00551E` |

A zero word at a record start ends the list.  `0425FE` copies the word at
+0x16 of every record to `FFFFC200` with a four-byte stride; `00551E` spawns
one object per record when the camera is inside the cull distances and the
state word is positive, then clears the state word.

The state word observed for an immediately active record is `0x0101`; `0x0000`
means "wait for a script".  `0xFFFF` is skipped by the spawner.

### 4.2 Block index map (`00188796`, consumer `01430A`)

The source is one row-run group:

```
count = byte[source] + 1
rows  = byte[source+1] + 1
p     = source + 2
dst   = zeroed 0x200 bytes
for r in 0..rows-1:
    dst[r*64 .. r*64+count-1] = rom[p .. p+count-1]
    p += count
```

The routine returns after this one group; bytes below the filled rows stay
zero.  The 64x8 byte grid is the block number for each 256x256 pixel cell:
0 = empty, 1..63 = block number (1-based).  A reference implementation is
`maps.decode_rowrun`.

### 4.3 Block definitions (`00163726`, consumer `008854`/`01429C`)

The table entry is an Enigma blob.  Every 0x200 bytes is one block: 16 rows
of 16 big-endian 16-bit tilemap words.  Block `n` (1-based in the index map)
starts at `(n-1)*0x200`.  A word is a tile number in the low bits plus flip
and palette bits; bit 15 is set on the samples and is the bit the collision
code tests when its caller passes `d7 = 15`.  The exact split is not proven:
the low 9 bits are the tile attribute index (`01429C` masks `0x1FF`), and the
collision test uses one caller-selected bit.

### 4.4 4bpp tile graphics (`004916`, `004928`)

This is the format behind the "span maps" of `docs/notes/data_formats.md`.
It is not a tilemap: the routine writes 4-bit pixel rows to the VDP data port.

```
header = word[source]
xor    = header & 0x8000
count  = (header * 8) & 0xFFFF          ; number of 32-bit words written
span table at source+2 (section 4.5), consumed bytes end at p
bit reader at p, most significant bit first, 16-bit reservoir
word   = 0; nibbles = 8; running = 0
loop count times:
  code = peek 8 bits
  if code >= 0xFC:
      consume 6; token = peek 7; consume 7      ; 13 bits in all
  else:
      bits = table[code*2]; token = table[code*2+1]; consume bits
  for i in 0 .. (token>>4):                     ; high nibble + 1 rows
      word = (word << 4) | (token & 0xF); nibbles--
      if nibbles == 0:
          running = running ^ word if xor else word
          write 32 bits of running to the VDP data port
          word = 0; nibbles = 8
```

The bit reader keeps a 16-bit reservoir: the first two bytes are its initial
value, `peek(n)` returns the top n bits, and `consume(n)` drops n bits.  After
a consume, if fewer than 9 bits remain, the next ROM byte is appended at the
bottom (`word = ((word & 0xFF) << 8) | byte`), so a following `peek(8)` always
has enough bits.  `consume` of the table length is the only operation; the
code peeks 8 bits first and then discards the table's bit count, which is why
a short code is stored in every 8-bit slot that shares its prefix.

A 32-bit write is one 8-pixel 4bpp row (four bytes, high nibble is the left
pixel); eight rows are one 8x8 tile.  The escape code consumes 13 bits; it
does not read a bit length from the table.  The VDP destination is set by the
caller's control-port write, not by this routine.  `014216` computes it as `((0x120 + 001402C[E500]) * 32) & 0xFFFF`;
`014058` uses 0x3860 for stages 0..1 and 0x2400 for stages 2..20.

### 4.5 Span dictionary (`0049CC`)

The mechanical decoder is `decompress.py span`; this section fixes its use as
a code table.  The source is a byte stream:

```
b = read()
if b == 0xFF: done
tile = b
loop:
  command = read()
  if command == 0xFF: done
  if command >= 0x80: tile = command; continue
  tile = (tile & 0x0F) | (command & 0x70) | ((command & 0x0F) << 8)
  n = command & 0x0F
  if n <= 8:
      shift = 8 - n
      value = read() << shift
      offset = (value + value) & 0xFFFF
      write word tile at base+sign_extend(offset), 1 << shift times
  else:
      read()
      fill the whole 16-bit address space
```

At base `FFFFFA00` the consumer sees 0x600 bytes; entry `i` is
`(bits = byte[2*i], token = byte[2*i+1])`.  Entry 0..0xFB are code-table
entries; 0xFC..0xFF are the escape in section 4.4.

### 4.6 Tile attribute tables

`00188ED8` (42 word-offset entries) and `0018940A` (48 word-offset entries)
are Enigma blobs.  The first is one byte per tile index 0..0x1FF; the second
is one 16-bit word per tile index.  `013F60`/`013F80` decompress them to
`FFFFB000`/`FFFFB200`.  `01FC94` computes a tile word with `01429C`, masks
the low 9 bits, indexes both tables, copies the byte to object+1 and the word
to object+2, then indexes the static tables `001FB7A` and `001F3FA` for a
tile type and a signed height/slope value.

### 4.7 Palettes

`0011C000` holds 21 word offsets (0x2C, 0x6C, 0xAC, ...).  Stage `n` gets the
0x40 bytes at `0011C000 + offset[n]`: 32 big-endian CRAM words (two 16-colour
lines).  `014260` copies 0x20 words to `FFEF00`.  The object-list header selects a 0x20-byte extra
group at `003084`; `042BAE` copies 16 words to `FFEF60`.

### 4.8 Tilemap chunk records (`0011C5AC`, `0011C65C`)

Each record is 8 bytes: 32-bit pointer, 16-bit word count (`d7` in
`0144F0`), 16-bit padding.  `0144F0` decompresses the blob with Enigma and
adds a tile base to the first `count+1` words:

- foreground `0011C5AC`: base `0x120`, destination `FFFF8000`;
- background `0011C65C`: base `0x120 + 001402C[E500]`, destination `FFFFB600`.

The result is a 32-word-wide tilemap strip; 412 words is 12 full rows plus 28
entries, so the strip height is the blob length, not a fixed rectangle.

### 4.9 Start position and bounds (`0008A96` RAM code, offset 0x3C6)

The `0008A96` Enigma blob decompresses to the 2,218-byte `FF9000` code.  At
blob offset `0x3C6` is a 21-entry table of four words.  The code at `FF9000`
offsets 0x2A8..0x2D0 writes:

| word | RAM | unit |
|---|---|---|
| 0 | `FFE504` | start x in 16-pixel units |
| 1 | `FFE5AE`, and `FFE502 = word+0x30` | right bound in pixels |
| 2 | `FFE506` | start y in 16-pixel units |
| 3 | `FFE508` | bottom bound in pixels |

For `ROUND 1-1` the values are 16, 6128, 32, 992: start (256, 512) px, camera
right bound 6128 px (level width 5816), bottom 992 px (level height 800).  The
consumer at `007944` compares `FFE5AE` with camera x to trigger the level-end
event.

## 5. The 40 blobs at `0000052A`

All 40 decode as Enigma; the table is 40 signed word offsets.  `#` is the
stage id (`FFE57D`), header is the two bytes before the blob, palette is the
object palette group address.

| # | stage | header | palette | blob | bytes | records |
|---|---|---|---|---|---|---|
| 0 | ROUND 1-1 | 0001 | 003084 | 000594 | 1746 | 67 |
| 1 | ROUND 1-2 | 0105 | 0030A4 | 0008B4 | 1148 | 44 |
| 2 | ROUND 1 BOSS | 0202 | 0030C4 | 000B0E | 186 | 7 |
| 3 | ROUND 2-1 | 0302 | 0030E4 | 000B58 | 1616 | 62 |
| 4 | ROUND 2-2 | 0401 | 003104 | 000E3C | 1642 | 63 |
| 5 | ROUND 2 BOSS | 0500 | 003124 | 00111C | 238 | 9 |
| 6 | ROUND 3-1 | 0600 | 003144 | 001186 | 1070 | 41 |
| 7 | ROUND 3-2 | 07ff | 003164 | 001396 | 1330 | 51 |
| 8 | ROUND 3 BOSS | 0800 | 003184 | 001638 | 186 | 7 |
| 9 | ROUND 4-1 | 0904 | 0031A4 | 001696 | 2110 | 81 |
| 10 | ROUND 4-2 | 0a01 | 0031C4 | 001A7E | 1538 | 59 |
| 11 | ROUND 4 BOSS | 0b01 | 0031E4 | 001CDE | 56 | 2 |
| 12 | ROUND 5-1 | 0c06 | 003204 | 001D06 | 2032 | 78 |
| 13 | ROUND 5-2 | 0d03 | 003224 | 002070 | 2422 | 93 |
| 14 | ROUND 5 BOSS | 0c01 | 003204 | 00247C | 108 | 4 |
| 15 | ROUND 6-1 | 0f02 | 003264 | 0024BC | 2188 | 84 |
| 16 | ROUND 6-2 | 10ff | 003284 | 002876 | 82 | 3 |
| 17 | ROUND 6 BOSS | 1402 | 003304 | 002E56 | 212 | 8 |
| 18 | ROUND 7-1 | 15ff | 003324 | 002EB0 | 368 | 14 |
| 19 | ROUND 7 BOSS | 1603 | 003344 | 002F66 | 212 | 8 |
| 20 | LAST BOSS | 1702 | 003364 | 002FD0 | 758 | 29 |
| 21 | BONUS STAGE 1 | 10ff | 003284 | 002876 | 82 | 3 |
| 22 | BONUS STAGE 2 | 10ff | 003284 | 0028BC | 56 | 2 |
| 23 | BONUS STAGE 3 | 1200 | 0032C4 | 0028EE | 108 | 4 |
| 24 | BONUS STAGE 4 | 13ff | 0032E4 | 002940 | 160 | 6 |
| 25 | BONUS STAGE 5 | 10ff | 003284 | 0029A6 | 160 | 6 |
| 26 | BONUS STAGE 6 | 10ff | 003284 | 002A06 | 108 | 4 |
| 27 | BONUS STAGE 7 | 10ff | 003284 | 002A50 | 160 | 6 |
| 28 | BONUS STAGE 8 | 10ff | 003284 | 002AA2 | 82 | 3 |
| 29 | BONUS STAGE 9 | 11ff | 0032A4 | 002AE4 | 134 | 5 |
| 30 | BONUS STAGE 10 | 10ff | 003284 | 002B3C | 316 | 12 |
| 31 | BONUS STAGE 11 | 1200 | 0032C4 | 002BB4 | 82 | 3 |
| 32 | BONUS STAGE 12 | 11ff | 0032A4 | 002BEC | 82 | 3 |
| 33 | BONUS STAGE 13 | 10ff | 003284 | 002C2E | 212 | 8 |
| 34 | BONUS STAGE 14 | 10ff | 003284 | 002CAC | 160 | 6 |
| 35 | BONUS STAGE 15 | 10ff | 003284 | 002D14 | 134 | 5 |
| 36 | BONUS STAGE 16 | 12ff | 0032C4 | 002D6C | 56 | 2 |
| 37 | (unreferenced) | 11ff | 0032A4 | 002D9C | 56 | 2 |
| 38 | (unreferenced) | 10ff | 003284 | 002DCE | 56 | 2 |
| 39 | (unreferenced) | 13ff | 0032E4 | 002E00 | 108 | 4 |

Entry 16 and entry 21 share the same blob (`002876`).  Entries 37..39 decode
but are past the 37-entry bonus graphics table `001856B4`, so no scene loads
them.

## 6. Tools and check

```
./dev assets-levels            # write build/assets/levels/{level_00..39,manifest}.json and maps/
./dev check-assets-levels      # verify against the translated routines

python3 tools/assets/levels.py --rom rom/ristar.md --out build/assets/levels/
python3 tools/assets/maps.py --rom rom/ristar.md --out build/assets/levels/maps/ --level 0
python3 tools/assets/maps.py --rom rom/ristar.md --out build/assets/levels/maps/ --static-spans
python3 tools/assets/maps.py --rom rom/ristar.md --out build/assets/levels/maps/ --special 0
```

`levels.py` writes one JSON per stage with the identity, every table address,
sizes, decoded object records, the block-index grid, the block definition
address and the tile attribute addresses.  `maps.py` writes the block grid
(and the expanded tile grid with `--expanded`), the four static span tables,
their 4bpp tile decodes and the 14 `000F2C6` special graphics streams (first at
`001EF9A6`).  When `tools/assets/tiles.py` and `tools/assets/png.py` are
present (they are in this tree) `maps.py` also writes a grey-ramp PNG sheet for
every decoded 4bpp stream with `tiles.sheet_image` and `png.write_rgb`.

The check output is:

```
runner: jobs=267
json output                        41/41
movie level 0                      14/14
stage background graphics          21/21
stage block definitions            37/37
stage block map                    37/37
stage bonus tile graphics          16/16
stage object list                  40/40
stage object palette               40/40
stage object state                 40/40
stage palette                      21/21
stage tile attribute bytes         37/37
stage tile attribute words         37/37
stage tile graphics                21/21
movie: level 0 in-situ at frames 1720, 1750, 1800 ok
levels: 40 descriptions, 37 reachable stages verified for objects, layout and tile data
PASS: check-assets-levels levels=40 verified=37
```

The movie run is a private copy of `build/ristar-headless` at
`build/assets/bin4/ristar-headless` with `movies/level1.txt`.  At frame 1720
`FF9000` holds the stage-0 object list and `FFFFC200` its state words; at 1750
`FFFAA400` is the block index map and `FF0000` the block definitions; at 1800
the attribute tables, the palette head and the two VRAM tile uploads match.

## 7. What is still unknown

- `00796C` reads the 14-entry table `000F2C6` with `E57D - 0x28`, but the same
  function clamps `E57D` to 0x10 below 0x15, so the index is negative for
  every reachable main stage.  Either the path is dead or it is entered with a
  different `E57D`; the 14 entries decode as 4bpp tile streams, including
  entry 12, which is not a valid stream.  This table is not used by the main
  load chain described above.
- `00064000`/`00064050` are 10-entry chunk tables used by `054EB2`, a
  separate 10-level mini-game; they are not indexed by the 40 stage ids.
- The second half of the level palette buffer (`FFEF00+0x40`) is overwritten
  by per-stage palette code; only the first two 16-colour lines and the first
  30 bytes of CRAM are compared in the movie check.  The 0xFFFF entry at palette
  index 0x16 is uploaded as 0x0EEE, so 0xFFFF acts as a marker.
- The meaning of the object-list header byte 1 and of the leading word at
  blob+0 is unknown.  Neither is read by `0425FE` or `00551E`.
- The exact bit split of a block tile word (tile index, flips, palette) is
  not proven beyond the low 9 bits used by `01429C` and the bit-15 collision
  test.
- The object record parameters 0..3 and subtype are copied into the object
  slot but their gameplay meaning is not decoded.
- Bonus stages have no start/bounds entry in the main table; `013582` does not
  call the `0008A96` code.  Their start position is unknown.
- The `0011C5AC`/`0011C65C` buffers are loaded, but the scrolling code that
  consumes `FFFF8000`/`FFFFB600` was not traced.
- The 0..1 entries of `001290B2` are called "level card art" by
  `tools/assets/tiles.py` and appear at VRAM 0x3860 on the level-start screen;
  whether the same tiles are reused during gameplay or the streamed `0008A418`
  banks replace them is not proven.  The `0008A418` index is `FFE80E`, not
  `FFE500`, so it is a streaming bank rather than a per-stage table.
- `00188856` (a 37-entry mapping table loaded to `FFFFA600` by `0088B6`) is
  not decoded; `01430A` is only verified for the block map and the chunk
  tilemaps.
- The music byte `0008F1C[stage]` is a sound-command id, not necessarily the
  music track number.

## 8. Suggested names

Names only; this note does not write to `db/names/`.

Functions:

| address | name | evidence |
|---|---|---|
| `007B44` | `stage_load_main` | clears `FFC000` objects, writes `E500`, calls `008836`/`00889E`, `042BAE`, `00890C` |
| `00796C` | `stage_load_alternate` | second loader with `000F2C6` and `001FE8AC`; index math is inconsistent (see unknowns) |
| `008836` | `stage_load_graphics` | `013FBA`, `014058`, `014260`, tail-calls `008854` |
| `008854` | `stage_load_layout` | `00163726` -> `FF0000`, `00188796` -> `FFFAA400`, `013F60`/`013F80` |
| `0088B6` | `stage_load_secondary` | `001856B4` -> `FF4000`, `00188856` -> `FFFFA600` |
| `00889E` | `stage_load_background` | `013FEA`, `014216`, falls into `0088B6` |
| `013582` | `bonus_stage_load` | sets `E57D = E62A + 15`, calls `0088B6`/`008854`/`042BAE` |
| `014058` | `stage_load_tile_graphics` | `001290B2`, Enigma or `004916` |
| `014216` | `stage_load_background_graphics` | `0012910A`, `001402C`, `004916` |
| `013FBA` | `stage_load_foreground_chunk` | `0011C5AC` -> `FFFF8000` |
| `013FEA` | `stage_load_background_chunk` | `0011C65C` -> `FFFFB600` |
| `013F60` | `stage_load_collision_bytes` | `00188ED8` -> `FFFFB000` |
| `013F80` | `stage_load_attribute_words` | `0018940A` -> `FFFFB200` |
| `01430A` | `block_map_expand` | one row-run group into 0x200 bytes |
| `01429C` | `block_tile_lookup` | reads `FFFAA400` and `FF0000` from x/y |
| `014260` | `stage_palette_load` | `0011C000` -> `FFEF00` |
| `00890C` | `camera_bounds_load` | `00089B2` -> `FFF000`, `FFF080` |
| `008F32` | `stage_callbacks_select` | `0008F50`/`0008F78` -> `FFEA72`/`FFEA8C` |
| `008ECE` | `stage_sound_play` | `0008F1C` -> `006474` |
| `042BAE` | `stage_object_list_load` | `00052A` -> `FF9000`, `0425FE` |
| `0425FE` | `stage_object_state_build` | 0x1A-byte records -> `FFFFC200` |
| `00551E` | `stage_object_spawn` | state word, cull distances, allocate from `00537A` |
| `005F64` | `copy_words` | `move.w (a1)+,(a2)+; dbf d7` |

RAM:

| address | size | name | evidence |
|---|---|---|---|
| `FFE57D` | 1 | `stage_index` | `007B44`, `013582`, `005BC46` |
| `FFE57E` | 2 | `next_stage_index` | `00794C`/`00795C` |
| `FFE5BE` | 1 | `selected_stage_index` | `005BC46`, `007B44` |
| `FFE500` | 1 | `tileset_id` | `007938`, `007B44`, every per-stage table |
| `FFE501` | 1 | `tileset_variant` | `013FBA`/`013FEA` |
| `FFE502` | 2 | `camera_x_max` | `FF9000` code writes `E5AE+0x30` |
| `FFE504` | 2 | `stage_start_x` (16px) | `FF9000` code, state at 1800 |
| `FFE506` | 2 | `stage_start_y` (16px) | `FF9000` code, state at 1800 |
| `FFE508` | 2 | `stage_bottom_bound` (px) | `FF9000` code, state at 1800 |
| `FFE5AE` | 2 | `stage_right_bound` (px) | `007944` compares camera x |
| `FFFAA400` | 0x200 | `block_index_map` | `01430A`, `01429C` |
| `FF0000` | up to 0x8000 | `block_definitions` | `008854`, `01429C` |
| `FFFF8000` | - | `foreground_chunk_tilemap` | `013FBA` |
| `FFFFB600` | - | `background_chunk_tilemap` | `013FEA` |
| `FFFFB000` | 452 | `tile_collision_bytes` | `013F60`, `01FC94` |
| `FFFFB200` | 904 | `tile_attribute_words` | `013F80`, `01FC94` |
| `FFFFC200` | 0x200 | `object_spawn_states` | `0425FE`, `00551E` |
| `FFFFC5FC` | 4 | `object_list_cursor` | `042BAE` writes `FFFF9002` |
| `FFEF00` | 0x40 | `stage_palette_buffer` | `014260` |
| `FFEF60` | 0x20 | `object_palette_buffer` | `042BAE` |
| `FFFFF010` | 4 | `block_index_map_ptr` | `007B44` stores `FFFAA400` |
