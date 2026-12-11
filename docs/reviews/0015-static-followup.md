# Review 0015: static-followup (gap rule, register values, table bases, sibling rule)

Reviewer: Claude Opus 5.5, a fresh agent that had no part in the work. Under review: the uncommitted
work in worktree `t3-9dcab67f-…` (base eb8e684) and its delivery in MAIN `build/work/static-followup/`
(`edges-1.patch`, `edges-1-045F1E.patch`, `tools-3.patch`, `tools-3-cumulative.patch`, `DELIVERY-1.md`,
`DELIVERY-tools-3.md`). I read AGENTS.md, review 0010, `docs/notes/indirect_targets.md`, the diffs of the seven
changed files, and the ROM code at the addresses below (disassembled to the terminal only; nothing from the
ROM is copied here except addresses, a few table values and reasoning). I did not read `$GPGX_SRC` or
third-party code under `oracle/`. I made no git writes. My scripts, database copies and outputs are in the
worktree's `build/work/review-0015/`. I ran only `check-indirect-surface` (and its self-test),
`check-callgraph-tables`, `callgraph`, and the gate's `check`/`report` on scratch database copies; no translate,
build, test or real-time check.

One side effect to report: a shell-quoting slip in my first callgraph rebuild dropped `--out`, so
`tools/callgraph.py` wrote the worktree's `build/analysis/callgraph.{json,txt}` with only the idle coverage.
I restored them with `./dev callgraph` (the canonical make rule, current code and db). The next
`./dev check-callgraph-tables` gives `PASS: check-callgraph-tables tables=605 table_edges=5697`.

## For the owner

The gate now catches the two traps the owner and play-ahead found, and it computes more than before:
- dead code beside a site's targets fails it (004982 → 0049B2);
- the values of an address register at a `jmp (aN)` are computed, not copied from the database;
- table bases and byte-index ranges are re-read from the ROM;
- two tables indexed by the same RAM variable must allow the same largest index (045F1E → 045F46).

What the gate still does **not** guarantee: that an index never goes past its table. For about 600 tables,
"structural" still means "the table's shape is right"; nobody has shown which values the index takes.

The new sibling rule can be silenced by one line of free text. With that line, the exact state that
trapped at 045F1E passes the gate, and no ratchet moves.

I found one table where the game itself stores a value past the end:
- **012BF6**, the per-frame routine of round 4-1 (stage 9).
- The author left it "structural" because the writer is outside the table's own code. That is not a safety
  argument.
- I predict `UNKNOWN TARGET 012C0E from 012BF6 kind j` in round 4-1.

## Verdict

**ADOPT WITH CHANGES.**

The tools are sound and the positive controls are real:
- the gap rule, register values, table bases, `bytes@`/`via@` checks, `sibling@` derivation and the
  callgraph builder fix;
- my own mutations fail as they should;
- the per-site class lists move exactly as claimed.

Fix MF1-MF3 before the counts line is read as a statement about traps.

## Must fix

**MF1. A `sibling SITE OTHER -- WHY` line satisfies the gate by text alone.** The site stays `structural`,
and `hand_reviewed` is not ratcheted.

Where the excuse is taken:
- `sibling_errors` skips the site on `if site in site_db.siblings` (`tools/indirect_surface.py:834`);
- `verify` checks only that OTHER is in the same group and larger;
- `classify` counts the site as structural plus hand (`tools/indirect_surface.py:1315`);
- `RATCHET = ("surface", "structural", "proven")` (`tools/indirect_surface.py:1977`).

Mutation m6: the pre-fix 045F1E line (`4 9 invalid@045F46`) plus `sibling 045F1E 01160E -- reviewer:
made-up reason, the trap of 045F1E`. The gate prints:
```
== m6 rc=0
PASS: check-indirect-surface proven=58 structural=598 observed_only=3 speculative=0 unknown=0 hand_reviewed=15
```
Without the line (m2), the same database fails as intended:
```
== m2 rc=1
error: site 045F1E sibling: its table allows index 20 of the word at FFE63C, site 01160E allows 24; extend the table or say why with a sibling line
```

The 13 lines are visible as `hand_reviewed=14`. But that number may rise freely, and the sites stay inside
`structural=598`.

014654's own line (`db/indirect_sites.txt:768`) says "weak, not bounded … the index can reach 12-14, past
the 18 slots". It is still accepted as an excuse, and the site is counted structural. A line that states
the table is not bounded is not a reason for the table's bound.

Required:
- ratchet `hand_reviewed` (fail when it rises);
- report sibling-excused sites as their own class or count, not inside `structural`;
- class 014654 as `open` (surface) or give it a real bound. See S2 for what bounds it in practice.

**MF2. Predicted trap at 012BF6 (round 4-1, stage 9): `UNKNOWN TARGET 012C0E from 012BF6 kind j`.**

