# Worker brief: integrate decompiled candidates `<CLUSTER-NAME>`

You are the integrator (`integrator.md` governs git, logs and commits; this brief adds the acceptance procedure
for hand-written leaf functions, from review 0005 section E). You did not write the candidates and you do not
fix them: a candidate either passes every step below as its author left it, or it goes back.

CANDIDATES: `<ADDR> <ADDR> ...` (from the cluster worker's report)
REPORT: `<path or text of the worker's report>`

## 0. Before you start

- `./dev check-verify-leaf` must end in `PASS: check-verify-leaf accepted=<n> readability_debt=<n>
  mutants_rejected=<n>/<n> open_attacks=<n> seed_fixtures_found=<n>/<n> open_seed=<names> parts=<n> cases=<n>`
  with every mutant rejected (it also runs the self parts of `docs/notes/verify_leaf.md`, "Self-test", among
  them `hidden-seed`, `names-identity`, `readability-debt` and `hand-accept`). If not, stop: the tool is broken, nothing is accepted.
- Make a hidden seed outside the repository, once per wave, and never show it to a worker:
  `(umask 077; ./dev -- python3 -c "import secrets; print(secrets.randbits(64) | 1 << 62)" > <private dir>/<wave>-seed)`.
  The tools refuse a hidden seed below 2^40 (its digest in `result.txt` could be searched). The seed never
  appears in any output, `result.txt` (which holds `seed_digest=`), failing-state report or command line: the
  harness reads it on stdin. The second seed is derived from it (`VERIFY_SEED_INDEX=2`), so one file is
  enough. `hand-accept` and `hand-accept-batch` refuse to run without `VERIFY_SEED_FILE`.
- Memory: the batch runs three verifications at a time inside the heavy lock; run nothing else heavy.
- Mode. A candidate whose `meta.txt` has `mode=live` was verified with `LIVE=1`: only the registers and flags
  `build/gen/liveness.txt` lists as live at its exit were compared. Run its batch, `hand-accept` and
  `hand-verify` with `LIVE=1` (or `--live`); without it the tools refuse it, and with it they refuse an exact
  candidate. Live and exact candidates go in separate batches. `accepted.txt` records `mode live (<mask>)`, and
  `hand-verify` re-checks a shipped function in its recorded mode. LIVE mode is only as sound as the liveness
  table: `./dev check-liveness` must end `PASS: check-liveness mask_violations=0 ...` on the current
  translation before a live candidate is accepted. Until `check-hand`'s comparison with the rig applies live
  masks and the decompiled build checks the liveness table's assumed bounds at run time, the tools refuse a
  live install into `src/` (`LIVE_CONDITIONS` in `tools/hand_accept.py`): accept a live candidate into a
  scratch `DEST=` only.

## 1. Mechanical check, hidden seed, many states, readability rules: one batch into a scratch directory

```
VERIFY_SEED_FILE=<private dir>/<wave>-seed ./dev hand-accept-batch FNS="<ADDR> <ADDR> ..." DEST=build/work/integrate-<wave>/accepted
```

(`LIST=<file>` takes the same addresses or `candidates/fn_<ADDR>` directories, one or more per line, `#`
comments allowed.) For each candidate the batch stages a copy, lints it, runs the leaf verifier with the
hidden seed at `STATES=200000` (label `batch-<time>-s1`) and, when the function has a branch or a loop, again
with the second hidden seed (label `batch-<time>-s2`, so the second run never overwrites the first
`result.txt`); the readability error rules are part of the verifier's verdict. One failing function never
stops the batch. It prints one row per function:

```
FN     insns      reason      executed by movies / detail
0C8A98     9 PASS -           attract,idle,level1,options,pause,random,round1_long,sound_test seeds=2
031640    17 FAIL readability none | FAIL: verify-leaf FN=031640 seed=(hidden seed) readability
PASS: hand-accept-batch accepted=<n> rejected_verifier=<n> rejected_readability=<n> rejected_other=<n>
```

`PASS` on the last line means the batch ran; rejections are data. `reason` is `verifier` (a comparison,
coverage, time or `hardware:` failure; the verifier refuses every function whose data accesses may reach
C00000-DFFFFF, `hw=yes` in `build/gen/liveness.txt`), `readability` (the comparison passed, an error rule of review 0006 C2 failed:
`build/work/verify_leaf/<ADDR>/batch-<time>-s1/result.txt` has the `readability: R<n>` lines), `names` (the
`meta.txt` name differs from the database), `lint` or `install`. `executed by movies` comes from
`build/movies/coverage/*`; `none` means `check-hand` will never re-check the function and the verifier is its
only evidence: say so in the log. Four functions at 200,000 states took 403 s.

With `DEST=` nothing in `src/game/` changes: the verified bytes, each `accepted.txt` and a copy of
`replacements.txt` go to that directory, for steps 2 and 3. A `coverage` failure at 200,000 states that passed
at 20,000 is a rejection: the edge minimum scales with `STATES`.

## 1b. Deferral and the reference pictures (review 0009: 0053FC, 006474, 004A6C)

Each accepted function defers its non-sync instructions in the decompiled build: an interrupt or a hardware sync
that falls inside it waits for its next sync point. That can move the decompiled build's pictures away from the
exact build's (`docs/notes/liveness.md`, "Why three pilot functions lowered the floors"). The decompiled build has
its own timing (`docs/DESIGN.md`, "Two builds"), so this is measured, not gated: `check-hand` (step 4) compares
the decompiled build with the original code on the rig under the same deferral set, and reports per movie how
many frames keep the exact build's picture. The exact build links no hand-written function, so acceptance cannot
move its reference-picture floors, and the batch runs no reference-picture probe.

## 2. Read the meta and the directed states

- `meta.txt`: `name=` equals `./dev -- python3 tools/names.py show <ADDR>` (the tool enforces it; check the
  evidence reads true). `sync=` points are on boundaries of the logic (compare with the `suggest SYNC=` and
  the block starts of `./dev verify-leaf-lumps FN=<ADDR>`). A `loop_*_impossible` key must match a
  `loop <HEAD>: count proven` line in `build/work/verify_leaf/<ADDR>/batch-<time>-s1/result.txt`.
- `states.txt` (if any): each line names the branch it targets in a `#` comment. Directed lines never count for
  coverage, so they cannot hide a gap; a line with no purpose is a reading note, not a rejection.

## 3. Read the code (by eye)

The tool already refused R1 (`goto`), R2 (register-named locals), R3/R4/R5 (names), R6 (branches on flags)
and R10 (scattered flag calls). Read the `readability: R7/R8/R9 warning` lines of each `result.txt`, then
reject (step 5) a candidate that:

- reads as the machine code in C even though every mechanical rule passes (review 0006 C3 item 8): flags
  computed after every store, a duplicated block, per-arm cost arithmetic (`70 - 14 + 28`, R7), one `CHARGE`
  per instruction (R9), three or more lines per instruction (R8); grade B or better is required;
- names a constant badly (a step, a count or a bit mask with a name that does not say what it means);
- writes data as literals: a run of literal stores or comparisons that reproduces a ROM table (the tool cannot
  tell a literal from an immediate; AGENTS.md rule 1);
- reads like it keys behaviour on one specific input value that is not a constant of the original
  (`tests/verify_leaf/open/value-trigger-wide-input` is the pattern);
- has a comment that explains what instead of why.

Also run, and expect no output:

```
grep -nE '#\s*(if|ifdef|ifndef|elif|pragma)|__|asm|extern|volatile' candidates/fn_<ADDR>/fn_<ADDR>.c
grep -nE 'void|char \*|uintptr_t|intptr_t|size_t|ptrdiff_t|\*\s*\(' candidates/fn_<ADDR>/fn_<ADDR>.c
```

The second grep finds what the lint does not refuse yet (review 0006 MF6: a `void *` view of the cpu
structure, a read of its padding, a stack address as an integer). Its only allowed hit is the
`void hand_<ADDR>(` line and `static void` helpers; anything else is a rejection. Aliased operands are
generated (MF1). In one generated state in four of a function that writes memory, the verifier moves one of the
original's memory operands onto another one: the same address, or 1, 2 or 4 bytes off. It moves the operand
through its nearest base register (the stack pointer included) or through the RAM index that positions it.
`generated: ... aliased=<n>` in `result.txt` counts these states. `tests/verify_leaf/mutants/alias-stack-queue-006474`
is the case this catches. Still read a candidate whose operands may alias for the order of its reads and
writes: the generator pairs operands at random, not every pair.

## 4. Accept: ship exactly the verified bytes

For the candidates that passed steps 1-3, run the batch again without `DEST=`, with the same seed file:

```
VERIFY_SEED_FILE=<private dir>/<wave>-seed ./dev hand-accept-batch FNS="<accepted ADDRs>"
```

It copies the verified staged bytes to `src/game/hand/fn_<ADDR>/` with `accepted.txt`: the file hashes,
`names_sha256` and `names_used` (every `names.h` name the source uses, with its value), the second-seed
`PASS` line when there was one, and the `PASS` line with `seed=(hidden seed)`; and it adds the line to
`src/game/replacements.txt`. (`./dev hand-accept FN=<ADDR>` does the same for one function with one seed.)
A newly accepted function is linked into the decompiled build only (`build/ristar-decomp*`); the exact build is the pure translation and links no hand-written function (`docs/notes/side_build.md`). No shim is written or needed: `tools/hand_accept.py` has no `shim` sub-command since side-build T2.
Then run once for the whole batch:

```
./dev check-hand
```

It re-checks every shipped function: bytes equal to `accepted.txt`, every used name's value unchanged in
`build/gen/names.h` (`names changed: <name> old=<v> new=<v>` otherwise), the leaf verifier on the shipped
directory, the decompiled build against the exact build on the planned prefixes, trace-compare and sync-point counts. Its
last line is `PASS: check-hand functions=<n> executed=<n> never_executed=<n> readability_debt=<n>`; it needs a
current `./dev build` first and holds the heavy lock for several minutes (measure it in the log).
`readability_debt` counts the shipped functions on `src/game/hand/readability_debt.txt`: the four shipped
before the rules (`004E5E 05844A 0C9D4E 0C9D78`). The list only shrinks; `hand-accept` never adds to it, a
listed function passes only while it breaks exactly its listed rules, and a rewritten one fails `check-hand`
until its line is removed.

A candidate changed after an earlier acceptance is accepted again the same way; acceptance replaces the
shipped copy. A function on the debt list can be re-accepted only once it is clean.

## 5. Reject: send it back

Write `candidates/fn_<ADDR>/REJECTED.txt` with: the step that failed, the raw output (the `FAIL:` line and the
state dump, or the lines you object to with the rule they break), and nothing else. Do not edit the
candidate. A rejected candidate is not shipped and goes back to the next cluster task for that subsystem,
whose brief lists it under FUNCTIONS. Never re-run with another seed to make a rejection go away.

## 6. Commit

Commit, with explicit paths only: the accepted `src/game/hand/fn_<ADDR>/` directories,
`src/game/replacements.txt`, `src/game/hand/readability_debt.txt` when a rewrite removed a line, the
accepted `candidates/fn_<ADDR>/` directories, the `REJECTED.txt` files,
the names database files `tools/names.py` changed (`db/names/*.txt`), and `logs/<NNNN>-<NAME>.log`. Never
`build/`, never the seed files.

The log holds, per candidate: the batch row (instructions, verdict, reason, executing movies), the two
hidden-seed last lines, its `names_used` line from `accepted.txt`, and the verdict with its reason; then the
`check-hand` last line. The commit message and the log end with

```
ACCEPT <cluster> accepted=<n> stubs=<n> rejected=<n> blocked=<n>
```

where `accepted` counts functions with logic, `stubs` lone-`rts` or `bra`-to-`rts` functions (counted apart:
they are not decompilation progress), `rejected` the candidates sent back, `blocked` the functions the worker
reported as not coverable. `./dev worklist-summary` before and after goes into the log.
