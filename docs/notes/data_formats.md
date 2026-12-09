# Data formats and extractable assets

Scope: the game's data compression and the data kinds a build-time extractor
meets.  Every number below was read from this tree's generated translation
(`build/gen/`) and the ROM image; no ROM bytes are reproduced here.  The
extractors write only under `build/assets/`, which is gitignored.

State: `./dev check-assets` passes: 306 distinct blobs in 2 formats, each
compared byte for byte with the translated game decompressor.

## 1. Method

- The 68000 code was read from the translated C in `build/gen/gen_000.c`.
  Each translated function is one C function per 68000 function and one
  labelled block per instruction, so registers, flags and memory accesses are
  visible without a disassembly listing.
- Every direct `jsr`/`bsr` and every tail `jmp` to the two decompressor entries
  was collected from `build/gen/analysis.json` with `tools/m68k/decode.py`.
  The call-site table in `docs/notes/ram_code_blocks.md` was used as a
  cross-check; this note adds the tail calls and corrects two table sources.
- Pointer tables were followed by probing entries until the next entry no
  longer decodes in the format; the next entry is data of another kind, so the
  probe length is the table length.
- Ground truth is the translated function itself: `tests/assets/decompressor_runner.c`
  calls `fn_004BBE` or `fn_0049CC` from `build/gen/gen_000.c` with the same
  register setup as the call sites and dumps the destination.  The check
  compares that with `tools/assets/decompress.py` for every listed blob.
- A private copy of `build/ristar-headless` (copied to
  `build/assets/bin/ristar-headless`) was also run with `--state-every 1`; the
  state files' work RAM and VRAM confirmed four decompressed blobs in the
  running game (section 4).

## 2. Formats

### 2.1 Enigma LZSS: `0x004BBE`, resumable copy at `0x004C3E`

This is the public Sega **Enigma** LZSS format.  The identification is from the
code, not from a name:

- a control bit of 1 is a literal and 0 is a back-reference;
- the second control bit is 1 for a 16-bit match word and 0 for a short match;
- the 16-bit word is read low byte first;
- its `word >> 3` is `0x2000 - distance` and its low three bits are a length
  code;
- a zero word ends the block;
- the short match is two length bits and an 8-bit `0x100 - distance`.

These fields match Enigma.  It is not Nemesis (no back-references) and not
Kosinski (different match packing); the code's shifts and masks are the
evidence above.  No deviation from Enigma was found; the local detail is the
low-byte-first 16-bit match word, which is how the code reads it.

Calling convention, synchronous entry `0x004BBE`:

| item | value |
|---|---|
| source | `a0`, a ROM address, advanced byte by byte |
| destination | `a1`, a work RAM address, advanced byte by byte |
| clobbered | `d0` control byte, `d1` bits left, `d2` match word, `d3` length, `d6` word high byte, `a0`, `a1` |
| length | none; the zero match word ends the stream |
| return | `rts` |

Decoder pseudocode:

```
read control byte into d0; bits_left = 8
loop:
  if bit() == 1:
      output(read_byte())
  else if bit() == 1:
      low = read_byte(); high = read_byte()
      word = high << 8 | low
      if word == 0: return
      distance = 0x2000 - (word >> 3)
      length = (word & 7) + 2
      if (word & 7) == 0: length = read_byte() + 1
      copy length bytes from output[-distance]
  else:
      length = two_bits() + 2
      distance = 0x100 - read_byte()
      copy length bytes from output[-distance]
```

`bit()` takes bits most significant first from the current control byte and
fetches a new one after eight; operand bytes are read outside the bit
reservoir.  A copy is byte by byte and may overlap the output (a run repeats
bytes it is still producing).  Valid distances are 1..0x2000 and 1..0x100,
lengths 1..256.  The routine does not check that the source stays in ROM or
that the destination stays in RAM.

Deferred entry `0x004C3E`:

`0x004C3E` is the same decoder with a different end action.  The loop from
`0x004C40` to `0x004CA0` is instruction-for-instruction the loop from
`0x004BC0` to `0x004C20`; only the first instruction (fresh control byte) and
the end action differ, so one decoder model covers both.  It is not called
directly.  A caller that wants the work to continue across a vertical
interrupt calls `0x004C24` with:

| item | value |
|---|---|
| source | `a0` |
| destination | `a1` |
| saved caller register | `a2` (stored, not used by the decoder) |
| effect | SR to `FFE6CC`, PC `0x004C3E` to `FFE6CE`, `a0`-`a2` to `FFE6B6`, flag `FFE5BC` = 1, `rts` |

The level-6 handler at `0x004284` saves `d0`-`d3`/`d6` and `a0`-`a2`, rewrites
the stacked PC to `0x006C6C`, and later resumes the saved PC through `jmp (a3)`
at `0x006C8E`.  When `0x004C3E` reaches the zero word it clears `FFE5BC` and
jumps to `0x006C6C`, the waiting stub that returns to the interrupted caller.
No other code calls `0x004C3E`.

Call sites.  There are 36 distinct `jsr`/`bsr` instructions to `0x004BBE`
(40 occurrences in the analysis, because two shared tails repeat a call) plus
2 distinct tail `jmp`s, for 38 distinct transfer instructions.  Sources and
destinations where the source is static:

| source | destination | call site(s) |
|---|---|---|
| `001FE8AC` | `FF0000`, `FF6000` | `007E46`, `00EF52`, `06200C` |
| `001FE34E` | `FF0000`, `FF6000`, `FF7000` | `007E76`, `007F14`, `007F8E`, `00F03A`, `061F60` |
| `001FE000` | `FF6000`, `FF6500` | `00EFC6`, `061EB0` |
| `00178032` | `FF0000` | `00990C` |
| `000924C6` | `FF1000` | `056850` |
| `000927D8` | `FF1000` | `0569E0` |
| `00066A52` | `FF1000` | `056B0A` |
| `0006BF1C` | `FF0000` | `0550B4`, `055216` |
| `00129162` | `FF0000` | `01411A` |
| `00008A96` | `FF9000` | `008A8C` |
| `00092BB6` | `FF2000` | `052214` (deferred start) |

Pointer-table sources.  The index is a byte from work RAM (`E500` or `E57D`
as noted), so the table length is the number of usable entries:

| table | records | entry layout | destination | call site(s) |
|---|---|---|---|---|
| `00163726` | 48 | 32-bit pointer | `FF0000` | `00886E`, `00F54E` |
| `001856B4` | 37 | 32-bit pointer | `FF4000` | `0088D0`, `009CC6` |
| `0007FA0E` | 44 | 32-bit pointer | `FF0000` | `054EFA` |
| `0007FA36` | 34 | 32-bit pointer | `FF4000` | `054F1A` |
| `0011C5AC` | 44 | 8-byte: pointer, word, word | `FFFF8000` or `FFFFB600` | `013FBA`, `013FEA` (through `0144F0`) |
| `00064000` | 20 | 8-byte: pointer, word, word | `FFFF8000` or `FFFFB600` | `054F5E`, `054F84` (through `054FD0`) |
| `001290B2` | 2 | 32-bit pointer | `FF0000` | `01408C`, `00F42E`; entries 2+ are another data kind |
| `0012910A` | 0 Enigma | 32-bit pointer | `FF1AA0` | `00F44E`; entry 0 (`0012EC24`) does not decode as Enigma, so the path is either dead or another data kind |
| `0000052A` | 40 | signed 16-bit offset from `0052A`; source is `0052A + offset + 2` | `FF9000` | `00EE86`, `042BE4` |
| `0008A418` | 10 | 4-byte: signed 16-bit offset, padding | `FF7000` | `055E68` (deferred start) |
| `00188ED8` | 42 | signed 16-bit offset from `188ED8` | `FFB000` | `013F7A` (tail `jmp`) |
| `0018940A` | 48 | signed 16-bit offset from `18940A` | `FFB200` | `013F96` (tail `jmp`) |

Other call sites take the source from the caller or from a RAM object:
`055040`, `055124`, `055286`, `0552F6` (source supplied by the caller before
the entry stub), `042BE4` (`2(a3)`, `a3` from the per-level table `0052A`),
and `05D4C4` (`24(a0)` source, destination `FFFF0000 | word(2C(a0))`).
`0144F4`, `054FD4` are shared helpers; the table is resolved by the two
entry-specific callers above.

