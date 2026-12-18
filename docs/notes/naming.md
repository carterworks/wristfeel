# Naming the work RAM and the functions

A name is a claim about what the game does.  This note is the contract for the
naming workers: which names are allowed, what evidence backs them, how the tool
writes them and what the check proves.  The work is GAME-side only: it uses the
static analysis of the translated ROM, never the oracle.

## 1. The database

Names live in six committed files under `db/names/` and are edited only
through `tools/names.py`.  The files are line-oriented so a diff shows one name
per line and the tool can sort them:

```
db/names/ram.txt        ADDR SIZE NAME EVIDENCE
db/names/overlays.txt   GROUP ADDR SIZE NAME EVIDENCE
db/names/functions.txt  ADDR NAME EVIDENCE
db/names/structs.txt    struct NAME
                        field STRUCT 0xOFFSET SIZE FIELD EVIDENCE
db/names/rom.txt        ADDR KIND SIZE NAME EVIDENCE
db/names/aliases.txt    OLD NEW EVIDENCE
```

`ADDR` is six upper-case hex digits, `SIZE` is bytes as `N` or `N*K` (N
elements of K bytes), `OFFSET` is C hex (`0x10`), and `EVIDENCE` is one line.
`tools/names.py export-header` turns the database into `build/gen/names.h`:
address macros, typed `read`/`write` accessors for scalar variables and
overlays, function
aliases, struct field offsets and sizes, field accessors, ROM symbols and
deprecated aliases.  The header is replaced atomically and only when its text
changes, because other workers' compiles read it while it is being written.

### ROM data symbols (`rom.txt`)

A ROM symbol names a table, string or blob that code reads from the cartridge.
The file records where it is and how big it is, never its bytes (hard rule 1).

- `KIND` is one of `table`, `jump-table`, `script`, `string`, `data`.  The name
  must end with the kind's suffix: `_table`/`_tables` for the two table kinds,
  `_script`/`_scripts`, `_text`/`_string`/`_strings`; `data` is free.
- `SIZE` is `-` (extent unknown), `N` bytes, or `COUNT*ENTRY` (rows of
  `ENTRY` bytes).  Prefer `COUNT*ENTRY` when the code indexes rows: the header
  then exports `_count` too.
- The tool refuses a symbol that starts on a function entry, inside a decoded
  instruction or covers one, overlaps another symbol, has an array of words at
  an odd address, or (for `jump-table`) disagrees with the jump table the
  analysis recovered.
- Header: `#define NAME 0xADDRu`, plus `NAME_size` and `NAME_count` when known.
  Hand-written code reads ROM through the bus accessors with these constants
  (`rd8(scene_hint_row_table + scene)`), never through a host copy.

The evidence describes the reader, the indexing and the row layout in words
(addresses, sizes, what each column is for), for example
`008F78 hint_handler_pair_table`: 14 rows of two longwords, the H-int handler
copied to FFEA72 and the frame callback copied to FFEA8C.

### Deprecated aliases (`aliases.txt`)

A rename must not break code that already spells the old name (accepted
hand-written functions, candidates, briefs).  `rename --keep-alias` keeps the
old spelling as an alias: one line `OLD NEW EVIDENCE` where `NEW` is the live
name of a variable, function or ROM symbol, or the exported identifier
`<struct>_<field>` of a field.  The header emits, after everything else:

```
/* deprecated: object_script_run is the old spelling of sprite_table_build_from_objects */
#define object_script_run sprite_table_build_from_objects
#define object_script_run_addr sprite_table_build_from_objects_addr
```

with one `#define` per exported suffix of the target (`_size`, `_read`,
`_write`, `_addr`, `_count` as they apply), so every old identifier keeps its
value.  A later rename of the target retargets its aliases; `remove` refuses
while an alias points at the entry.  New code uses the new name.  `add-alias
OLD NEW --evidence ...` records an alias for a name that was retired without
`--keep-alias`.

