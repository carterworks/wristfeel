# Objects: from a slot to sprites on the screen

Date: Wed Dec 09 2026.
Scope: this note documents how an object slot (enemy, item, player, effect)
becomes hardware sprites, the animation and sprite-mapping data formats, and
how object tiles reach video memory.  It is a tools/tests note: every claim
was read from the translated game code in `build/gen/`, the static analysis
database (`build/gen/analysis.json`, `build/analysis/ram_access.txt`), the
reference states in `build/ref/`, or from the extraction itself
(`tools/assets/objects.py`).  No ROM data is reproduced here; the extractor
writes only under `build/assets/objects/`.

State: `./dev check-assets-objects` passes:

```
dispatch entries=448 no_op=65
animations tables=150 scripts=439
mappings tables=229 frames=1629 pieces=4201
pictures=47
PASS: check-assets-objects animations=439 mappings=229 frames=1629 rendered=47
```

## 1. The per-frame object loop

One gameplay frame is `007872` (`level_frame`, mode `0x0C`) -> phase handler
from the table at `007930` -> slot 17 (`007978`, `object_frame_pipeline`).
`007978` is the whole object pipeline:

| step | routine | what it does |
|---|---|---|
| 1 | `004EEA` with `FFDFF4` | run the list at `FFDFF4` |
| 2 | `0087C6` | run `FFDFF2`, the fixed records at `FFC000`, `FFDFF0` and `FFDFF6` |
| 3 | `004EEA` with `FFDFF8` | run the list at `FFDFF8` |
| 4 | `0087FC` | compute screen positions and cull; walk `FFDFF2`, `FFDFF0`, `FFDFF8` |
| 5 | `004FCA` | turn the draw buckets into hardware sprite entries |
| 6 | `054754` when `FFE57D == 0x0C` | scene-specific tail (calls `0548E8`) |

`0087C6` runs list `FFDFF2`, then `004ECA` on `FFC000` with `d7 = 0` (one
record) and on `FFC080` with `d7 = 5` (six records), then lists `FFDFF0` and
`FFDFF6`.  The "11 level records" of `docs/notes/program_map.md` are the whole
`FFC000` block; the live update path runs seven of them and the cull pass
handles eight.

`004EEA` is the list driver.  Its exact loop:

```
a0 = (a1)                 ; the list head word (a pointer into FFC600)
while a0 != 0:
    d0 = word(a0)         ; the routine selector
    if d0 != 0:
        d0 &= 0x7FFC
        a1 = *(long *)(0x003B84 + d0)
        jsr (a1)
    d0 = word(FFFFDFFA)   ; the free-list head
    if a0 == d0:          ; the routine freed its own slot
        a0 = word(0x48,a0)   ; continue from the previous link
    a0 = word(0x46,a0)    ; next object
```

`004ECA` is the same dispatch for the fixed records, one record per call,
walking `a0 += 0x40` (the fixed records are 0x40 bytes, not 0x50).

**The 83 slots are not iterated.** `005348` builds the pool once: 83 slots of
0x50 bytes at `FFC600`, each linked to the next through `+0x46`, and
`FFDFFA = FFC600` is the free-list head.  `00537A` pops a slot off the free
list, links it into the list whose head address is in `a1`, and clears
`+0x00`, `+0x16`, `+0x34` and `+0x3F`; `0053B4` unlinks; `0053D8` unlinks and
pushes the slot back.  So the per-frame loops visit only allocated slots, in
whatever list they were linked into.

**Dispatch.** The word at slot `+0x00` is a byte offset into the 448-entry
longword table at `0x003B84`; the mask is `0x7FFC`, so only multiples of four
are legal.  The table occupies `003B84`-`004283`; 65 of its entries are
`000528` (a lone `rts`).  Every entry is a code address inside the ROM.

