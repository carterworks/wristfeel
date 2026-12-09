# Jump-table recovery

Scope: `tools/m68k/jumptables.py` (new), the fixed-point loop in
`tools/m68k/analysis.py` and the report in `tools/analyze.py`.  No `db/` file,
no decoder and no translator file was touched.

`tools/analyze.py` follows control flow from the vector table, the entries in
`db/entries.txt` and the indirect edges in `db/indirect.txt`.  An indirect
`jmp`/`jsr` whose target the two reference runs never observed had no way into
the analysis, so the translated game would stop with "unknown target" the
first time a player reached an unobserved table entry.

The recovery below finds the table behind such a site statically, for the
three idioms whose table address is static.  It runs inside the analysis fixed
point (newly found code can contain more tables); the resulting targets become
function entries exactly like the targets of `db/indirect.txt` edges.

```
jump tables: sites=610 recovered=593 entries=5086
jump tables observed-not-recovered: 0
jump tables recovered-not-observed: 4586
indirect sites without static recovery: 17
```

The rest of this note is the survey, the rules and the evidence behind those
lines.  `./dev check-analysis-unit` runs the 10 new unit tests.

## Step 1 - survey of the starting code

Before any recovery the analysis found 69 indirect sites (48 `jumpind`, 21
`callind`).  They divide into five idioms:

| idiom | shape | sites | recoverable locally |
|---|---|---|---|
| a | 16-bit offsets relative to the table | 7 | yes |
| b | a table of short branch instructions | 49 | yes |
| c | a table of 32-bit code addresses | 4 | yes |
| d | address register loaded from a RAM object field | 7 | no |
| e | other computed transfer | 2 | no |

The three idioms in more detail:

- **a** has three encodings in this ROM: `lea TABLE; adda.w (0,aN,dX.w),aN`
  (signed offsets, sites `009028`, `00A148`, `0108A4`, `055658`, `0562AE`),
  `lea TABLE; move.w (0,aN,dX.w),dX; adda.l dX,aN` (unsigned offsets,
  `0553E4`), and a word table read with `pc` as the base and a word index
  (`0576C2`).
- **b** is a `jmp/jsr` into a contiguous run of `bra.w` (stride 4) or
  `bra.s`/`rts` (stride 2) instructions.  The index is scaled with
  `add.w dN,dN`/`lsl`/`asl`, or is a state byte that already steps by 4.
- **c** is `lea TABLE; movea.l (0,aN,dX.w),aN; jsr (aN)`; the index is a byte
  offset (masked with `#7FFC` at three of the four sites).

Generic schematics, one per idiom, with placeholder operands and no ROM
address or immediate:

```
  lea   TABLE,aN
  adda.w (0,aN,dX.w),aN
  jmp   (aN)
```

```
  add.w dX,dX
  jmp   (TABLE,pc,dX.w)
```

```
  lea   TABLE,aN
  movea.l (0,aN,dX.w),aN
  jsr   (aN)
```

```
  movea.l OBJECT_FIELD.w,aN
  jmp   (aN)
```

```
  move.w (INDEX_FIELD,aN),dX
  jmp   (TABLE,pc,dX.w)
```

The full survey, with the number of distinct targets observed for every site:

| site | idiom | observed |
|---|---|---|
| `0004FE` | c | 4 |
| `0042CE` | d | 6 |
| `00455A` | b | 1 |
| `004982` | d | 4 |
| `004EDC` | c | 3 |
| `004EFE` | c | 12 |
| `006C8E` | d | 28 |
| `0075D6` | b | 8 |
| `007930` | b | 4 |
| `009028` | a | 1 |
| `00A148` | a | 1 |
| `00A1CA` | b | 1 |
| `00E860` | b | 1 |
| `010352` | b | 4 |
| `0108A4` | a | 1 |
| `014576` | b | 1 |
| `014654` | b | 4 |
| `014D56` | b | 4 |
| `014EC0` | b | 2 |
| `014EF0` | b | 2 |
| `015BAE` | b | 1 |
| `015C90` | b | 1 |
| `0162E8` | b | 0 |
| `016414` | b | 1 |
| `0172D6` | b | 0 |
| `0191E4` | b | 0 |
| `0194EC` | b | 0 |
| `01C534` | b | 1 |
| `01D4E2` | b | 0 |
| `01D5DC` | b | 0 |
| `01E5EE` | b | 4 |
| `01E93C` | b | 2 |
| `01EC78` | b | 6 |
| `01FE4C` | d | 2 |
| `01FE6C` | d | 2 |
| `01FE86` | d | 2 |
| `0203B0` | b | 5 |
| `041798` | b | 2 |
| `042C12` | b | 3 |
| `04382A` | b | 1 |
| `045592` | b | 8 |
| `04569A` | b | 2 |
| `04FD68` | b | 2 |
| `054A16` | b | 3 |
| `054E66` | c | 11 |
| `054FFE` | b | 4 |
| `0551D2` | b | 4 |
| `0553E4` | a | 4 |
| `055658` | a | 1 |
| `0557AE` | b | 26 |
| `055830` | d | 13 |
| `055838` | b | 5 |
| `0559DC` | e | 14 |
| `055CB4` | b | 4 |
| `0562AE` | a | 4 |
| `057282` | b | 4 |
| `05752A` | e | 3 |
| `0575DC` | b | 2 |
| `057646` | b | 2 |
| `0576C2` | a | 3 |
| `057DAC` | b | 2 |
| `057F56` | b | 7 |
| `058182` | b | 1 |
| `058694` | b | 2 |
| `0C8DA2` | b | 2 |
| `0C8DBC` | b | 2 |
| `0C8F90` | b | 1 |
| `0C9CD6` | b | 19 |
| `0C9D5C` | b | 3 |

## Step 2 - recovery rules

**Table base.**  For `jmp/jsr (d8,pc,iN.w)` the base is the decoder's
effective address with index 0 (the byte after the extension word plus `d8`).
For the register forms the base comes from the `lea TABLE,...` that feeds
`movea.l (0,aT,iN.w),aR` (long table), `adda.w (0,aT,iN.w),aT` (signed word
offsets) or `move.w (0,aT,iN.w),iN; adda.l iN,aT` (unsigned word offsets).  If
the register is loaded from RAM (the `d` idiom) there is no static base and
the site is left alone.

**Stride.**  Explicit `add.w i,i`, `lsl/asl #n` and `mulu #n` before the
transfer give the stride (2, 4, 6 or 8).  With no arithmetic on a byte index
the stride is guessed by trying 4, then 2, then 6 and accepting a guess only
when the first slot is exactly one instruction of that length; every such site
in this ROM steps by 4.

**Entry validity (all idioms).**  An entry target must be even, inside the
image, must not start inside an instruction already found, must not run across
a known instruction start, and decoding from it must reach a terminator
(`rts`/`rte`/`bra`/`bcc`/`jmp`) within 64 instructions without hitting an
illegal opcode.  A branch-table entry must additionally be exactly one
branch/return instruction whose length equals the stride.

**Length rules.**  The index comes from RAM, so nothing states the length;
each rule stops the walk at the first slot that cannot be an entry.

1. **Branch table**: stop at the first slot that is not one
   branch/return instruction of the stride.  `0075D6` has 8 `bra.w` slots and
   slot 9 is a two-byte instruction; the table ends there.
2. **Offset table**: stop before the first slot whose address is at or past
   the lowest target seen so far (entry 0 of `009028` points at `009054`,
   which is exactly where its 21-word table ends), before a slot that is
   already known code (`0553E4`: the dispatcher at `05540A` follows its
   18-word table), or before an entry whose target is not plausible
   (`0562AE`).
3. **Long table**: stop before a slot that is already known code (`004EDC`:
   the object-routine table `003B84` ends at `004284`, the level-6 handler) or
   before a word that is not a plausible code address (`054E66`: entry 51 is
   the first instruction word after the 51-long table).
4. **Compare bound**: a `cmpi #n,iN` between the index write and the transfer
   caps the table at `n+1` entries.  It is implemented and unit-tested; in
   this ROM the clamping idiom (compare, branch, then clamp the index to the
   largest valid value) makes most compares not reduce a table, and no
   production table depends on it.
5. **Trailing code entry**: a dispatcher whose index range is one wider than
   its stored entries falls through to the code right after the table.
   `0C9CD6` jumps past 31 `bra.w` slots to the embedded second dispatcher at
   `0C9D56`; `0557AE` jumps to the shared negative-bytecode handler at
   `055828`.  When the slot right after a branch table is already a function
   entry and decodes as exactly one slot, it is appended as one more target.
   The address must already be an entry, so the rule can never invent a
   function, and the following slot must not be another such entry, so it
   cannot walk through a run of code.
