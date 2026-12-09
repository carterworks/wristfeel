# Program map: Ristar (USA/Europe, August 1994)

Scope: a map of the 5,145 translated 68000 functions for the naming and
hand-decompilation waves.  Every address below is a game address; the code was
read in the generated translation (`build/gen/*.c`) and the static analysis
database (`build/gen/analysis.json`), never from a reference-emulator source.
No ROM bytes, graphics, level data or whole-routine listings are reproduced.

Tooling for the numbers in this note:

```
./dev callgraph              # build/analysis/callgraph.json and .txt
./dev analyze                # build/gen/analysis.json (already run for this tree)
./dev table-target FN=000528 # tables and slots that reach one function
./dev check-callgraph-tables # verify the table data against the ROM
```

`tools/callgraph.py` builds one node per function and six edge kinds:

| kind | source | meaning |
|---|---|---|
| `call` | static `bsr`/`jsr` | direct call to another function entry |
| `tail` | static `bra`/`bcc`/`jmp` or end-of-block fall-through | control leaves the function into another entry |
| `call-table` / `jump-table` | recovered jump tables (`tools/m68k/jumptables.py`) | table target of a `jsr`/`jmp` |
| `call-indirect` / `jump-indirect` | `db/indirect.txt` | target observed in a reference run or inferred by hand |

A table edge in `callgraph.txt` ends with `table=<base> slot=<index>
site=<dispatcher>`, one line per slot, so a target that sits in several slots
gives several lines and no one has to rebuild the dispatcher's `lea` and index
by hand.  The JSON edge records carry the same facts in a `table_edges` list per
edge and per function `callees`/`callers` row.  The table fields are appended
after the kind, so a reader that takes the first three whitespace fields of an
edge line is unaffected.  The `table_edges` total counts slot placements (one
per slot, per containing function body), not distinct `(from,to)` pairs.

The `.txt` also has a `tables:` section, one line per recovered table base:
`entries` (the real count after trimming), `recovered` (what the scan produced),
`stride`, `encoding`, the dispatching sites and the names-database name.  The
encodings are `long-absolute` (a 32-bit address), `word-offset` and
`word-offset-signed` (a 16-bit offset relative to the base) and `branch-slot`
(the slot holds a branch, and the slot address is the function entry; the last
slot may be the code entry just past the table).  The names database has no
table category today, so `name` is `-` unless its function or RAM files name the
base address (a branch table's base is slot 0, so that name is the slot
function's, not the table's).

A `suspect:` line marks a table whose recovered entries run into another table
or into known code.  The mode table `003B24` is the known case: the scan sees the
472 contiguous longwords up to `004284`, but the real mode table is only the 24
entries before the object table `003B84`, and the report trims it there without
changing the analysis database.  `./dev table-target FN=000528` prints the 17
unused mode slots (`0,1,4-13,15-17,22,23`) and the 65 `003B84` slots that hold
the same no-op; a placement that the mode dispatcher's over-wide table also
covers is reported under `003B84` with its original dispatcher.

The level-4 vector points at the six-byte RAM trampoline `FFEA70`; the tool uses
the `db/entries.txt` rows marked "hint handler via FFEA70 trampoline" as the
horizontal-interrupt roots, together with `0x44B0`, the boot-installed default.
Eighteen rows carry that note; `0x44B0` is tagged `irq` below, the other
seventeen are tagged `hint`.  An
indirect database edge whose target is an interrupt vector entry is dropped: the
reference hook records such an edge when the interrupt is taken at the transfer,
so the handler was entered by hardware, not by the jump.  Only
`j 004982 -> 004284` is affected (five copies, one per function body that
shares the site).

Coverage comes from `build/ref/idle/coverage.bin` and
`build/ref/level1/coverage.bin`, the per-ROM-byte coverage files written by the
reference-emulator runs (docs/DESIGN.md section 8; docs/STATUS.md section 6).
They are per movie, not per frame.  Frame-level evidence below additionally uses
the reference states in `build/ref/<movie>/state/`, which were written every 300
frames; the state file starts with the 64 KiB work RAM, so the words
`FFEA00`/`FFEA02` and the bytes `FFE57D`/`FFE5A2` can be read directly.

## 1. Numbers at a glance

```
functions                     5145
function bytes (sum)         463626   (shared tails counted once per function)
unique instruction starts     73612
unique code bytes            311540   (matches worklist-summary)
edges                         18150   call 8637, tail 3112, jump-table 3524,
                                      call-table 2515, jump-indirect 221,
                                      call-indirect 141
distinct (from,to) pairs      17739
leaves                         961
recursive components            14   (63 functions)
depth from reset             max 8   (mean 2.72)
reachable from reset          5008
reachable from vblank           138
reachable from hblank           129
executed, idle movie            336 functions
executed, level1 movie          731 functions
```

Depth histogram from reset: depth 0: 1, 1: 398, 2: 2,220, 3: 1,321, 4: 612,
5: 388, 6: 57, 7: 10, 8: 1.  Another 137 functions are reachable only from an
interrupt root and have no reset depth.

Reachability classes (a function can be reachable from several roots):

| class | functions |
|---|---|
| reset only | 4,987 |
| reset + vblank | 14 |
| reset + vblank + hblank | 7 |
| vblank only | 13 |
| hblank + vblank | 104 |
| hblank only | 18 |
| none of the three roots | 2 |

The two "none" functions are `000200` (the shared body for every unused vector:
`nop; nop; bra.s 000200`) and `0557B2` (the continuation of the byte-code
dispatcher at `0557A4`, reached by `pea 000557B2` followed by `rts`, which the
static graph cannot connect).  `indirect_only` (reachable from a root only
through a table/indirect edge) is 5,054 of 5,145: object and mode handlers are
dispatched through tables, so direct call graphs alone reach only about 90
functions.

Recursive components:

| component | functions |
|---|---|
| `004C44`..`004CA0` (41 entries) | instruction boundaries of the resumable Enigma decoder, cross-linked by the deferred `jmp (a3)` at `006C8E` |
| `02A1D4 02A1D8 02A1DC 02A1E0` | one 4-function object loop |
| `028F72 028F76 028F7A` | one 3-function object loop |
| `028A9E 028AA2` | one 2-function object loop |
| `045F16 045F22` | one 2-function object loop |
| `00499C 0049A6 0049BC` | the three continuation entries of the `jmp (a3)` routine at `004982` |
| self-recursive singletons | `000200`, `004ECA`, `005F64`, `006C6C`, `007872`, `031816`, `038732`, `0C99D0` |

The 20 most-called functions, by number of distinct function callers (the full
50 are in `build/analysis/callgraph.txt`; shared
tails duplicate bodies, so the caller count is an upper bound; the distinct call
sites are lower):

| address | name now | callers |
|---|---|---|
| `005324` | `fn_005324` | 1707 |
| `005176` | `fn_005176` | 815 |
| `0053FC` | `fn_0053FC` | 741 |
| `04245C` | `fn_04245C` | 737 |
| `0053B4` | `fn_0053B4` | 531 |
| `04166C` | `fn_04166C` | 520 |
| `04248C` | `fn_04248C` | 484 |
| `006474` | `fn_006474` | 380 |
| `00537A` | `fn_00537A` | 355 |
| `0058C6` | `fn_0058C6` | 123 |
| `02023E` | `fn_02023E` | 100 |
| `00661E` | `fn_00661E` | 87 |
| `0158A2` | `fn_0158A2` | 78 |
| `04AA32` | `fn_04AA32` | 71 |
| `005314` | `fn_005314` | 66 |
| `02BA74` | `fn_02BA74` | 61 |
| `006580` | `fn_006580` | 60 |
| `02EE24` | `fn_02EE24` | 60 |
| `0053D8` | `fn_0053D8` | 50 |
| `0051C2` | `fn_0051C2` | 48 |

The rest of the top 50 is in `build/analysis/callgraph.txt`.  `005324` has 780
distinct call/jump sites and 1,707 containing functions; it is an object draw
list append (see section 6), not a normal subroutine.

## 2. Start-up, from the reset vector to the main loop (a)

The vector table is at `000000`-`0001FF`:

| vector | value | function |
|---|---|---|
| initial SP (`000000`) | `00FFFE00` | stack top |
| reset (`000004`) | `000206` | `fn_000206` |
| level 4, horizontal (`000070`) | `00FFEA70` | RAM trampoline `jmp <handler>` |
| level 6, vertical (`000078`) | `004284` | `fn_004284` |
| every other unused vector | `000200` | spin stub `nop; nop; bra.s 000200` |

`fn_000206` is 692 bytes / 171 instructions and does all of the following in one
straight line (addresses are the instruction that does it):

1. **TMSS / console detection** (`0206`-`0234`): reads `A10008` and `A1000C`;
   writes the `SEGA` string to `A14000` when the TMSS register reports a
   Genesis 3-style boot.  The table at `0294` loads `d5`-`d7` and `a0`-`a4`
   with the VDP data/control, Z80 and I/O bases.
2. **VDP base initialisation** (`0234`-`0292`): writes the VDP register list
   from the `0294` table and finishes with SR `2700`.  The Z80 reset proper is
   later, in `006350`.
3. **Header checksum** (`0300`-`0368`): reads the ROM end pointer at `0001A4`,
   sums the words from `0200` to that pointer and compares the result with the
   word at `018E`.  A mismatch jumps to `050A`, which clears VRAM and spins
   forever.  The `PASS` path continues at `036C`.
4. **Controller port detect** (`036C`-`0382`): calls `0044B2` and checks the
   returned pad ID (`0x0D` is accepted with three `nop`s); it then writes `40`
   to `A10009`, `A1000B` and `A1000D`.
5. **First RAM clear** (`0396`-`03A4`): 16,384 longwords from `FF0000`.
6. **Boot variables** (`03A8`-`0432`): magic `696E6974` ("init") at `FFFFFFE0`;
   `FE00=2`; `FE02=0` copied to `FF2C`; `FE3C=0x2710`; `FF28=0x98961C`;
   `FE06`-`FE10` all `0x20FF` (six-button pad enable pattern); twelve longs of
   `0x3C0000` at `FECC`; eight longs of `0x8CA0` at `FF00`; `FEFC=0x1A5E0`.
7. **Magic check and second clear** (`043A`-`0454`): if the magic is still
   "init" it clears 0x3F7F longwords from `FF0000`, i.e. all of work RAM except
   the `FFFE00`+ variables just written.
8. **Sound/level variables** (`0458`-`047A`): `EB16=2`, `EB22=0x1FF`,
   `EB44=0`, `EB42=0x7F`, `EA98=0`, `FE02=FF2C`.
9. **PAL detect** (`047C`-`0490`): reads VDP status bit 0 into `FFFFFF`
   (`is_pal`).