**Draw buckets.** Each object routine ends by calling `005324`, which is how
an object enters the draw phase.  The bucket is `byte(+0x05) * 0x80` bytes
from `FFA000`; the first word of a bucket is a count and the rest are slot
words, up to 0x3F objects per bucket.  `0087FC` then computes the screen
position of every allocated object: `005416` for the eight fixed records
(storing `x - FFF020` and `y - FFF024` into `+0x28`/`+0x2A`), `0054A2` for the
lists at `FFDFF2`, `FFDFF0` and `FFDFF8`.  `0054A2` also sets bit 0 of `+0x02`
for objects outside the 0x1F0-pixel window and clears it for visible ones;
objects with bit 3 set are drawn from their own `+0x20`/`+0x24` words with an
0x80 origin instead of the camera subtraction (the fixed records use this).

`004FCA` then walks **eight** buckets (`FFA000` to `FFA380`, layers 0-7 only)
and calls `005050` for every object in them, in bucket order.  Objects with a
layer byte of 8 or more are appended to a bucket but never drawn by this
routine; level 1 only uses layers 0-4.

## 2. The animation format

The slot holds no pointer to its animation table: each object routine loads it
with `lea <table>,a1` and calls the stepper.  The relevant slot fields are

| field | use |
|---|---|
| `+0x06` word | byte offset of the selected animation inside the table (0, 2, 4, ...) |
| `+0x08` long | sprite mapping table base (section 3), not the animation table |
| `+0x03` byte | current mapping frame id, written by the stepper |
| `+0x0C` byte | frame timer |
| `+0x0D` byte | index of the current frame inside the script |
| `+0x02` bit 2 | set when the script wraps |

**Entry points:** `005176` (`object_anim_update`, 815 callers) and `0051C2`
(`object_anim_step`, added by this task).  `0051C2` is the core without
`005176`'s empty-record path; it returns as soon as the script ends instead of
wrapping.

**Table layout.** `word(table + (slot+0x06))` is a signed 16-bit offset from
the table base to the selected record:

```
record:
  byte  count      number of frames (0 = no animation)
  byte  duration   ticks per frame
  byte  frame[count]   sprite mapping frame ids
```

**Stepping** (`005176`, read from the code):

```
a1 += signed_word(table[index])
if byte(a1) == 0:            ; count 0
    slot+0x0D = 0
    slot+0x03 = byte(a1+2)   ; the duration byte, in practice 0
    return
timer = slot+0x0C + 1
if timer >= byte(a1+1):      ; duration reached
    slot+0x0D += 1
    timer = 0
slot+0x0C = timer
index = slot+0x0D
if index >= byte(a1):        ; script end
    slot+0x0D = 0
    set bit 2 of slot+0x02
    index = 0
slot+0x03 = byte(a1 + 2 + index)
```

So the duration is per script, not per frame, and a frame is shown for exactly
`duration` calls.  The stepper copies the frame id; it does not know about
mapping tables.

**What the extractor decodes.** 150 animation tables, 439 scripts, 2,493 frame
ids.  The table length is not stored.  When an object routine stores a static
index in `+0x06`, the largest such index gives the length (82 tables); for the
other 68 tables the extractor uses `word(table)/2`, i.e. the convention that
entry 0 points just past the index table.  Compared with the 82 code-derived
lengths, that word is an exact match for 53 tables and larger for 29, never
smaller, so it is an upper bound in this build; a table's decoded length is
only as good as its stated source (`count_from` in `animations.txt`).

## 3. The sprite mapping format

`005050` (`object_script_step` in the name database; the role is a sprite
builder, see section 7) turns a frame id into sprite attribute entries.

```
a1 = *(long *)(slot+0x08)            ; mapping table base
a1 += signed_word(a1 + 2 * byte(slot+0x03))   ; frame id * 2
count = byte(a1)+
if bit 7 of count: return            ; no sprites
byte(slot+0x04) = byte(a1+1)         ; box/size index for 04245C
loop over count+1 pieces:
    dy   = signed byte
    size = byte
    attr = word
    flip = byte
    dx2  = signed byte
```

**Frame record layout**