6. Nothing else: a walk is capped at 4096 entries.

**Fixed point.**  `analyze()` alternates discovery and table scanning until a
round adds no target.  The scan reads the current code map, so it never walks
into code that discovery already found; the map only grows, which makes later
rounds more conservative, not less.  With the current database the rounds add
794, 2267, 624, 68 and 10 targets, then 0.

## Step 3 - validation

Per-site recovery, for the 69 survey sites (`-` = not recovered):

| site | idiom | table | entries | bound |
|---|---|---|---|---|
| `0004FE` | c | `003B24` | 472 | known code |
| `0042CE` | d | - | - | not recovered |
| `00455A` | b | `004568` | 2 | entry is not a branch |
| `004982` | d | - | - | not recovered |
| `004EDC` | c | `003B84` | 448 | known code |
| `004EFE` | c | `003B84` | 448 | known code |
| `006C8E` | d | - | - | not recovered |
| `0075D6` | b | `0075DA` | 8 | entry is not a branch |
| `007930` | b | `007934` | 18 | trailing code entry |
| `009028` | a | `00902A` | 21 | lowest target |
| `00A148` | a | `00A14A` | 53 | lowest target |
| `00A1CA` | b | `00A1CE` | 5 | entry is not a branch |
| `00E860` | b | `00E8A2` | 6 | entry runs past its slot |
| `010352` | b | `010356` | 5 | entry is not a branch |
| `0108A4` | a | `0108A6` | 52 | lowest target |
| `014576` | b | `01457A` | 52 | entry is not a branch |
| `014654` | b | `014658` | 18 | entry is not a branch |
| `014D56` | b | `014D62` | 8 | entry is not a branch |
| `014EC0` | b | `014F02` | 11 | entry is not a branch |
| `014EF0` | b | `014F02` | 11 | entry is not a branch |
| `015BAE` | b | `015BB2` | 7 | entry is not a branch |
| `015C90` | b | `015C94` | 7 | entry is not a branch |
| `0162E8` | b | `0162EC` | 4 | entry is not a branch |
| `016414` | b | `016418` | 12 | entry is not a branch |
| `0172D6` | b | `017312` | 11 | entry is not a branch |
| `0191E4` | b | `0191E8` | 6 | entry is not a branch |
| `0194EC` | b | `0194F6` | 14 | entry is not a branch |
| `01C534` | b | `01C538` | 18 | entry is not a branch |
| `01D4E2` | b | `01D4E6` | 3 | entry is not a branch |
| `01D5DC` | b | `01D5E0` | 3 | entry is not a branch |
| `01E5EE` | b | `01E5F2` | 5 | known code |
| `01E93C` | b | `01E948` | 7 | entry is not a branch |
| `01EC78` | b | `01ECB0` | 35 | entry is not a branch |
| `01FE4C` | d | - | - | not recovered |
| `01FE6C` | d | - | - | not recovered |
| `01FE86` | d | - | - | not recovered |
| `0203B0` | b | `0203B4` | 9 | entry is not a branch |
| `041798` | b | `04179C` | 18 | entry is not a branch |
| `042C12` | b | `042C16` | 3 | entry is not a branch |
| `04382A` | b | `043832` | 4 | trailing code entry |
| `045592` | b | `045596` | 8 | entry is not a branch |
| `04569A` | b | `0456A0` | 2 | entry is not a branch |
| `04FD68` | b | `04FD6C` | 3 | entry is not a branch |
| `054A16` | b | `054A1A` | 5 | entry is not a branch |
| `054E66` | c | `055F26` | 51 | known code |
| `054FFE` | b | `055002` | 10 | entry is not a branch |
| `0551D2` | b | `0551D6` | 10 | entry runs past its slot |
| `0553E4` | a | `0553E6` | 18 | known code |
| `055658` | a | `05565A` | 18 | lowest target |
| `0557AE` | b | `0557B8` | 29 | trailing code entry |
| `055830` | d | - | - | not recovered |
| `055838` | b | `05583C` | 5 | entry is not a branch |
| `0559DC` | e | - | - | not recovered |
| `055CB4` | b | `055CBA` | 4 | entry is not a branch |
| `0562AE` | a | `0562B0` | 18 | implausible target |
| `057282` | b | `057286` | 4 | entry is not a branch |
| `05752A` | e | - | - | not recovered |
| `0575DC` | b | `0575E0` | 2 | entry is not a branch |
| `057646` | b | `05764A` | 2 | entry is not a branch |
| `0576C2` | a | `0576C6` | 4 | lowest target |
| `057DAC` | b | `057DB0` | 2 | entry is not a branch |
| `057F56` | b | `057F5A` | 13 | entry is not a branch |
| `058182` | b | `0581AA` | 2 | entry is not a branch |
| `058694` | b | `058698` | 3 | entry is not a branch |
| `0C8DA2` | b | `0C8DA6` | 4 | entry is not a branch |
| `0C8DBC` | b | `0C8DC0` | 4 | entry is not a branch |
| `0C8F90` | b | `0C8F94` | 12 | entry is not a branch |
| `0C9CD6` | b | `0C9CDA` | 32 | trailing code entry |
| `0C9D5C` | b | `0C9D60` | 10 | entry is not a branch |

