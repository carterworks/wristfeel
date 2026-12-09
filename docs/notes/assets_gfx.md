# Palettes and tile graphics extracted from the ROM

Date: Wed Dec 09 2026.
State: working tree at the time of this task; `./dev check-assets-gfx` passes.
Scope: build-time extraction only.  Every extracted byte is written under
`build/assets/`, which is gitignored; this note names addresses, sizes and
format fields but reproduces no graphics, palette or level data.

## 1. Method

- The upload code was read from the translated C in `build/gen/` and from a
  decoder over the same ROM (`tools/m68k/decode.py`), so the addresses below
  are instruction operands, not guesses from data shape.
- Palette values were checked against the game's own colour RAM: a private
  copy of `build/ristar-headless` (under `build/assets/bin2/`) is run with a
  movie and `--state-every N`.  A state is `ram[0x10000]`, `vram[0x10000]`,
  `cram[128]`, `vsram[80]`, `vdp_regs[24]`, `cpu[18]`, all big-endian.
- Graphics were checked against the same VRAM: for nine blobs the decoded
  bytes equal a contiguous VRAM region at the frame after the load (section
  5).  The tile layout was settled by rendering VRAM and the blobs and
  comparing them with the game's own framebuffer.
- The tools use `tools/assets/decompress.py` and `tools/assets/list_assets.py`
  as libraries and never modify them.

## 2. Colour format

A colour is one big-endian 16-bit CRAM word, `0000 BBB0 GGG0 RRR0`: three bits
per channel, bits 15-12 and bit 0 unused.  The conversion in
`tools/assets/palettes.py` is `channel * 255 // 7`, so 0 -> 0 and 7 -> 255
exactly.  Bit 0 is not always zero in the ROM: `0x00E3BE` contains one word
with bit 0 set, which confirms that the game leaves it alone rather than
masking it.  The extractor ignores bit 0 when converting.

A palette is one CRAM row: 16 colours, 32 bytes, 16 words.  The VDP has four
rows, so a screen palette is four 16-colour rows at CRAM 0/0x20/0x40/0x60.
The extractor writes one JSON file per row, including multi-row tables split
into rows, so every JSON file has exactly 16 entries.

## 3. Palette sources

### 3.1 Fixed upload tables

| address | colours | uploaded by | evidence |
|---|---:|---|---|
| `00E37E` | 16 | `00E2A0` | `lea 00E37E`, 8 `move.l` to CRAM 0 |
| `00E39E` | 16 | none found | palette-shaped data between the halves `00E2A0` loads; no reference |
| `00E3BE` | 16 | `00E2A0` | `lea 00E3BE`, 8 `move.l` to CRAM 0x20 |
| `00E3DE` | 48 | `00E30E` | `lea 00E3DE`, 24 `move.l` to CRAM 0 |
| `00E3FE` | 16 | `00E250` | `lea 00E3FE`, 8 `move.l` to CRAM 0x20; bytes equal `00E3DE+0x20` |
| `009FF6` | 32 | `00959C` then `00E142` | 128 bytes copied to `FFFFFA00`, the V-interrupt uploader |
| `00A076` | 32 | `012036` then `00E142` | alternate table selected by a flag at `E695` |
| `0011C34` | 16 | `011C0A`/`011C18` | copied to `FFFFEF60` and `FFFFEFE0` |
| `0003104` | 16 | `011C5C`/`011C68` | copied to `FFFFEFE0` |
| `00F338` | 16 | none found | palette-shaped data before the screen palette; no reference |
| `00F358` | 64 | `00F240` | `lea 00F358`, `moveq 3F`, copy words to `FFFFFA00`, select `00E142` |
| `00F574` | 16 | `00F4C2` | 16 words copied to `FFFFEF60` (CRAM row 3) |

The first study described `00E37E` as one 64-byte, 32-colour table.
The code shows otherwise: `00E2A0` loads 32 bytes at `00E37E`
and then 32 bytes at `00E3BE`, skipping `00E39E`; `00E30E` is a separate
routine that loads 96 bytes at `00E3DE`.  `00E3FE` is inside `00E3DE` and is
uploaded again by `00E250`; it is an exact copy of `00E3DE` colours 16-31.