The table (`db/indirect_sites.txt:43-44`):
- `table 012BF6 bra 012BFA 4 4 invalid@012C0A`;
- `spec 012BF6 012C0A` (slot 4, a routine; an entry in the translation);
- index = byte FFFE90 × 4.

Facts, from the analysis (`build/work/review-0015/refs.py`, `to.py`, `isfn.py`) and the ROM:
- 012BEC is called unconditionally from 012BD0 (`bsr` at 012BE0). 012BD0 is slot 9 of the stage
  dispatcher 0108A4 (`E57D`), so it is stage 9's per-frame routine.
- The same routine calls 012C5C first. 012C5C reads the same byte FFFE90 (`andi #7`) as an index into a
  music byte table at 012C92. That table has exactly six bytes before code: `1B 05 06 07 08 12`, then `43 F8`
  (a `lea`). So the designed range of FFFE90 is 0-5.
- The writers of FFFE90:
  - 009738: start value from the table at 00976A (0, 2, 3);
  - 009764: restore from the checkpoint save, which 00ED58 saves from FFFE90 itself;
  - **0305B0: `move.b #5`**, in the routine reached through slot 5 (03056A → 0305A0) of the object dispatch
    030552, taken when `($18,a0) == $40`;
  - 031064: `addq.b #1` (object routine 030F12).
- Index 5 → 012BFA + $14 = **012C0E**: an instruction start inside fn_012C0A, not an entry
  (`012C0E entry=False insn_start_in=['012C0A']`).
- The translation dispatches every indirect jump through `m68k_jump` → `m68k_find`
  (`src/platform/m68k_rt.c:288-296`). A non-entry traps there.
- On hardware, index 5 is harmless. After `add.w d0,d0` Z=0, so the `beq` at 012C0E is not taken, then
  `cmpi.b #3,d0` (d0=$14) → `rts`. So the original game can do this silently.

I did not run round 4-1. The one unproven link is that the 030552 object appears in stage 9. FFFE90 is only
initialised by stage 9's init (00968E) and only read by stage 9's routine, so another stage writing it would
be meaningless.

Database change:
- make 012C0A a hard slot and add 012C0E as an entry and a target of 012BF6 (index 5);
- bound the table at 6 by the six-entry music table that the same routine reads with the same byte. This is
  a structural reason the gate could check (same RAM byte, table length before code).

**MF3. "The exceeding writer runs only outside the table's handler code" is not a safety argument.** 14 sites
rest on it, all left structural:

01160E 01186A 012BF6 012DAA 013AF0 022DCC 03C772 03D85C 04E3F8 04E41E 04EA5A 04F36A 054FFE 0551D2

I reconstructed this list from the author's `idxwriters.py`: its "constant writer beyond the table" output is
26 sites, minus the 11 FFE628 lines and 054A16.

The index is global RAM. A writer anywhere that runs while the dispatcher still runs feeds it. Being outside
the handlers is the normal case, not the safe one. MF2 is a counterexample: the writer 0305B0 is in an
object routine, not in 012BF6's handlers.

Two more I read and could not settle either way:
- **01160E (FFE63C).** The word is shared stage scratch with 40 writers, among them `#$320` at 0358EA in
  the player code 03583C and `#$3C0` at 03A81C. This is the variable of the 045F1E trap.
- **013AF0 (FFE67C).** 18 writers of mixed width (`bset`/`bclr`, long stores, `#$C` at 00AB02 in a stage
  script).

Required:
- the delivery must list the 14 sites in the database or the notes;
- the counts line must carry them as a separate number (e.g. `structural_exceeding=14`), ratcheted
  downwards;
- each site leaves that number only by a table extension, a proven bound, or a reason the gate checks.

## Should fix