`tests/names/committed_identifiers.txt` lists every identifier of the header as
committed (names only).  `check-names` fails if the generated header stops
defining one of them; regenerate the list only when the integrator commits a
header change that is meant to remove a name.

### Overlay names (`overlays.txt`)

`ram.txt` holds one meaning per address and refuses overlapping variables.  The
game reuses some work RAM for different data in different scenes or
subsystems: `FFE638-FFE65F` and `FFE67A-FFE69F` are named scalars for one
subsystem and record arrays or pointer tables for another.  An overlay gives
such RAM a second name for the code that uses the second meaning.

- Use one when the evidence shows the same RAM holding different data for
  different code: cite the functions that use this meaning, as for a variable.
- Do not use one when the existing name is merely wrong: rename it (`rename
  --keep-alias`).  An overlay is not a way around a disputed name.
- `GROUP` is a lower_snake_case word naming the user of that meaning
  (`gameplay_e_scratch`).  Overlays of one group never overlap; they may
  overlap variables and overlays of other groups.  The file is sorted by group,
  then address.
- The name shares the one namespace with variables, functions, structs, field
  identifiers, ROM symbols, aliases and other overlays.  The size check and
  `--force-size` work as for `add-var`.
- The header emits an overlay exactly like a variable (`NAME`, `NAME_size`,
  `NAME_read`/`NAME_write` for 1, 2 and 4 bytes), after the variables, so C
  uses it like a variable name.  `show ADDR` lists the variable, then every
  overlay covering the address with its group; `remove` and `rename
  --keep-alias` work as for variables (`remove ADDR` refuses when overlays of
  several groups start there: remove by name).

```
python3 tools/names.py add-overlay gameplay_e_scratch FFE638 4 e_record_pointer \
  --evidence "<function> loads the record pointer from FFE638 ..."
```

### Field accessors and big-endian game memory

Game memory is big-endian 68000 memory reached through the bus (`rd8/rd16/
rd32`, `wr8/wr16/wr32` in `bus.h`).  A struct layout in the database is a list
of byte offsets, never a C struct: never overlay a host `struct` on game RAM or
ROM, never cast a game address to a host pointer.  Host structs would get the
byte order, padding and alignment wrong and would bypass the bus.

For every field of 1, 2 or 4 bytes (not an array), the header exports the
offset and two accessors that take the game address of the object:

```
#define object_slot_velocity_x 0x1C
static inline uint16_t object_slot_velocity_x_read(uint32_t base);
static inline void object_slot_velocity_x_write(uint32_t base, uint16_t value);
```

Both forms are allowed; the accessor is the readable one.  Before and after,
from `candidates/fn_015FC8/fn_015FC8.c`:

```
uint32_t velocity = rd16(c->a[0] + object_slot_velocity_x);    /* before */
uint32_t velocity = object_slot_velocity_x_read(c->a[0]);       /* after */
```

The accessor compiles to the same bus call.  Use the plain offset form for
arrays, for `lea`-style address arithmetic, and when one access covers two
fields (a `move.l` over two word fields).

## 2. Conventions

- `lower_snake_case` for every name.  A name must be a valid C identifier and
  must not be a C keyword.
- Variables are named for their role and their subsystem, not for their type:
  `frame_counter`, `vint_countdown`, `decoder_save_flag`, `pad1_state`.
  No Hungarian prefixes.  Put the unit in the name only when it is not
  obvious: `_frames`, `_bytes`, `_cycles`.
- Arrays are plural or end in `_buffer`; because sizes are explicit, do not
  encode the length in the name (`vdp_register_shadow`, not `vdp_regs_19`).
- Functions are verb phrases: `<subsystem>_<verb>[_<object>]`, for example
  `vint_handler`, `read_pad_port`, `vdp_write_register_shadow`,
  `z80_bus_acquire`, `random_next_a`.  A function that only waits is
  `_wait_stub`; a function that only clears is `_clear`.
- Struct layouts are nouns; if a variable already owns the plain name, suffix
  the layout with `_layout` (`hint_trampoline` variable,
  `hint_trampoline_layout` struct).  Fields are plain nouns (`state`,
  `previous`, `pressed`) and are exported as `<struct>_<field>`.