```
byte  count-1     pieces - 1; bit 7 set means the frame has no sprites
byte  index       copied to slot +0x04 (consumed by 04245C with a caller table)
piece[count+1]:
    byte dy       signed y offset from slot +0x2A
    byte size     bits 1-0 = height-1, bits 3-2 = width-1 (1..4 tiles each)
    word attr     tile offset added to slot +0x0E; bit 11 = horizontal flip
    byte flip     h-flip control byte, also the x offset when +2 bit 7 is clear
    byte dx2      x offset used when +2 bit 7 is set
```

`+0x04` is a byte index into a table of word pairs that `04245C` loads into
`+0x12`/`+0x10`; it is not used for drawing.

**From a piece to four VDP words.** `005050` writes into the sprite attribute buffer at RAM `FFEC00` (the code
spells it `FFFFEC00`), four words per piece: `y`, `size|link`, `attribute`, `x`.  `d6`
starts at 1 and is the link of each new entry, so the entries form a chain.
Rules, all from the code:

| slot `+0x02` bit | effect |
|---|---|
| 0 | skip the object (`005050` returns at once) |
| 1 | skip the object (same test) |
| 4 | do **not** set the priority bit 15 of the attribute |
| 5 | allow `x == 0`; otherwise an x of 0 becomes 1 |
| 6 | draw upward: `dy = -dy - ((flip&3)+1)*8`, and set bit 12 (v flip) |
| 7 | horizontal mirror: toggle bit 11 of every attribute and use `dx2` |

The attribute is `(attr + slot+0x0E) | 0x8000` (bit 15 set unless +2 bit 4),
so `slot+0x0E` carries the VRAM tile index in bits 0-10, the palette in bits
13-14 and the h-flip state in bit 11.

Bit 7 of `+0x02` is the mirror state: `00524E` clears bit 0 of `+0x2C`,
toggles `+0x02` bit 7 and sets `+0x2C` bit 0 back when the animation reaches
frame `0x69` (a "turn around" marker).  The new `facing` field at
`object_slot+0x2C` records this.

**Termination and the sprite table.**  After all eight buckets, `004FCA`
stores the end pointer in `FFE700`, the count in `FFE702`, clears the link
byte of the last entry (`-5(a2)`) and zeroes the next long.  The buffer is RAM
`FFEC00` and the limit is 0x50 entries.

**Upload.** The level vertical-interrupt callback `00D1C0`
(`level_vint_handler`, installed at `FFEA8C` by `007944`/`007970`) calls
`004314` every frame, which DMAs 0x140 words (80 sprites) from RAM `FFEC00` to
VRAM.  The VDP command is `0x6800`/`0x0002`, which splits the address `0xA800`
across the two command words; that is exactly the sprite table base from VDP
register 5 (`0x54 << 9 = 0xA800`) in the sampled states.  `0043EA` (the boot
callback) programs two other DMA uploads and then tail-jumps to `004314`, so
the sprite DMA runs under that callback too.

A second sprite source runs at the end of the frame when the scene id is
`0x0C`: `054754` -> `054774` -> `0548E8` appends up to 40 single-tile sprites
from the 8-byte records at `FFFA10` (byte 0 terminates, byte 1 is the tile
minus 0x3EE, word 2 is x>>4, word 4 is y>>4).  Those go into the same
`FFEC00` chain, so the full table mixes object sprites and this fixed list.

**What the extractor decodes.** 229 mapping tables, 1,629 frames (269 of them
empty records) and 4,201 pieces.  A table's length is not stored either; the
extractor walks frames from 0 until a record stops decoding (out-of-ROM
target, piece count > 0x40, size > 0x0F, attribute >= 0x1000).  That is the
same "probe until the format ends" method `docs/notes/data_formats.md`
describes for the other asset tables.

The 229 tables come from two store patterns: 180 `move.l #imm,(8,a0)` sites
in the object routines and 49 more from the same immediate store to `+0x08`
through another base register (the object pointer is not always in `a0`).  The
30 addresses seen in slot states add nothing new: 29 are in those lists and
`0090F6` is a rejected pointer.  Eleven candidate pointers were rejected
because their first record is not a frame: an attribute that is not a tile
offset, or a single frame that points just past the pointer.