- **S1. `check-callgraph-tables` can pass on a stale graph.** `CALLGRAPH_DB` (`mk/callgraph.mk:4`) does not
  list `db/indirect_sites.txt`. `check_tables` re-reads the existing json.
  - In the worktree the json was 13:12, older than `db/indirect_sites.txt` (13:21), so the author's PASS
    line was on a graph built before the last db edits.
  - A fresh build gives the same result: `PASS: callgraph functions=5301 edges=18032 tables=605
    table_edges=5697`, then `PASS: check-callgraph-tables tables=605 table_edges=5697`.
  - Add the file to `CALLGRAPH_DB`. That is an integrator change (`mk/` is not the author's).
- **S2. 014654: the line's account of E57D is wrong, and a better bound exists.**
  - 054B62 (`E57D := E5BE`) is in slot 2 of 054A16, which sets `EA00 = 8` (054B32). It is the exit from
    mode $54, not the value 014654 sees.
  - At 054DDE (slot 1), E57D is the value mode $54 was entered with: $B or $10 (007A50/007A6A after
    `bsr 00EA1C`), 4 or 2 (054990), 8 (00E532), or, via 007A3E → slot 7 → slot 8 → 00EA02, the next stage
    when `7A92[E57D] ≠ 0`. That last path includes $12 (round 7-1): `7A92` is `01 00 00` ×7, then `FF`.
  - If mode $54 ever ran slot 1 with E57D=$12, `bsr 0553D0` at 054DC4 runs first in the same frame. 0553E4
    then reads word 05540A (`7000`) as an offset and jumps to 05C3E6, which is data (`$F00F`, a line-F
    opcode on hardware). That suggests the shipped game never does this.
  - Every E57D store reachable between 054DC4 and 054DDE is below $12 (057CAA #7, 057CCC #$11, 05F1DC #3,
    060E5C #4).
  - So 014654 is no more exposed than 0553E4. The honest statement is: "safe exactly when 0553E4 is", and
    one oracle run through the round 6 boss → round 7-1 transition, logging `EA00`/`E57D`, settles both.
  - Correct `docs/notes/indirect_targets.md:356` and the line's text.
- **S3. The ratchet needed a manual rise for a legitimate improvement.** Ratchet `surface` and
  `surface + structural` instead of `structural` alone. Then observed → structural passes without editing
  the stored number, and the header's "one allowed rise" exception goes away.
- **S4. The 11 FFE628 lines can be machine-checked**, and I checked them mechanically
  (`build/work/review-0015/ffe628.py`):
  - all 46 `addq.b #1` stores to FFE628 sit in the slot handlers each line names;
  - no stage's increments can carry the step past its table;
  - the constant stores (inits 0/2/9, 00A206 and 00AC48 #4 in stages 0 and B only, 03DF2C #3, 054BA8 with
    d0 = 0 from the slot-0 dispatch, 007BE0/00EDB8 after `moveq #0`) all fit.

  The partition by the 00A148 stage selector is exactly what a gate rule could compute. Then these become
  proven-by-tool instead of hand.
- **S5. Note numbers:** `indirect_targets.md:260` says the sibling rule sees "41 of 603 table sites". My count
  with the same `index_storage` is `table sites 599 with abs index storage 47`, in 7 groups.
- **S6. `sibling@` and `next@` "is analysed code" is circular after the record is applied.** The record makes
  the slot an entry. Validate against the analysis without the record, as review 0010 S4 asked. I did not
  build a mutation that shows a false pass.

## Confirmed claims and how

- **Positive control 004982** (m1: `const 004982 0049B2/0049BC` removed, field back to `hand arg:a3`, edges
  removed):
  ```
  == m1 rc=1
  error: site 004982 gap: 0049B2 (after run 00499C-0049A6) is dead code inside or next to its targets and not in the database; bound the table with a reason or add the member
  ```
- **Positive control 045F1E:** m2 above.
- **The integrator's form passes:**
  - m2b (`4 10 inline@045F46` + `j 045F1E 045F46`): `PASS … hand_reviewed=14`.
  - On a scratch copy of MAIN (`build/work/review-0015/main`), I applied the integrator's form, then
    `patch -p1 --dry-run` of `tools-3-cumulative.patch` and `edges-1.patch` (both clean), then the patches.
    The self-test and the gate give `PASS: indirect-surface-selftest cases=31` and
    `PASS: check-indirect-surface proven=58 structural=598 observed_only=3 speculative=0 unknown=0 hand_reviewed=14`.
  - The resulting sidecar equals the worktree's except the 045F1E line.
- **My mutations** (scratch copies in `build/work/review-0015/<name>/db`):

  m3, an interior member of a closed table removed (`const 0042CE 00D3BA` and its edge):
  ```
  error: line 677 field 0042CE: writer 01180C stores 00D3BA, which no const line lists
  FAIL: check-indirect-surface 1 database errors
  ```
  m4, sibling 04E41E shrunk 4 → 3:
  ```
  error: line 530 table 04E41E: the slot at 04E42E could be an entry (one 4-byte branch)
  error: site 04E41E sibling: its table allows index 8 of the byte at FFE658, site 04E3F8 allows C; extend the table or say why with a sibling line
  FAIL: check-indirect-surface 2 database errors
  ```
  m4b, the same plus a made-up `sibling 04E41E 04E3F8` line: the sibling error is gone (MF1), and only the
  slot check still fails:
  ```
  error: line 530 table 04E41E: the slot at 04E42E could be an entry (one 4-byte branch)
  FAIL: check-indirect-surface 1 database errors
  ```
  m5, `closed reg:` value changed (`const 01FE4C 01FCEC` → `01FCEE`):
  ```
  error: line 722 const 01FE4C 01FCEE: writer 0174B0 gives 01FCEC
  error: line 721 field 01FE4C closed reg:a5: a5 can hold 01FCEC, which no const line lists
  error: line 721 field 01FE4C closed reg:a5: const 01FCEE is not a value a5 can hold
  error: site 01FE4C refuted: observed 01FCEC outside its reasoned set of 2
  FAIL: check-indirect-surface 4 database errors
  ```
  These should not fail, and pass:
  - p1, a sibling line's reason text rewritten: `PASS … hand_reviewed=14`;
  - p2, the sparse table 0576C2 with its reason, its record moved to the end of the file: `PASS … hand_reviewed=14`.
- **Self-test:** `PASS: indirect-surface-selftest cases=31`, and the gate `PASS: check-indirect-surface proven=58
  structural=598 observed_only=3 speculative=0 unknown=0 hand_reviewed=14`.
  - No old case was dropped. "made-up const" moved from 0127FC (no longer open) to the open site 05752A.
  - The 004982 interior-member case now expects the `reg:a3` error.
  - No line of the old `verify`/`classify` was deleted except the ones widened (the grep of `-` lines in
    the diff).
- **Register values are computed** (m5, and `RegisterValues` in `tools/indirect_surface.py:550-728`).
  - Trusted: the database's indirect target sets as predecessors. An open site is Unknown; anything entered
    indirectly is Unknown.
  - Assumed: interrupt handlers restore the registers they change. This is stated in the docstring.
- **Ratchet, per site** (`report` with the base tool on the base db versus the new tool on the new db,
  `build/work/review-0015/report_{base,new}.txt`):
  - exactly four sites change class, all `observed → structural`: 0127FC 02DE64 03467C 038894;
  - no other site changes class;
  - hand flags: minus 004982 019908 01FE4C 01FE6C 01FE86 01FEA8 01FEC0 (now `reg:`), plus the 13 sibling
    sites.

  So 594 → 598 hides no regression. The four are structural by the gate's own definition: bases are
  computed from the register, and the slots are runs of `bra.w`. Their indexes are unbounded (`&$7F`, a
  byte read from a table that runs into code), like the other ~575 bra tables.
- **`check-callgraph-tables`:**
  - the diff of `tools/callgraph.py` touches `slot_tables`, `build_table_records` and `Graph._add_table`
    only;
  - `check_tables`, `verify_table_entry` and `tests/callgraph` are unchanged;
  - no address literal appears in the diff.

  One case per class, from the fresh json:
  - A: 055830's walk targets are `call-indirect` with no slot;
  - B: 0042CE's const targets are `call-indirect`, while 00D1C0 keeps its two real slots (008F7C slot 0,
    05617C slot 7);
  - C: table 0551D6 (`ctl@0551FE`) is `trailing: True`;
  - D: list 00BADA places 00BB0A, 00BC1A, …, 00BB80 at slots 0, 1, …, 4 in list order.
- **The FFE628 sibling lines (11)** hold, checked mechanically (S4), with 00A1CA's FE9A weakness as stated.
- **054A16:** every store to FFEA02 in the scene routines that mode $54 dispatches (0553E4's targets
  056EE8 … 06156E) and in 054A1A/054A1E/054A22 is 0, 1, 2 or 3, or +1 in slot 0. Mode $54 is entered from
  $50 only.
- **`predicted-edges-1.txt`:** I checked all 147, not 10. Every target except FFEA70 is a function entry of
  the worktree analysis (`entries 145 not 2`, including 045F46 now). Because dispatch is global
  (`m68k_find`), an entry cannot trap.

  The two exceptions are `j 004982 FFEA70` and `c 004EFE FFEA70`. FFEA70 is the level-4 autovector
  (`70:FFEA70` in the vector table), so interrupt artefacts is consistent. Ten I looked at by hand:

  0460CA 0471BA 05403E 00A3EE 046748 046FEC 02A1E0 011E2E 01034C 02A550

- **Files:** `git status` in the worktree shows only the seven listed files. The `mk/test.mk` line is
  proposed, not made.
- **The FFE57D bound is refuted as the author says.**
  - `7A72` is the identity over 0-$15, so `E57D` takes $12-$14 (rounds 7-1, 7 boss, last boss) in normal
    play.
  - The sites that cited it (0042CE, FFEA70, 0553E4, 055658, 0562AE, and 014654 through its sibling line)
    are all structural, so no count changes.
  - The gate has no E57D value model. With E57D = $33 it would still say structural for all of them.
  - At index $12 in mode $54 the reads land at 05C3E6 (0553E4, data) and 05B75A (055658, mid-function
    05B70A); at 014654 they land at 0146A0 (not an entry). See S2 for why the shipped game probably never
    does this.

## Not checked

- Whether the 030552 object is placed in stage 9 (MF2's last link), and an actual run of round 4-1.
- 11 of the 14 MF3 sites (only 012BF6, 01160E and 013AF0 read).
- The author's E57D register-store ranges ($15+E62A, $28-$33) beyond the table reads above.
- `RegisterValues` on paths through exception handlers. `writes_areg` coverage of every instruction kind
  (`exg`, `movem` restores without a paired save).
- That `sibling@` would refuse a slot that is data (S6).
- The callgraph's duplicate `jump-indirect` edges next to `jump-table` edges for the same slot target (seen
  at 0551D2). They do not affect the check, and I did not trace them.
- `check-names` and `check-translate` (not re-run).

## Re-check after round 2

I re-ran the worktree as it stands: tools-4 + edges-3, MAIN HEAD still eb8e684. My runs are in
`build/work/review-0015/r2/`, and each mutation is a scratch copy of `db/` checked with `--stored
tests/indirect_surface/surface.txt` unless noted.

The base gate:
```
PASS: check-indirect-surface proven=58 structural=561 sibling_excused=0 exceeding_writer=1 crash_excused=36 observed_only=3 speculative=0 unknown=0 hand_reviewed=1
```

**Verdict on round 2:**
- MF1 closed.
- MF2 closed.
- MF3 is **open** for one reason: the new "crash" class marks targets inside an instruction or inside a data
  table as crashes without decoding them (N1).
- One should-fix on patch order (N2).

### MF1: closed

A sibling line no longer excuses anything:
- m6 (the pre-fix 045F1E line, its `beyond` lines removed, plus a made-up `sibling 045F1E 01160E`):
  ```
  error: line 1046 sibling 045F1E: a sibling line does not excuse the values past the table (24 320 3C0 600); record each with beyond
  ```
- A `beyond` record edited to another entry (b1, 013AF0 C → 013B12):
  ```
  error: line 776 beyond 013AF0 C: the original goes to 013B26, code (slot 013B26: 013B26 is an analysed instruction start)
  ```
- A code value relabelled `crash` (b2, 01160E 3C0):
  ```
  error: line 761 beyond 01160E 3C0: crash, but code (slot 0119D2: 0119D2 is an analysed instruction start)
  ```
- A `beyond` line deleted (b3):
  ```
  FAIL: check-indirect-surface exceeding_writer=2 above stored 1
  ```
- The only hand record left in this area is `domain FFE57D 0-33`. Shrinking it to 0-11 (d1) fails with 60
  `domain@FFE57D does not produce the value past the table` errors.
- Removing those lines repeatedly (d2, 162 lines in 3 rounds) still fails: the widest table on E57D, 00A148
  (53 slots), keeps the values alive. For example:
  ```
  error: site 014654 sibling: its table allows index 11 of the byte at FFE57D, site 00A148 allows 34; extend the table, record the values past it (beyond) or say why with a sibling line
  ```
  So the refuted E57D < 18 bound cannot be brought back by editing text.
- The 11 FFE628 sites are now computed `beyond` records, with no hand line.

### MF2: closed

- `db/indirect_sites.txt:964`: `table 012BF6 bra 012BFA 4 6 peer@012C6E`.
- The generated `build/gen/gen_functab.c` (15:27, consistent with the current analysis; see below) has
  `{ 0x012C0Au, fn_012C0A }` and `{ 0x012C0Eu, fn_012C0E }`, so index 5 resolves.
- `peer@` is computed: 7 slots →
  `error: line 964 table 012BF6: the byte table at 012C92 holds 6 bytes before code, the table has 7 slots`;
  5 slots → the same message with "5 slots".

### MF3: the code targets and the counts are right; the "crash" rule is not (N1)

- **Per-site classes**, round 1 report versus now (`report_r2.txt`):
  - exactly 37 sites change: 36 structural → crash, and 0553E4 structural → exceeding;
  - no other site changes, and none enters or leaves proven;
  - hand-reviewed is now only 006C8E, because the 13 sibling lines were replaced by computed records;
  - 598 − 37 = 561 and 14 − 13 = 1 are therefore explained site by site;
  - crash is not inside proven: it counts in `not_proven`.
- **New functions:** 85 against eb8e684's database (5298 → 5383; `build/gen/gen_functab.c` holds 5384 = these
  plus FFEA70, the RAM trampoline, matching the current analysis).
  - All 85 are named by a `beyond`, `sibling@` or `peer@` record.
  - None starts inside an instruction of the eb8e684 analysis (`r2/newfn.py`: `added with record: 85
    off-boundary: 0`).