The three examples used in the summary:

| site | idiom | table | length | rule that bounded it |
|---|---|---|---|---|
| `009028` | a | `00902A` | 21 | entry 0 targets `009054`, the table's end (lowest-target rule) |
| `0075D6` | b | `0075DA` | 8 | slot 9 at `0075FA` is two bytes long, not a four-byte branch |
| `004EDC` | c | `003B84` | 448 | the table runs into the level-6 handler at `004284` (known-code rule) |

Numbers, with the database as of this run:

| | before | after |
|---|---|---|
| functions | 621 | 5124 |
| instructions | 13825 | 73541 |
| code bytes | 51702 | 311266 |
| unresolved indirect sites | 4 | 4 |
| coverage idle missing | 2 | 0 |
| coverage level1 missing | 2 | 0 |
| illegal reached | 0 | 0 |
| overlaps | 0 | 0 |

The four unresolved sites before were `0162E8`, `0191E4`, `01D4E2`, `01D5DC`;
this recovery resolves all four.  The four after are different sites inside
code the recovery discovered (`0127FC`, `02DE64`, `03467C`, `038894`), all of
class `d`/`e`.

The database gained `0044B0`, `0557B2` and `06173E` entries while this work
was in progress (another task), which is why "before" here is 621 functions,
not the 619 of the first report.

Validation lines:

- `jump tables observed-not-recovered: 0`.  All 208 distinct (site, target)
  pairs that `db/indirect.txt` observed from a recovered site are inside the
  recovered tables.  This is the line that would catch a wrong length rule.
- `jump tables recovered-not-observed: 4586`.  That is the gain: table slots
  the reference runs never took.  3979 distinct addresses, of which 3763 were
  not previously function entries (the rest were already database entries).
- `indirect sites without static recovery: 17`, listed below.
- Coverage of both reference runs is now complete (`missing=0`), and
  `illegal reached` and `overlaps` stayed 0.

## Sites without static recovery

`d` = the routine pointer comes from a RAM object (`0042CE`, `004982`,
`006C8E`, `00BAA2`, `019908`, `01FE4C`, `01FE6C`, `01FE86`, `01FEA8`,
`01FEC0`, `02DE64`, `055830`).  These are the object `update`/`draw` pointers
that the game copies into RAM; the analysis cannot know them without the data
that fills the objects.

`e` = other computed transfers: `0127FC`, `03467C`, `038894` take a computed
base register and a word index; `0559DC` walks a bytecode stream, reading a
word from the stream, adding it to the pointer and calling the result; and
`05752A` takes a byte offset straight out of an object field.  None of them has
a table in ROM.

## Unit tests

`./dev check-analysis-unit` now runs 26 tests; the 10 new ones use synthetic
hand-assembled tables:

1. signed offset table bounded by its lowest target,
2. unsigned offset table bounded by its lowest target,
3. word table read through a `pc`-relative word index,
4. branch table scaled by four, bounded by the first non-branch slot,
5. branch table of two-byte entries (`rts`/`bra.s`), scaled by two,
6. long address table, bounded by an odd non-pointer word,
7. table capped by a `cmpi` compare bound,
8. an entry with an implausible branch target ends the table,
9. nested discovery: a recovered entry contains a second table, and the
   second table's target is found by the fixed point.
10. an observed target outside the recovered table produces the
    `observed-not-recovered` line and a failure.

## Commands

```
./dev check-analysis-unit
./dev analyze
./dev translate
```