Output path: every `004BBE` destination in the table is a work-RAM staging
buffer.  The caller then either writes the VDP control/data ports directly
(for example the sequence beginning at `007E4C` after the `001FE8AC` load) or
hands the buffer to the DMA queue at `004D10`.  No `004BBE` call writes the
video port itself.

### 2.2 Tile-index spans: `0x0049CC`

`0x0049CC` fills a 16-bit-word buffer with runs of one tile index.  It is not
Enigma/Kosinski/Nemesis; there is no bit reservoir and no back-reference.

Calling convention:

| item | value |
|---|---|
| source | `a0`, a ROM address, advanced byte by byte |
| destination | `a1`; the game's consumer `0x004916` sets `FFFFFA00` |
| output buffer | `0x600` bytes at `FFFFFA00` for the map consumer; offsets whose 24-bit address falls in ROM are ignored, and this extractor ignores VDP/I/O destinations |
| clobbered | `d0`, `d1`, `d2`, `d3`, `d5`, `d7`, `a0` |
| length | none; `0xFF` ends the stream |
| return | `rts` |

Decoder pseudocode:

```
b = read_byte()
if b == 0xFF: return
tile = b
loop:
  command = read_byte()
  if command >= 0x80:
      if command == 0xFF: return
      tile = command
      continue
  tile = (tile & 0x0F) | (command & 0x70) | ((command & 0x0F) << 8)
  n = command & 0x0F
  if n <= 8:
      shift = 8 - n
      value = (read_byte() << shift) & 0xFFFF
      offset = (value + value) & 0xFFFF
      if shift == 0:
          write_word(destination + sign_extend(offset), tile)
      else:
          for k in 0..(1 << shift)-1:
              write_word(destination + sign_extend((offset + 2*k) & 0xFFFF), tile)
  else:
      read_byte()
      for offset in 0,2,...,0xFFFE:
          write_word(destination + sign_extend(offset), tile)
```

The 68000 shifts are 16-bit and wrap, and the address addition uses the
sign-extended 16-bit offset.  The consumer's destination `FFFFFA00` means
offsets 0..0x5FF stay in the map buffer; offsets 0x600..0x7FFE wrap into ROM
and are ignored; offsets 0x8000..0xFFFE move backwards to `FF7A00`..`FFF9FE`.
That makes an `n > 8` command a fill of the map buffer plus the 0x8000-byte
region below it, and is why the effective output of a full fill is 0x8600
bytes of work RAM, not 64 KiB.

Static sources and tables:

| source/table | records | destination | consumer |
|---|---|---|---|
| `0008E678` | - | `FFFFFA00` | `00E7DC` calls `004916` |
| `001E30B6` | - | `FFFFFA00` | `00F21E` |
| `001E78B2` | - | `FFFFFA00` | `00F234` |
| `001ED42E` | - | `FFFFFA00` | `009954` |
| `0000E886` | 7 | `FFFFFA00` | `00E848` |
| `0000F2C6` | 14 | `FFFFFA00` | `00F1AA`, `056EBA` |

`006CA0` takes `a0`/`a1` from a caller-provided list, and `055204` takes a
caller-supplied source; both are dynamic.  The two span tables are 7 and 14
pointers long: `E886` is indexed by `E57D / 3` and `F2C6` is indexed by
`E57D - 0x28`, whose 14 entries cover levels 40..53.  The longword after each
table is code, not another pointer.

### 2.3 Other unpackers met on the way (not decoded)

- `0x005050` reads a per-object script.  `a0` points at an object with a
  flags byte at +2, an index at +3 and a table pointer at +8; `a2` receives
  words and bytes.  Call sites `005010` and `054950`; the source table is
  reached through the object pointer, not through a static ROM table.
- `0x01430A` expands a raw mapping table to `FFFFA400`: it zeroes 512 bytes
  and copies byte runs into 64-byte rows.  Sources are the 85 long pointers
  at `00188796` (data from `001888EA`); call sites `00888C`, `008904`,
  `00991C`, `054F38`, `054F56`, `00F56C`.