- **6 code values recomputed from the ROM**, all equal to the record:
  - 009028 $1F: word E630 at 009068 → 00765A;
  - 009028 $2C → 00CDA6;
  - 055658 $18: word 2478 → 057AD2;
  - 055658 $19: E6EC, signed → 053D46;
  - 055658 $2B → 053BFE;
  - 0553E4 $19: word 6B08, unsigned (`adda.l` after `move.w`) → 05BEEE.

  The bra ones are base + value: 01160E 3C0 → 0119D2, 013AF0 C → 013B26, 054FFE 29 → 0550A6, 022DCC B4 → 022E84.
- **6 crash values checked:**
  - 01186A B0B → 012379 and 707 → 011F75 are odd. A real address error on the original.
  - 0553E4 1A → 057627 is odd. Also an address error.
  - 01186A E → 01187C is the displacement word `$00DC` of a `bra.w`. It decodes as an illegal `ori` size,
    so this one really crashes.
  - **00B73E 5 → 00B756** is "inside an analysed instruction". Decoded, it is `and.b -(a0),d0`, then
    00B758, which is an analysed `blt`. The original does **not** crash; it rejoins the code.
  - **01160E 600 → 011C12** decodes as `asl.w d7,d0`, then `bsr` at 011C14, which is analysed code.
  - **01160E 320 → 011932** decodes as `btst d0,d0`, then `bgt` at 011934, which is analysed code.