10. **VDP register shadow** (`049A`-`049E`): calls `004E5E` then `004E44`,
    which copy 19 words from `004E7E` to `FFEA44` and write them to `C00004`.
11. **Interrupt installation** (`04A2`-`04B0`): writes `jmp $0044B0` into
    `FFEA70`/`FFEA72` and puts `0043EA` in the vint callback at `FFEA8C`.
12. **Video, sound and mode** (`04B8`-`04D0`): calls `004CAC` (VRAM clear),
    `006350` (Z80 sound init), `004634` (plane fill); sets SR `2500`, clears
    `E6EA`, and writes `0050` to `FFEA00` (the initial game mode, section 3).
13. **One-shot setup call** (`04D6`-`04E8`): `006D56` (currently a lone `rts`)
    with `d0=0x10`, `d1=0x40`, `d2=0x20`, then falls through to the main loop.

The main loop starts at `04EC`: it reloads `a7` from `#FFFE00` (a clean stack
every frame), reads the mode word at `FFEA00`, indexes the longword table at
`003B24`, and calls the handler with `jsr (a1)` at `04FE`.  `0500` increments
`FFEA0C` (`frame_counter`) and `0504` calls `006490`, the sound-command pump and
vertical-blank wait; `0508` branches back to `04EC`.

## 3. The main loop and the game-mode dispatch (b)

**Mode variable.** `FFEA00` is a *byte offset* into the 24-entry longword table
at `003B24` (not an index): `move.w (FFEA00),d0; lea 003B24,a1; movea.l
(0,a1,d0.w),a1; jsr (a1)`.  Modes step by 4.  `006CAA` (`scene_advance`)
performs the transition: it clears `EF00` (0x100 bytes) and `E700` (0x200
bytes), resets `FFEA0C`, sets the decoder budget to 4, installs the vint
callback `0043EA`, executes `addq.w #4,FFEA00`, clears `FFEA02`, and copies six
words from `006D4A` to `FFEA2A` (`scene_parameters`).

**The table.** `003B24` has 24 entries; `003B84` (the next 448 entries) is the
object-routine table, so the jump-table recovery reports one 472-entry table
at `003B24` for the site `04FE`.  The mode table is only the first 24 rows:

| value | table slot | handler | role | evidence |
|---|---|---|---|---|
| `00`,`04` | `003B24`,`003B28` | `000528` | `rts` no-op | never executed in either movie |
| `08` | `003B2C` | `0076C6` | `scene_prepare` | level1 coverage (67 of 95 instructions) |
| `0C` | `003B30` | `007872` | `level_frame` (gameplay) | level1 coverage (19 of 42) |
| `10`-`34` | `003B34`-`003B58` | `000528` | unused | not executed |
| `38` | `003B5C` | `007870` | `rts` placeholder | not executed |
| `3C`,`40`,`44` | `003B60`-`003B68` | `000528` | unused | not executed |
| `48` | `003B6C` | `00BE9C` | scene/title sequence controller (guess) | not executed in either movie |
| `4C` | `003B70` | `00BF6E` | title/menu screen (guess) | level1 coverage (65 of 306) |
| `50` | `003B74` | `054990` | level/scene init | idle and level1 coverage (22 of 25) |
| `54` | `003B78` | `054A08` | front-end scene frame | idle and level1 coverage (5 of 5) |
| `58`,`5C` | `003B7C`,`003B80` | `000528` | unused | not executed |

What the handlers do (from the code):

- `054990` (`level_scene_init`, mode `50`): calls `006CAA` (which advances the
  mode to `54`), queues sound command `0xC3`, calls `006490`, fills the plane,
  calls `006D56`, clears `EF22/EF24/EF42/EF44`, sets `E70A=0x4000`,
  `E57D=4`, `E57E=0`, `FE03=0`, and then either returns or, when `E6EA` is
  negative, sets `E57D=2` and `EA02=2`.
- `054A08` (`level_scene_frame`, mode `54`): dispatches `FFEA02` through the
  five-entry table at `054A1A`:
  `0 -> 054B9A` (load scene), `1 -> 054CF2` (scene run/input), `2 -> 054A68`
  (scene-specific dispatch), `3 -> 054A2E`, `4 -> 054A34` (end scene).  The
  last one queues `0xC3`, installs the `0043EA` vint callback, calls `006490`
  and sets the mode to `08`.
- `0076C6` (`scene_prepare`, mode `08`): sets VDP register state, calls
  `006CAA` (advance `08 -> 0C`), fills the plane, runs the upload script at
  `042632`, calls `006A7E`, maps `FE02` through the byte table at `00783A` to
  `FE3B`, and sets `E5A2`/`E57D` for the next scene.
- `007872` (`level_frame`, mode `0C`): this is the interactive gameplay frame,
  not the front-end.  It has a pause check (`E57D==0C`, `FF2E`, Start), a
  music-toggle check (`E596`, commands `0xC4`/`0xC5`) and then the 18-entry
  branch table at `007930` indexed by `FFEA02` (section 4).
- `00BF6E` (mode `4C`, 1,354 bytes): reads Start (`EA3B` bit 7), compares
  `EA9A` with the table at `BF4E`, and jumps to `008182`/`008238` (camera and
  scroll code).  On Start it queues `0xC3`, sets `FFEA00=0x50` and writes
  `FF2C -> FE02`.  It is plausibly the title/level-select menu; it is not
  executed by the idle movie, so the "title screen" label is a guess.
- `00BE9C` (mode `48`, 214 bytes): calls `0076C6`, cycles `E57D`/`E5A2`
  through the tables at `BF4E`/`BF5E` by `FF2D`, calls `007B44`, and writes
  `FFFC00` to `a3`.  It is never executed by either recorded movie; treat it as
  an unused or later-scene path.

**Scene system below the mode.**  `FFE57D` (`scene_id`) selects the scene, and
`FFE5A2` (`scene_act`) the act.  The scene chain is the 18-byte table at
`054AB0`: `[1,2,3,FF,00,FE,0A,00,09,06,0F,FE,FF,FD,04,04,FE,04]`.  Values
`0..0x7F` are stored back into `E57D` by `054B8E` (the next scene), `0xFE` and
`0xFD` are special cases at `054B0A`/`054AC2`, and `0xFF` runs the end path
(`054A34`, mode `08`).  The table at `054CCE` maps `E57D` to a level data set
index stored in `FFE500`: `[0,1,2,3,4,5,5,5,6,7,8,9,9,5,5,5,5,5]`.

Frame samples (reference states, every 300 frames; `mode/sub/scene` are
`FFEA00`/`FFEA02`/`FFE57D`):

| movie | frame | mode | sub | scene | reading |
|---|---|---|---|---|---|
| idle | 300 | `54` | 1 | 4 | Sega/boot logo scene |
| idle | 600 | `54` | 0 | 0 | loading title scene |
| idle | 900, 1200 | `54` | 1 | 0 | title scene |
| idle | 1500-2700 | `54` | 1/0 | 1 | attract demo scene |
| level1 | 300 | `54` | 1 | 4 | boot logo scene |
| level1 | 600 | `54` | 0 | 0 | loading title scene |
| level1 | 900, 1200 | `54` | 1 | 3 | level-1 intro scene |
| level1 | 1500 onward | `0C` | 2 then 5 | 0 | interactive gameplay |

Scene ids 4 (logo), 0 (title), 1 (attract demo) and 3 (level 1 intro) are read
from this order and from the movie contents; the semantic labels are a guess.
`idle` never presses Start, so it stays in the front-end scenes; `level1` presses
Start four times and reaches mode `0C`.

## 4. The per-frame structure (c)

The game does not busy-wait in the main line.  One iteration is:

```
main loop 04EC
  -> mode handler (table 003B24)
       mode 0C: 007872
         -> phase handler from table 007930 (FFEA02)
         -> 007978 object pipeline
              -> 004EEA list 4
              -> 0087C6  (lists 2/0/3 + 11 records at FFC000)
              -> 004EEA list 8
              -> 0087FC  (cull and draw sort)
              -> 004FCA  (object scripts, budget FFE702)
              -> 054754  (scene-specific tail)
  -> 0500 increment FFEA0C
  -> 0504 call 006490
        -> pop sound command queue FFEA10/FFEA18 into FFE00A/B/C
        -> 006C60 wait for FFEA08 == 0, or resume a deferred decoder
  -> 0508 bra 04EC
```

The vertical interrupt at `004284` is the other half of the handshake:

1. `004284` tests `FFE5BC` bit 7; if set it takes the decoder save-and-defer
   path at `0042EA` (section 5).
2. Otherwise `0428A` increments `FFAE10` (`vint_counter`), masks interrupts
   (`2700`), saves `d0`-`d7`/`a0`-`a6`, decrements `FFEA0E`
   (`vint_countdown`), adds the PAL delay, and advances the two random seeds
   (`006580`, `0065B2`).
3. `0042C4` loads the callback pointer at `FFEA8C` and calls it.  At boot it is
   `0043EA`: that routine programs two VRAM DMAs from `FFF600`/`FFF500`, then
   tail-jumps to `004314`, which calls `0044F2` (`read_pads`), programs two
   more DMAs and returns.  `007B44` later installs `0044AE` (a lone `rts`) and
   `007944`/`007970` install `00D1C0`.
4. If the callback did not set `FFE5B4`, `0042D6` calls `0C8018`, the sound
   driver tick.
5. `0042DC` clears `FFEA08` (`decoder_budget`), restores registers, sets SR
   `2500` and `rte`s.

So "wait for vertical blank" is `006C6C`: it loops while `FFEA08` is nonzero and
the vint clears it at `0042DC`.  The same path is the deferred-decompressor
resume: if `FFE5BC` is set, `006C60` branches to `006C74`, restores `a0`-`a2`,
`d0`-`d3`/`d6` and the saved SR/PC, and `006C8E` jumps through `a3` back into
the Enigma decoder.

Order within one gameplay frame: mode handler -> phase handler -> object update
lists -> cull/draw sort -> scripts -> frame counter -> sound pump and vblank
wait.  The video port work for the frame is split between the vblank callback
(VRAM sprite/tile DMAs from `FFF600`/`FFF500`) and the next frame's object code
(the FFC000/FFA000 lists).

### Gameplay phase table at 007930

`007872` reads `FFEA02`, shifts it left twice and jumps through the 18-entry
branch table at `007930` (each slot is a four-byte `bra.w`; the slot itself is a
function entry):