## 4. How object tiles reach video memory

There are two paths.

**Static, per level/scene.** `054EB2` (`level_decompress_graphics`) loads the
scene's graphics: two Enigma blobs to `FFFF0000`/`FFFF4000`, then expands two
mapping banks to `FFFFA400`/`FFFFA600` with `01430A`; `054F5E`/`054F84` load
and rebase the plane maps.  The scene upload scripts selected by `04266A`
from the table at `04268C` (plus the fixed script `042626`) write the tile
sets to VRAM.  `docs/notes/assets_gfx.md` verifies four level-1 terrain sets
(`0008A418[6..9]`) at VRAM `F000`, i.e. tiles `0x780`-`0x7C5`, and object
slots in level 1 use tile bases inside that range (`0x47B4` = tile `0x7B4`).

**Dynamic, per object frame.** Some object routines call `04248C`
(`object_sprite_attr_set` in the name database) on every update with three
arguments:

| register | meaning |
|---|---|
| `a1` | a table of 4-byte entries indexed by the frame id: word 0 = tile offset from `d2`, word 1 = tile count |
| `d2` | a ROM source pointer to raw 32-byte tiles |
| `a0` | the slot; `+0x3A` is a sign-extended word that points at the 32-byte request record |

`04248C` compares the frame byte with the record's `+0x0E`; when it changes it
builds a 68k-to-VRAM DMA request in the record and sets bit 7 of `+0x0F`.  The
new `tile_stream_record` struct in the name database documents the layout:

| offset | use |
|---|---|
| `+0x00` | long: end-of-source address (the vint writes a word from here to start the DMA) |
| `+0x04` | long: source registers `0x9500`/`0x9600` built by `006D58` |
| `+0x08` | word: `0x9700 | source bits 22-17` |
| `+0x0A` | long: length registers `0x9300`/`0x9400`, tile count * 16 words |
| `+0x0E` | byte: frame the record was built for |
| `+0x0F` | bit 7: request pending |
| `+0x10` | word: tile base, turned into the VRAM destination command |

The records live at RAM `FFE800` in 32-byte steps (`04248C` is given
`0xE800` in `+0x3A`, which `movea.w` sign-extends to `FFFFE800`, i.e. 24-bit
`FFE800`).  The
vertical-interrupt callback `00D1C0` contains the consumer at address
`042518` (`a1 = FFE800`, `d7 = byte(per-level data + 1)`, then a backwards loop
`a1 -= 0x20`): for every record whose pending bit is set it programs the DMA
length, source and command registers and triggers the transfer with a word
from the end-of-source address.  The scan count comes from the per-level data
table at `0000052A`, not from the requests themselves.

In the level-1 movie the scan runs every frame but `04248C` has no coverage,
so level 1 does not request tile uploads; the path is for other objects and
levels (the 0x20000-0x2FFFF object bank contains the callers).

## 5. The extractor and its outputs

`tools/assets/objects.py` writes `build/assets/objects/`:

- `animations.txt`: one `table=` line per animation table (entries and where
  the count came from) and one `script=` line per animation record.
- `mappings.txt`: one `table=` line per mapping table, one `frame=` line per
  frame (stored count and `+0x04` index) and one `piece=` line per piece with
  the signed offsets, size, attribute and the resulting tile width/height.
- `frame_<table>_<frame>.png`: sprite frames drawn at 2x.  A piece is drawn
  from the tile data of `0008A418[6]` (`08B602`) when its tile falls in the
  verified `F000` region; otherwise it is a filled rectangle with a white
  outline and the tile index is only in `mappings.txt`.  `index.json` says
  which pictures used tiles.  The `F000` region has four static variants
  (`08B602`, `08BBF0`, `08C1D8`, `08C7AA`, loaded at different points of level
  1); the pictures always use the first, which is byte-identical to VRAM at
  level-1 frames 802-812, 900 and 1200 in the reference states but not later.
  Colour index 0 is transparent; other indices use the piece's palette bits to
  pick one of level 1's four CRAM rows (`05A358`, `05A378`, `05A398`,
  `05A3B8`, the rows `docs/notes/assets_gfx.md` verifies for level 1).
