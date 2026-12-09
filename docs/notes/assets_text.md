# Fonts, strings and the text routines

Date: Wed Dec 09 2026.
State: `./dev check-assets-text` passes.
Scope: build-time extraction only.  Every decoded byte is written under
`build/assets/text/`, which is gitignored; this note names addresses, sizes,
counts and format fields and reproduces only a few short words as examples.

## 1. Method and proof levels

The code was read in the translated C in `build/gen/` and in a decoder over
the same ROM (`tools/m68k/decode.py`).  The formats below are the routines'
own behaviour; the display list of one string is also compared byte for byte
with the list the running game wrote (section 5).

Three levels are used:

- **proven (code)**: the routine's instructions and the call sites that load
  the table or the string were read; the address is an instruction operand.
- **proven (state)**: the same bytes are visible in a work RAM or VRAM dump of
  the running game.
- **shape**: the data has the right shape and range but the exact consumer or
  font load was not observed.

The extractor imports `decompress.py`, `tiles.py` and `png.py` as libraries
and does not modify them.  It writes `strings.txt`, one `font_<address>.png`
per font and `manifest.json` with the counts, tables and evidence.

## 2. Fonts

A font is a packed 4bpp tile blob, the same layout as `tiles.py`
(32 bytes per 8x8 tile, high nibble first).  `0x61E98` is the font loader:
it decompresses three blobs in turn to work RAM `FF6000` and DMAs each to a
tile number passed in `d1`, `d2` and `d3` (a negative value skips that font).
`0x61E98` is called from 15 sites, all in the `0x56xxx` story-scene code.
The three blobs are:

| address | tiles | proposed name | load sites | evidence |
|---|---:|---|---|---|
| `001FE000` | 42 | `ascii_font` | `0x61E98` (`d1`), `0x00EFBA` | `0x61E98` calls pass tile 0x3F0 and 0x3B; `0x00EFBA` DMAs it to VRAM `0x5800` (tile 0x2C0); the frame-1150 state has its bytes at VRAM `0x7E00` (tile 0x3F0) |
| `001FE34E` | 84 | `story_font` | `0x61E98` (`d2`), `0x00F02E` | calls pass tile 0x580 and 0x780; `0x00F02E` DMAs it to VRAM `0x5D00` (tile 0x2E8); the frame-1150 state has its bytes at VRAM `0xB000` (tile 0x580) |
| `001FE8AC` | 168 | `sega_logo` | `0x61E98` (`d3`), `0x007E3A` | calls pass tile 0x41B; `0x007E3A` DMAs it to VRAM `0x0200` (tile 0x10); the frame-1150 state has its bytes at VRAM `0x8360` (tile 0x41B).  The sheet spells SEGA; at glyph scale 4 its tiles form the large letters |

The sheets in `build/assets/text/font_<address>.png` use a grey ramp for the
story font and the first 16 colours of the ROM palette the game pairs with
the blob (`00E37E` for `1FE000`, `00E3DE` for `1FE8AC`).  The palette is a
presentation choice; the blobs store only colour indices.

The story font's 84th tile is followed in VRAM by more tiles: the character
table's apostrophe entry (0x2A) is drawn at font tile 0x54, one tile past the
blob.  The extractor allows four tail tiles for that font and says so in the
manifest.  This is why the font sheet has exactly 84 tiles but the range check
uses 88.

## 3. Character tables and the renderers

### 3.1 `0058EE`: text object and display list

`0058EE` allocates an object through `00537A`, stores the caller's buffer
pointer at `+8` and a tile base at `+0xE`, and decodes the string into a
display list in that buffer (`a3`).

Arguments:

| register | meaning |
|---|---|
| `a1` | list head for `00537A` (`FFFFDFF0`, `F2` or `F8`) |
| `a2` | ROM string address |
| `a3` | destination buffer in work RAM |
| `d5` | tile base: tile number in bits 0-10, palette in bits 13-14 |
| `d6` | flags: bit 0 = wide line step (0x1200 instead of 0x900), bit 2 = scale the glyph index by 4 instead of 2 |

The first pass counts the bytes before the first byte with bit 7 set.  The
frame width is `-(count*4)`, or `-(count*8)` with flag bit 2; the display list
stores the x position relative to that negative start, so a following
`0xFE`/`0x80..0xFE` control byte resets x to the same start.

Display list, little detail that matters: the header is a word `0x0002`, then
the byte `count-1` at `+2`; `+3` is not written by the routine (the live game
leaves `0xFF` there).  Each drawn character adds six bytes:

| offset | size | field |
|---|---:|---|
| +0 | 2 | entry word: starts at `d6`, grows by 0x900 (0x1200 with flag bit 0) at every line break |
| +2 | 2 | glyph word: `map[char-0x20]`, doubled, or multiplied by four with flag bit 2 |
| +4 | 1 | x position (`d1`, relative to the negative start) |
| +5 | 1 | zero |

Characters: space (`0x20`) and the `%` byte (`0x25`) write no entry; space
keeps the previous character's advance, `%` uses the width table entry 4.
Every other byte with bit 7 set is a line break (`0xFF` ends the string).
An entry's final tile index is the object's `+0xE` tile base plus the glyph
word (the game adds the two when it draws the object).

`005BAC` (`text_draw_request`) formats a decimal number into a stack string
and then calls `0058EE`; `FFFFE705` (`number_print_started`) suppresses
leading zeros.  The place-value longwords are the table ending at `0x5F60`
(1, 10, 100, ... `0x186A0`).

`0x5B318` (`text_object_from_descriptor`) is the common entrance.  It reads a
20-byte descriptor through `a4`:

| offset | size | field | object field |
|---|---:|---|---|
| +0 | 2 | low 16 bits of the buffer address (`0xFF0000 | value`) | buffer pointer given to `0058EE` |
| +2 | 2 | tile base (`d5`) | `+0xE` |
| +4 | 2 | flags (`d6`) | |
| +6 | 2 | object routine word (offset into `003B84`) | `+0` |
| +8 | 2 | draw bucket (low byte) | `+5` |
| +10 | 2 | value | `+0x18` |
| +12 | 2 | value | `+0x3A` |
| +14 | 2 | value | `+0x42` |
| +16 | 2 | x position | `+0x20` |
| +18 | 2 | y position | `+0x24` |

`0x5B314` (two instructions before it) is the inline-string entrance:
`lea (0x14,a4),a2`, i.e. the string follows the descriptor immediately.
Callers that need a variable string set `a2` from an offset table and call
`0x5B318` directly.  There are 19 `0x5B314` sites and 10 `0x5B318` sites.

### 3.2 `005A30`: text by copying font tiles to VRAM

`005A30` copies a font tile straight to the VDP data port for every character:

| register | meaning |
|---|---|
| `a1` | decompressed font base in work RAM (0x20 bytes per tile) |
| `a2` | string |
| `d6` | size code: glyph index is used as is, doubled (bit 1) and doubled again (bit 0) |

The caller has already written the VRAM address command.  Byte `0xFF` (in
fact any byte with bit 7 set) ends the string.  The table is `0x59B0`; a
character's tile is `map[char-0x20] << scale`.

Four call sites (`0x7E64`, `0x7EA4`, `0x7FAC`, `0x7FCA`) load it with the
decompressed `1FE8AC` or `1FE34E` at `FF0000`; the strings are `DEMO PLAY`,
`HIGH-SCORE`, `WORSTSCORE`, `HEIGHT BONUS` and `PTS.`.

### 3.3 `005D3A`: text into a tilemap

`005D3A` was never executed by any recorded movie: the coverage byte at
`0x005D3A` is `0x00` in all eight movies.  Its format is therefore proven by
code only.

| register | meaning |
|---|---|
| `d0` | VRAM address (turned into a write command by `004D10`) |
| `d1` | tilemap attribute base (bits 13-14 palette) |
| `a1` | string |
| `FFFFEA34` | word added to `d0` (as a longword) at every `0xFE` byte; the address is the sixth word of `scene_parameters` at `FFEA2A` |

Control bytes: `0xFF` ends, `0xFE` adds `FFFFEA34` to the address (new line),
`0xFD n` writes `n+1` copies of the base tile (blanks), `0xFC xx` changes the
attribute bits (`xx` rotated right by 3 and OR-ed into `d1` with `0x9FFF`
masked out).  Other bytes use the glyph table `0x5DA0` with `char-0x20`.

The five call sites and strings are `0x00E484` (`OPENING DEMO`), `0x00E638`
(`GAME OVER`), `0x00E9E6` (`ROUND`), `0x00EACC` (`CLEAR DEMO`),
`0x00EC3A` (`STAGE SELECT`) and `0x0560FE` (`PART SELECT`).  The `ROUND`
screen then calls `0x5E96` (`text_number_render`) to write the stage number as
digits `0x17..0x20` of the font, using the place-value table at `0x5F60`.

### 3.4 Character tables