### 3.2 Palette banks

These are contiguous palette entries indexed by a work-RAM byte or a small
index table.  The `count` column is the number of entries the code can
address, not the length of the surrounding data run.

| base | entries | entry size | indexed by | evidence |
|---|---:|---:|---|---|
| `009CD6` | 35 | 16 colours | `E62E * 4` entries | `011AB0`: `a0 = 009CD6 + d0*128`; `d0` is `E62E` |
| `010DAA` | 6 | 16 colours | entry 0-5 | `010D66`: `a0 = 010DAA + index*32` |
| `010E6A` | 6 | 16 colours | entry 0-5 | `010D76`: `a0 = 010E6A + index*32` |
| `01102E` | 10 | 16 colours | entry 0-9 | `010F86`: `a0 = 01102E + index*32` |
| `01116E` | 8 | 16 colours | `01101C` bytes | `010FF0`: `a0 = 01116E + index*32` |
| `0112B4` | 5 | 32 colours | `0112AC` bytes | `01128C`: `a0 = 0112B4 + index*64` |
| `00F594` | 6 | 32 colours | level id `(E500-0x24)/2` | `00F50C`: `a1 = 00F594 + index*64`, 32 words to `FFFFEF00` |

`0112B4` entries are 32 colours; each is written as two 16-colour JSON files
(`...a`/`...b`) so the file format stays uniform.  `009CD6` is the bank the
attract/title screens use.  `011AB0` loads four consecutive entries as one
64-colour screen (`a0 = 009CD6 + index*128`), while fixed loaders start at
`009CD6` (entries 0-3), `009ED6` (16-19), `009F56` (20-23), `009FD6`
(entry 24), `009FF6` (25-28) and `00A0B6` (31-34).  `009FF6` and `00A076`
are therefore also in the fixed list: they are entries 25-26 and 29-30 of
this same bank.

`00F594` is the table indexed by level/act.  The level loader remaps `E57D`
through the byte table `00F3FC`, reads a 16-bit id from `00F3D8`, then uses
`(E500 - 0x24) / 2` as the entry index; the six 32-colour entries therefore
cover twelve consecutive level ids.  `00F574` supplies CRAM row 3 for the same
scene.  This is separate from the object-script palettes below, which handle
the levels that use a script rather than this table.

`0030E4` is followed by 21 palette-shaped 16-colour entries, but the only
reference found is entry 1 (`003104`, section 3.1); the rest are left
unlisted rather than guessed.

### 3.3 Per-level / per-act palettes in object scripts

The level object scripts contain palette commands.  The shape was read from
85 commands in the `00050000`-`00070000` region:

```
50 00 <32-bit first palette> <32-bit second palette>
[54 xx]                         ; CRAM row: (xx & 0x60) >> 5, low nibble fade speed
58 F0 00 00                     ; fade parameters
```

`05556E` is the cross-fader: it interpolates between the two 16-colour
palettes one CRAM component at a time, 16 steps, into `FFFFEF00`; the command
is how a level/act brings its four CRAM rows in.  The second pointer is the
palette the scene settles on, so these are the per-level/act palettes.  The
extractor scans for `50 00`, requires both pointers to be 16-colour
palette-shaped and the next byte to be `54` or `58`, and writes the two
pointers as palettes (37 distinct pointers, including the all-zero fade
palette at `055DFE`).  Examples used by the check: level 1's four rows are
`05A358`, `05A378`, `05A398`, `05A3B8`; the SEGA-logo screen uses `05A744`,
`05A724`, `05994E`, `05AC42`.

The fade itself has no table: `05556E` computes each component from the two
palettes with a 16-step ramp.  That is why CRAM frames in the middle of a
fade (for example level-1 frame 900) are not equal to any ROM palette.

## 4. Tile graphics

### 4.1 Layout

A tile is **32 bytes packed 4bpp**: eight rows of four bytes, each byte holds
two pixels, high nibble first.  Colour index `0` is transparent for sprites
and the backdrop for planes.  This is the layout the game's renderer reads
(`tile*32 + y*4 + x/2` in `src/platform/vdp_render.c`) and it is confirmed by
the VRAM comparisons in section 5.  It is not the Mega Drive's bitplane
layout; the translation's VDP model uses byte-packed tiles throughout.