- Prefixes in use: `vint_` (level-6 handler), `decoder_` (the deferred
  decompressor), `pad_`/`input_` (controller state), `z80_`/`sound_` (sound
  driver), `vdp_` (video port and shadows), `dma_` (DMA and upload buffers),
  `random_` (PRNG), `frame_`/`scene_`/`game_` (main loop and mode), `level_`/
  `obj_`/`player_` (gameplay).  Introduce a new prefix only if the region has
  no reasonable existing one.
- Reserved: names starting `fn_` or `ram_`, and names ending `_read`,
  `_write`, `_addr` or `_size` (the exporter derives such macros).
- Variable, overlay, function and struct names share one namespace.  A field name is
  unique inside its struct and the exporter always emits it as
  `<struct>_<field>`, so two structs may both have a `state` field.
  `tools/names.py check` rejects every macro collision instead of letting the C
  preprocessor hide it.

## 3. What counts as evidence

Evidence is one line and must cite at least one six-digit function or ROM
address.  It says which function does what with the address.  Good evidence is
one of:

- a vector entry (`level-6 vector 0x78 points at 004284`), including the
  vector offset;
- a caller/callee chain plus the operation (`006C60 copies it to FFEA08`);
- a hardware address and operation (`00450A toggles TH on A10003 or A10005`);
- a constant the code writes or compares (`006580 uses 2A6D365A when the seed
  is zero`);
- a documented fact from `docs/notes/` or `docs/DESIGN.md`, with the note
  named in the evidence.

Do not name from a single write when hundreds of unrelated functions write the
same address.  Do not turn a guessed gameplay meaning into a name: name the
mechanism (`level_flags` is a mechanism, `player_is_jumping` is a guess).  If
the evidence only supports "scratch used by several paths", leave the address
unnamed.  Stack slots and the reset stack pointer are not variables.  A size
that contradicts the static accesses needs `--force-size REASON`, and the
reason must explain why the declaration is still right (for example, two
subsystems reuse the same scratch at different times).

## 4. Using the tool

```
./dev ram-profile                      # refresh build/analysis/ram_access.{json,txt}
python3 tools/names.py show FFE5BC
python3 tools/names.py show 004284
python3 tools/names.py list
python3 tools/names.py add-var FFE5BC 1 decoder_save_flag \
  --evidence "004284 tests bit 7, 00430A sets 1 after saving and 006C84 sets 0xFF while resuming"
python3 tools/names.py add-overlay gameplay_e_scratch FFE638 4 e_record_pointer \
  --evidence "<function> ..."                   # second meaning of reused RAM
python3 tools/names.py add-func 004284 vint_handler \
  --evidence "level-6 autovector 0x78 points at 004284; it calls the FFEA8C callback"
python3 tools/names.py add-struct decoder_context
python3 tools/names.py add-field decoder_context 0x00 4 a0 \
  --evidence "004284 stores a0-a2 at FFE6B6 with movem.l"
python3 tools/names.py add-rom 008F78 table 14*8 hint_handler_pair_table \
  --evidence "008F32 indexes 8-byte rows at 008F78: H-int handler to FFEA72, frame callback to FFEA8C"
python3 tools/names.py rename old_name new_name
python3 tools/names.py rename object_script_run sprite_table_build_from_objects \
  --keep-alias --evidence "004FCA ..."           # old spelling stays as an alias
python3 tools/names.py rename pitch_envelope modulation_control --keep-alias \
  --evidence "..."                                # field: alias sound_channel_pitch_envelope
python3 tools/names.py add-alias old_identifier live_identifier \
  --evidence "renamed at 004FCA ..."
python3 tools/names.py remove FFE5BC
python3 tools/names.py check
./dev check-names
```