- `index.json`: counts, SHA-256 of the two text files, the picture list and
  the tile regions.

`tools/assets/objects.py` only imports the existing `decompress`, `png` and
`tiles` modules; it does not modify them.

## 6. Evidence

**Code reading.**  All statements above are from the translated C of the
routines named; the table/dispatch entries are from the ROM.

**Routine probes.**  A private runner compiled from `build/gen/gen_000.c`
(copied to `/tmp`, not part of the tree) called the translated routines with a
synthetic slot:

- `005176` with table `01E7D0`, `+6 = 4` (record `0x1E7EC`, count 6,
  duration 3) produced `frame 0B timer 1`, `0B 2`, then `0C 0`, `0C 1`,
  `0C 2`, `0D 0`, ... - exactly the timer/duration rule above.
- `005050` with table `01F9BEA`, frame 0, flags `0x80` produced attributes
  `C852, C85A, C84C, C84E` and x `0x8F, 0x87, 0x76, 0x70`; the same call with
  flags 0 produced `C052, C05A, C04C, C04E` and `0x61, 0x71, 0x7A, 0x78`.
  That is the mirror rule: every attribute bit 11 toggled and the second
  offset byte used.

**Reference states.**  `build/ref/<movie>/state/*.bin` starts with 64 KiB
work RAM, 64 KiB VRAM, CRAM, VSRAM and the VDP registers.  The check below
decodes every allocated slot with a ROM mapping table and compares the
resulting four-word entries with the sprite attribute table the game built
(VDP register 5 selects the base, links are followed, `x == 0` ends the
list):

| state | sprite entries in VRAM | decoded | identical |
|---|---|---|---|
| `level1/000900` | 29 | 29 | 29 |
| `idle/000900` | 37 | 21 | 21 |
| `attract/001800` | 34 | 13 | 12 |
| `level1/001800` | 24 | 33 | 22 |
| `level1/002700` | 26 | 37 | 22 |

The level-1 900 frame is an exact match across four mapping tables
(`08CE54`, `08CE34`, `08CE42`, `08CD58`), including size, attribute and x/y.
The later gameplay states have more decoded sprites than the table because the
state is written after the sprite list was built: objects spawned or culled
during the frame appear in one and not the other, and a moving object's screen
position differs by one pixel.  Re-checking with a one-pixel tolerance matches
them; no decoded sprite has a different attribute or size.

**The up-anchored variant.**  `round1_long/012900` slot 18 has flags `0x48`
(bit 6 set, no mirror).  Its three sprites decode to attributes `0xF0E2`,
`0xF0F7`, `0xF0FA` at x 288 and y 206/198/190; the state's sprite table holds
the same attributes at the same x and y 204/196/188.  The 2-pixel y difference
is the object's own movement between the list build and the state write.  That
confirms the bit-6 formula (negate dy, subtract `((flip&3)+1)*8`, set bit 12).

**Pictures.**  `frame_08CE54_06.png` has exactly the 12 pieces of the 12
sprite entries that the frame-900 state shows for that object, and all their
tiles are inside the `08B602` blob, so that picture is drawn from the same
tiles the game uploaded.

## 7. Names added

- `0051C2` -> `object_anim_step` (function).
- `object_slot+0x2C` byte -> `facing` (bit 0, mirror state toggled by
  `00524E`).
- new struct `tile_stream_record` with seven fields, section 4.

The existing database names `005050 object_script_step` and
`04248C object_sprite_attr_set` describe the right addresses but the wrong
roles: `005050` builds sprite entries from a mapping table and `04248C` builds
a tile-stream DMA request.  The slot field `+0x08 script` is likewise the
sprite mapping table (a word-offset table), not a byte stream.  The names were
left unchanged to avoid clashing with the other workers; this note is the
correction.