| address | size | used by | meaning |
|---|---:|---|---|
| `0059B0` | 64 | `0058EE`, `005A30` | glyph index for `char-0x20` (0 = `O`; `%` also maps to 0, space is special-cased and writes no entry) |
| `0059F0` | 64 | `0058EE` | pixel advance, used only when flag bit 2 is set; otherwise the advance is fixed at 8 |
| `005DA0` | 64 | `005D3A` | glyph index for `char-0x20` (digits at 0x17, letters at 0x21) |

The two maps are different layouts of the same fonts: `0x59B0` maps `A` to
0x0D and `O` to 0, while `0x5DA0` maps `A` to 0x21 and `0` to 0x17.  That is
why the two renderers need different tables.

## 4. String tables

`strings.txt` holds one line per decoded string: address, a `table:index`
source, then the bytes with `\n` for 0xFE and `<XX>` for other control bytes.
`%` is printed as the game stores it; the game uses it where a space glyph is
wanted.

### 4.1 Offset tables

A word offset is added to the table's own base and the string runs to `0xFF`.

| table base | entries | consumer | content |
|---|---:|---|---|
| `005C154` | 21 | `005BEEA` | stage names (`ROUND 1-1` .. `LAST BOSS`), 14-byte records |
| `005BFB6` | 18 | `005BEE0` | next-area / boss-arena names |
| `005C2F4` | 12 | `005BF16` | 12 short level codes (`3-51 UNK` style) |
| `0060FE4` | 7 | `0060F58` | `FIRST CONTACT IS...` .. `SEVENTH CONTACT IS...` |
| `00610AE` | 7 | `0060F70` | boss names |
| `0061340` | 7 | `006128E` | `<boss> CLEAR!` |

The stage-name offsets point at 14-byte records: 12 characters, `0xFF`, `0x00`.
The area table's entry 18 would point into the `0x5C154` table, so the count
is 18; the stage table's count is 21 (the 21 main stages).

### 4.2 Page tables

A page table is a word `count-1` followed by `count` long pointers.

| table | entries | consumer | content |
|---|---:|---|---|
| `0058138` | 2 | `0058106` | title menu labels (`GAME START`, `OPTION`) |
| `00582FC` | 5 | `00582B2` | options menu: two groups, `SOUND`, `PASSWORD`, `EXIT` |
| `0058C60` | 9 | `0058AF8` | password names with a payload word and a message |

A menu entry can be a leaf (`0xFFFF` then the string) or a group.  A group is:

```
word                 ; unused by the walker
long                 ; pointer to a work-RAM selector byte
long pointer[0..n-1] ; one string per value, no 0xFFFF marker
```

`0x582FC` entries 0 and 1 select on `FFFE02` (level) and `FFFE01` (control).
At options frame 1300 `FFFE02` is 1 after Right changed LEVEL to HARD, which
is how the group is proven.

A password entry is a name terminated by the first byte with bit 7 set, a
16-bit payload, then a message terminated by `0xFF`.  Payload `0xFE00` and
`0xFF00` are control words, not values: `0x58B86` treats a negative payload
as an effect code.

The page tables' string pointers point at `0xFFFF` leaf markers; the group
pointers point directly at the first byte of a string.

### 4.3 Text descriptors

The 20-byte descriptors at the 19 `0x5B314` sites have their string inline at
`+0x14`.  `strings.txt` writes them as `descriptor:XXXXXX`.  They are the
title and options headings, the password and continue screens, the sound
theater, the time-attack screens, the story narration and the ending text
(`COPYRIGHT SEGA 1995` is a password message).

## 5. Verification

`./dev check-assets-text` runs the extractor, then
`tests/assets_text/check_assets_text.py`.  It proves:

1. **Counts.** 9 string tables, 29 descriptors, 140 strings, 3 fonts and 1,774
   glyph-to-tile mappings.  The check recomputes them from the ROM and the
   extractor code and fails on any drift.
2. **Terminators.** All 140 strings end at a terminator inside the ROM (0xFF,
   or the first bit-7 byte for a password name).
3. **Font range.** Every drawn character maps to a tile in the font of its
   renderer.  This includes the one-tile case described in section 2.
4. **Output.** `strings.txt` is decoded again line by line and its SHA-256
   must equal the value stored in the check.
5. **Running game, text object.** The `OPTION` string of descriptor
   `0x582E0` has buffer `FF1000`, tile base `0x6580` and flags 1.  The check
   runs `movies/options.txt` to frame 1250, reads work RAM `FF1000` from the
   state and compares it with the 40 bytes this extractor predicts: `0002 05
   xx` then six entries.  All bytes except `+3` (which `0058EE` does not
   write) must match, and every glyph word must equal `0x6580` plus the tile
   `6580 65B6 65BC 65AA 6580 65B4`.