| slot entry | body address | apparent role |
|---|---|---|
| `007934` | `00E43E` | level intro/phase 0; calls `005D3A`, `006490` |
| `007938` | `00E642` | level phase 1 |
| `00793C` | `00E978` | level phase 2 |
| `007940` | `007B44` | level start/load (largest handler, 279 instructions) |
| `007944` | `008182` | camera/scroll phase |
| `007948` | `008238` | camera/scroll phase (second entry) |
| `00794C` | `0079A4` | transition handler |
| `007950` | `007AA8` | transition handler |
| `007954` | `00EA02` | scene script |
| `007958` | `00E492` | scene script |
| `00795C` | `00E540` | scene script |
| `007960` | `00E5BA` | scene script |
| `007964` | `00EAD8` | scene script |
| `007968` | `00EAE6` | scene script |
| `00796C` | `00EC9C` | scene script |
| `007970` | `008182` | camera/scroll (same body as slot 4) |
| `007974` | `00F714` | scene script |
| `007978` | (itself) | object update pipeline; also called by `078FA` |

The body addresses are not separate function entries; they are bodies of the
slot functions, which is why the analysis reports them under the slot entries.
The role labels for slots 0-2 and 8-16 are guesses from their call clusters;
slot 3 (`007B44`) is certain enough: it clears the level arrays, decompresses
the level graphics (`004BBE`) and sets up the camera bounds.

## 5. Interrupt handlers (d)

| vector | address | handler |
|---|---|---|
| level 4, `000070` | `00FFEA70` | RAM trampoline (6 bytes: `jmp <FFEA72>`), default target `0044B0` (`rte`) |
| level 6, `000078` | `004284` | `vint_handler`: 144 bytes, 32 instructions |
| every other vector | `000200` | unused-vector spin |

The level-4 handler is installed by the boot code at `04A2`/`04A8` and can be
changed at run time by two tables:

- `05612C` (index `FFE57D`) writes `056174[offset]` to `FFEA72` and
  `05617C[offset]` to `FFEA8C`.
- `008F32` (index `8F50[FFE57D]`) writes the first long of the `8F78` row to
  `FFEA72` and the second to `FFEA8C`.

The resulting horizontal handlers, all in `db/entries.txt` as "hint handler via
FFEA70 trampoline":

| handler | installed by | what it does |
|---|---|---|
| `0044B0` | boot `04A8`, `06D08`, `08588`, `0BC10`, `0D4FA`, `0E150`, `0E4F0`, `0EA5A`, `0F1D8`, `619A4`, `61A0E`, `61AC2` | lone `rte` — ignore the interrupt |
| `06173E` | `05612C` table | writes VSRAM from `FFF024`, sets VDP reg `0A=FF` |
| `061982` | `61972` | counts `FFE6F0`; branches to `6198A` at zero, else `rte` |
| `0619F2` | `619B8` | VSRAM/scroll write from `FFF024`/`FFE6F2` |
| `061B96` | `61AEA` | counts `FFE6D6` toward `FFE6D8`; writes the VDP data port |
| `061BD0` | `61BAA` | continuation of `61B96` installed when the counter passes |
| `061C40` | `61C28` | count-up variant; VDP data/scroll ports |
| `061C64` | `61B42` | counts `FFE6D6` toward `FFE6D8` |
| `061C9E` | `61C78` | continuation of `61C64`; 58 bytes |
| `061D0E` | `61CF6` | continuation variant; 36 bytes |
| `00BDFA` | `BDF0` | sets VDP reg `0A=7` and installs `00BE14` |
| `00BE14` | `BE08` | increments `FFE68A` by 8 toward `FFE688`; writes VSRAM through command `40000010` |
| `00BE9A` | `BE8A` | lone `rte`, ends the `BDFA` effect |
| `00E142` | `0D3C8`, `0F258`, `11804`, `8F78` rows 1/7 | deferred upload from `FFFA00` to VRAM when `FFEA92` is set; restores `0044B0` |
| `00E1D2` | `8F78` row 2 | same deferred upload, table-selected only |
| `00E250` | `11646` | CRAM upload of the 8-long table at `00E3FE` (command `C0200000`) |
| `00E2A0` | `11758` | CRAM upload of the 16-long table at `00E37E` |
| `00E30E` | `1179E` | CRAM upload of the 24-long table at `00E3DE` |

Two corrections to older notes are worth recording:

- `00BDFA`/`00BE14` write VSRAM (`40000010`), not CRAM, so the "palette fade"
  description in docs/notes/ram_code.md is probably wrong.  The real CRAM
  uploaders are `00E250`, `00E2A0` and `00E30E`.
- `00E142` restores `0044B0` into `FFEA72` before returning, so it is a one-shot
  deferred upload, not a fade step.

The level-6 handler has a special save-and-defer path.  When `FFE5BC` bit 7 is
set, it copies the exception SR/PC to `FFE6CC`/`FFE6CE`, copies `d0`-`d3`/`d6`
and `a0`-`a2` to `FFE6C2`/`FFE6B6`, rewrites the stacked PC to `006C6C`, clears
`FFEA08` at the end, lowers the mask to 5 and `rte`s.  The main loop then lands
on the wait stub `006C6C`, which returns to `000508`; the decoder resumes later
through `006C74`/`006C8E`.  This is the mechanism docs/notes/lockstep.md
describes for the level-1 decompressor.

## 6. The object system (e)

### Memory

| range | size | content |
|---|---|---|
| `FFC000`-`FFC2BF` | 0x2C0 | 11 level records of 0x40 bytes; `004F20` walks them and `004ECA` dispatches their word at +0 through `003B84` |
| `FFC600`-`FFDFEF` | 0x19F0 | 83 object slots of 0x50 bytes; `005348` builds this pool |
| `FFDFF0`-`FFDFF9` | 10 | five list head words: `F0`, `F2`, `F4`, `F6`, `F8` |
| `FFDFFA` | 2 | free-list head; `00537A` pops, `0053D8` pushes |
| `FFA000`-`FFBFFF` | 0x2000 | 0x40 draw buckets of 0x80 bytes; `005324` appends an object word per bucket |
| `FFA400`-`FFA5FF` | 0x200 | expanded sprite/tile mapping buffer (`01430A`, `006E88`, `006ECA`) |
| `FFE940` | 0x100 | per-frame sprite list buffer (`00C8DE`, `00CA0A`) |

The 0x50-byte slot layout and the 0x40-byte level-record layout are different.
`005348` sets `FFDFFA = FFC600` and chains 83 slots: for each, the next pointer
is written at +0x46 and the address advances by 0x50.  `00537A` allocates from
`FFDFFA`, links the object into the list whose head word is at `(a1)`, and
clears +0, +0x16, +0x34 and +0x3F.  `0053D8` unlinks and returns the object to
the free list.  `0053B4` only unlinks (used when an object is moved between
lists).

### Dispatch

`004EEA` is the linked-list driver:

```
d0 = (a0)                  ; list head word
while d0 != 0:
    a0 = d0
    a1 = 003B84 + ((a0 -> +0 word) & 0x7FFC)
    jsr (a1)               ; object routine
    d0 = a0 -> +0x46
```

`004ECA` is the same dispatch for the 11 fixed records at `FFC000` (records of
0x40 bytes, d7 counts 0..10).  `004F20` (a dead routine in both movies, see
section 10) would first run the 11 records, then the five lists, then the
scripts.  The live path is `007978` -> `004EEA`/`0087C6` -> `0087FC` ->
`004FCA`.

`003B84` has 448 longword entries, `003B84`..`004283`.  The object word at +0
is a byte offset into it, masked with `0x7FFC`; 65 entries are `000528` (a
no-op).  The table ends exactly at the level-6 handler `004284`, which was the
bound used by the jump-table recovery.

### Fields (from the routines that read or write them)

| offset | size | meaning | evidence |
|---|---|---|---|
| +0x00 | 2 | routine offset into `003B84` (`& 0x7FFC`) | `004EEA`, `004ECA` |
| +0x02 | 1 | flags (build/update/draw/cull bits) | `00537A`, `0054A2`, `04166C` |
| +0x03 | 1 | mapping/frame index | `04248C` |
| +0x04 | 1 | sprite mapping index | `04245C` |
| +0x05 | 1 | draw-layer bucket 0..0x3F | `005324` |
| +0x06 | 2 | animation/script id | `005176`, `01BE26` |
| +0x08 | 4 | animation/mapping table pointer | `012A70`, `01E55A` |
| +0x0A | 6 | VDP sprite attribute (tile/size/flip) | `04248C` |
| +0x0E | 2 | tile base / sprite attribute word | `0058EE`, `01BE2C` |
| +0x10 | 2 | sprite width/height word A | `04245C` |
| +0x12 | 2 | sprite width/height word B | `04245C` |
| +0x16 | 1 | state/substate (usually `addq.b #4`) | `00537A`, `0057F8E` |
| +0x1C | 2 | velocity x (8.8 fixed) | `0053FC`, `006FAC` |
| +0x1E | 2 | velocity y (8.8 fixed) | `0053FC`, `006FAC` |
| +0x20 | 4 | position x (24.8 fixed) | `0053FC`, `0070C4` |
| +0x24 | 4 | position y (24.8 fixed) | `0053FC`, `0070C4` |
| +0x28 | 4 | x motion delta (`0070C4`) or screen x bound (`0058C6`); two views, not forced | `0070C4`, `0058C6` |
| +0x2A | 2 | screen y bound (read-only view) | `0058C6` |
| +0x2C | 4 | y motion delta | `0070C4` |
| +0x34 | 2 | collision/state flags | `04166C`, `01C104` |
| +0x3A | 2 | sprite record index | `04248C` |
| +0x3E | 1 | timer | `042026` |
| +0x3F | 1 | layer/phase counter | `00537A`, `04175A` |
| +0x40 | 2 | draw-list link | `057FAE` |
| +0x42 | 2 | sprite/VRAM attribute word | `00831C` |
| +0x43 | 1 | variant byte | `01E566` |
| +0x44 | 2 | second draw-list link | `057FB6` |
| +0x46 | 2 | next object in list | `00537A`, `0053D8`, `004EEA` |
| +0x48 | 2 | previous object in list | `00537A`, `0053D8` |
| +0x4E | 1 | level flag byte | `04166C` |

These offsets are the common set visible across many routines, not a complete
struct.  The playfield/level records at `FFC000` use a different layout:
`041E68` reads the record counter at +4, the terrain byte at +0x35, the flag at
+2 and the position at +0x20/+0x24.

### Core routines

| address | proposed role |
|---|---|
| `004EEA` | run one linked list |
| `004ECA` | run the 11 fixed records |
| `004FCA` | object script runner (budget `FFE702`) |
| `005050` | object script step (flags +2, index +3, table +8) |
| `00515A` | clear the 0x2000-byte object area |
| `005176` | animation frame update (`(6,a0)` table, `(C,a0)`/`(D,a0)` counters) |
| `005324` | append to the `FFA000` draw bucket |
| `005348` | build the 83-slot pool |
| `00537A` | allocate and link |
| `0053B4` | unlink |
| `0053D8` | free |
| `0053FC` | x/y integration of velocity |
| `005416` | cull test |
| `0054A2` | draw-order/cull sort |
| `0087C6` | update groups |
| `0087FC` | draw/cull phase |
| `007978` | per-frame pipeline |