- `0x004A4E`/`0x004A58`/`0x004A68`/`0x004A6C` extract bit fields from two
  bytes; `0x004916` uses them for the tile-map header before calling
  `0x0049CC`.  They are a helper, not a blob format.

## 3. Tools and commands

```
./dev check-assets
python3 tools/assets/list_assets.py --rom rom/ristar.md
python3 tools/assets/decompress.py --rom rom/ristar.md --format enigma \
    --offset 0x008A96 --out build/assets/ramcode.bin
python3 tools/assets/decompress.py --rom rom/ristar.md --format span \
    --offset 0x008E678 --out build/assets/title_map.bin
```

`list_assets.py` prints one row per distinct blob:

```
000594 enigma compressed=797    unpacked=1746   refs=1   00052A[0] word offsets ...
08E678 span   compressed=88     unpacked=490    refs=1   jsr 0x004916 at 0x00E7DC ...
```

Counts: 306 distinct blobs in 405 references; 281 Enigma blobs
(761,702 unpacked bytes, 282,777 compressed bytes) and 25 span blobs
(1,728 compressed bytes; the `unpacked` column is the written extent, and a
full-fill command reports 65,536).

## 4. Verification

Primary check: `tests/assets/decompressor_runner.c` is compiled from
`build/gen/gen_000.c` with `-ffunction-sections -Wl,--gc-sections`.  It calls
the translated `fn_004BBE` or `fn_0049CC` with `a0` = source, `a1` = the
destination used by the call site (`0xFFFFFA00` for spans), and a cleared
work RAM.  `tests/assets/check_assets.py` compares the dumped destination with
`tools/assets/decompress.py` for every listed blob.  The check's output:

```
format=enigma blobs=281 bytes=761702
format=span blobs=25 bytes=1638400
PASS: check-assets blobs=306 formats=2
```

Secondary check against the running native game: a private copy of
`build/ristar-headless` was run with `movies/level1.txt`, 260 frames,
`--state-every 1`.  Four blobs survive to a frame boundary and match the
decoder exactly:

| blob | size | frame | location |
|---|---|---|---|
| `0007FABE` | 1,536 | 204-207 | work RAM `FF0000` |
| `0007FB74` | 1,536 | 204-207 | work RAM `FF4000` |
| `001FE000` | 1,344 | 216 | work RAM `FF6000` |
| `001FE34E` | 2,688 | 216-219 | VRAM `F000` |

Most blobs are decompressed and consumed inside one frame (uploaded to VRAM
or expanded into another buffer), so they are not visible in a frame-boundary
state.  The runner check covers those.

One blob is also anchored to the reference emulator through the existing RAM
code build product: the `0x008A96` decode is byte-identical to
`build/gen/ramcode_ff9000.bin`, the file `check-ramcode` compares with the
reference emulator's `FF9000` dump.  That chain is independent of this task's
runner.

The private binary and the state runs are under `build/assets/bin/` and
`build/assets/verify/`; both are build products.

## 5. Catalogue of uncompressed and not-yet-decoded data kinds