`add-var` refuses a size that no static access supports.  `add-func` refuses an
address that is not a function entry of the analysis: if `./dev analyze` has
not run since an entry was added, run it first.  Every modification takes an
`flock` on `build/names.lock` and rewrites the three files atomically, so
workers can add names in parallel.  Never edit `db/names/*.txt` by hand.
`rename --evidence` replaces the entry's evidence together with the name.
`add-rom` reads `build/gen/analysis.json` (run `./dev translate` first if it
is missing).

## 5. The check

`./dev check-names` runs the unit tests of the tool on temporary database
copies (`PASS: check-names-unit`), then `names.py check` on the committed
database (`PASS: names-check`), then exports `build/gen/names.h`, checks that it
still defines every identifier of `tests/names/committed_identifiers.txt`
(`PASS: check-names-superset`) and compiles `tests/names/header_smoke.c` with
`clang -std=c11 -Wall -Wextra -Werror`.  The last line is
`PASS: check-names vars=<n> funcs=<n> structs=<n> fields=<n>
field_accessors=<n> rom_symbols=<n> aliases=<n>`.

`names.py check` verifies the file format and sorting, C identifiers, duplicate
names, variable and field overlaps, RAM range, function entries, size conflicts,
ROM symbol placement and vocabulary, aliases that point nowhere or at another
alias, and every derived macro collision (aliases included).  A failing line names the address and the
conflicting access or name.  Do not weaken the check: fix the name, the size or
the evidence.

## 6. Reading the profile

`./dev ram-profile` re-runs the recursive-descent analysis over the ROM and
`db/` (the same code path as `tools/worklist.py`) and writes:

- `build/analysis/ram_access.json`: per RAM address, the access counts, sizes,
  reader and writer functions and the full use list; per function, its absolute
  RAM and hardware accesses and its `d16(An)` offsets; the same for hardware.
- `build/analysis/ram_access.txt`: the summary, the 40 most referenced RAM
  addresses, every RAM and hardware address, and one line per function with its
  RAM addresses and the first base-register offsets.

Useful queries:

```
python3 -c 'import json; p=json.load(open("build/analysis/ram_access.json")); print(json.dumps(p["ram"]["FFE5BC"], indent=1))'
python3 -c 'import json; p=json.load(open("build/analysis/ram_access.json")); print(p["functions"]["004284"]["offsets"])'
```

The profile sees only absolute (`$xxxx.w`/`$xxxxxx.l`) operands.  Work RAM is
`0xFF0000-0xFFFFFF`; the VDP and I/O range is `0xA00000-0xDFFFFF`.  Limitations
that matter when naming:

- `d16(An)`, `d8(An,Xn)` and plain `(An)` (offset 0) operands are listed per
  function under `offsets`, never as absolute addresses.  That is the raw material for object and buffer
  layouts.  The sound driver, for example, loads `a6 = 0x00FFE000` and reaches
  its state only through offsets.
- Hardware ports reached through a base register (`A10003`/`A10005` via `a1`)
  never appear as absolute hardware addresses; find those functions through
  their caller or through the offset list.
- `movem` is recorded with its element size, not the number of bytes it moves.
- A `move.l #imm` whose immediate lies in the RAM range is treated as a pointer
  (the `move.l #addr` rule), so a data constant such as `FFFFFFFF` can appear as
  a false address-taken.
- Shared tails are duplicated: one instruction can appear in several functions,
  and the profile counts it once per function.  The function list is the truth,
  not a global instruction count.
- Resume targets created by `db/entries.txt` and `db/indirect.txt` are often
  one-instruction pseudo-functions (`004C3E`, `004C90`).  Name the routine that
  owns the block, not the pseudo-entry.
- The `FF9000` RAM block is code, not data.  Its 2,218 bytes are decompressed
  from ROM at run time and are not candidates for variable names.

## 7. Proposed split for parallel naming tasks

The region labels are working labels from the dominant users, not database
entries.  The counts come from the current profile: "distinct" is the number of absolute
addresses in the range, "estimate" adds room for fields that only appear as
`d16(An)` offsets.  The stack proper is excluded.  A task owns its range and must not
add names outside it.

