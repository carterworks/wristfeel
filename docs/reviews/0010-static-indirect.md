# Review 0010: static indirect-target surface

Reviewer: Claude Opus 5.5, a fresh agent that had no part in the work. Under review: the uncommitted
delivery in worktree `t3-7367c545-…` (base eaf587e). I read `build/work/static-indirect/DELIVERY.md` and
`PROGRESS.md`, `docs/notes/indirect_targets.md`, `db/indirect_sites.txt`, `tools/indirect_surface.py`,
`tools/m68k/indirect_db.py`, the diff of `tools/m68k/analysis.py` and `tools/translate.py`,
`mk/indirect_surface.mk`, `tests/indirect_surface/*`, and the author's `body_why.py`. For test 2 I read
`db/indirect.txt`, `db/entries.txt` and `docs/notes/coverage.md` in the coverage worker's worktree
(`t3-67ef0ed3-…`), read-only. I did not read `$GPGX_SRC` or any third-party code under `oracle/`. I made
no git writes and wrote no file except this one. My scripts and outputs are in `build/work/review-0010/`.
I ran no translate, build or test.

## Verdict

**ADOPT WITH CHANGES.**

The sidecar format, the derive/report/check split, the three table corrections and the analysis hooks
are sound and useful. No function body changed beyond the 51 that are explained, and no entry was lost.
The headline claim "649 complete" is not true as stated, though. At three sites an observed target lies
past the bound the database calls complete. One of them is already in the delivered database, hidden as
a `spec`. The hand-written arguments for three player-probe sites are wrong. The gate cannot detect a
false `const`, `noise` or truncated `long` record. Fix MF1-MF4 before the integrator adopts the surface
number as a ratchet.

## Must fix

**MF1. A structural `bra` bound (`invalid@`/`next@`) is counted as complete, and an observed target past
it does not fail the gate. It only turns into a `spec`.** `classify` (`tools/indirect_surface.py`,
`complete` when `O ⊆ R ∪ S`) accepts an observed target that only a speculative line explains. Three
refutations:
- `0C9CD6` (in the delivered database, sound-driver command dispatch `(d5-$E0)*4`, so 32 commands):
  `table 0C9CD6 bra 0C9CDA 4 31 invalid@0C9D56` plus `spec 0C9CD6 0C9D56`. `db/indirect.txt` already
  records `j 0C9CD6 0C9D56`. The scanner had this right ("trailing code entry"); `derive_table` takes the
  slot out of R on purpose (`if table.bound == "trailing code entry": slots -= 1`).