### 4.2 What the first study's "tile set" tables really are

The tables `00163726` (48 entries), `001856B4` (37), `0007FA0E` (44) and
`0007FA36` (34) are called "level tile set tables" in
`docs/notes/data_formats.md`.  Their blobs are not tile pixels:

- `07FA0E[0]` (`07FABE`) is a repeating 16-bit plane entry with the
  priority bit set and the same tile index in every word, the shape a plane
  map uses;
- `080AA8` and `080B88` are sequences of small tile indices;
- `1693C0` (table `00163726`[3]) is 32,768 bytes with 15,237 zero bytes and
  two byte values repeated in long runs; rendered as packed or planar tiles it
  is a field of vertical stripes, not artwork;
- none of the blobs from these four tables appears in VRAM at any sampled
  frame of the level-1 or idle movies.

They are therefore not decoded as graphics here.  The blobs that do match
VRAM are in `0008A418` (sprite tile sets), `001290B2` (title-card art) and the
static sources below.  This is a correction to the first study, not a change
to its verified decompressor results.

### 4.3 Graphics blobs

`tools/assets/tiles.py` decodes these 17 blobs.  `static` means the address is
an immediate `lea` at a call site; the other rows are table entries.

| address | table[index] | tiles | proposed name | evidence |
|---|---|---:|---|---|
| `001FE000` | static | 42 | `ascii_font` | `0x00EFBA` to `FF6500`; sheet reads `0123456789...ABCDEF...` |
| `001FE34E` | static | 84 | `story_font` | `0x00F02E` to `FF7000`; VRAM `F000` at idle frame 215 equals it |
| `001FE8AC` | static | 168 | `sega_logo` | `0x007E3A` to `FF0000`; sheet spells SEGA |
| `0006BF1C` | static | 197 | `story_forest_background` | `0x0550B4`/`0x055216`; 196/197 tiles in VRAM in the story scene |
| `00129EDE` | `001290B2`[0] | 353 | `level_card_art_tiles_a` | title-card uploader `0x01408C`; 356 VRAM tile matches at frame 1740 |
| `0012BBEA` | `001290B2`[1] | 331 | `level_card_art_tiles_b` | second title-card entry; 172 tile matches at frame 1740 |
| `00129162` | static | 161 | `title_logo_art_tiles` | `0x01411A`; 162 tile matches at frame 1740 |
| `00178032` | static | 80 | `unclassified_tiles_178032` | `0x00990C`; rendered as packed tiles it is a repeated layer pattern, kept as unclassified |
| `000924C6` | static | 40 | `sprite_tiles_924C6` | `0x056850` to `FF1000`; sheet shows terrain/object pieces, no VRAM frame |
| `000927D8` | static | 45 | `sprite_tiles_927D8` | `0x0569E0` to `FF1000`; sheet shows terrain/object pieces, no VRAM frame |
| `00066A52` | static | 51 | `sprite_tiles_66A52` | `0x056B0A`; sheet shows object pieces, no VRAM frame |
| `00092BB6` | static | 86 | `sprite_tiles_92BB6` | deferred `0x052214`; sheet shows terrain/object pieces, no VRAM frame |
| `0008A440` | `0008A418`[0] | 45 | `extra_tiles_a` | decodes to tiles but no VRAM match in the sampled movies; frame/destination unknown |
| `0008B602` | `0008A418`[6] | 70 | `level1_tiles_a` | deferred upload `0x055E68`; VRAM `F000` frame 802 equals it |
| `0008BBF0` | `0008A418`[7] | 70 | `level1_tiles_b` | VRAM `F000` frame 812 equals it |
| `0008C1D8` | `0008A418`[8] | 68 | `level1_tiles_c` | VRAM `F000` frame 818 equals it |
| `0008C7AA` | `0008A418`[9] | 68 | `level1_tiles_d` | VRAM `F000` frame 822 equals it |