## 7. Other subsystems (f)

### 7.1 Video, VDP and DMA queue

Addresses: `0045BE`, `004608`, `00460A`, `004634`, `0048B6`, `0048B8`,
`004916`, `004CAC`, `004D10`, `004E44`, `004E5E`, `005A30`, `006C90`,
`006D58`, `006D7E`, `006E3A`, `006E88`, `006ECA`, `042626`, `04266A`.

- `004608`/`00460A` write a VDP command word to `(a6)` (`C00004`); `006C90` is
  the script interpreter that takes a list of count/command/tilemap triples.
- `0048B8` is the rectangle filler: it builds a VRAM command from `d0`/`d2`
  and writes `d1` through `C00000`; `0048B6` is its zero-colour entry, and
  `004634` fills a plane with an incrementing colour index.
- `004916` runs the tile-map span decoder at `0049CC` and uploads the map.
- `005A30` expands a character list through the table at `0059B0` and writes
  tiles to `C00000`.
- `0043EA` and `004314` are the vblank DMA chain: four uploads from
  `FFF600`/`FFF500`/`FFEF00` and the pad read.  `004D10` builds the VDP command
  long; `006D58` builds the `0x9400`/`0x9600`/`0x9700` DMA register words.
- `042626` runs a fixed upload script at `042632`; `04266A` selects one from
  the `04268C` table by `E57D`.

Confidence high: every routine writes or builds a VDP port command.

### 7.2 Sprite list builder

Addresses: `00C8DE`-`00CD7C` and `04245C`, `04248C`.

`00C8DE` reads `FFE67C`/`FFE67D` and calls `00CD4C` to append entries to the
sprite list at `FFE940`; `00CD7C` builds the VDP DMA/attribute words from
`004D10`.  `04245C` sets the sprite mapping words at +0x10/+0x12 and `04248C`
builds the attribute long at +0xA from the record index at +0x3A.  None of the
`00C8DE` group is executed by the two movies; it is part of the sprite path for
other scenes.

### 7.3 Collision and terrain

Addresses: `04166C`-`042194`.

`04166C` is called by 520 object functions.  It tests the object's routine word,
the global flags at `FFAEB6`, the level record at `FFC000` and then calls
`041B4A`, `042026`, `041E68` or `04175A` depending on flags.  `04175A` indexes
the slope/terrain tables at `0417E4`/`041874` by the record byte at `(a1)+0x35`
and dispatches through the branch table at `04179C`.  `041E68` reads the level
record's terrain byte, indexes `001F38A`, and calls `041F34`; `042026` snaps to
the floor.  The role "player/terrain collision" is high confidence for the
cluster, but the exact player-vs-generic split is not proven.

### 7.4 Level loading and decompression

- `004BBE` is the Enigma LZSS decoder (documented and tested in
  docs/notes/data_formats.md).  `004C3E` is its resumable copy and `004C24`
  saves a context for the level-6 handler.
- `008A82` decompresses `008A96` to `FF9000` with `004BBE` and jumps to the
  RAM block; the block is translated as `fn_FF9000` (`db/ramcode.txt`).
- `054EB2` and `054F5E`/`054F84`/`054FEA`/`05518E` load level graphics and
  tile maps; `054F5E`/`054F84` use the 8-byte records at `00064000`.
- `007B44` clears the level arrays, loads the graphics and sets the camera
  bounds.
- `00E6AA`/`00E754`/`00E8D4`/`00E958`/`00EA1C`/`00EC22`/`00F40E` are the
  level-1 scene scripts that call the object pipeline.

Confidence high for the decoder and the RAM block; medium for the individual
level loaders (their exact staging buffers are not all named yet).

### 7.5 Palette and CRAM uploads

- `00E250` uploads 8 longwords from `00E3FE` to CRAM (`C0200000`).
- `00E2A0` uploads 16 longwords from `00E37E`.
- `00E30E` uploads 24 longwords from `00E3DE`.
- `00E142`/`00E1D2` upload the `FFFA00` buffer to VRAM when `FFEA92` is set.

These are H-interrupt handlers, so the upload happens during active display;
`FFEA92`/`FFFA00` are the handshake and buffer.  `00BDFA`/`00BE14` are a
VSRAM scroll effect, not CRAM (see section 5).

### 7.6 HUD and text

`0058EE` (`text_object_spawn`) allocates a text object of type `0x1FC`, stores
the string pointer at +8 and the tile base at +0xE.  `005D3A` renders a string
to VRAM through the glyph table at `005DA0` and the command from `004D10`.
`005BAC` queues a text request; `006094` is a fade/transition loop that clears
the scroll buffers.  `0058C6` (`object_on_screen_test`) is used by the HUD and
object culling.  Confidence medium: the string object and glyph path are clear,
but the exact HUD layout is not decoded.

### 7.7 Sound

Two layers:

1. **68000-side control** (`006350`-`0064DA`): `006350` resets the Z80
   (`006402`), clears Z80 RAM (`0064DA`), calls `0C8014` and clears the
   command queue.  `0063C4`/`0063D2`/`0063F8` acquire and release the Z80 bus.
   `006474` appends a byte to the 8-byte queue at `FFEA10`; `006490` pops one
   byte per main-loop pass into `FFE00A`/`FFE00B`/`FFE00C` while holding the
   bus.  `FFE00A` is read as a longword by `0C8ECA` at `(0xA,a6)` with
   `a6 = 0x00FFE000`; the three bytes are the command mailbox.
2. **68000 sound driver** (`0C8000`-`0C9FFF`): 112 functions in 8.2 KiB.  The
   three entry stubs are `0C8014` (upload), `0C8018` (tick) and `0C801C`
   (third command).  `0C8018` branches to the tick at `0C867E`, which loads
   `a6 = [0C8010] = 0x00FFE000`, runs `0C9A00`/`0C9608`/`0C9474`/`0C8816`/
   `0C8E42`/`0C86EE`, and reads `FFFFFF` (PAL) for a tempo split.  `0C979A`
   uploads the 5,723-byte driver image from `0CC599`/`0CC875` to Z80 RAM
   `A00000`/`A002DC`; `0C9702` writes the mailbox bytes at `A01FEA`/`A01FF4`/
   `A01FFE`; `0C998C`/`0C99B2` are the YM2612 register writes (busy bit on
   `A04000`), and `0C99D0` waits for the Z80 bus.
   `0C8F1C` is the 1,336-byte command dispatcher; `0C8ECA` consumes the
   `FFE00A` mailbox.

Confidence high for the interface and the module boundary; medium for the
individual sequencer routines (their role is inferred from the call order).

### 7.8 Maths and random

`006580` and `0065B2` are the two 32-bit LCGs (seeds `FFEA22`/`FFEA26`).
`0065D8` multiplies the 256-word table at `006632` by a scale byte at
`(0x2F,a0)`; `00661E` returns the sine/cosine pair at index `d0` and `d0+0x80`.
This is a signed sine table, used by object movement.

### 7.9 Controller reading

`0044B2` clocks the 8-byte sequence at `0044EA` into `A10003` to identify a
6-button pad; `0044F2` reads both ports in the vblank callback and stores the
held/pressed bytes at `FFEA3A`/`FFEA3C`/`FFEA3D` and `FFEA3E`/`FFEA40`/
`FFEA41`; `00450A` is the per-port TH-toggle reader; `00454E` decodes the extra
buttons through the `004568` table.  Gameplay tests `FFEA3A`/`FFEA3B`.

### 7.10 Scene/front-end

`006C60`/`006C6C`/`006C74` (vblank wait and decoder resume), `006CAA` (advance
mode), `0076C6` (prepare), `007870`/`007872` (mode 0x38/0x0C), `007930` (phase
table), `007978` (object pipeline), `00BE9C`/`00BF6E` (menu guesses),
`00C01E` (sound cue dispatch), `00D1C0` (vblank scroll callback), and the
`006A7E`/`006A92`/`006AD4`/`006B60`/`006BEC` group (title/menu scripts, guessed).

### 7.11 Gameplay object banks

`010000`-`0548E7` is the object/gameplay code bank.  It contains the 448
object routines from `003B84` and their callees.  Only a small part runs in the
two movies:

| range | functions | executed in level1 | note |
|---|---|---|---|
| `010000`-`017FFF` | 417 | 124 | level-1 objects, some executed |
| `018000`-`01FFFF` | 239 | 50 | objects, some executed |
| `020000`-`02FFFF` | 1,149 | 117 | objects, some executed |
| `030000`-`03FFFF` | 1,109 | 0 | cold |
| `040000`-`04FFFF` | 1,053 | 37 | mostly cold; `04166C` collision is here |
| `050000`-`0548E7` | 215 | 0 | cold |

The cold ranges are not dead: they are reached through object tables for
levels/scenes the two movies never play.  Naming them by role needs a run of
another level or reading the object spawn tables; this note only delimits them.

## 8. Subsystem table (g)

Byte counts are the sum of each function's size; shared tails are counted once
per containing function (the unique total is 311,540 bytes).  "Exec" is
idle/level1 functions with at least one covered instruction.