- `02C276` → `02C282` and `036FBE` → `036FCE` (from the coverage worker's movies, test 2). The slot after
  the last `bra.w` is a 6-byte `jmp $5324`. `invalid@` accepts it because it is "not one 4-byte branch",
  yet it is the table's last entry: the state value 8 is stored at 02C232 and #$C at 036E2C.
- After the merge, `derive` (`build/work/review-0010/dbM`) writes `spec 02C276 02C282 trailing-slot` and
  `spec 036FBE 036FCE trailing-slot`, and the gate PASSes again. The refutation disappears without any
  message. This contradicts DELIVERY.md, which says "the gate reports the site as observed and fails".

Required: `complete` needs `O ⊆ R`. An observed target outside R at a `table` site is a refuted bound and
an error, not a spec. Keep the scanner's trailing code entry in R. Treat a single control instruction
right after the last slot as a table entry (`rts` or `jmp abs`). There are 15 such tables, `ends.py`
output: 00E860 01186A 011E2A 01205E 02C276 02F530 036FBE 03DB94 03DD36 03DECC 03FECC 04CAD2 04DBC6
0551D2 05843E. Register those slots as hard entries; each one follows an unconditional `bra`, so the body
split is clean.

**MF2. The hand records for the player probe sites 019908, 01FEA8 and 01FEC0 are wrong.** The record
(`db/indirect_sites.txt`, hand part, `field 019908 closed obj:+18`) says a4 is set by `lea 0199BC`
(0198DA) or `lea 0199E0` (0198E6) "on the only path to 019904". In fact 0198B8 `lea 019A04,a4` and 0198C4
`lea 019A28,a4` (taken when |vx| ≤ |vy|, and on the zero-velocity path 019882→0198AC) both reach
`bra 0198EC` → 019904. The records at 019A04 and 019A28 hold +18 = 01FBBA/01FC3C, +1C = 01FCEC/01FCEC
and +20 = 01FD3C/01FD3C. The correct sets are 019908 = {01FCEC 01FD3C 01FBBA 01FC3C} and
01FEA8 = 01FEC0 = {01FC3C 01FBBA 01FCEC 01FD3C}; the records list only two targets each. Nothing traps
today, because all four are function entries. But "complete" is false, and the per-site set is exactly
what review 0008 F7 (liveness) and any decompiled `switch` would consume. The coverage worker's note
(coverage.md lines 100-101) has the same omission, so this is a shared blind spot, not a copy error.
The arguments for 01FE4C/01FE6C/01FE86 (callers 0171AE, 0174CE, 017504; `lea` directly before; no a5
writer in the closure) and for 004982 (two entries 004916/004928; callees 0049CC 004A4E 004A58 004A6C
never write a3) hold. I found every direct caller, and no data pointer to them outside instruction
operands (`refs.py`).

**MF3. The gate re-checks table bounds but not the facts that make a site complete.** `verify` checks a
`const` only for "the writer is an instruction". It never checks that the writer stores TARGET. It never
checks a `field … closed` claim, and never checks `noise` at all. `invalid@` on `long`/`woff` tables is
circular, because a slot is "invalid" when its target is not an entry, and it stops being an entry once
the table is cut. Results on scratch copies of `db/`:

| edit (scratch copy) | gate |
|---|---|
| `open 0127FC …` → `const 0127FC 012800 writer@0127FC` (made up) | **PASS**, unknown 5→4, surface 9 |
| add the real edge `j 02C276 02C282` | FAIL surface 11 > 10 (correct) |
| …then add `noise 02C276 02C282 -- interrupt artefact` | **PASS**, surface 10 |
| `table 054E66 long 055F26 4 51 next@055FF2` → `4 50 invalid@055FEE` (drops one object routine) | **PASS** |
| `table 054E66 …` → `4 20 invalid@055F76` | FAIL (observed edges fall outside) |
| `table 020F56 bra … 9` → `5 next@020F74` | FAIL "nothing known starts" (correct) |

The four self-test mutations all fail as intended, but none of them covers these holes. Required:
- check that a `const` writer decodes as `move.l #TARGET`, `pea TARGET`, or a `lea TARGET` feeding the
  store, into the site's field;
- check `field closed` against `writers_of_abs`/raw-store for `abs:` fields; for `arg:`/`obj:`
  fields, mark the line hand-reviewed and count it separately;
- allow `noise` only for a target that is an exception-vector routine (read from the vector table at
  0-$FF), and count it in the report;
- make `invalid@` non-circular for `long`/`woff` (odd, outside the image, or not decodable);
- add self-test cases for each of these.

**MF4. The merge statement in DELIVERY.md is wrong.** It says that with the coverage worker's edges
"surface unchanged at 10" and that the trailing `jmp.l` targets "02C282 036FCE 03C77E 03C8F4 03EA4E are
trailing-slot specs here". Only three of the five are specs. With their `db/indirect.txt` and
`db/entries.txt` merged, the gate reports `complete=647 observed_only=12 unknown=0 surface=12` → **FAIL**.
After `derive` it reports `complete=649 observed_only=10` → PASS, only through MF1. Correct the note once
MF1 is fixed.

## Should fix

- **S1. 006C8E is called closed although its own record says it is not.** The record says the
  interrupted PCs 006C8A/006C8E "are also reachable in principle … not registered". An interrupt taken
  right after `move.w (FFE6CC),sr` at 006C8A stacks 006C8E; 0042F0 saves it; the next resume runs
  `jmp (a3)` to 006C8E, which is not an entry. Either register it (the body of fn_006C6C ends there
  anyway), or class the site observed. The rest of the argument checks out: FFE5BC goes negative only at
  006C84 and is cleared at 004CA2, and its other writers (00430A, 004C36, 054E34) store 0 or 1.
- **S2. 00BAA2 can be closed statically, and that answers point 5.** `movea.l (BAD6,pc,d0.w)` with
  d0 = E67E×4. Structurally the table has one entry, because its second long is the list itself
  (00BADA). The list holds 8-byte records ending at FFFFFFFF: 00BB0A, 00BC1A, 00BC2A, 00BCDC, 00BB80,
  exactly the five edges the coverage worker observed. The "unreached" region 00BC08-00BDF8 consists of
  these record routines: 00BC2A → 00BC66 → the store at 00BC6A of 00BDB6, and 00BC08/00BDF0 nearby.
  They run from fn_00A816 → `bsr 00BA7C` → 00BAA2, a stage routine selected through the stage table
  00A148, and a player does reach them (the coverage movies did). After the merge every constant they
  store is an entry: 00D63A, 00BDB6 (spec now), 00BDFA, 0044B0. This is a cheap `list` record type.
  05C40A and 061972 lie in the 05/06xxxx script code reached through 0559DC, so the script walk
  (risk 2) covers them.
- **S3. The stage-indexed tables are classified inconsistently.** 0553E4, 055658 and 0562AE (18
  entries) and the pair table 056150 (18 pairs) all rest on E57D < 18. Every constant store to E57D is
  ≤ $11 (`writers.py FFE57D`). The three tables count as complete while 0042CE/FFEA70, which rests on
  the same fact, counts as open. State the E57D bound once (the constant stores plus the register
  stores at 00772C 00775A 007780 007A14 007B6E 00BED4 00EBFE 00F4F6 00F7EC 0135DE 054B62 054B8E), then
  close or open all of them together. 009028 (21) and 00A148/0108A4 (53/52, next@ the lowest target)
  are safe because they cover more than 18 entries.
- **S4. Two `next@` reasons are validated by the speculative code they introduce.** For 01160E
  (`next@011636`) and 01E5EE (`next@01E606`), "known code" holds only because the spec function
  011636/01E606 now exists. That is harmless here, since the slot is registered, but the reasoning is
  circular. Validate `next@` against hard code only.
- **S5. `body_why.py` is a regex test, not a diff.** A body counts as explained if it gains `return
  fn_X(c)` only for pushed-return targets and no new labels. Any other change in the same body would
  pass. Compare the after-body to the before-body cut at the new entry plus one tail call. I re-derived
  the scope independently: 5202 → 5213 hard functions, no entry removed, exactly 51 bodies with a
  different instruction set.
- **S6. Index-field writer analysis** (the author's "next step") is cheap and finds candidates. I wrote
  a path-sensitive approximate walker (`advance3.py`). For the 457 `bra` tables whose index is a byte
  object field, it follows each slot's handler, tracks stores to the field, and follows callees one
  level deep but not tail jumps. It reports 4 tables. Two are false: 0226BA (masked by `andi #$7F`) and
  024518 (024752 changes the object type to $414 first). Two are plausible index = count cases that I
  did not prove: 048168 (slot 1 sets $16 = $10, then 048244 `addq.b #4` when `bclr` finds the bit →
  $14 → 048180, in-function code) and 030F02 (030FD8 `beq 030FB0` loops back over 030FB6 `addq.b #4` →
  $28 → 030F2E). Both "past" slots are the code of slot 0, the inline-handler idiom of MF1.
- **S7. The ratchet only fails upward, which is the right direction.** It does not ask anyone to lower
  `surface.txt` when the surface drops, and hand records lower the surface with no machine check
  (MF3). Print a "lower the stored surface to N" line, and report hand-closed sites as a separate count.
- **S8. Note §7 says "the player object … reach only complete sites".** That rests partly on the MF2
  records. Correct it.
- **S9. Ownership.** The patch edits the shared translator files `tools/m68k/analysis.py` and
  `tools/translate.py`; the integrator should confirm the task granted them. I did not re-run the
  author's `check_game_objects` E2BIG finding. It is plausible, and urgent if true, since this work plus
  the coverage merge adds about 80 functions.

## Answers to the brief, point by point

1. **Is complete complete?** Not for every site: see MF1 (3 refuted sites, 15 single-instruction
   trailing slots, and an approximate check of the remaining in-function trailing slots in S6) and MF2
   (three hand sets missing two targets each). Every table entry is valid: every target of every
   `table` record is an even in-image function entry at an instruction start (`small.py`, and the gate's
   own slot check for `bra`). Every cited bound address is what the record says.
2. **Test 2:** see the numbers below. 2 refutations, MF1.
3. **The three corrected tables are right.** 003B24 is indexed by word FFEA00 (`0004F2`). Every
   constant store, analysed or raw (`31FC xxxx EA00` and `5878 EA00`), stores $08, $40, $48 or $50,
   plus `addq #4` steps after $50 or $08; the maximum is $54 = entry 21 < 24. Entries 22-23 are the
   filler 000528. The 448 dropped entries are the object table 003B84 and remain targets of
   004EDC/004EFE; site 0004FE was only ever observed going to 0076C6, 007872, 054990 and 054A08 (both
   databases). For 03766E/0376F4, both sibling tables are indexed by the same field `$17(a0)` and hold 6
   branches each; the dropped 6 slots are the sibling tables' entries, still targets of 037648/0376CE,
   and neither 037650 nor 0376D6 has any observed edge.
4. **`noise`:** 1 line (004982 → 004284, the level-6 vector). It is plausible as a trace artefact and
   harmless, but the gate does not check it, and the same record type hides a real edge (MF3 table).
5. **The 8 new speculative functions** are 7 trailing slots (011636 `rts`, 01E606 `rts`, 012C0A,
   026E64, and the `jmp $53B4` stubs 03C77E, 03C8F4, 03EA4E) plus 00BDB6 (raw store at 00BC6A). Each
   decodes as plausible code and none is data. I listed all 8 bodies. The 3 `jmp` stubs are confirmed by
   the coverage worker's movies. For the unreached region, see S2.
6. **The translator change** does not alter correct code beyond the 51 bodies: no entry was removed, the
   speculative entries are not body boundaries, and the analysis's duplicate count went 10700 → 10680.
   `body_why.py` is weak (S5).
7. **The gate** re-checks `table` bounds against the ROM, but the surface can be lowered dishonestly
   with `const` or `noise`, and a `long` table can be shortened (MF3). The ratchet fails only upward
   (S7).
8. **Residual risk:** see the ranking below.
9. **Other:** DELIVERY.md's merge claim (MF4), the note's player claim (S8), circular `next@` (S4). The
   self-test writes temporary copies under the dev shell's `/tmp` and removes them; none were left
   behind.

## Test 2 (coverage worker's 62 new edges, 16 sites)

| | edges |
|---|---|
| site classified complete here | 12 |
| …target inside the static set (predicted without seeing it) | **10** (7 in R: 019908×2, 01FEA8×2, 01FEC0×2, 004982→0049B2; 3 in S: 03C77E, 03C8F4, 03EA4E) |
| …target missing: **refuted** | **2** (02C276→02C282, 036FBE→036FCE; cause: `invalid@` accepts a 6-byte `jmp` slot as a table end, MF1) |
| site open/unknown here (no prediction) | 50 (00BAA2 5, 055830 1, 0559DC 7, 0127FC 12, 02DE64 2, 03467C 17, 038894 6) |

Predicted 10 of 62; contained 10 of 12 at complete sites; refuted 2.

## Residual trap risk for a player, most likely first

1. **An index equal to the count on a `bra` table whose next slot is in-function code.** There are about
   496 such tables plus 15 with an `rts`/`jmp` slot. Three of about 580 are already observed in movies
   (0C9CD6 already in the base `db/indirect.txt`, plus 02C276 and 036FBE from the coverage movies); S6 finds two more candidates. This is the most
   likely trap. **Cheapest step:** MF1 (keep the scanner's trailing entry in R; make the 15 control slots
   hard entries), then run the index-field writer walk of S6 across all tables, and register each slot it
   reaches as a hard entry.
2. **Object-script bytecode 055830/0559DC.** Open; 22 and 39 targets known from movies only, used by
   later-round objects and bosses. The coverage worker's script walk (140 script starts) should become a
   derive rule.
3. **05752A** (byte offset from an object field, 3 observed targets). Open.
4. **0042CE/FFEA70** (stage callbacks). Every stage load runs them, but the only unproven assumption is
   E57D < 18, and every constant store respects it (S3). Low.
5. **0127FC, 03467C, 038894, 02DE64, 00BAA2.** Low once the coverage merge lands: that worker
   enumerated whole tables, and 00BAA2 is statically a single list (S2).
6. **Negative indices, or two or more past the end.** Not covered anywhere, but no evidence of them.
   Lowest, except for the interrupted-PC case 006C8E (S1), which depends on timing and is rare.

## What I checked and how

All commands ran in the worktree through `./dev`. Scripts are in `build/work/review-0010/`.
- `./dev indirect-surface-report` → `report.txt` (659 sites, 649/5/0/5); `./dev check-indirect-surface`
  → selftest 4/4, PASS.
- Test 2: the new lines are `diff` of `git show HEAD:db/indirect.txt` (main; identical to eaf587e)
  against the coverage worktree's file → `new_edges.txt` (62 lines). `test2.py` classifies them against
  `classify()`. Merged gate: `dbM/` (their `indirect.txt` and `entries.txt`, before and after `derive`).
- Sample for point 1: **54 sites**, covering:
  - all `long` tables (0004FE, 004EDC, 004EFE, 054E66);
  - all `woff`/`uwoff` tables (009028, 00A148, 0108A4, 013550, 050EDC, 0553E4, 055658, 0562AE, 0576C2);
  - the RAM-pointer tables of 0042CE/FFEA70 (bytes 008F50, pairs 056150);
  - 006C8E, 004982, 019908, 01FE4C, 01FE6C, 01FE86, 01FEA8, 01FEC0;
  - 9 pushed returns by listing (02306E 03368A 03955A 03C51E 03D774 0489E8 053A6C 0558DA 055B20), and
    all 48 by an independent scan for every `pea`/`move.l #,(a7)` of a code address (`pushes.py`: 48,
    all sites);
  - 22 random `bra` tables, `random.Random(10010).sample` over the 580: 0113FC 01D4E2 020F56 028F6E
    02F862 032C74 033B58 0385AE 038674 038824 0391B0 03BB28 03EB76 042C12 042D14 04382A 045C08 046198
    04932E 04BD04 0519AA 05F81A (`sample.py` → `sample.txt`). None of these 22 is refuted.
  - In addition, every `bra` table by end-slot type (`ends.py`) and every byte-field-indexed `bra`
    table by the writer walk (`advance3.py`, 457 tables).
- Index and field writers: `writers.py` (FFEA00, FFE57D, FFE5BC, FFE6CE, FFE67E) and a raw ROM scan for
  `31FC/5878 … EA00`. For callers and register writes: `refs.py` (direct, address constants, table
  targets, observed edges, raw longs in data) and `regw.py` (a3/a4/a5 writes in a call closure).
  Listings: `lst.py`.
- Gate attacks: `dbA`, `dbA2`, `dbB`, `dbC`, `dbC2`, `dbC3` (scratch copies; the real `db/` is
  untouched).
- Translator scope: `run_analysis(…, with_sidecar=False)` against `analyze()` (entries removed or
  added, body instruction sets, duplicate count).