## 8. Guesses and open points

1. **Mapping table length is probed, not stored.**  A table ends when a frame
   record stops decoding.  For the 27-frame table `1F9C3C` this coincides
   exactly with the frame ids the paired animation table uses (0-0x1A), which
   is strong but not proof for every table.
2. **Animation table length** uses static `+0x06` values when available, else
   `word(table)/2`.  68 tables have no static index and could be shorter than
   decoded (the word is an upper bound).
3. **`+0x04` (the mapping index byte)** is copied to the slot and consumed by
   `04245C` with a caller-supplied table of word pairs; what that table means
   (collision box, draw size) was not determined.
4. **The five rejected mapping candidates** `0090F6`, `00FB7E`, `016319E`,
   `01F67EA` and `01FB2DE` are pointers some routine stores at `+0x08` but they
   do not look like mapping tables: `0090F6` and `00FB7E` have a single frame
   whose offset points just past the pointer itself, and the other three have a
   first record whose attribute is not a tile offset.  The first two look like
   text or spawn-script pointers (routine `0x1FC` text objects also keep a
   string pointer at `+0x08`).
5. **Object tiles for most level-1 objects are not in any of the 306 static
   blobs.**  The player set at VRAM `0x980` (tile `0x4C`) and the objects at
   `0x1C40`/`0xF680` do not match a decompressed blob at any sampled frame, so
   those pictures are rectangles.  The level streamer (`0425FE` group) and the
   per-level RAM code in `FF9000` are the likely producers; that was not
   reversed here.
6. **The mirror path inside a real frame is not fully verified.**  The code is
   unambiguous and the probe proves the attribute flip, but the one mirrored
   object checked in a state (`idle/000900` slot 12) has attributes that a
   simple mirror of its twin does not reproduce; timing or a different frame
   record is the likely cause and was not pursued.
7. **The per-level tile-request scan bound** at `042518` comes from
   `byte(per-level data + 1)`; which levels set it, and whether any level-1
   object ever requests a tile upload, was not determined.  `04248C` has zero
   movie coverage.
8. **The `+0x3A` request pointer is always `0xE800`** in the routines seen
   (`021AF2`, `021EF2` and the other callers of `04248C`); whether a second
   record is ever used is unknown.

## 9. What a hand-written object renderer needs

1. **Object storage.**  A slot array with the 0x50-byte layout, the five list
   heads at `FFDFF0`/`FFDFF2`/`FFDFF4`/`FFDFF6`/`FFDFF8`, the free list at
   `FFDFFA`, and the fixed 0x40-byte records at `FFC000`.
2. **Dispatch.**  The 448-entry table at `003B84`, indexed by
   `word(+0) & 0x7FFC`.  A routine per entry; 65 are no-ops.
3. **Update order.**  `FFDFF4`, `FFDFF2`, the fixed records, `FFDFF0`,
   `FFDFF6`, `FFDFF8`; then the cull and screen-position pass; then the sprite
   build.  An object must call the bucket append (`005324`) itself to be
   drawn.
4. **Animation state.**  `+0x06` (table offset), `+0x0C` timer, `+0x0D` index,
   `+0x03` frame; a stepper that reproduces the duration/count rule and the
   "count 0" and bit-2-end behaviour.
5. **Sprite build.**  `+0x08` mapping table, `+0x03` frame, `+0x02` flags,
   `+0x0E` tile base, `+0x28`/`+0x2A` screen position; produce the four-word
   linked entries with the terminate-at-80 rule.
6. **Upload.**  A 0x140-word DMA from RAM `FFEC00` to the base in VDP register 5
   each vblank, plus the optional `FFFA10` fixed list.
7. **Tiles.**  Either the static per-scene VRAM layout (level loaders) or the
   per-frame request records at `FFE800`; a renderer that only draws the
   sprite table also needs to know which tiles are in VRAM.