| subsystem | address range(s) | funcs | bytes | leaves | exec | confidence | evidence |
|---|---|---|---|---|---|---|---|
| `boot` | `000200`-`000526` | 3 | 728 | 0 | 2/2 | high | reset vector `000004`, `000206` init, `0004EC` loop |
| `irq` | `004284`-`0044B0`, `00D1C0` | 8 | 1374 | 4 | 6/7 | high | vectors `0070`/`0078`, `FFEA8C` callback, `FFEA70` |
| `input` | `0044B2`-`004568` | 4 | 182 | 1 | 4/4 | high | `A10003`/`A10005`, `FFEA3A`-`FFEA41` |
| `hint` | `00BDFA`-`00BE9A`, `00E142`-`00E30E`, `06173E`-`061D32` | 17 | 1272 | 12 | 1/1 | high | 17 `hint handler via FFEA70` db entries, tables `056150`/`08F50` |
| `video` | `0045BE`-`004E5E`, `005A30`, `006C90`, `006D58`-`006ECA`, `042626`/`04266A` | 68 | 1574 | 8 | 16/62 | high | VDP ports `C00000`/`C00004`, DMA `9400`/`9600`/`9700` |
| `decompress` | `0049CC`-`004CA6` | 10 | 264 | 6 | 6/10 | high | `004BBE` 29 callers; docs/notes/data_formats.md |
| `object` | `004ECA`-`0054A2` | 31 | 3162 | 19 | 11/23 | high | `003B84` dispatch, `FFC600` pool, `FFDFFA` free list |
| `sprite` | `00C8DE`-`00CD7C`, `04245C`-`04248C` | 26 | 890 | 1 | 0/1 | high | `FFE940` list, VDP attribute build |
| `collision` | `04166C`-`042194` | 8 | 1580 | 3 | 0/6 | high | `FFC000` records, `01F38A` terrain table, 520 callers |
| `level` | `0058EE`-`0062FFF`, `0548E8`-`054A08`, `006A1A`-`008FE8` | 460 | 35372 | 128 | 155/166 | medium | mode `50`/`54`, `054A68`, `007B44`, `008A82` |
| `scene` | `000528`, `006A7E`-`006BEC`, `006C60`-`006CAA`, `0076C6`-`007AA8`, `00BE9C`-`00C01E` | 34 | 10910 | 8 | 4/17 | medium | `FFEA00` table `003B24`, mode transitions |
| `hud` | `0058C6`, `005D3A`, `006094`-`006110` | 3 | 266 | 1 | 0/0 | medium | text object `01FC`, glyph table `005DA0` |
| `sound` | `006350`-`0064DA`, `0C8000`-`0C9FFF` | 121 | 8564 | 49 | 88/91 | high | Z80 bus, `FFE00A`, `0C8F1C`, YM ports `A04000` |
| `math` | `006580`-`006632` | 4 | 178 | 4 | 3/4 | high | sine table `006632`, LCG seeds `FFEA22`/`FFEA26` |
| `ramcode` | `FF9000` | 1 | 274 | 1 | 0/0 | high | `db/ramcode.txt`, `008A82` |
| `gameplay_a` | `009054`-`00BAD6` | 141 | 10562 | 15 | 0/6 | low | level object spawn scripts; `008FE8` calls them |
| `gameplay_b` | `01034C`-`018004` | 417 | 27704 | 160 | 40/124 | low | object code bank |
| `gameplay_c` | `01800E`-`01FFFE` | 239 | 35422 | 49 | 0/50 | low | object code bank |
| `gameplay_d` | `02001C`-`03005C` | 1149 | 129610 | 131 | 0/117 | low | object code bank |
| `gameplay_e` | `0300C8`-`03FF84` | 1109 | 94592 | 149 | 0/0 | low | object code bank, cold |
| `gameplay_f` | `040128`-`0500A6` | 1053 | 78990 | 169 | 0/37 | low | object code bank, mostly cold |
| `gameplay_g` | `0500EA`-`0548E8` | 215 | 18242 | 39 | 0/0 | low | object code bank, cold |
| `gameplay_h` | `00E8A2`-`00E8C2` | 6 | 54 | 3 | 0/3 | low | six 2-instruction stubs |
| `gameplay_i` | `00F9AE`-`00FEA2` | 18 | 1860 | 1 | 0/0 | low | object state routines, cold |

The 5,145 rows of `db/subsystems.txt` are exactly these tags.

## 9. Coverage picture

`idle` executes 336 functions; `level1` executes 731.  The executed sets are
dominated by the boot, vblank, level-1 scene, level engine, sound module and the
level-1 object bank.  Whole 4 KiB blocks that have no executed function:
`030000`-`03FFFF` (0 of 1,109), `050000`-`0548E8` (0 of 215), and most of
`010000`-`017FFF` (293 of 417 not executed).  This is the clearest split
between the "hot" code a worker can verify against the movies and the "cold"
code that needs a new movie or a static reading of the spawn tables.

The idle and level1 coverage files agree with the notes: coverage of
`006C6C` is nonzero in both movies (the decoder wait stub), `004C3E`-`004CA6`
is covered in level1 (the deferred decoder), and the four unresolved indirect
sites (`0127FC`, `02DE64`, `03467C`, `038894`) are not needed by either movie.

## 10. Dead code, artefacts and uncertainties

1. **`004F1E` is dead code.**  It is a complete object-update driver (clear the
   lists, run the 11 records, run the five lists, run the scripts) but it is not
   a function entry and has zero coverage in both movies.  It is the
   immediately-following bytes after `004EEA`'s `rts`; the live driver is
   `007978`.  Treat it as a leftover version, not as a lead.
2. **`0557B2` has no static edge.**  It is the continuation of the byte-code
   dispatcher at `0557A4`, materialised only by `pea 000557B2`/`rts`.  It is
   correctly a database entry and is in the unreachable class for the static
   graph.
3. **`000200` is the unused-vector stub.**  It is not dead; it runs only if an
   unused interrupt fires.  The static roots do not include those vectors.
4. **`j 004982 -> 004284` is an interrupt artefact.**  The site is `jmp (a3)`
   (a return jump); the reference hook recorded the vblank vector when the
   interrupt was taken at the transfer.  The callgraph drops indirect edges
   whose target is a vector entry.
5. **The mode table is 24 entries, not 472.**  `003B24` is immediately followed
   by the 448-entry object-routine table at `003B84`; the recovered table
   covers both.  The `004FE` site only indexes 0..0x5C.
6. **Byte sums double-count shared tails.**  The translator emits a shared tail
   in each containing function (10,593 duplicated instruction starts), so the
   sum of per-function sizes is 463,626 while the unique code is 311,540.
7. **Mode and scene semantics are partly guesses.**  The labels for modes
   `48`/`4C` and for scene ids 0/1/3/4 come from execution order, the movie
   contents and the tables, not from art or a level-name table.  The 300-frame
   state sampling can miss short modes.
8. **The `00BDFA`/`00BE14` "palette fade" in docs/notes/ram_code.md is
   probably a VSRAM scroll effect.**  The handler writes command `40000010`
   and VSRAM, not CRAM.  The real CRAM uploads are `00E250`/`00E2A0`/`00E30E`.
9. **`006474`/`006490` are sound-command routines, not input.**  The existing
   db/names entries call them `input_queue_push`/`frame_step` and describe an
   input mailbox; the code queues bytes with `006474`, pumps them into
   `FFE00A` with `006490`, and `0C8ECA` reads `FFE00A` as the sound mailbox.
   The player pad is read in the vblank path (`0044F2`/`00450A`) into
   `FFEA3A`/`FFEA3E`.
10. **`FFAEB6` is written as a 32-bit word by hundreds of object routines.**
    `0x4166C` tests its bytes +1..+3.  It is a global object/level flag word,
    not a counter; the exact bit meanings are not decoded.
11. **Unresolved indirect sites.**  `0127FC`, `02DE64`, `03467C`, `038894`
    remain static unknowns; they are not reached by either movie.
12. **The 0x50-byte slot layout is inferred from accesses, not from a
    declaration.**  Some fields (+0x28, +0x2C, +0x40, +0x42, +0x44) have only
    two or three users and could be different views of the same scratch.

## 11. Suggested names

These are proposals, not database writes; another worker owns `db/names/`.
Addresses are existing function entries.  Existing good names
(`reset_init`, `vint_handler`, `decompressor_run`, `z80_sound_init`, ...) are
omitted.  For `006474`/`006490` the proposal is a rename: the existing
`input_queue_push`/`frame_step` names describe the wrong subsystem (section 10).

### Functions (133)