6. **Running game, sprite name table.** The title menu string `GAME START`
   (page table `0x58138`) is drawn with tile base `0x43F0`, scale 1.  At
   `movies/options.txt` frame 1150 the VDP sprite table (register 5 points at
   `0xA800`) contains the nine-word run `4403 43FD 4409 4401 440D 440E 43FD
   440C 440E`, which is exactly `0x43F0 + map[char]` for the nine non-space
   characters of `GAME START`.  The check finds that run in the state.

Output:

```
text: fonts=3 tables=9 descriptors=29 strings=140 glyphs=1774 sha256=fef2e254...
text game options frame=1250 descriptor=0582E0 text=OPTION entries=6 buffer=1000 tiles=6580 65B6 65BC 65AA 6580 65B4
text sprites options frame=1150 text='GAME START' tiles=4403 43FD 4409 4401 440D 440E 43FD 440C 440E
string terminators = 140
glyph tile mappings checked = 1774
PASS: check-assets-text tables=9 strings=140 fonts=3 verified_against_game=2
```

The tilemap renderer `005D3A` has no coverage in any movie, so a comparison
with a *plane* name table is **NOT VERIFIED**; the two game comparisons above
use the text-object display list and the sprite attribute table instead.  Both
are the tile indices the game itself wrote for the extracted strings.

## 6. Commands and products

```
./dev assets-text
./dev check-assets-text
python3 tools/assets/text.py --rom rom/ristar.md --out build/assets/text
python3 tools/assets/png.py build/assets/text/font_1FE34E.png
```

Products under `build/assets/text/`:

- `strings.txt`: 140 lines, `address source text`.
- `font_1FE000.png`, `font_1FE34E.png`, `font_1FE8AC.png`: 16 tiles per row,
  2x scale, 1-pixel grid.
- `manifest.json`: counts, the font loads, all 64-entry character tables,
  every table with its consumer and evidence, and every string.
- `bin/ristar-headless`: private copy used by the check.

## 7. What is proven, guessed and missing

Proven by code: the three fonts and their loads, the two character tables and
the scaling rules, the display-list layout, the descriptor layout, the four
control bytes of `005D3A`, every table base/count/consumer in section 4, the
group selector bytes `FFFE01`/`FFFE02`, and the password name/payload/message
layout.

Proven by state: `1FE000` at VRAM tile 0x3F0, `1FE34E` at 0x580 and `1FE8AC`
at 0x41B in the options frame-1150 state; the `OPTION` display list in work
RAM `FF1000` at frames 1250/1700; the nine sprite tile words of `GAME START`
in the frame-1150 sprite table; `FFFE02` becoming 1 at frame 1300.

Shape only: the stage-select text uses tile base `0x603B` with flags 5, so
its glyphs need a font of about 145 tiles.  `1FE8AC` (168) is the only blob
large enough, but no sampled state shows it loaded at tile `0x3B`; the
assignment is a range argument, not an observed load.  The same applies to
the `0x2062`/`0x4062`/`0x130` descriptors.

Not found or not decoded:

- The routine that walks the six-byte display list.  `0058EE` queues the
  object in the `FFA000` draw bucket, but `005050`, the only bucket walker in
  the live path, reads five-byte mapping entries.  The descriptor's `+6` word
  (`0x5C`) resolves through `003B84` to `0x33B20`; that routine was not
  analysed here.  The list itself is proven; its consumer is not.
- The meaning of the `%` byte and why the character maps give it index 0
  (the same index as `O`).  The stage-select screen was not reached by any
  recorded movie, so the rendered result was not seen.
- `0x005D3A`'s font.  The renderer was never executed and no state shows a
  font at its tile base 0, so the check only asserts that the `0x5DA0` glyph
  indices fit the 84-tile story font.
- Unreferenced text in the same region: the planet names at `0x5BB42`
  (`PLANET NEER` .. `CASTLE OF GREEDY`) have a word-offset table at `0x5BB30`
  but no code reference was found; the `CANDY`/`RISTAR WAS INVINCIBLE` strings
  next to the password table are not pointed at by its nine entries.
- `0x005C2F4`'s 12 codes look like level-select codes but their consumer only
  adds the offset and spawns the descriptor; what the codes mean is unknown.

The names database (`db/names/`) has no place for a ROM table: `add-var`
rejects addresses below `0xFF0000`, so only the routines could be added
(`005B318 text_object_from_descriptor`, `0061E98 font_load`,
`005E96 text_number_render`).  The tables keep their names in this note and
in `manifest.json`.
