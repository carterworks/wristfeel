# Indirect targets: the static surface and its reasons

An indirect `jmp`/`jsr` (and an `rts` that returns to an address the code
pushed itself, and the RAM trampoline at `FFEA70`) whose target is not a
function entry ends the session with `TRAP pc=...` (AGENTS rule 13).  Until
2026-12-09 targets came from movies and from a heuristic table scan whose
bounds were nowhere recorded.  This note describes the static, reasoned and
measured replacement:

- `db/indirect_sites.txt`: one record per fact, every bound with its reason,
  every speculative entry with its provenance;
- `tools/indirect_surface.py`: `derive` writes the generated part of that
  file, `report` prints one line per site and the four counts, `check` is the
  gate;
- `./dev check-indirect-surface` (`mk/indirect_surface.mk`): runs the gate's
  self-test, then the gate against `tests/indirect_surface/surface.txt`.

## 1. Sites

The site list is the translator's own: every instruction with flow `jumpind`
or `callind` in any function the analysis builds (the same instructions
`ProgramFlow.jump_indirect`/`call_indirect` emit `m68k_jump` for), plus

- `r` sites: `pea ADDR` or `move.l #ADDR,(a7)`/`-(a7)` followed within eight
  instructions, with no call and no other stack change, by `rts`;
- `FFEA70`: the RAM `jmp` that `src/game/ram_trampoline.c` performs through
  the long at `FFEA72`.

Cross-check by scanning the code map: `raw_constant_stores` searches the whole
ROM, analysed or not, for `move.l #imm,(field)` into each RAM pointer field.
It found constant stores to `FFEA8C` and `FFEA72` inside code no analysis
reaches (`00BC08`, `00BC6A`, `00BDF0`, `05C40A`, `061972`): that code is
itself behind a transfer nobody has resolved, and one of its constants
(`00BDB6`) was not a function entry.

## 2. Record format (`db/indirect_sites.txt`)

`RECORD FIELDS... [-- free text]`; `#` starts a comment.  The file has two
parts: the generated part, rewritten by `derive`, and the hand-written part
below the marker line `# --- hand-written records ...`; `derive` keeps the
hand part verbatim and derives nothing for a site that has a hand record.

| record | fields | meaning |
|---|---|---|
| `table` | `SITE KIND BASE STRIDE COUNT BOUND [via@ADDR]` | a table read from the image at analysis time; KIND `bra` (the slots are the targets), `long` (32-bit addresses), `woff`/`uwoff` (signed/unsigned 16-bit offsets from BASE) |
| `list` | `SITE BASE STRIDE COUNT term@END [via@ADDR]` | COUNT records whose first long is a target, ended by a negative long at END that the reader tests before every call (00BAA2) |
| `walk` | `SITE call\|obj:+D interp@SITE ROOTS` | the targets of an object-script interpreter over every script reachable from ROOTS (`M:TABLE:N` master tables, `B:BLOCK` blocks, `S:START` scripts); opcode lengths, branch operands, `jsr (a2)` targets and routine pointers stored into `(D,a0)` come from a symbolic run of each handler of the dispatch table at `interp@` (`tools/m68k/objscript.py`) |
| `range` | `SITE START END irq@ADDR` | every instruction start from START to END: ADDR saves the PC an interrupt stacked while that code ran (006C8E) |
| `field` | `SITE closed\|hand\|open WHERE` | the site jumps through a pointer in RAM (`abs:ADDR`), an object field (`obj:+D`) or an argument register (`arg:aN`) |
| `const` | `SITE TARGET writer@ADDR[+DISP],...` | a constant the cited instruction stores into the pointer or pushes before `rts` |
| `spec` | `SITE TARGET RULE from@ADDR` | a speculative target and the data or code that pointed at it |
| `open` | `SITE WHY` | a site whose set the analysis cannot close, and why |
| `noise` | `SITE TARGET -- WHY` | an edge in `db/indirect.txt` that is not a target; TARGET must be an exception-vector routine |
| `beyond` | `SITE VALUE TARGET\|crash SOURCE@ADDR,... -- WHY` | an index VALUE (hex) that a cited source puts past SITE's table, and what the original runs for it: TARGET (code, added to R) or `crash`; SOURCE is `writer` (a constant store), `domain` (the variable's `domain` record) or `sibling` (a wider table on the same variable).  Written by `derive`; the gate recomputes source, target and outcome (section 4, values past the table) |
| `domain` | `VAR LO-HI[,LO-HI] -- WHY` | the values a RAM index variable takes, for variables with register stores the writer walk cannot bound (E57D: 0-$33); every constant writer of VAR must store inside it; WHY is required and the range is a hand assumption |
| `sibling` | `SITE OTHER -- WHY` | kept for the format only: a sibling line never excuses a value past the table; the gate fails it when the site needs no excuse and when values past the table are unrecorded (section 4) |

Bound reasons (`BOUND`), each re-checked by the gate against the image.
`limit` and `writers` are **proven** (the index cannot leave the table);
the others are **structural** (the table ends there, but the index comes from
RAM that the analysis has not bounded):