| address | proposed name | evidence |
|---|---|---|
| `004314` | `vint_dma_pads` | 004314: 0x43EA branches here; reads both pad ports via 0x44F2 and programs two 256/16-long DMA uploads |
| `0044AE` | `vint_callback_rts` | 0044AE: rts stub installed at FFEA8C by 0x7B44 and 0x54A34 |
| `0044B0` | `hint_default_rte` | 0044B0: installed at FFEA72 by 0x4A8; the level-4 vector FFEA70 jumps here; a lone rte |
| `0044B2` | `pad_port_detect_6button` | 0044B2: 0x206 calls it; clocks the 8-byte table at 0x44EA into A10003 to identify a 6-button pad |
| `00454E` | `pad_decode_extra_buttons` | 00454E: 0x450A calls it; indexes the 0x4568 table with FFEA FE01 and merges the extra buttons into d1 |
| `0045BE` | `vram_clear_planes` | 0045BE: 0x6D40 calls it; fills VRAM C000/E000 with 0x1000 bytes and clears the FFF600 and FFF500 buffers |
| `004608` | `vdp_set_vram_address_tiles` | 004608: 0x6C98 calls it from upload scripts; d0 is a tile index (shifted by 5) and the command is written to (a6) |
| `00460A` | `vdp_set_vram_address_word` | 00460A: 0x6D14 calls it; builds a VDP write command from d0 without the tile shift |
| `004634` | `vdp_fill_plane_pattern` | 004634: 0x206/0x76C6/0x54A08 call it; fills a 0x20-line plane with an incrementing colour index |
| `004916` | `tilemap_span_upload` | 004916: 0x6CA0 calls it; runs the 0x49CC span decoder into FFFF FA00 and uploads the map |
| `0049CC` | `span_decompress` | 0049CC: 0x4916/0x6CA0 call it; expands the tile-index span format (0xFF terminator) to (a1) |
| `004A4E` | `bitfield_extract_a` | 004A4E: 0x4916 calls it; extracts a bit field from two bytes (0x4A58/0x4A68/0x4A6C are siblings) |
| `004A58` | `bitfield_extract_b` | 004A58: helper used by 0x4916 to unpack tile-map header bits |
| `004A68` | `bitfield_extract_c` | 004A68: helper used by 0x4916 to unpack tile-map header bits |
| `004A6C` | `bitfield_extract_d` | 004A6C: 0x4966/0x4990 call it; extracts a field and returns it in d0 |
| `004C3E` | `decompressor_resume` | 004C3E: the saved PC from 0x4C24; the level-6 handler resumes it through jmp (a3) at 0x6C8E |
| `004C90` | `vdp_upload_script_run` | 004C90: 0x6C90/0x42626/0x4266A jump here; runs a VDP command/tilemap script from (a1) |
| `004D10` | `vdp_vram_command` | 004D10: builders at 0x6D58/0xCD8C call it; d0 -> VDP VRAM write command with the 0x4000 bit |
| `004ECA` | `object_slot_run` | 004ECA: 0x87D8 calls it for the 11 records at FFC000; (a0)+0 is the routine offset into 0x3B84 |
| `004EEA` | `object_list_run` | 004EEA: 0x7944 etc. call it; walks a list head and calls each object routine through 0x3B84 |
| `004FCA` | `object_script_run` | 004FCA: 0x7990/0xE8EC call it; runs object scripts with the budget at FFE702 |
| `005050` | `object_script_step` | 005050: 0x4FCA/0x548E8 call it; interprets the per-object byte stream (flags +2, index +3, table +8) |
| `00515A` | `object_tables_clear` | 00515A: 0x6CAA/0x7B44/0x54B9A call it; clears 0x2000 bytes at FFC000 |
| `005176` | `object_anim_update` | 005176: 815 callers; indexes the animation table at (a1)+(6,a0) and advances (0xC,a0)/(0xD,a0) |
| `005324` | `object_draw_list_add` | 005324: 1700+ tail callers; indexes FFA000 by (5,a0) and appends the object to a 0x40-entry bucket |
| `005348` | `object_pool_init` | 005348: 0x54A1A/0x7B44 call it; builds 83 free objects of 0x50 bytes at FFC600 and sets FFDFFA |
| `00537A` | `object_alloc` | 00537A: 355 callers; pops FFDFFA, links into the list at (a1), clears +0x16/+0x34/+0x3F |
| `0053B4` | `object_unlink` | 0053B4: 531 callers; removes a6 from its +0x46/+0x48 list |
| `0053D8` | `object_free` | 0053D8: 50 callers; unlinks an object and pushes it on the FFDFFA free list |
| `0053FC` | `object_integrate_velocity` | 0053FC: 741 callers; x += vx<<8 at +0x20, y += vy<<8 at +0x24 |
| `005416` | `object_cull_screen` | 005416: 0x87FC calls it; tests FF AE DE and the object position against the view |
| `0054A2` | `object_draw_sort_list` | 0054A2: 0x87FC calls it; walks a list, tests +2 flags and +0x20/+0x24 bounds, and rebuilds the draw order |
| `0058C6` | `object_on_screen_test` | 0058C6: 123 callers; returns d0=0 when +0x28/+0x2A are inside the 0x60..0x1E0/0x180 view |
| `0058EE` | `text_object_spawn` | 0058EE: 20 callers; allocates an object (type 0x1FC) with the string at +8 and tile base at +0xE |
| `005A30` | `vram_upload_tiles` | 005A30: 0x7E64/0x7EA4 call it; expands a tile list through the 0x59B0 character map to C00000 |
| `005BAC` | `text_draw_request` | 005BAC: 10 callers; queues a text string for 0x5D3A and sets the VRAM base in FFEA34 |
| `005D3A` | `text_render_to_vram` | 005D3A: 0x5BAC calls it; converts characters through 0x5DA0 and writes glyph indices to C00000 |
| `005FA2` | `screen_fade_out` | 005FA2: 0x7872/0x54A68 call it; loops 0x61CA/0x6258/0x6490 while FFEA1A counts down |
| `006094` | `screen_fade_in` | 006094: called from the scene fade path; clears the scroll buffers, runs 0x6286/0x629A and waits on FFEA1A |
| `00616A` | `scene_sound_cue_a` | 00616A: 0x8182 calls it when the scene table byte is nonzero; writes a sound command |
| `0061CA` | `scroll_buffer_shift` | 0061CA: 0x5FA2 calls it; shifts the 0x40-long buffers at FFEF00/FFEF80 |
| `006258` | `scroll_buffer_merge` | 006258: 0x5FA2 calls it; merges FFEF80 into FFEF00 with the roxl bit stream at FFE70E |
| `006286` | `scroll_buffer_clear` | 006286: 0x5FA2/0x6094 call it; copies FFEF00 to FFEF80 and clears FFEF00 |
| `00629A` | `scroll_buffer_clear_b` | 00629A: 0x6094 calls it; second half of the scroll-buffer reset |
| `0063D2` | `z80_bus_request` | 0063D2: 0x6490/0x6C? call it; writes 0x100 to A11100 and polls bit 0 |
| `006474` | `sound_command_push` | 006474: 380 callers; appends a byte to the 8-byte queue at FFEA10 and bumps FFEA18 |
| `006490` | `sound_command_pump` | 006490: 0x508 calls it every main loop; pops one queue byte into FFE00A/B/C and then waits for the V-int |
| `0065D8` | `sine_scaled` | 0065D8: 2 callers; multiplies the 0x6632 sine table by the byte at (0x2F,a0) |
| `00661E` | `sine_cosine_pair` | 00661E: 87 callers; returns the 0x6632 table entries at d0 and d0+0x80 (sine/cosine) |
| `006A1A` | `score_add` | 006A1A: 11 callers; adds d0*100 to FFE574 with a cap of 0x98961C and awards extra lives |
| `006A60` | `extra_life_award` | 006A60: 0x6A1A calls it; bumps FFE578 up to 0x63 and queues sound command 0x26 |
| `006A7E` | `score_flags_set` | 006A7E: 0x76C6/0x54A22 call it; sets FFE579/57A/57B |
| `006A92` | `title_script_a` | 006A92: level-1 scene code calls it; runs a title/menu script from the 0x6A.. group (role is a guess) |
| `006AD4` | `title_script_b` | 006AD4: second title/menu script step used by the 0x6A.. group |
| `006B60` | `title_script_c` | 006B60: title/menu VDP setup used by the 0x6A.. group |
| `006BEC` | `title_script_d` | 006BEC: title/menu frame step used by the 0x6A.. group |
| `006CAA` | `scene_advance` | 006CAA: 0x6CAA clears EF00/E700, sets the decoder budget, adds 4 to FFEA00 and loads six words from 0x6D4A |
| `006D58` | `vdp_dma_command_build` | 006D58: 16 callers; turns d0 into the 0x9400/0x9600/0x9700 DMA register words in (a1) |
| `006D7E` | `tilemap_write_row` | 006D7E: 9 callers; copies a tile row from (a2) into the buffer based at d5-0x5C00 |
| `006E3A` | `tilemap_lookup` | 006E3A: 0x6D7E calls it; resolves a tile row address in the level map |
| `006E88` | `tilemap_mark_rect` | 006E88: 12 callers; sets bits in the FFFA400 mapping buffer for a rectangle |
| `006ECA` | `tilemap_mark_rect_v` | 006ECA: 13 callers; vertical variant of 0x6E88 in the FFFA400 buffer |
| `006FAC` | `object_terrain_probe` | 006FAC: 13 callers; builds the 0x100000 mask words for object x/y terrain probes |
| `0070C4` | `object_apply_bounds` | 0070C4: 35 callers; integrates +0x20/+0x24 with +0x28/+0x2C and clamps to +0/+4/+8/+C |
| `007140` | `object_tile_collide_x` | 007140: 41 callers; tests the tile under the object and calls 0x71B2 |
| `0071B2` | `object_tile_collide_y` | 0071B2: 0x7140 calls it; builds the tile address and tests the collision byte |
| `007384` | `sprite_buffer_flush` | 007384: 4 callers; flushes FFF100/FFF202 sprite buffers to C00000 |
| `0073B6` | `sprite_buffer_flush_rows` | 0073B6: 0x7384 calls it; writes 0x20-long rows to the VDP data port |
| `0076C6` | `scene_prepare` | 0076C6: scene mode 0x08; sets VDP regs, calls 0x6CAA, fills the plane and loads FE02/E57D state |
| `007870` | `mode_rts` | 007870: mode 0x38; a lone rts placeholder |
| `007872` | `level_frame` | 007872: scene mode 0x0C; handles pause, sound and the 18-entry EA02 phase table at 0x7930 |
| `007978` | `object_frame_pipeline` | 007978: called by 0x7872 and slot 17; runs 0x4EEA/0x87C6/0x87FC/0x4FCA and 0x54754 |
| `007B44` | `level_start` | 007B44: phase 3; sets the vint callback 0x44AE, clears the level arrays and decompresses the level graphics |
| `0087C6` | `object_update_groups` | 0087C6: 7 callers; updates lists F2/F0/F6 and the 11 FFC000 object slots |
| `0087FC` | `object_draw_phase` | 0087FC: 7 callers; culls and sorts the draw lists via 0x5416/0x54A2 |
| `008836` | `level_graphics_load_a` | 008836: 2 callers; loads the level graphics script for the current scene |
| `008854` | `level_graphics_load_b` | 008854: 2 callers; variant of 0x8836 with a different source table |
| `00889E` | `level_graphics_init` | 00889E: 0x7B44 calls it; initialises the level graphics buffers |
| `0088B6` | `level_palette_load` | 0088B6: 3 callers; loads the scene palette into the staging buffer |
| `00890C` | `level_objects_spawn` | 00890C: 10 callers; spawns the per-scene object set through 0x537A |
| `008A82` | `level_ramcode_load` | 008A82: 3 callers; loads 0x8A96 to FF9000 with 0x4BBE and jumps to the RAM block |
| `008ECE` | `level_setup_a` | 008ECE: 2 callers; level-1 setup helper around the FF9000 block |
| `008F32` | `hint_table_install` | 008F32: 2 callers; installs the H-int handler pair from table 0x8F78 |
| `008FE8` | `level_object_spawn_scripts` | 008FE8: 0x7B44 calls it; calls the 0x90xx spawn routines for the current level |
| `01430A` | `sprite_mapping_expand` | 01430A: 6 callers; expands the 0x188796 mapping table into FFFA400 |
| `04166C` | `object_collision_update` | 04166C: 520 callers; tests FFC000 level data, FF AEB6 flags and terrain for an object |
| `04175A` | `terrain_slope_dispatch` | 04175A: 0x4166C calls it; indexes 0x417E4/0x41874 by the terrain byte at (a1)+0x35 |
| `041B4A` | `collision_probe_a` | 041B4A: 0x4166C calls it; clears bit 0 of +0x34 and calls 0x41EF2 |
| `041E68` | `terrain_tile_lookup` | 041E68: 15 callers; reads the FFC000 level record and indexes the 0x1F38A table |
| `041F34` | `terrain_collision_test` | 041F34: 0x41E68 calls it; tests a tile at the computed position |
| `042026` | `floor_snap` | 042026: 0x4166C calls it; tests +0x1E and +0x16 to snap an object to the floor |
| `04245C` | `object_sprite_map_set` | 04245C: 737 callers; loads two words from (a1)+(4,a0)*4 into +0x12/+0x10 into +0x12/+0x10 |
| `04248C` | `object_sprite_attr_set` | 04248C: 484 callers; builds the sprite attribute long at +0xA from (3,a0) and the record at +0x3A |
| `042626` | `vdp_script_run_static` | 042626: 0x76C6 calls it; runs the fixed upload script at 0x42632 |
| `04266A` | `vdp_script_run_scene` | 04266A: 0x7B44 calls it; selects an upload script from 0x4268C by E57D |
| `0C8014` | `sound_entry_upload` | 0C8014: sound command 0 entry; bra to the driver upload at 0xC979A |
| `0C8018` | `sound_entry_tick` | 0C8018: sound command 1 entry; bra to the driver tick at 0xC867E |
| `0C8ECA` | `sound_mailbox_consume` | 0C8ECA: reads FFE00A (a6=0xFFE000 + 0xA) and consumes a 4-byte command |
| `0C8F1C` | `sound_command_dispatch` | 0C8F1C: large command dispatcher; compares command bytes 0x7B/0x59/0x8C and indexes 0xC852A |
| `0C9702` | `z80_mailbox_init` | 0C9702: 7 callers; writes 0x80 and zeros into Z80 RAM A01FEA/1FF4/1FFE |
| `0C998C` | `ym2612_write_bank0` | 0C998C: 6 callers; busy-waits A04000 bit 7 and writes the register/value pair to A04000/A04001 |
| `0C99B2` | `ym2612_write_bank1` | 0C99B2: 7 callers; same for A04002/A04003 |
| `0C99D0` | `z80_bus_wait` | 0C99D0: 16 callers; holds A11100 and polls A01FFF before releasing the bus |
| `0C9A00` | `sound_volume_fade` | 0C9A00: updates the per-channel volume at (0x9,a5) from the tempo at (0x28,a6) |
| `00D1C0` | `vint_scroll_callback` | 00D1C0: 742-byte vint callback installed at FFEA8C by 0x7944; scroll/VRAM updates |
| `00BDFA` | `hint_effect_start` | 00BDFA: writes VDP reg 0x0A=7 and installs 0xBE14 in the FFEA70 trampoline |
| `00BE14` | `hint_effect_step` | 00BE14: increments FFE68A by 8 and writes VSRAM from FFE688 |
| `00BE9A` | `hint_effect_end` | 00BE9A: lone rte that ends the 0xBDFA effect |
| `00E142` | `hint_deferred_upload_a` | 00E142: H-int uploader; tests FFEA92, restores 0x44B0 and copies FFFA00 to VRAM |
| `00E1D2` | `hint_deferred_upload_b` | 00E1D2: H-int uploader; same as 0xE142 but selected only by the 0x8F78 table |
| `00E250` | `hint_cram_upload_a` | 00E250: copies the 8-long 0xE3FE palette to CRAM C0200000 and clears FFEA92 |
| `00E2A0` | `hint_cram_upload_b` | 00E2A0: copies the 16-long 0xE37E palette to CRAM |
| `00E30E` | `hint_cram_upload_c` | 00E30E: copies the 24-long 0xE3DE palette to CRAM |
| `06173E` | `hint_scroll_vram` | 06173E: H-int handler; writes VSRAM from FFF024 and VDP reg 0x0A=0xFF |
| `061982` | `hint_scroll_count_a` | 061982: decrements FFE6F0 and branches to 0x6198A |
| `0619F2` | `hint_scroll_vram_b` | 0619F2: VSRAM/scroll handler with FFF024 and FFE6F2 |
| `061B96` | `hint_scroll_count_b` | 061B96: counts FFE6D6 toward FFE6D8 and writes the VDP data port |
| `061BD0` | `hint_scroll_count_b2` | 061BD0: continuation of 0x61B96 installed when the counter passes |
| `061C40` | `hint_scroll_count_c` | 061C40: count-up variant using the VDP data/scroll ports |
| `061C64` | `hint_scroll_count_d` | 061C64: counts FFE6D6 toward FFE6D8 |
| `061C9E` | `hint_scroll_count_d2` | 061C9E: continuation of 0x61C64 |
| `061D0E` | `hint_scroll_count_e` | 061D0E: continuation variant of 0x61C64 |
| `0548E8` | `level_stage_a` | 0548E8: level engine stage called from 0x7B44; sets up the 0x54990 mode |
| `054990` | `level_scene_init` | 054990: scene mode 0x50; calls 0x6CAA, clears the level arrays and sets E57D=4/EA02 |
| `054A08` | `level_scene_frame` | 054A08: scene mode 0x54; 5-entry EA02 table at 0x54A1A for load/run/end |
| `054EB2` | `level_decompress_graphics` | 054EB2: 0x54A1A calls it; decompresses the level graphics through 0x4BBE/0x1430A |
| `00E6AA` | `level_scene_script_a` | 00E6AA: level-1 scene script step; calls 0x5348/0x537A |
| `00E754` | `level_scene_script_b` | 00E754: level-1 scene script step; calls 0x4EEA/0x87C6 |
| `00E8D4` | `level_scene_script_c` | 00E8D4: level-1 scene script; runs the object pipeline and 0x54754 |
| `00E958` | `level_scene_script_d` | 00E958: 0xE8D4 calls it; scene-specific object update |
| `00EA1C` | `level_scene_script_e` | 00EA1C: 5 callers; scene script with 0x515A/0x76C6 |
| `00EC22` | `level_scene_script_f` | 00EC22: level-1 scene tail |
| `00F40E` | `level_scene_script_g` | 00F40E: level-1 scene script; reads FFF000/FFF024 |