| # | task | address range | distinct | estimate | dominant users and notes |
|---|---|---|---|---|---|
| 1 | frame and vint | `FFEA00-FFEAFF` | 39 | ~35 | vint handler 004284, frame step 006490, pad and random code; 19 names already seeded here |
| 2 | core globals | `FFE500-FFE5FF` | 97 | ~100 | scene handlers 007944/007974 and VDP code; many flags and counters |
| 3 | object state | `FFE600-FFE6FF` | 155 | ~160 | gameplay functions 03583C/035848 and 06176A; mostly object-slot fields, needs `offsets` |
| 4 | scene state | `FFE700-FFE9FF`, `FFEB00-FFECFF` | 23 | ~25 | 007968 and the hint handlers; small but cross-referenced |
| 5 | level globals | `FFAE00-FFAEFF` | 84 | ~85 | level code 01B440/007944; the FFAEB6 flag is written by 1,191 sites |
| 6 | level state | `FFC000-FFC5FF`, `FFC600` | 31 | ~40 | 00551E/005598 and 007944; 255 functions `lea` the `FFC000` block and use fields such as +0x35 and +0x4E |
| 7 | VRAM upload buffers | `FFEF00-FFF0FF`, `FFF100` | 70 | ~70 | 05619C/05D112 and 011F4A; tile buffers filled by the hint and level code |
| 8 | DMA buffers | `FFDF00-FFE0FF` | 19 | ~20 | 006490, 0407EE and 007944; source addresses for VDP DMA, plus the input mailbox |
| 9 | low buffers | `FF0000-FFADFF`, `FFB000-FFB608` | 48 | ~50 | 00796C/007B44/057016; one base address per large buffer, mostly `lea` targets |
| 10 | misc buffers | `FFF200-FFF6FF`, `FFFA00-FFFAFF`, `FFFC00` | 14 | ~15 | 007384/00AAC4 and the H-int palette buffer at `FFFA00` |
| 11 | stack | `FFFE00-FFFFFF` | 47 | 1 | not names; the only variable is the boot-time PAL flag `is_pal` at `FFFFFF`, the rest is the stack |

The table covers all 627 distinct addresses in the profile: 580 outside the
stack (enough for roughly 600 names) and the 47 stack addresses, where the
seeded `is_pal` is the only name.
Addresses not in the table do not exist in the current profile.  If a later
analysis finds new ones, extend the nearest range in the same task and update
this table.

## 8. Workflow for one naming task

1. Claim one row of the table (the integrator assigns rows).
2. Run `./dev ram-profile` and read the summary; the range's addresses are in
   `build/analysis/ram_access.txt`.
3. For each address, read the accesses, then read the functions that touch it
   (`./dev worklist-summary`, `show`, or the generated C).  Cluster addresses
   that the same function writes as one structure or one state block.
4. Add the names with one evidence line each; use `show` to check what you
   added.  If two subsystems reuse an address, name the second meaning with
   `add-overlay` (section 1), or leave it unnamed when the evidence is thin.
5. Run `./dev check-names`; it must end with the `PASS:` line.
6. Report the names, the evidence and any address you deliberately left
   unnamed because the evidence did not support a name.

## 9. Open questions

- `db/names.json` (edited by `tools/db.py`) still supplies the `fn_XXXXXX`
  symbol names used by the translator.  The new `db/names/` database is
  independent; wiring the two together is a follow-up, not part of this tool.
- The sound driver's RAM at `FFE000` is almost entirely base-register relative.
  A sound naming task must first produce an offset map from the driver code
  (`0C8018` loads `a6 = 0x00FFE000`); the absolute profile is not enough.
- Object slots are reached through `a0`; the profile gives offsets but not the
  slot type.  Struct layouts for objects need per-type call-site analysis.
- `FFE6B4` is an unrelated 32-bit scratch that overlaps the first two bytes of
  the deferral context at `FFE6B6`; the seeded context carries a forced size
  with that reason.  If a worker can prove the two are disjoint in time, the
  forced-size reason can be replaced by a precise evidence sentence.