| reason | kind | the gate checks |
|---|---|---|
| `limit@ADDR` | proven | ADDR is an `andi`/`cmpi`(+`bhi`/`bcc`/`bgt`/`bge`) on the index register, on the straight-line path to the site with no branch from elsewhere landing in between, and it allows exactly COUNT entries |
| `writers@ADDR,...` | proven | the index is loaded from a RAM byte or word; the gate re-derives every writer of it (analysed code, plus any decodable store found by searching the ROM for the address in code the analysis never reached), each is a constant or an increment inside the table's own slot handlers (not in a loop), no `lea` takes the address, the cited list equals the derived one, and no value reaches COUNT |
| `next@ADDR` | structural | ADDR is the table's end and another table or analysed, non-speculative code starts there |
| `invalid@ADDR` | structural | ADDR is the table's end; `bra`: the slot is not one branch of the stride; `long`/`woff`/`uwoff`: the slot's target is odd, outside the image, inside the table, inside a known instruction or not decodable (never "not an entry", which made the bound depend on itself) |
| `ctl@SLOT` | structural | SLOT is the last slot of a `bra` table and holds a single `rts` or `jmp` (a 6-byte `jmp` slot used to be taken for the table's end) |
| `inline@SLOT` | structural | SLOT is the last slot and an analysed entry of the analysis WITHOUT the sidecar: the in-function code that follows the branch slots (the scanner's trailing code entry, kept in R).  Judged without the sidecar because the record itself makes SLOT an entry (review 0015 S6: `table 02A1D0 bra 02A1D4 4 5 inline@02A1E4`, a data slot, passed the old gate) |
| `bytes@TAB,STEP,LEN,SCALE` | structural | the index is a byte from `TAB+k*STEP`, `k<LEN` (LEN is hex), times SCALE: COUNT = largest offset / STRIDE + 1; `via@` names the instruction that reads the table.  At an indexed-mode site `via@` must be a `move.b (d,aM,dK)` with an `andi` bounding dK before it, and every value aM can hold (register bases, below) must read inside the cited bytes.  Structural because `k` is the stage byte E57D (section 7) |
| `sibling@OTHER` | structural | the table was short of OTHER on the same RAM index; `derive` added the slots up to OTHER's reach because the original runs code there; the gate checks the same index (variable and size; each table's own scale), that every added slot is code on the analysis without the sidecar, and that the reach now equals OTHER's (045F1E, 054FFE, 0364E4, 014576) |
| `peer@ADDR` | structural | ADDR is a `move.b (TAB,pc,Dn)` reading a byte table with the same RAM index (variable and size) as the site, and the bytes from TAB up to the next analysed code (on the analysis without the sidecar), scaled as the site scales its index, fill exactly the table's slots (012BF6: 6 slots, peer 012C6E reads the music table 012C92; review 0015's predicted trap) |

A `long` table read by `movea.l (aM),aN` with `via@` (02DE64) must have aM
set by a `lea (d,pc,dX)` whose base is the record's BASE.  A `bra` table read
through `jmp (d,An,dX)` (0127FC, 03467C, 038894) must have one record per
value of d plus the values An can hold, and no record more.

Field states: `closed abs:ADDR` means the gate re-derives the writer list
(`writers_of_abs` plus the raw `move.l #imm` scan) and every writer is a
`const` line of the site or one of its table reads (`via@`); `closed reg:aN`
means the gate computes the values aN can hold at the site (register bases,
below) and they must equal the site's `const` targets exactly (004982 a3,
019908 01FE4C 01FE6C 01FE86 01FEA8 01FEC0 a5); `hand` means a hand-reviewed
argument the gate cannot re-derive (`arg:`, `obj:`, and 006C8E's interrupt
argument), counted apart as `hand_reviewed`; `open` means writers exist that
store values the analysis cannot bound.

Register bases (`RegisterValues`): the values an address register can hold
before an instruction, found by walking back over every predecessor
(fall-through, branches, calls, and the transfers of known indirect sites)
to a definition: `lea`, `movea #`, `lea (d,aM)`, `movea aM`, `movea (d,aM)`
reading a long from the ROM, and `adda`/`addq`/`suba`/`subq #`.  A call is
crossed only when no function its callee closure contains writes the
register (a paired `movem` save and restore is allowed); a7, a cycle, an
entry the analysis cannot see the callers of, or more than 64 values makes
the set not closed, and the gate then fails the record that needs it.

`const` writers are checked from the ROM bytes: the cited instruction is a
`move.l #TARGET`, `pea TARGET` or `lea TARGET`; with `+DISP` it is a `lea
RECORD` and the long at `RECORD+DISP` is TARGET; a cited `adda #N` adds N to
the others.  For an `abs:` field the store must go into that field (directly,
or from the register the `lea`/`move` loaded within the next eight
instructions); for a pushed return the writer must push.

Speculative rules (`RULE`):