**N1 (new must-fix). "Crash, so it cannot happen in a working game" is decided without decoding for most of
the 209 crash records.**

`original_outcome` (`tools/indirect_surface.py`, the `code_map[target] == 2` branch, the `in_data` branch
and the `off_dead_boundary` branch) returns `crash` as soon as the target is:
- inside an analysed instruction (96 records);
- inside a data table (37);
- inside an unanalysed instruction (4).

It never decodes what the original would run there. A 68000 that lands inside an instruction or a table
executes those words. As the three counterexamples above show, it often rejoins the real instruction stream
after one or two instructions. When that happens the original keeps running and the translation traps.

That is the 012BF6 pattern again, one level down.

Sites whose excuse rests on this rule with a real constant writer (`writer@`):

| site | values (writers) |
|---|---|
| 01160E | $320 (0358EA, 035D5A), $600 (032B7A, 03337C) |
| 045F1E | $320, $3C0, $600 (the 045F1E trap's own variable, FFE63C) |
| 022DCC | $180 $2A0 $2C0 $320 $32 |
| 01186A | $202 $606 $C0C $E |
| 054FFE | $10 $24 $B $FC |
| 0551D2 | $15 $24 $29 $B |
| 04E3F8, 04E41E, 04EA5A | $20 |
| 054A16 | 6 A F |
| 00A1CA 00A3FC 00A69A 00AB88 00B45E 00B73E | 9 |
| 013550 | $404 |
| 03DD36 | 2 |
| 03DECC | $AC |

19 sites in all. Some are unreachable for other reasons: I showed FFE628 = 9 only in stage B in round 1,
and 054A16's 6/A/F writers are outside mode $54. But the gate's class claims a crash it has not shown.

The author's 5 overlaps were reclassified the same way, so that `analyze` passes:
- 054A16 F/10/11, "inside the dead routine at 054A54";
- 055658 13/1C/2F, "inside its own offset table". The words there, such as `0024`, decode as valid
  `ori.b` instructions.

That reclassification hid an unknown outcome; it did not show a crash.

Required:
- for these three reasons, decode from the target as the code below the branches already does;
- call a value a crash only on a proven fault: odd address, illegal or line-A/F opcode, or a fault before any
  branch;
- an instruction-boundary conflict the translator cannot represent is `undecided`, counted in
  `exceeding_writer` (ratcheted).

Expect `exceeding_writer` to rise from 1 to most of the sites listed above. That is the honest number.

No predicted trap line from this: I did not show that any of these writers runs while its dispatcher runs.
FFE63C at 01160E/045F1E is the one to test first, since it already trapped once.

### Ratchet: behaves as stated

Each of the five capped keys lowered by one, and proven raised by one, in a copy of `surface.txt`:
```
FAIL: check-indirect-surface surface=3 above stored 2
FAIL: check-indirect-surface not_proven=601 above stored 600
FAIL: check-indirect-surface sibling_excused=0 above stored -1
FAIL: check-indirect-surface exceeding_writer=1 above stored 0
FAIL: check-indirect-surface hand_reviewed=1 above stored 0
FAIL: check-indirect-surface proven=58 below stored 59
```
`crash_excused` has no cap of its own. A site can move from exceeding to crash freely, which is why N1
matters.

### Patches on MAIN (HEAD eb8e684)

Applied in the stated order to a copy of MAIN:
- `tools-4-cumulative.patch`, then `edges-3-cumulative.patch`;
- clean, with no `.rej`;
- all eight resulting files (`db/indirect_sites.txt`, the three tools, the self-test, `surface.txt`,
  `mk/callgraph.mk`, the notes) are byte-identical to the worktree's.

So the worktree's gate results stand for MAIN. MAIN has unrelated uncommitted changes in `mk/sdl_input.mk`
and `mk/session.mk`, which the patches do not touch.

**N2 (should-fix).** If the integrator's own 045F1E line lands first (`4 10 inline@045F46` + `j 045F1E 045F46`),
`edges-3-cumulative.patch` fails one hunk (`Hunk #6 FAILED at 421`), and DELIVERY-3 does not say so.
Keeping the integrator's line instead of the patch's passes:
```
PASS: check-indirect-surface proven=58 structural=561 sibling_excused=0 exceeding_writer=1 crash_excused=36 observed_only=3 speculative=0 unknown=0 hand_reviewed=1
```
The delivery should say "drop that hunk or keep either line".

### Not re-checked

- The 47-case self-test. I ran my own mutations instead, given the machine load.
- `check-callgraph-tables`, check-translate, check-movies.
- `index_storage`'s new `adda` patterns beyond the three sites the author names.

## Re-check after round 3

I checked the worktree as it stands (tools-5 + edges-4; MAIN HEAD still eb8e684). Scratch files are in
`build/work/review-0015/r2/`, and mutations are checked against the stored `surface.txt` unless noted. I did
not re-run the 54-case self-test, translate, the build or the movies.

Results in brief:
- **N1: closed.** A crash now needs a decoded fault, and I verified the vector claim.
- **One-past-end specs: ok.** They have their own count, cannot be mistaken for proven or structural,
  removal and bogus additions fail, and they leave existing function bodies unchanged.
- **Exact build:** one named risk. It comes from the hard entries of rounds 2-3, not from the specs; see
  below.
- No new must-fix.

### N1: closed

**The vector claim, read from the ROM header:**
- vectors 2-15 (bus and address error, illegal, divide, CHK, TRAPV, privilege, trace, line A, line F) all
  hold 000200;
- vectors 32-47 (TRAP #0-#15) hold 000200;
- vectors 48-63 hold 000200;
- 000200 is `nop`, `nop`, `bra.s 000200`, an endless loop.

Interrupts are the exception: level 4 → FFEA70 and level 6 → 004284. A fault leaves the interrupt mask as it
is, so on the original the vblank handler keeps running while the main program spins at 000200. Music and
interrupt work go on, and the game is frozen.

**My three counterexamples are now undecided, with the decode in the reason.** From the gate's `beyond`
listing:
```
00B73E FFE628.1*4   5 ... 00B756  undecided slot 00B756: 00B756 decodes as valid code that rejoins analysed code at 00B758, but it runs through the analysed instruction bytes at 00B756: an alternate decoding the translation cannot host
01160E FFE63C.2*1 320 ... 011932  undecided slot 011932: ... rejoins analysed code at 011934 ...
01160E FFE63C.2*1 600 ... 011C12  undecided slot 011C12: ... rejoins analysed code at 011C14 ...
```
Their sites (00B73E, 01160E) are among the 27 counted in `exceeding_writer`.

**Six of the 133 crash records, decoded by hand.** Each fault is reached on the only path, before any
branch:

| record | target | what the original runs |
|---|---|---|
| 00B06A 8 | 00B08E | `$00FF`: `ori` with size field 11, illegal |
| 04F36A 1 | 04F36F | the index is used unscaled, so `jmp (d,pc,d0.w)` goes to an odd address: address error |
| 054A16 D | 054A4E | `$0008`: `ori` to An, illegal |
| 054FFE FC | 0553F2 | `sub.w ($9DE8).w,d2` (even), then `$71DA` at 0553F6: `moveq` with bit 8 set, illegal |
| 0562AE 2F | word `0120` at 05630E → 0563D0 | four moves through registers, no branch, then `move.w ($0563DF,pc),-(a5)`: odd word read, address error. An odd a6/a4/a5 on the earlier moves would only fault sooner |
| 009028 16 | 00902A, the offset table run as code | `ori.b`, `bset`, `andi.l`, `movep.w`, `addi.w`, `bchg`, no branch, then `$08CE` at 009042: static `bset` to An, illegal |

**Hang versus TRAP.** For a crash value the original freezes at 000200 (interrupts still running). The
translation stops with `UNKNOWN TARGET … from SITE`. Both end play at the same moment, so the owner loses
nothing. The TRAP is the more useful outcome: it names the site and value, and the saved movie reproduces it.

STATUS should say so in one line: `crash_excused` sites are places where the original game itself would
freeze. A TRAP there is a fault of the original game, not of the translation, and the right response is to
check the input that led there, not to add an entry.

### One-past-end specs: ok

**8 records checked by hand:**

| site | END = base + count×4 | what follows the last slot |
|---|---|---|
| 021E2A | 021E2E + 2×4 = 021E36 | `move.w #$40,d7` … |
| 022402 | 022406 + 2×4 = 02240E | `bsr` … |
| 02169A | 02169E + 10×4 = 0216C6 | `move.w #$FE80,($1C,a0)` … |
| 03F056 | 03F05A + 23×4 = 03F0B6 | `move.w a0,($E62A).w` … |
| 016414 | 016418 + 12×4 = 016448 | `move.b #$2A,d0`, `jsr 6474` (a sound call) … |
| 02D8A2 | 02D8B8 + 2×4 = 02D8C0 | the code the last slot itself branches to |
| 0214FA | 0214FE + 9×4 = 021522 | `move.w #$E2,($E,a0)` … |
| 014EF0 | 014F02 + 11×4 = 014F2E | `movea.w ($4,a3),a2` … |

All are `bra` tables bounded by `invalid@` at END. In each case END is the instruction right after the last
branch slot, so index COUNT runs exactly that instruction. All eight continue as ordinary in-function code,
not data.

**Their count is their own:**
- the sites stay `structural` (561, unchanged from round 2);
- `spec_one_past_end` is separate and ratcheted.

**Mutations:**
- o1, a record removed:
  `error: site 016414: index COUNT runs the code at 016448, one past the end of its inline table; add its one-past-end spec (derive)`
- o4, a bogus record on a proven (`writers@`) table, with the ratchet raised to 473 so only the rule can
  catch it:
  `error: line 1447 spec 017924 017930 one-past-end: not the analysed instruction one past the end of an inline table of a site without an enumerated or proven index`
- o2, a record moved one instruction on: fails the same way.
- Nit: o3, an exact duplicate of an existing line (0127FC 012830), is not flagged as a duplicate. It counts
  twice, so the ratchet catches it (`spec_one_past_end=473 above stored 472`).

**Do the specs change the exact build on paths that run today? No.**
- `INSN` charges cycles and polls interrupts per instruction (`src/platform/m68k.h:70`), not per function.
  `m68k_find` is an exact-address binary search, so a new entry is only ever reached by a transfer that
  traps today.
- The functions that contain the END addresses are byte-identical to MAIN's generated code:
  fn_016418/0420/0428/0434/0438, fn_02169E, fn_03F05A and fn_02D8BC.
- No generated function anywhere tail-calls a one-past-end function ("tail calls into one-past-end
  functions: 0").

**The exact build does change elsewhere, and that is the named risk:**
- 63 functions that exist on MAIN have different bodies in the worktree. All 63 are explained by new hard
  entries: round 2-3 `beyond` code targets and `sibling@`/`peer@` slots.
- Some sit on executed paths. One example is fn_00A1CE, stage 0's stage-script handler (round 1-1): it is
  now cut at 00A1E2 and its tail moved to new functions. Another is fn_014586 → `return fn_0146C4(c)`.
- These should be behaviour-identical: same instructions, the same per-`INSN` cost, a musttail call in
  place of a `goto`.
- The integrator should prove it, not assume it. Run `./dev trace-compare` on the round 1 movies
  (instruction trace against the reference, the strongest check that a cut changed nothing) and
  `check-ref-pictures` with its floors (frame-identical).
- The author's `check-movies` PASS covers trap-freedom, not identity.
- Rebuild first: the worktree's `db/indirect_sites.txt` (16:46) is newer than its `build/gen` (15:56),
  although the function count still matches (5857).

### Integrator 045F1E form: ok

On a copy of MAIN (eb8e684) I applied the integrator's form (`4 10 inline@045F46` plus `j 045F1E 045F46`),
then `tools-5-cumulative.patch` and `edges-4-on-integrator-045F1E.patch`. Both apply cleanly, the sidecar is
byte-identical to the worktree's, and the gate prints:
```
PASS: check-indirect-surface proven=58 structural=561 sibling_excused=0 exceeding_writer=27 crash_excused=10 observed_only=3 speculative=0 unknown=0 hand_reviewed=1 spec_one_past_end=472
```

### The 70 alternate decodings and the 27 exceeding sites

**Sizing.** About 100-150 lines, 63 functions and up to 57 rejoin entries is plausible:
- 70 values collapse to fewer distinct targets;
- each alternate decoding rejoins after one or two instructions, so it needs a rejoin entry;
- the translator already decodes each function on its own (5,665 duplicated instructions today), so the work
  is in the analysis's overlap check and the owner maps.

The real cost is proving that an entry at a non-boundary does not change the existing functions it overlaps.
That needs the same trace-compare as above.

**Most urgent: the FFE638/FFE63C family**, 01160E, 045F1E and 022DCC:
- This is where the 045F1E trap already happened.
- The writers include 01160E's own state handlers: 011656 `move.l #$02C00000` to FFE638, and 011718 and
  011820 (FFE638 = $2C0/$2A0).
- They also include the player-state code under the dispatcher 035822, which runs every frame of play:
  0358DE and 0358EA store $320 to FFE638 and FFE63C, and 035D5A $320 to FFE63C.
- The readers are 01160E, 045F1E (the routine 045F16 called from 011602) and the object routine 022D96
  (022DCC, reached through the object dispatch 004EDC/004EFE).

So a writer and a dispatcher can plausibly be live in the same mode, the gameplay mode. One oracle run of the
stage that runs 01160E, recording FFE638/FFE63C and the executed PCs, settles all three.

**Next: FFE658** (04E3F8, 04E41E, 04EA5A, value $20). The writers 03573E and 036910/0369FC sit in the player
state code and in object 0366E6, and the readers are object routines: again gameplay on both sides.

**The rest are lower:**
- E57D (009028, 014654, 0553E4, 055658): mode $54, behind 0553E4, per S2;
- FFE628, where only sibling-sourced values remain: bounded per stage in round 1;
- 054A16: game-mode writers against a mode-$54 dispatcher;
- E500 (054FFE, 0551D2): game-mode writers, mode-$54 reader;
- 01186A, 013550, 03DECC: single writers I did not trace.

PASS: review-0015-recheck-2 n1=closed spec=ok exact_build_risk=named new_must_fix=0