### RAM variables and fields (72)

| address | size | proposed name | evidence |
|---|---|---|---|
| `FFEA02` | 2 | `game_substate` | FFEA02: 0x7872 indexes the 18-entry table at 0x7930; 0x54990/0x6CAA clear it |
| `FFEA10` | 8 | `sound_command_queue` | FFEA10: 0x6474 appends bytes; 0x6490 pops them one per main-loop pass |
| `FFEA18` | 2 | `sound_command_count` | FFEA18: 0x6474 increments up to 8; 0x6490 decrements; 0x6350 clears |
| `FFEA1A` | 2 | `fade_counter` | FFEA1A: 0x5FA2/0x6094/0x8182 count it down/up during transitions |
| `FFEA1E` | 1 | `spawn_variant` | FFEA1E: 0x10A66/0x10AAA mask it to vary spawned object x positions |
| `FFEA20` | 1 | `spawn_timer` | FFEA20: 0xCA14 reads it as a spawn delay mask |
| `FFEA34` | 2 | `text_vram_base` | FFEA34: 0x5D4A reads it into the high word of the VDP command for text |
| `FFEA36` | 2 | `plane_fill_colour` | FFEA36: 0x463C stores the plane-fill colour index here |
| `FFEA7C` | 2 | `camera_limit_x0` | FFEA7C: 0x7B44 writes 0x60; 0x6FAC reads it as a level bound |
| `FFEA80` | 2 | `camera_limit_x1` | FFEA80: 0x7B44 writes 0x90; 0x6FAC reads it as a level bound |
| `FFEA84` | 2 | `camera_limit_y0` | FFEA84: 0x7B44 writes 0x80; 0x6FAC reads it as a level bound |
| `FFEA88` | 2 | `camera_limit_y1` | FFEA88: 0x7B44 writes 0xC0; 0x6FAC reads it as a level bound |
| `FFEA92` | 2 | `deferred_upload_pending` | FFEA92: 0xE142/0xE1D2/0xE250/0xE2A0/0xE30E test and clear it |
| `FFEA97` | 1 | `scene_busy` | FFEA97: 0x54A08 sets 1 while the front-end scene is running |
| `FFEA98` | 2 | `scene_reset` | FFEA98: 0x206 clears it; 0x54A1A/0x54A1E clear it on a new scene |
| `FFEA9A` | 2 | `scene_anim_timer` | FFEA9A: 0xBE9C/0xBF6E count it while cycling the title scenes |
| `FFAE04` | 1 | `object_update_enable` | FFAE04: 0x7B44 clears it; 0xBF6E tests it to gate the object update |
| `FFAE64` | 2 | `object_spawn_timer` | FFAE64: 0x7B44 clears it; 0x16DC8/0x1AE8E count it |
| `FFAE9E` | 1 | `boss_spawn_flags` | FFAE9E: 0x1BD54/0x1BDF4 set bits 0/1 once when spawning the boss |
| `FFAEEC` | 1 | `object_freeze_flag` | FFAEEC: 0x6FAC/0x7944 test it to freeze object updates |
| `FFAEF1` | 1 | `level_graphics_flag` | FFAEF1: 0x7B44/0x7CE0 write it; 0x4166C tests it |
| `FFAEB6` | 4 | `global_object_flags` | FFAEB6: written as a long by many object routines (e.g. 0x12AB0, 0x20544); 0x4166C tests bytes AEB7-AEB9 |
| `FFDFF0` | 2 | `object_list_0` | FFDFF0: head of the first object list; 0x4EEA walks it |
| `FFDFF2` | 2 | `object_list_1` | FFDFF2: head of the second object list; 0x4EEA walks it |
| `FFDFF4` | 2 | `object_list_2` | FFDFF4: head of the third object list; 0x4EEA walks it |
| `FFDFF6` | 2 | `object_list_3` | FFDFF6: head of the fourth object list; 0x4EEA walks it |
| `FFDFF8` | 2 | `object_list_4` | FFDFF8: head of the fifth object list; 0x4EEA walks it |
| `FFDFFA` | 2 | `object_free_head` | FFDFFA: head of the free list built by 0x5348; 0x537A pops it |
| `FFC000` | 704 | `level_collision_map` | FFC000: 11 records of 0x40 bytes walked by 0x4F20/0x4ECA; 0x4166C reads it |
| `FFC020` | 4 | `camera_x` | FFC020: 0x8182/0x8238 read it; 0x7B44 initialises it from 0x7D92 data |
| `FFC024` | 4 | `camera_y` | FFC024: 0x8182/0x8238 read it; 0x7B44 initialises it from 0x7D92 data |
| `FFC038` | 1 | `level_graphics_id` | FFC038: 0x7D0E/0x7EAA write it from the FE02 table at 0x8120 |
| `FFC600` | 6640 | `object_pool` | FFC600: 83 slots of 0x50 bytes built by 0x5348 |
| `FFE000` | 224 | `sound_state` | FFE000: 0xC867E loads a6 from the pointer at 0xC8010 (=0xFFE000); the driver uses +0..+0xB2 |
| `FFE00A` | 4 | `sound_mailbox` | FFE00A: 0x6490 stores command bytes; 0xC8ECA reads it as a long (a6+0xA) |
| `FFE500` | 2 | `level_data_index` | FFE500: 0x54B9A loads the word at 0x54CCE[E57D] here; 0x1910C/0x1BDF4 compare it |
| `FFE502` | 2 | `level_geometry_id` | FFE502: cleared by 0x4F20; the FF9000 block writes E502-E508 (docs/notes/ram_code.md) |
| `FFE57D` | 1 | `scene_id` | FFE57D: 0x7872 compares 0xC; 0x54A68 indexes 0x54AB0; 0x76C6 tests 0xC |
| `FFE57E` | 2 | `scene_parameter` | FFE57E: 0x54990 clears it; the FF9000 block and scene code use the word |
| `FFE5A0` | 1 | `scene_state` | FFE5A0: bit 0 set by 0x7B44/0x7922; 0x8182/0x8238 clear it |
| `FFE5A2` | 1 | `scene_act` | FFE5A2: level/act byte read by the FF9000 block (docs/notes/data_formats.md) |
| `FFE5B9` | 1 | `input_lock` | FFE5B9: 0x7B44 sets bit 0; 0x7872 tests it before the phase dispatch |
| `FFE5BB` | 1 | `scene_restart_flag` | FFE5BB: 0x7B44/0x7872 test it; 1 means the level is restarting |
| `FFE5BD` | 1 | `scene_load_phase` | FFE5BD: 0x7B44 writes 0xFE; used by the E57D<0x15 level branch |
| `FFE5BE` | 1 | `scene_fallback_id` | FFE5BE: 0x7B62 clamps E57D through it |
| `FFE596` | 1 | `music_toggle` | FFE596: 0x7872 toggles it and queues sound commands 0xC4/0xC5 |
| `FFE628` | 1 | `level_palette_id` | FFE628: cleared by 0x7B44 before the palette load |
| `FFE62A` | 2 | `level_flags` | FFE62A: 0xFA84 tests bit 1; 0x7B44 clears the 0x34-word block |
| `FFE67C` | 1 | `sprite_entry_count` | FFE67C: 0xC8DE reads it and 0xC90A compares it with 0xFFE67D |
| `FFE688` | 2 | `scroll_effect_target` | FFE688: 0xBE14 compares it with FF E68A and stops the effect |
| `FFE68A` | 2 | `scroll_effect_current` | FFE68A: 0xBE14 adds 8 and writes it to VSRAM |
| `FFE690` | 1 | `sprite_anim_phase` | FFE690: 0xCA0A/0xCA28 use it for sprite-list animation |
| `FFE694` | 1 | `sprite_anim_timer` | FFE694: 0xCA0A decrements it and reloads from FFEA20 |
| `FFE6D6` | 2 | `hint_counter` | FFE6D6: 0x61B96/0x61C64 count it |
| `FFE6D8` | 2 | `hint_target` | FFE6D8: 0x61B96/0x61C64 compare the counter with it |
| `FFE6EA` | 1 | `level_restart_request` | FFE6EA: 0x206 clears it; 0x549EC tests the sign |
| `FFE70A` | 2 | `level_vram_base` | FFE70A: 0x549D4 writes 0x4000; 0x6D3A clears it |
| `FFE940` | 256 | `sprite_list_buffer` | FFE940: 0xC8DE/0xCA0A build the per-frame sprite list here |
| `FFEF00` | 256 | `scroll_buffer` | FFEF00: 0x61CA/0x6258/0x6286 shift and clear it |
| `FFEF80` | 256 | `scroll_buffer_shadow` | FFEF80: 0x61CA/0x6258 read the previous line buffer here |
| `FFFF2C` | 1 | `scene_pending_id` | FFFF2C: 0x206 copies FE02 here; 0xBF6E/0x7B.. read it |
| `FFFF2D` | 1 | `scene_select_index` | FFFF2D: 0xBE9C/0xBF6E use it to index the 0xBF4E/0xC0C4 tables |
| `FFFF2E` | 1 | `scene_skip_flag` | FFFF2E: 0x7872/0xBE9C/0xBF6E test it |
| `FFF000` | 256 | `scroll_state` | FFF000: 0x7D62 writes +0x20/+0x24/+0x30/+0x34; 0x919A/0x99EA/0x9B82 write it; 0x7B44 reads it |
| `FFF020` | 4 | `camera_scroll_x` | FFF020: 144 readers; the H-int handlers use it for VSRAM |
| `FFF024` | 4 | `camera_scroll_y` | FFF024: 111 readers; 0x6173E writes it to VSRAM |
| `FFF100` | 256 | `sprite_buffer` | FFF100: 0x7384/0x73B6 flush it to C00000 |
| `FFF202` | 2 | `sprite_count` | FFF202: 0x7140/0x7384 read it as the sprite list length |
| `FFF284` | 256 | `sprite_work_a` | FFF284: 0x7384 flushes this second sprite buffer |
| `FFF386` | 256 | `sprite_work_b` | FFF386: 0x7384 flushes this third sprite buffer |
| `FFA000` | 8192 | `object_layer_list` | FFA000: 0x5324 indexes it by (5,a0) and stores up to 0x40 object words per layer |
| `FFA400` | 512 | `sprite_mapping_buffer` | FFA400: 0x1430A expands the mapping table here; 0x6E88/0x6ECA set bits |

