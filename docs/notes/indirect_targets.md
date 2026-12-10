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
| `inline@SLOT` | structural | SLOT is the last slot and an analysed entry: the in-function code that follows the branch slots (the scanner's trailing code entry, kept in R) |
| `bytes@TAB,STEP,LEN,SCALE` | structural | the index is a byte from `TAB+k*STEP`, `k<LEN`, times SCALE: COUNT = largest offset / STRIDE + 1; `via@` names the instruction that reads the table.  Structural because `k` is the stage byte E57D (section 7) |

Field states: `closed` (only `abs:`) means the gate re-derives the writer list
(`writers_of_abs` plus the raw `move.l #imm` scan) and every writer is a
`const` line of the site or one of its table reads (`via@`); `hand` means a
hand-reviewed argument the gate cannot re-derive (`arg:`, `obj:`, and 006C8E's
interrupt argument), counted apart as `hand_reviewed`; `open` means writers
exist that store values the analysis cannot bound.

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
  `invalid`, `ctl`, `inline`, `bytes`, `list`, `walk`);
- `speculative`: R empty, S not empty;
- `observed` (printed `observed_only`): the site is open (`open` or `field
  open`); its targets are the observed ones plus whatever R it has;
- `unknown`: nothing at all.

An observed target outside R at a site that is not open is a **refutation**:
the gate fails and names the site (`site X refuted: observed T outside its
reasoned set`); `derive` prints `refuted:` and never turns it into a `spec`.

`check` fails on any database error (every reason above, every `const` writer,
every `closed` field, every `noise` target, every `spec` provenance, every site
without a record, every refutation) and on the ratchet in
`tests/indirect_surface/surface.txt`: `surface` (observed_only + unknown) and
`structural` may not rise, `proven` may not fall, so a structural site can
only move to proven.  When a number improves the gate prints `note: lower the
stored ... to N` (or raise `proven`).  The self-test
(`tests/indirect_surface/selftest.py`) mutates a scratch copy of `db/` sixteen
ways and requires `FAIL:` each time: a table without its reason, a spec
without provenance, a site without a record, an observed edge outside its
table, the three dishonest edits of review 0010 (a made-up `const 0127FC
012800 writer@0127FC`, `noise 02C276 02C282`, `table 054E66 long 055F26 4 50
invalid@055FEE`), one false claim per record kind (`ctl@` on a branch slot,
`writers@` missing a writer, a moved list terminator, a walk without its
interpreter table, a range that misses its end, `closed` on an object field,
an unlisted writer of a closed field, a `+DISP` const naming another long) and
a ratchet one below the current structural count.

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
| 4 | 0042CE, FFEA70, 0553E4, 055658, 0562AE, 00BAA2 | structural | rest on the stage byte E57D < 18 (the pair table 056150, the stage-indexed offset tables) or on E67E = 0 (00BAA2); every constant store to E57D is at most $11, but E57D also has register stores (00772C 00775A 007780 007A14 007B6E 00BED4 00EBFE 00F4F6 00F7EC 0135DE 054B62 054B8E) | a value analysis of those register stores |
| 5 | 0127FC, 03467C, 038894, 02DE64 | observed | `jmp (0,aN,dX.w)` with aN set by a `lea` before a shared `bra`; the coverage worker listed every slot by hand, so every reachable target is already an entry | a path-sensitive base register |
| 6 | an index two or more past the end, or negative | not modelled | | |

E57D is stated once here: all four E57D-dependent groups are structural, none
is counted proven.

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
- Hand-reviewed sites (8) rest on arguments the gate cannot re-derive; their
  `const` lines are checked byte for byte, their completeness is not.
- Speculative entries (2 functions: 012C0A, 026E64) are translated but
  never executed by any movie.
- The object-script walk derives opcode lengths from the handlers by a small
  symbolic run (a2 = opcode address + constant + signed words read from the
  script); a handler that changed a2 in another way would stop the walk at
  that opcode (none does today: every one of the 28 opcodes has a length).