The names are the naming proposal; each row's evidence column is the ground
truth.  `08A418[6..9]` are four successive tile sets the level-1 loader swaps
in while the camera moves; the sheets look like the same terrain art with
different pieces.  `0008A418`[0] (`08A440`) also decodes and is in the sheet
set, but no VRAM match was found, so its frame and destination are unknown.
`001290B2[0..1]` are the only entries of that table that decode and are
used; the data after entry 1 is another kind, as the first study noted.

### 4.4 What the sheets show

The seventeen sheets were opened after rendering, and the names come from what is
visible:

- `1FE000` is a complete 8x8 ASCII font: digits, capitals, punctuation and a
  few control glyphs, one glyph per tile.
- `1FE34E` is a second font: wider, rounder glyphs used by the story text.
- `1FE8AC` is the SEGA logo.  The letters are split across tiles exactly as
  the logo appears at the start of the idle movie.
- `06BF1C` is the story forest: tree trunks, foliage, grass and the small
  orange flowers seen behind the intro text.
- `129EDE` and `12BBEA` are dense illustrations for the level title card, not
  sprites: both show large curved shapes and lettering made of many small
  tiles.
- `129162` is the logo/lettering artwork used with the title card.
- `08A440` is a smaller set of the same kind of terrain pieces, but it
  was not caught in VRAM in either movie.
- `924C6`, `927D8`, `66A52` and `92BB6` are sprite/object pieces loaded to
  `FF1000`; they were not caught in VRAM in the sampled movies.
- `178032` is the one tile-shaped blob whose sheet reads as a repeated
  scrolling-layer pattern rather than artwork, so it is named unclassified.
- `08B602`, `08BBF0`, `08C1D8` and `08C7AA` are four successive level-1
  terrain sets: bark, leaves, water and ground pieces in the same orange,
  green and cyan palette as the round-1 screen at frame 1800.

The font and terrain sheets are recognisable even with the neutral grey ramp;
the SEGA logo and forest sheets use the ROM palettes listed in the table.

### 4.5 Palette used on a sheet

`tiles.py` justifies a sheet palette in one of two ways:

- `rom`: the first 16 colours of a ROM palette the game pairs with the table
  (`00E37E` for the ASCII font, `00E3DE` for the SEGA logo, `05A358` for the
  level-1 tile sets).  It is a presentation choice; the blob itself stores
  only colour indices.
- `grey_ramp`: a neutral 16-step grey ramp when no per-blob palette mapping
  is documented (the story font, the title-card art and the logo art).  Those
  sheets show shape, not colour, and the manifest says so per blob.

## 5. Verification

`./dev check-assets-gfx` builds both outputs and runs
`tests/assets_gfx/check_assets_gfx.py`.  The binary is copied to
`build/assets/bin2/ristar-headless`; the check uses that copy, not the
shared `build/ristar-headless`, because other workers rebuild `build/`.

What it proves:

1. **Tiles.**  Six blobs loaded by `movies/level1.txt` and three by
   `movies/idle.txt` are compared with the VRAM of the state at the frame
   after the load.  The decoded pixel matrix is compared as well as the
   bytes.  Nine blobs pass.  Seven of them (the six level-1 entries and the
   idle `1FE34E`) cover their whole blob; two idle entries (`1FE000` and `06BF1C`) cover the part the game leaves in VRAM at
   that frame boundary (816 of 1344 and 6272 of 6304 bytes).  The tail is
   overwritten by the next upload before the state is written, so the check
   reports `loaded part` rather than claiming the whole blob.
2. **Palettes.**  On six frames (idle 500; level1 860, 880, 920, 940, 960)
   all four CRAM rows equal an extracted 16-colour palette.  The level-1
   rows resolve to `05A358`/`05A378`/`05A398`/`05A3B8`; the SEGA logo rows
   resolve to `05A744`/`05A724`/`05994E`/`05AC42`.  Level-1 frame 900 is
   deliberately not used: its first row is a mid-fade value and is not a ROM
   palette.
3. **Pictures.**  Every written PNG is decoded by `tools/assets/png.py`; the
   tile sheets are checked against their blob and palette at the first
   pixel, and the swatch sheet against the palette count.

Output:

```
binary build/assets/bin2/ristar-headless sha256=d5e129d3e7b875bcf20d8ef18a5345382349ff48b5426604690427f3bf8b54cf
tiles level1  frame=760  06BF1C -> vram=6420 bytes=6304/6304 full
tiles level1  frame=802  08B602 -> vram=F000 bytes=2240/2240 full
tiles level1  frame=812  08BBF0 -> vram=F000 bytes=2240/2240 full
tiles level1  frame=818  08C1D8 -> vram=F000 bytes=2176/2176 full
tiles level1  frame=822  08C7AA -> vram=F000 bytes=2176/2176 full
tiles level1  frame=1740 129EDE -> vram=3860 bytes=11296/11296 full
tiles idle    frame=215  1FE34E -> vram=F000 bytes=2688/2688 full
tiles idle    frame=215  1FE000 -> vram=0760 bytes=816/1344 loaded part
tiles idle    frame=1460 06BF1C -> vram=4B00 bytes=6272/6304 loaded part
palette idle    frame=500  0:0x05a744 1:0x05a724 2:0x05994e 3:0x05ac42
palette level1  frame=860  0:0x05a358 1:0x05a378 2:0x05a398 3:0x05a3b8
palette level1  frame=880  0:0x05a358 1:0x05a378 2:0x05a398 3:0x05a3b8
palette level1  frame=920  0:0x05a358 1:0x05a378 2:0x05a398 3:0x05a3b8
palette level1  frame=940  0:0x05a358 1:0x05a378 2:0x05a398 3:0x05a3b8
palette level1  frame=960  0:0x05a358 1:0x05a378 2:0x05a398 3:0x05a3b8
pngs=18 palette_frames=6
PASS: check-assets-gfx tiles_blobs=17 palettes=143 verified_blobs=9
```

An independent picture check also passes:
`./dev -- ffmpeg -v error -i build/assets/tiles/tiles_1FE000_ascii_font.png -f null -`.

## 6. Commands and products

```
./dev assets-gfx
./dev check-assets-gfx
python3 tools/assets/palettes.py --rom rom/ristar.md --out build/assets/palettes/
python3 tools/assets/tiles.py --rom rom/ristar.md --out build/assets/tiles/
python3 tools/assets/png.py build/assets/tiles/tiles_1FE000_ascii_font.png
```

Products under `build/assets/`:

- `palettes/palette_<address>_<name>.json`: one 16-colour row each, with the
  original words, RGB, table, index and evidence.
- `palettes/index.json`: the same list in sheet order, plus the conversion.
- `palettes/swatches.png`: 143 rows of 16 swatches, 32x32 pixels each.
- `tiles/tiles_<address>_<name>.png`: 16 tiles per row, 2x scale, 1-pixel
  grid.
- `tiles/manifest.json`: blob address, table, index, tile count, palette
  source, sheet name, evidence and the verification list.

Counts: 143 palettes (19 rows from 12 fixed tables, 87 rows from seven
banks, 37 script pointers including the all-zero fade palette) and 17
graphics blobs (1,959 tiles).

## 7. Not covered / open points

- The pixel data of the blobs from `00163726`, `001856B4`, `0007FA0E` and
  `0007FA36` is not decoded.  They are map-like (section 4.2); if any of them
  is a tile set in another pixel format, that format is still unknown.
- `0008A418`[0] (`08A440`) decodes but no VRAM use was found.  The other
  entries of `0008A418` do not decode as Enigma.  The `0011C5AC` and
  `00064000` records are not decoded as tiles; they are mapping/level data
  until a VRAM use is shown.
- `0030E4` has 21 palette-shaped entries but only entry 1 is referenced.
- Not every level/act was visited.  The 37 script palettes are every pointer
  found by the `50 00` pattern in `00050000`-`00070000`; a level whose script
  uses a different encoding would be missed.
- The level-1 background as displayed at frame 1800 is not one of the 17
  blobs; its tiles are produced by the per-level RAM code (`008A96` starts it)
  or by the map expander `01430A`, which this task did not reverse.  The 17
  blobs are the tile-shaped sources in the first study's static and table
  lists; nine of them have VRAM evidence, the rest are included by data shape.
- The idle verification has one full blob and two exact loaded parts; the
  rest of those two blobs is rewritten before the next frame boundary.  A
  finer state dump around the upload instruction would be needed to see the
  whole upload in VRAM.