Names that conflict with the existing `db/names` files are not repeated above:
`reset_init`, `main_loop_continuation`, `vint_handler`, `vint_vdp_dma`,
`read_pads`, `read_pad_port`, `vdp_fill_plane`, `vdp_fill_rect_zero`,
`vdp_fill_rect`, `decompressor_run`, `decompressor_save_context`,
`decompressor_clear_save_flag`, `vram_clear`, `vdp_write_register_shadow`,
`vdp_init_register_shadow`, `z80_sound_init`, `z80_bus_acquire`,
`z80_bus_release`, `z80_reset`, `z80_ram_clear`, `random_next_a`,
`random_next_b`, `decoder_wait_stub`, `sound_driver_tick`, `game_mode`,
`decoder_budget`, `decoder_budget_reload`, `frame_counter`, `vint_countdown`,
`vint_counter`, `pad1_state`, `pad1_previous`, `pad1_pressed`, `pad2_state`,
`pad2_previous`, `pad2_pressed`, `z80_bus_held`, `vdp_register_shadow`,
`hint_trampoline`, `vint_frame_callback`, `is_pal`, `scene_parameters`,
`random_seed_a`, `random_seed_b`, `decoder_save_flag`, `decoder_saved_context`,
`input_queue_count`.

## 12. Proposed parallel work packages

Twenty packages, 5,145 functions, no package over 560 functions.  Package
boundaries follow the subsystem tags and, inside the cold object banks, the
0x4000-aligned address blocks.  "Read first" is the entry point that explains
the package; the full list is `db/subsystems.txt` filtered by tag.

| package | tags | funcs | bytes | leaves | read first |
|---|---|---|---|---|---|
| `boot_irq` | boot, irq, input, hint | 32 | 3556 | 17 | `000206`, `004284`, `0043EA`, `0044F2`, `0044B0` |
| `video_dma` | video, decompress | 78 | 1838 | 14 | `004BBE`, `004C3E`, `004608`, `004916`, `004D10`, `004CAC` |
| `sprite_collision` | sprite, collision | 34 | 2470 | 4 | `04245C`, `04248C`, `00C8DE`, `04166C`, `04175A` |
| `object_core` | object | 31 | 3162 | 19 | `004EEA`, `004ECA`, `005050`, `005176`, `005324`, `00537A`, `0053FC` |
| `sound_driver` | sound | 121 | 8564 | 49 | `006350`, `006474`, `006490`, `0C8018`, `0C8F1C`, `0C998C` |
| `scene_front` | scene, hud, math, ramcode | 42 | 11628 | 14 | `006CAA`, `0076C6`, `007872`, `00BE9C`, `00BF6E`, `0058EE` |
| `level_engine` | level | 460 | 35372 | 128 | `054990`, `054A08`, `054A68`, `054EB2`, `007B44`, `0087C6` |
| `gameplay_misc` | gameplay_a, h, i | 165 | 12476 | 19 | `008FE8`, `009054`, `00E8D4`, `00F9BC` |
| `gameplay_b` | gameplay_b | 417 | 27704 | 160 | `01034C` group; start at the object table rows that point here |
| `gameplay_c` | gameplay_c | 239 | 35422 | 49 | `01800E` group |
| `gameplay_d1` | gameplay_d `020000`-`023FFF` | 356 | 49440 | 37 | `02001C`, `02023E` |
| `gameplay_d2` | gameplay_d `024000`-`027FFF` | 268 | 28698 | 27 | `0241F4` |
| `gameplay_d3` | gameplay_d `028000`-`02FFFF` | 525 | 51472 | 67 | `028140` |
| `gameplay_e1` | gameplay_e `030000`-`033FFF` | 252 | 24218 | 27 | `0300C8` |
| `gameplay_e2` | gameplay_e `034000`-`037FFF` | 315 | 27740 | 42 | `034178` |
| `gameplay_e3` | gameplay_e `038000`-`03BFFF` | 275 | 24022 | 39 | `0380F2` |
| `gameplay_e4` | gameplay_e `03C000`-`03FFFF` | 267 | 18612 | 41 | `03C0DC` |
| `gameplay_f1` | gameplay_f `040000`-`047FFF` | 496 | 34158 | 106 | `040128` (collision `04166C` is a separate package) |
| `gameplay_f2` | gameplay_f `048000`-`04FFFF` | 557 | 44832 | 63 | `048004` |
| `gameplay_g` | gameplay_g `050000`-`0548E8` | 215 | 18242 | 39 | `0500EA` |

Suggested worker order: `boot_irq`, `object_core`, `sound_driver`,
`video_dma`, `level_engine`, `scene_front`, `sprite_collision`, then the
gameplay banks (hot ones first: `gameplay_b`, `gameplay_d1`, `gameplay_d3`,
`gameplay_f1`).  The cold `gameplay_e*` and `gameplay_g` packages have no movie
coverage, so a decompiler who takes one must rely on the object-table rows and
on the translated C alone.

## 13. Commands and self-checks

```
./dev callgraph
# -> build/analysis/callgraph.json, build/analysis/callgraph.txt
# last line: PASS: callgraph functions=<n> edges=<n> tables=590 table_edges=6479

./dev table-target FN=000528
# the mode-table and object-table slots that reach 000528, with dispatcher and
# containing function; direct-only functions list their callers instead
# last line: PASS: table-target address=000528 tables=3 slots=83

./dev check-callgraph-tables
# last line: PASS: check-callgraph-tables tables=590 table_edges=6479

./dev worklist-summary
# functions: total=5145 hand_decompiled=0 translated=5145
# code bytes: total=311540 ...
```

The tool's self-checks: every edge endpoint is a known function; every
`db/subsystems.txt` row is a function entry; the reset vector is an entry; the
function count is the same analysis the work list uses (5145).  When
`build/gen/analysis_report.txt` is current it is compared too; a stale report
is printed as a note, not a failure.  If a real check fails the tool prints
`FAIL: callgraph ...` and exits 1.

`check-callgraph-tables` re-reads every `table=`/`slot=` pair from the ROM with
the encoding printed in the `tables:` section and compares it with the edge's
target; it also recounts the edge/table/placement totals, parses both the JSON
and the text output back, and pins the `000528` facts (17 unused mode slots,
65 object-table slots).  `tests/callgraph/test_callgraph_tables.py` unit-tests
the encoding arithmetic and the line parsers.