| rule | meaning |
|---|---|
| `trailing-slot` | the slot right after a structural `bra` table decodes as a routine and nothing excludes an index one past the end |
| `one-past-end` | the slot one past the last `bra` table of a site with no proven bound and no enumerated index is an analysed instruction start that is not an entry: index COUNT runs that code by the encoding (045F1E's shape), so the translation hosts it as a speculative entry; `derive` writes one for every such site and the gate requires exactly that set (472 today) |
| `raw-store`, `field-writer`, `pushed-return`, `interrupted-pc` | reserved |

A speculative target is never an observed one: an observed target outside R
is a refutation (section 4), not a spec.  It must decode as a valid routine
(`valid_routine`): every instruction legal, no trap/stop, no unresolved
indirect transfer, every direct branch inside the image, at most 400
instructions, and it must be NEW code: its flow may reach already-translated
code only at a function entry, and calls go to entries or to routines that
pass the same test.  The last rule exists because a speculative copy of code
that an existing function already contains makes that code "shared": the leaf
verifier then refuses the function (`not eligible: shared by 1 other
function(s)`), and a deferred instruction must belong to exactly one function.

## 3. How the translator uses it

`tools/m68k/indirect_db.py` reads the file; `db/indirect.txt` is read exactly
as before by `_read_edges` (three fields, `kind from to`), so old-format lines
from other workers merge without any change.  Three functions changed:

- `Analysis.read_db` (`tools/m68k/analysis.py`) also reads the sidecar;
  `_initial_entries` and `_indirect_targets` include `const` targets.
- `Analysis.recover_tables` replaces the heuristic scanner's table for every
  site that has `table`, `list`, `walk` or `range` records by R of that site
  (`SiteDb.reasoned_targets`, read from the image), plus its `spec` targets
  that are already entries (so `./dev analyze` sees every observed edge inside
  the recovered set); this is what corrects the over-counted tables and makes
  every R target a hard entry.
- `Analysis.add_speculative_entries` (new, run once after the fixed point)
  gives every `spec` target its own function without making it a body
  boundary: it is in the function table (`m68k_jump` and `m68k_resume` find
  it), no other function's body changes, and it cannot influence the table
  scan.  Its direct callees that are not entries become speculative too.
- `prepare_db` (`tools/translate.py`) copies the sidecar into the temporary
  database it builds when replacements exist.

There is no per-site switch in the generated code: a dispatch is
`m68k_jump(c)`, a lookup in the generated function table.  A table that gains
an entry therefore changes the function table only; a function body changes
only where a new hard entry (a `const` or `table` target) lies inside it,
where the body now ends in a guaranteed tail call to the new function.

## 4. Classes and the gate

Per site, with R = targets of reasoned records (`table`, `list`, `walk`,
`range`, `const`), S = `spec` targets and O = targets listed without a reason
(`db/indirect.txt` edges, `db/entries.txt` lines for pushed returns and the
trampoline, minus `noise`):

- `proven`: R not empty, not open, O within R, and every record proven
  (`limit`/`writers` tables, verified `const` lines, a verified `closed`
  field) or hand-reviewed (`hand_reviewed` counts those apart);
- `structural`: the same, but at least one record is structural (`next`,
  `invalid`, `ctl`, `inline`, `bytes`, `sibling@`, `peer@`, `list`, `walk`);
- `exceeding` (printed `exceeding_writer`): a proven or structural table site
  whose index has a value past the table (section 4, values past the table)
  with no `beyond` record, or with one the gate can only call `undecided`;
- `crash` (printed `crash_excused`): every value past the table has a
  `beyond` record and at least one of them takes a proven fault on the
  original;
- `sibling` (printed `sibling_excused`): a site excused only by a `sibling`
  line.  Kept as a class so the ratchet holds it at 0; since a wider
  sibling's values are themselves computed as values past the table, a
  sibling line can no longer excuse anything and the class is empty by
  construction;
- `speculative`: R empty, S not empty;
- `observed` (printed `observed_only`): the site is open (`open` or `field
  open`); its targets are the observed ones plus whatever R it has;
- `unknown`: nothing at all.

An observed target outside R at a site that is not open is a **refutation**:
the gate fails and names the site (`site X refuted: observed T outside its
reasoned set`); `derive` prints `refuted:` and never turns it into a `spec`.

`check` fails on any database error (every reason above, every `const` writer,
every `closed` field, every `noise` target, every `spec` provenance, every site
without a record, every refutation, every `beyond`, `domain` and `sibling`
line) and on the ratchet in `tests/indirect_surface/surface.txt`.  None of
these may rise: `surface` (observed_only + unknown), `not_proven` (surface +
structural + sibling + exceeding + crash), `sibling_excused`,
`exceeding_writer`, `crash_excused`, `spec_one_past_end`, `hand_reviewed`;
`proven` may not fall.  So a site can
move between the structural classes (a `beyond` record turns exceeding into
crash, or back into structural when every value past the table is code) but
the not-proven total cannot grow.  When a number improves the gate prints
`note: lower the stored ... to N` (or raise `proven`).  The self-test
(`tests/indirect_surface/selftest.py`) mutates a scratch copy of `db/` 53
ways and requires `FAIL:` each time, naming the defect where the case gives
one (and one unmodified copy that must pass; 54 cases): a table without its reason, a spec
without provenance, a site without a record, an observed edge outside its
table, the three dishonest edits of review 0010 (a made-up `const` line at an
open site, `noise 02C276 02C282`, `table 054E66 long 055F26 4 50
invalid@055FEE`), one false claim per record kind (`ctl@` on a branch slot,
`writers@` missing a writer, a moved list terminator, a walk without its
interpreter table, a range that misses its end, `closed` on an object field,
an unlisted writer of a closed field, a `+DISP` const naming another long),
each of the six ratchet keys moved the wrong way by one in the stored file,
the gap cases below, a `reg:` value without its const and a const the
register cannot hold, a missing base of 0127FC, a `bytes@` range too short
for 038894, a moved base of 02DE64, the S6 mutation (`inline@02A1E4` on a
data slot), a `peer@` table one slot too long, and the cases of values past
the table below.

### Gap sites (the 004982 -> 0049B2 trap)

`TRAP UNKNOWN TARGET 0049B2 from 004982` (round 1-1 bonus area): the site's
targets were four short stubs back to back, three of them in the database
because movies had run them, the third one missing.  The gate now computes
this shape from the image and the database (`gap_sites`, printed by
`python3 tools/indirect_surface.py gaps ...`):

- K = the site's targets (R plus observed, minus `noise`).  A member's block
  is its straight-line code up to the first instruction without fall-through
  (`bra`, `jmp`, `rts`, `rte`) or the next member it falls into.
- A dead block is code no analysed instruction covers (every byte unanalysed:
  no transfer, fall-through or table reaches it), decodes legally, has no
  member inside and ends in an instruction without fall-through.  Code that
  falls into a member (byte tables decoded as `ori`, 03467C) is not a block.
- A run is a chain of member blocks that follow each other in the image,
  directly or across dead blocks.  A **gap** is a dead block between two
  members of a run.  A run of two or more members also has **neighbours**:
  the dead block right after its last member and the dead instruction without
  fall-through that ends at its first member; in a slot run (every member a
  single instruction of one length, a branch table read through a computed
  base) a neighbour must be one instruction of that length.
- A gap or neighbour is excused only by a machine-checked record that lists
  the site's targets from the image or from verified writers: a `table`, a
  `list`, or a `closed` field.  Then the dead block is legitimately not a
  member (0576C2: four word offsets, and the dead handler 0576F6 between two
  of their targets is one no offset reaches).  `hand`, `open`, `walk`,
  `range` and `const`-only sites have no such reason, so the gate fails with
  `site S gap: M (...)`.

The self-test covers it with five cases: the `const`/edge of 0049B2 removed
(FAIL: now the `reg:a3` field names 0049B2 first); 004982 as it was before the fix (`open`, the
edges of `6c8b5dd^`: FAIL naming 0049B2); one slot of the open slot run 0127FC
removed (FAIL naming 012808); 0576C2 with its table record replaced by `open`
and its four targets as edges (FAIL naming 0576F6); and the database as it is
(PASS, no gap error for 0576C2).

Limits: a missing member whose code falls through into the next member
without a transfer is not seen (it cannot be told from data); a run of one
member has no neighbours; dead code is "dead" with respect to the analysis,
so a member that other code also reaches by a direct branch is not a dead
block and is not reported.

### Values past the table (the 045F1E -> 045F46 trap; review 0015)

`UNKNOWN TARGET 045F46 from 045F1E kind j`: routine 0117F8 stores $24 into
the word FFE63C; 045F1E read it with 9 slots (index up to $20) while 01160E,
on the same word, has 10.  Review 0015 found that the first fix (a free-text
`sibling` line could excuse a short table) passes the gate with a made-up
line (m6), and that 26 sites had a known constant writer past their table.
The gate now computes, for every table site whose index it can read, every
value that leaves the table and what the original runs for it.

Index storage (`index_storage`): the RAM variable, its size and the scale
from the variable to the byte offset, on the unique path back from the site:
`move.b`/`move.w` from an absolute address, then shifts or adds; `jmp (aN)`
after `adda dK,aN` follows dK back to `move (d,aM,dJ),dK` (the offset-word
dispatchers 009028, 00A148 and 0553E4, which the first sibling rule missed:
it saw only `jmp (d,pc,dX)` sites, 41 of 603 by my count, 47 of 599 by the
review's).  `cmp`/`tst` do not write the register.  55 of 599 table sites
have storage today; for the others (object fields, masked or computed
indexes) the gate knows no values and says nothing (section 8).

Values (`IndexModel.sources`), each one past the table's reach or between
two slots:

- `writer`: every constant store into the variable (the writer walk of
  `writers@`), masked as the site masks the index;
- `domain`: every value of the variable's `domain` record;
- `sibling`: every value up to the reach of a wider table on the same
  variable (same address and size, each table's own scale) that still lands
  on a slot of that table.

Target per value: `bra` BASE + offset; `woff`/`uwoff` BASE + the word at
BASE + offset; `long` the long there; offsets are 16-bit signed unless the
index is a long.  Outcome (`original_outcome`), judged on the analysis
WITHOUT `db/indirect_sites.txt` so that no record vouches for its own target
(`decode_outcome`), decoding forward from the target the way the 68000
would, whatever bytes are there:

- `crash`: a proven fault on the path the original must take (before any
  conditional branch, and not after a call returns, since the callee might
  not): an odd target, an illegal or line-A/F opcode (the decoder matches
  the reference disassembly over every opcode, `check-decode`), TRAP #n, a
  jump or call to an odd address, or a word/long access to an odd absolute
  or pc-relative address.  Each counts only because its vector's handler
  hangs: in this ROM every fault and TRAP vector points to 000200, `nop`,
  `nop`, `bra.s 000200`.  The record's reason names the fault;
- `code`: an analysed instruction start (an entry as before), or valid code
  over unanalysed bytes only whose every path returns or rejoins analysed
  code at an instruction start (a new entry the translation can host),
  unless another decoded target puts different instruction boundaries on
  the same bytes;
- `undecided`: everything else: valid code that starts inside an analysed
  instruction or runs through one before it rejoins (an **alternate
  decoding**: the original keeps running, but the translation has one
  instruction stream per address and cannot host it), two decoded targets
  whose boundaries conflict, a path that leaves the image, an indirect
  transfer, STOP, or a fault only after a branch or a call.

Each value must have a `beyond` record whose source, target and outcome the
gate recomputes: a code value names its target, which joins R (an entry, so
the translation runs it like the original); a crash value says `crash`: the
translation traps where the original hangs in 000200 anyway.  Round 2
called a target a crash as soon as it was inside an analysed instruction,
inside a data table or inside unanalysed code; review 0015's re-check (N1)
decoded three of those (00B756 `and.b` then the `blt` at 00B758; 011C12
`asl.w` then the `bsr` at 011C14; 011932 `btst` then the `bgt` at 011934):
the original rejoins its code and keeps running, so the translation would
trap where the original does not.  Now nothing is a crash without a decoded
fault.  Every decided value needs its record (`site S: value X past the
table is code|crash (...) and has no beyond record`); a value that is only
`undecided` has none and makes the site `exceeding`.  `derive` writes the records to a fixpoint (new targets change
the analysis) and drops the `spec` lines they cover.

A `sibling` line no longer excuses anything: the gate fails it when the
site needs no excuse, when its values past the table are not all recorded
("a sibling line does not excuse the values past the table ...; record
each with beyond"), when the two tables read different variables, and when
OTHER is not larger.

The stage byte E57D has register stores the writer walk cannot bound
(identity table 007A72 for 0-$15, 007A88, 00F3FC for $28-$33, $15 + E62A at
0135DE), so it carries `domain FFE57D 0-33`, a hand assumption: E62A is
shared scratch and its bound is not proven.  Every constant writer of E57D
is checked to be inside the domain.

Tried and dropped: a `partition` record that would have said 009028/00A148
and 014654 run in disjoint game modes.  The reset 007BE0 does not dominate
the init call 00809A (`bmi 007CCC` at 007B9C when E5BB < 0), and FFEA02 has
constant stores the analysis never reached (00EAC4 #9, 12694C, 18E8B0), so
neither argument could be checked; computing every value instead made it
unnecessary.

The self-test: 045F1E as before its fix (FAIL naming 045F1E); m6, the same
table plus a made-up `sibling 045F1E 01160E` line (FAIL: the line does not
excuse value $24); a sibling line where none is needed; one naming a table
on another variable; one naming a smaller table; a `sibling@` table one slot
too long; a `beyond` record removed (exceeding_writer rises); a wrong
target; `crash` on a code value; a target on a crash value; a writer that
stores another value; the E57D domain shrunk below a constant writer
(057CCC stores $11).

## 5. Merging with old-format edges

Another worker adds `db/indirect.txt` lines in the old format.  They need no
conversion: the reader is unchanged and every such target becomes an entry as
before.  After a merge, run
`python3 tools/indirect_surface.py derive --segment FF9000:build/gen/ramcode_ff9000.bin:ff9000`
(it re-derives the generated part with the merged edges, keeps the hand part,
and prints `refuted:` for any merged edge that lands outside a table) and
`./dev check-indirect-surface`.  A merged edge at a closed site is either
inside R (a prediction confirmed) or a refutation that fails the gate.

## 6. Numbers (2026-12-10, base eaf587e plus the coverage worker's database lines)

Before any of this work, today's database classified by the same tool
(`report --without-sidecar`, round 1): 659 sites, 0 with a reasoned set, 98
observed-only, 560 unknown.

Round 2 (review 0010), same 659 sites:

| state | proven | of which hand-reviewed | structural | observed_only | speculative | unknown |
|---|---|---|---|---|---|---|
| before the coverage merge | 58 | 8 | 594 | 3 | 0 | 4 |
| after the coverage merge | 58 | 8 | 594 | 7 | 0 | 0 |
| static-followup (2026-12-10) | 58 | 1 + 13 | 598 | 3 | 0 | 0 |

static-followup: the six probe sites and 004982 became `closed reg:` fields
(machine-checked, no longer hand-reviewed); 0127FC, 02DE64, 03467C and 038894
gained table records whose bases the gate checks (observed -> structural); 13
structural sites carry a `sibling` line and count as hand-reviewed.

static-followup round 2 (review 0015), same 659 sites:

| proven | hand_reviewed | structural | sibling_excused | exceeding_writer | crash_excused | observed_only | unknown |
|---|---|---|---|---|---|---|---|
| 58 | 1 (006C8E) | 561 | 0 | 1 (0553E4) | 36 | 3 | 0 |

The 13 `sibling` lines are gone; 012BF6 has 6 slots (`peer@012C6E`).  Of the
55 table sites whose index storage the gate reads, 38 have a value past
their table: 294 values with a `beyond` record (85 code, 209 crash) and 5
undecided (0553E4 $20 $22 $26 $2C $2E: the offset words lead to code that
branches before it reaches data).  By site: 1 closed entirely by targets
(013AF0), 36 with at least one value that crashes the original, 1 unbounded
(0553E4).

| site | index | sources | code | crash |
|---|---|---|---|---|
| 009028 | E57D byte, x2 | domain, sibling 00A148 | 6 | 26 |
| 00A1CA 00A2FA 00A3FC 00A4D2 00A69A 00AB88 00B06A 00B114 00B28A 00B45E 00B73E | FFE628 byte, x4 | writers 00A206 00AC48 (#4) 0097BE (#9), sibling 00AC1C | 1-5 each, 39 | 1-3 each, 19 |
| 0108A4 | E57D byte, x2 | sibling | 0 | 1 |
| 01160E | FFE63C word | writers 0358EA 035D5A ($320) 03A81C ($3C0) 032B7A 03337C ($600) | 1 | 2 |
| 045F1E | FFE63C word | the same writers | 0 | 3 |
| 01186A | FFE630 word | writers | 2 | 9 |
| 012DAA, 013550 | FFE642, FFE62C word | writers | 0 | 1 each |
| 013AF0 | FFE67C word, x4 | writer | 1 | 0 |
| 014654 | E57D byte, x4 | domain, sibling 014576 | 12 | 23 |
| 022DCC | FFE638 word | writers | 2 | 6 |
| 03C772 03C8EC 03CA7E 03D85C 03DB94 03DD36 03DECC 04F36A | FFE676/678/6C0/6A0-6A3/654 | writers | 0 | 1-2 each |
| 04E3F8 04E41E 04EA5A | FFE658 byte | writers | 1 each | 1 each |
| 054A16 | FFEA02 word, x4 | writers, sibling 007930 | 4 | 9 |
| 054FFE, 0551D2 | FFE500 byte, x4 | writers | 2 each | 4 each |
| 0553E4 | E57D byte, x2 | domain, sibling | 1 | 29 (+5 undecided) |
| 055658 | E57D byte, x2 | domain, sibling | 10 | 25 |
| 0562AE | E57D byte, x2 | domain, sibling | 0 | 35 |

`python3 tools/indirect_surface.py beyond ...` prints the full table (site,
storage, value, sources, target, outcome and why).  Review 0015 MF3 named 26
sites with a known constant writer past the table; all 26 are in this table,
with the E57D sites 009028 and 00A148's partner 0553E4 that the first
sibling rule could not see.

Translation: 5,302 functions with edges-2 -> 5,384 with the `beyond`
targets (82 new entries; the other code values were entries already),
untranslated 0, `./dev analyze` 0 overlaps.

Round 3 (review 0015 re-check, N1), same 659 sites:

| proven | hand_reviewed | structural | sibling_excused | exceeding_writer | crash_excused | observed_only | spec_one_past_end |
|---|---|---|---|---|---|---|---|
| 58 | 1 | 561 | 0 | 27 | 10 | 3 | 472 |

The same 299 values past the table, decoded: 87 code (85 analysed
instruction starts, 2 new code over unanalysed bytes: 045F1E $320 -> 046242
and 055658 $13 -> 055676, inside its own offset table), 133 crash with a named fault, 79 undecided (70
alternate decodings: 63 targets that run through analysed instruction bytes
and rejoin at 57 instruction starts, 4 of them conflicting decodes of
unanalysed bytes; 9 faults that follow a branch or a call).  Of round 2's 209
crash records, 76 were not faults: they are now code or undecided.
exceeding_writer rises 1 -> 27 and crash_excused falls 36 -> 10: the honest
figures under the stricter rule (the stored numbers were edited once, for
this).  The FFE63C sites: 01160E $320 and $600, 045F1E $3C0 and $600 are
alternate decodings; 01160E $3C0 -> 0119D2 and 045F1E $320 -> 046242 are
code.

| site | index (var.size*scale) | sources | code | crash (proven fault) | undecided: alternate decoding | undecided: other | class |
|---|---|---|---|---|---|---|---|
| 009028 | FFE57D.1*2 | domain, sibling | 6 | 14 | 12 | 0 | exceeding |
| 00A1CA | FFE628.1*4 | sibling, writer | 3 | 0 | 2 | 0 | exceeding |
| 00A2FA | FFE628.1*4 | sibling, writer | 4 | 0 | 1 | 0 | exceeding |
| 00A3FC | FFE628.1*4 | sibling, writer | 4 | 0 | 2 | 0 | exceeding |
| 00A4D2 | FFE628.1*4 | sibling, writer | 3 | 1 | 1 | 0 | exceeding |
| 00A69A | FFE628.1*4 | sibling, writer | 4 | 0 | 2 | 0 | exceeding |
| 00AB88 | FFE628.1*4 | sibling, writer | 3 | 0 | 3 | 0 | exceeding |
| 00B06A | FFE628.1*4 | sibling, writer | 4 | 1 | 1 | 0 | exceeding |
| 00B114 | FFE628.1*4 | sibling, writer | 4 | 0 | 1 | 0 | exceeding |
| 00B28A | FFE628.1*4 | sibling, writer | 5 | 0 | 1 | 0 | exceeding |
| 00B45E | FFE628.1*4 | sibling, writer | 1 | 0 | 1 | 0 | exceeding |
| 00B73E | FFE628.1*4 | sibling, writer | 4 | 0 | 2 | 0 | exceeding |
| 0108A4 | FFE57D.1*2 | sibling | 0 | 1 | 0 | 0 | crash |
| 01160E | FFE63C.2*1 | writer | 1 | 0 | 2 | 0 | exceeding |
| 01186A | FFE630.2*1 | writer | 2 | 8 | 1 | 0 | exceeding |
| 012DAA | FFE642.2*4 | writer | 0 | 1 | 0 | 0 | crash |
| 013550 | FFE62C.2*2 | writer | 0 | 0 | 0 | 1 | exceeding |
| 013AF0 | FFE67C.2*4 | writer | 1 | 0 | 0 | 0 | structural |
| 014654 | FFE57D.1*4 | domain, sibling | 12 | 11 | 12 | 0 | exceeding |
| 022DCC | FFE638.2*1 | writer | 2 | 2 | 4 | 0 | exceeding |
| 03C772 | FFE676.2*1 | writer | 0 | 2 | 0 | 0 | crash |
| 03C8EC | FFE678.2*1 | writer | 0 | 1 | 0 | 0 | crash |
| 03CA7E | FFE6C0.2*1 | writer | 0 | 1 | 0 | 0 | crash |
| 03D85C | FFE6A0.1*1 | writer | 0 | 1 | 0 | 0 | crash |
| 03DB94 | FFE6A1.1*1 | writer | 0 | 1 | 0 | 0 | crash |
| 03DD36 | FFE6A2.1*1 | writer | 0 | 1 | 0 | 0 | crash |
| 03DECC | FFE6A3.1*1 | writer | 0 | 0 | 1 | 0 | exceeding |
| 045F1E | FFE63C.2*1 | writer | 1 | 0 | 2 | 0 | exceeding |
| 04E3F8 | FFE658.1*1 | writer | 1 | 0 | 1 | 0 | exceeding |
| 04E41E | FFE658.1*1 | writer | 1 | 0 | 1 | 0 | exceeding |
| 04EA5A | FFE658.1*1 | writer | 1 | 0 | 1 | 0 | exceeding |
| 04F36A | FFE654.1*1 | writer | 0 | 1 | 0 | 0 | crash |
| 054A16 | FFEA02.2*4 | sibling, writer | 4 | 4 | 5 | 0 | exceeding |
| 054FFE | FFE500.1*4 | writer | 2 | 1 | 3 | 0 | exceeding |
| 0551D2 | FFE500.1*4 | writer | 2 | 2 | 2 | 0 | exceeding |
| 0553E4 | FFE57D.1*2 | domain, sibling | 1 | 29 | 0 | 5 | exceeding |
| 055658 | FFE57D.1*2 | domain, sibling | 11 | 15 | 6 | 3 | exceeding |
| 0562AE | FFE57D.1*2 | domain, sibling | 0 | 35 | 0 | 0 | crash |

totals: sites 38, values code 87, crash 133, alternate decoding 70, other undecided 9

One past the end (kind i: inline `bra` tables; kind ii: offset and long
tables), over the table sites with no enumerated index and no proven bound:
535 inline tables, of which index COUNT lands on an analysed instruction
start that is not an entry at 472 (each now a `one-past-end` spec), on an
entry at 24, inside an instruction at 11 and on unanalysed bytes at 28; 8
offset/long tables, none of them on a non-entry instruction start (5 odd or
outside, 2 entries, 1 unanalysed), so nothing is added there.  The 472 specs
add 471 functions (5,386 -> 5,857), 8,826 translated instructions, 2,340,627
bytes of generated C (27.85 MB -> 30.19 MB, +8.4 %) and 5,665 duplicated
instructions (11,025 -> 16,690): a speculative entry is a separate function
that copies its host's code from that point, and no host body changes.

Movie coverage (`build/movies/coverage/*/coverage.bin` of the main checkout,
2026-12-09: attract, idle, level1, options, pause, random, round1_long,
sound_test; boss_rush, grab_b, round_select, sound_theater, time_attack and
user_round1_clear have no coverage data): 76 of the 599 table sites ran in
at least one movie.  The 523 that never ran, as runs of consecutive table
sites (count): 00A2FA-00B73E (13), 00F9B4-00FBA4 (2), 01048A-0106D0 (2),
010C56-01436C (15), 014E0E-014E2E (2), 0163C8 (1), 016718 (1),
0194EC-01C0FC (2), 01D4E2-01DE48 (3), 02062E (1), 0208C2-022DF0 (29),
023432-0322F6 (120), 032C74-0414EC (146), 042D14-0431EE (5),
0438BE-043CDA (3), 0444C4-0453C2 (8), 045B8A-04FC04 (119),
0500F0-05209A (18), 0534AA-0540CC (12), 057B28 (1), 059084-05F92E (15),
06075A-060EC8 (5).  01160E, 045F1E and their FFE63C writers 0358EA, 035D5A,
03337C, 03A81C ran in none of the eight (032B7A in sound_test only), so the
data cannot show a writer and its dispatcher in the same mode.

`derive` writes byte-identical records before and after the merge: no merged
edge changed a reasoned set.  Of the 62 merged edges, 17 land at proven or
structural sites and all 17 are inside R (004982, 019908, 01FEA8, 01FEC0,
00BAA2, 02C276, 036FBE, 03C772, 03C8EC, 03EA3E); 8 land inside the script
walk at the open sites 055830/0559DC; 37 land at open sites with no reasoned
set (0127FC, 02DE64, 03467C, 038894).  None is refuted.

Proven: 48 pushed returns, 1 `limit@` table, 1 `writers@` table (017924,
index FFAEE2: 8 constant writers, largest index 1 of 2) and 8 hand-reviewed
sites (006C8E, 004982, 019908, 01FE4C, 01FE6C, 01FE86, 01FEA8, 01FEC0).
Structural: 578 `bra` tables (all derived), 9 offset tables, 4 long tables, 0042CE and
FFEA70 (closed fields whose table reads rest on E57D), 00BAA2 (list).

Bound reasons of the 597 `table` lines: `invalid` 532, `inline` 26, `ctl` 20,
`next` 13, `bytes` 4, `limit` 1, `writers` 1.

The index-writer walk (`derive --walk-report`, every `bra` table not bounded
by `limit@`, 578 tables; `build/work/static-indirect/index_walk.txt` in the
delivering worktree):

| outcome | tables |
|---|---|
| proven by a closed writer set (`writers@`) | 1 (017924) |
| extended: the table's own slot handlers store index = COUNT, and the slot there is in-function code | 2 (048168 +1 slot 048180, 030F02 +1 slot 030F2E) |
| index is an object field (+16 287, +17 73, others 23): written through other address registers and by computed stores all over the code; no closed writer set | 383 |
| index is a RAM variable with a computed writer (39) or an address taken by `lea` (1) | 40 |
| index is not a plain load: masked after scaling (56), a branch lands between load and dispatch (44), high byte not cleared (21), defined before a branch or call (10), computed or loaded another way (`subq`, `addi`, `rol`, postincrement, ... 21) | 152 |

The object-field search is not a proof (it follows only the table's own slot
handlers, path by path, one call level deep); it is used only to find an
index past the end, which it did exactly at the two tables review 0010's own
walk called plausible.

Translation (merged state): 5,202 functions on the base -> 5,296 (5,294 hard,
2 speculative), worklist code bytes 318,264 -> 321,014, untranslated 0
(5,298 and 321,016 once 01205E's slot is registered, merge 0021k); 108
previously translated bodies change, each only by being cut at a new entry
(a block-by-block diff: every remaining block identical once the tail call is
put back as the `goto` it replaced, every removed block inside a new
function).

The three over-counted tables of round 1 stay corrected (`003B24` 24 entries
`next@003B84`, `03766E` and `0376F4` 6 entries each).

The 15 tables that end in an `rts`/`jmp` slot named in review 0010,
plus 01160E, 01E5EE, 03C772, 03C8EC and 03EA3E, carry that slot as a hard
entry (`ctl@`, 20 tables).  01205E got its `ctl@012086` (and the trailing
spec 01208A) at merge 0021k: registering the slot makes fn_012062 a tail
call, so the check-verify-leaf fixture `clean_012062` was replaced by
`clean_013984`, another clean dispatch-slot no-op leaf; 26 tables keep the scanner's trailing code entry (`inline@`,
including 0C9CD6 with all 32 sound commands).

## 7. What remains open, and what would close it

Ranked by how likely a normal play-through is to meet it:

| rank | site(s) | state | why open | would close it |
|---|---|---|---|---|
| 1 | about 575 structural `bra` tables | structural | the index field has writers the analysis cannot bound; an index exactly COUNT lands on in-function code (now registered where the slot handlers store it: 048168, 030F02) | object-type-aware writer analysis (which code writes +16/+17 of which object type) |
| 2 | 055830, 0559DC | observed | the script walk follows the master tables, blocks and two constant stores to +10; six computed stores to +10 install scripts it does not reach, and 3 observed targets (0573C4, 05960E, 057F24) lie there | follow the computed +10 stores (they load from per-object tables) |
| 3 | 05752A | observed | byte offset from an object field | writer analysis of the field |
| 4 | the 27 exceeding sites (section 6, round 3) | exceeding | 70 values are alternate decodings: valid code inside an analysed instruction that rejoins the known stream; the original runs it, the translation would trap.  9 more fault only after a branch or call.  01160E/045F1E on FFE63C first, the variable that trapped once | an alternate-decoding entry in the analysis and translator (below), or oracle runs that show which writers run while their dispatchers do |
| 5 | 014654, 009028, 055658, 0562AE, 0108A4, 0553E4 (and 0042CE, FFEA70 through `bytes@`) | exceeding or crash_excused | rest on the stage byte E57D.  Every value up to $33 is decoded: 014654 has 12 code (now targets), 11 proven faults and 12 alternate decodings.  E57D's domain is an assumption: constant stores are at most $11; register stores give $12-$15 (007A72/007A88), $15 + E62A (0135DE) and $28-$33 (00F3FC at 00F4F6, undone by $28 at 00F7EC).  014654 runs in mode $54; the store 054B62 (`E57D := E5BE`) is the exit from that mode, not the value 014654 sees.  At 054DDE E57D is the value the mode was entered with, and `bsr 0553D0` at 054DC4 runs 0553E4 first in the same frame, so 014654 is safe exactly when 0553E4 is (review 0015 S2) | the same run or analysis |
| 6 | an index two or more past the end, or negative | not modelled (index COUNT at the 472 inline tables is a `one-past-end` spec) | | |

The alternate-decoding entry (not done: the files are the analysis and
translation owners', and `./dev analyze` fails on any overlap by design).
What it needs, sized: a record (`beyond SITE VALUE TARGET alt@REJOIN`) so
the target joins R; in `tools/m68k/analysis.py` a function kind whose body
is the instructions from TARGET up to the rejoin address, kept out of the
global code map's overlap accounting, with the rejoin made an entry (a cut
of its host, as `beyond` code targets are today) so the body ends in a tail
call; in `tools/analyze.py` the overlap check exempting those bodies; the
per-address owner maps in callgraph, names and the worklist accepting two
owners at different boundaries.  About 100-150 lines across those files plus
a self-test fixture (00B756: `and.b -(a0),d0` then the `blt` at 00B758); it
would add 63 functions and up to 57 entries at rejoin points.

E57D is stated once here: no E57D-dependent site is counted proven.

A structural bound refuted by play (pass 0021n): 045F1E (`bra` table at
045F22, index word FFE63C) was derived as 9 entries `invalid@045F46`.  In round
2-1, 0117F8 stores 0x24 into FFE63C once the flood arena's third creature wave
is dead, and 045F1E jumps on it in the same frame to 045F46, the code right
after the nine branch slots (also slot 04's target): `UNKNOWN TARGET 045F46
from 045F1E kind j`, frame 39357 of movies/long/trap_round2_1_flood.txt.  The
site is now a hand record of 10 entries `inline@045F46`, still structural:
FFE63C's round 2-1 writers are constants 4..0x24, but it has computed writers in
other stages.  The sibling dispatch 01160E on the same word already had 10
entries (`ctl@011636`).  So `invalid@` says where the table's bytes stop, not
where the index stops; checking the writers of each table's index (rank 1) is
the follow-up.
Pass 0021o replaced that hand record with the static follow-up's derived
`table 045F1E bra 045F22 4 10 sibling@01160E` (the same 10 slots, reasoned
from the sibling dispatch); the `j 045F1E 045F46` edge stays in
db/indirect.txt.

The player and the grab (`report --reach`): the player state dispatcher
035822 (82 functions) reaches 6 sites and the grab 04166C/041B4A (38
functions) 1 site, all of them structural `bra` tables (none proven, none
open).  The player probe sites 019908, 01FEA8 and 01FEC0 are hand-reviewed
with four targets each (round 1 listed two; review 0010 MF2).

## 8. Limits

- Proven is proven only under the tool's model of the code: writers in code
  the analysis never reached are found by decoding every place the ROM holds
  the field's address (`writers@`) or by the raw `move.l #imm` scan
  (`closed` fields); a store through a computed address register is not seen.
- Hand-reviewed sites (1: 006C8E) rest on an argument the gate cannot
  re-derive; its `const` lines are checked byte for byte, its completeness is
  not.
- Values past the table are computed only at the 55 of 599 table sites whose
  index is a plain load of a RAM variable (section 4).  017924 is proven by
  `writers@`; the other 543 (object fields, masked or computed indexes) have
  no enumerated writers: their bound is the structural one alone.  "An
  indirect jump to an entry cannot trap" bounds little there: index COUNT
  lands on an entry at 28 of the 543, on an analysed instruction start that
  is not an entry at 472 (mostly the code right after the branch slots: the
  original runs it, the translation would trap), inside an instruction or
  outside the image at 16 and on unanalysed bytes at 27; index COUNT+1 lands
  on an entry at 3.  The `bytes@` field sites 0042CE and FFEA70
  read E57D through the pair tables 008F50/056150 and are reported, not
  gated: up to $33 they give 6+6 and 25+18 crash values, one value (17 at
  0042CE -> 00537A) that is code outside R but an existing entry (cannot
  trap), and one undecided (FFEA70, 17).
- A crash is proven only as far as the decoder matches the 68000 (checked
  against the reference disassembly by `check-decode`) and the fault vector
  hangs (all of them point to 000200 in this ROM).  Faults that follow a
  conditional branch or a call are not counted.
- A `one-past-end` spec runs the following code where the original would;
  it is speculative (nothing shows an index reaches COUNT) and is never
  executed by a movie unless such an index occurs.
- `domain FFE57D 0-33` is a hand assumption (E62A is shared scratch); the
  gate checks only that no constant writer leaves it.
- An `original_outcome` of code says the original runs code there, not that
  it does anything useful; a crash value traps in the translation where the
  original runs garbage, which rule 13 accepts.
- The FFE628 stage-script tables are crash_excused, not proven: review 0015
  S4 shows a partition by the 00A148 stage selector would prove them; the
  gate does not compute it (a partition record was tried and dropped,
  section 4).
- Speculative entries (2 functions: 012C0A, 026E64) are translated but
  never executed by any movie.
- The object-script walk derives opcode lengths from the handlers by a small
  symbolic run (a2 = opcode address + constant + signed words read from the
  script); a handler that changed a2 in another way would stop the walk at
  that opcode (none does today: every one of the 28 opcodes has a length).