| kind | ROM range or table | format | consumer |
|---|---|---|---|
| Sega header and vector table | `000000`-`000200` | known, 68000 vectors | boot code |
| Enigma LZSS and span blobs | 306 distinct blobs: 281 Enigma, 25 span (section 2) | known and verified | `004BBE`, `004C24`/`004C3E`, `0049CC` |
| tile graphics (inside Enigma blobs) | e.g. `001637E6`.. from table `00163726` | compressed layer known; 4bpp planar tile layout likely but not verified | `004BBE` then DMA queue `004D10` / VDP upload |
| tile-index span maps | `0008E678`, `001E30B6`, `001E78B2`, `001ED42E`; tables `0000E886` (7), `0000F2C6` (14) | known and verified | `0049CC`, called by `004916` |
| palettes | `0000E37E` (64 bytes, 32 colours), `0000E3DE` (96 bytes, 48 colours), `0000E3FE` (32 bytes, 16 colours); RAM `FFFFFA00` 128 bytes | 16-bit big-endian CRAM words, 9 bits used; upload routines known | `00E2A0`, `00E30E`, `00E250`, `00E142` (V-interrupt deferred uploads) |
| sprite/tile mapping tables | `00188796` (85 long pointers), data `001888EA`.. | raw; row-run copy format partially known | `01430A` -> `FFFFA400` |
| object/sprite scripts | source through object `+8`, `+3` index | partially known | `005050` at `005010`, `054950` |
| per-level data structures | table `0000052A` (40 word offsets) -> `FF9000` | Enigma outer layer verified; inner layout unknown | `00EE86`, `042BE4`; walker `0425FE` |
| text strings | `00058041`.. (e.g. `058041`, `058144`, `058CB0`, `058E19`, `05F2F1`) | byte strings; `0x80`-bit terminates the length scan, `0xFF`/`0xFE` appear as controls; `%` is space | `0058EE` text object, font tile base `6580` in VRAM |
| PCM samples | descriptor table `000CC100` (59 records of 16 bytes), samples `000DDB7A`..`0011A6E4` (248,682 bytes) | raw signed 8-bit PCM (from `docs/notes/z80_driver.md`) | Z80 driver banked window; 68000 sends the records |
| Z80 driver image | `000CC599`-`000CDBF3` (5,723 bytes) | raw, copied byte for byte | loader `00C979A`, destination `00A00000` |
| VDP DMA queue | service routine `004D10` | not a file format | uploads staging buffers to VRAM/CRAM |

The palette evidence is the upload loop: `00E2A0` copies 16 longwords from
`0000E37E` to CRAM, `00E30E` copies 24 longwords from `0000E3DE`, `00E250`
copies 8 longwords from `0000E3FE`, and `00E142` copies 32 longwords from
`FFFFFA00`.  A longword is two 16-bit CRAM words; every value in the three ROM
ranges is at most `0x0EE0`.

## 6. Next extractor tasks

1. **Name the Enigma blobs (S).**  Map each table entry to the level/act and
   destination, and emit `build/assets/manifest.json`.  Verify only the
   existing `check-assets` data plus the call-site table; no new decoder.
2. **Palette extractor (S).**  Extract `0000E37E`, `0000E3DE`, `0000E3FE` and
   the `FFFFFA00` staging palette; write 16-colour rows.  Verify against the
   `cram` column or a state dump at the upload frame.
3. **Tile graphics (M).**  Determine the 4bpp planar tile layout inside the
   Enigma outputs, write a tile/PNG extractor, and verify a VRAM region after
   the DMA at a known frame.
4. **Span map extractor (M).**  Turn the 25 span blobs into tile grids using
   the consumer's 0x600-byte buffer, and verify the `FFFFFA00` buffer at the
   load frame (the runner already verifies the bytes).
5. **Mapping table `01430A` (M).**  Decode the 85 entries at `00188796` and
   the row-run format; verify `FFFFA400` at a frame.
6. **Object script `005050` (M).**  Reverse the per-object byte stream and
   verify the `a2` output for one object type.
7. **Text and font (M).**  Extract the strings, identify the font tile source
   (renderer assumes VRAM tile base `6580`), and verify one rendered frame.
8. **PCM manifest (S).**  Extract the 59 descriptor records and the sample
   range; verify the Z80 RAM image and the descriptor table.  No synthesis.
9. **Level data structures (S).**  Decode the 40 Enigma blobs from `0000052A`
   and document the inner layout; verify `FF9000` at level start.
10. **Raw table coverage (S).**  Add `00188796`, the H-interrupt handler
    tables `0008F78`/`00056174` and the `0008A418` word records to the asset
    catalogue once their consumers are named.

## 7. Open questions

- Which table index (`E500`, `E57D`) selects which level/act, and whether all
  48/42/37 entries are reachable.  The probe gives the table end, not the
  game's level count.
- `0012910A` entries do not decode as Enigma; the first entry is reached at
  `00F44E`, which may be a dead path.  The data looks like another kind.
- The 4bpp tile layout and whether any post-decompression conversion runs
  before the DMA.
- The `005050` object script and the `01430A` row-run format are only partly
  understood.
- The font tile graphics are not separately identified; the renderer's tile
  base is known but not the source blob.
- The span `n > 8` fill is modelled from the 68000's 16-bit shifts and the
  bus's 24-bit mask; no map in the sample uses it except as a buffer fill.
