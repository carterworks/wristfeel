# Worker brief: integrate decompiled candidates `<CLUSTER-NAME>`

You are the integrator (`integrator.md` governs git, logs and commits; this brief adds the acceptance procedure
for hand-written leaf functions, from review 0005 section E). You did not write the candidates and you do not
fix them: a candidate either passes every step below as its author left it, or it goes back.

CANDIDATES: `<ADDR> <ADDR> ...` (from the cluster worker's report)
REPORT: `<path or text of the worker's report>`

## 0. Before you start

- `./dev check-verify-leaf` must end in `PASS: check-verify-leaf accepted=<n> mutants_rejected=<n>/<n>
  open_attacks=<n>` with every mutant rejected. If not, stop: the tool is broken, nothing is accepted.
- Make a hidden seed outside the repository, once per wave, and never show it to a worker:
  `./dev -- python3 -c "import secrets; print(secrets.randbits(63))" > /tmp/<wave>-seed-1` and a second one
  `/tmp/<wave>-seed-2`.
- Memory: one verifier run at a time, sequentially, in the foreground.

## 1. Mechanical check, hidden seed, many states

For each candidate, in order:

```
VERIFY_SEED_FILE=/tmp/<wave>-seed-1 ./dev verify-leaf FN=<ADDR> STATES=200000 LABEL=integrate
```

It must end in `PASS: verify-leaf FN=<ADDR> ... seed=(hidden seed) source=<digest>`. For a function with a
conditional branch or a loop (`branches=` > 0 in `./dev verify-leaf-eligible`), run it again with
`VERIFY_SEED_FILE=/tmp/<wave>-seed-2`. Keep both raw last lines for the log.

Any `FAIL:` line is a rejection (step 5). A `coverage` failure at 200,000 states that passed at 20,000 is a
rejection too: the edge minimum scales with `STATES`.

## 2. Read the meta and the directed states

- `meta.txt`: `name=` equals `./dev -- python3 tools/names.py show <ADDR>` (the tool enforces it; check the
  evidence reads true). `sync=` points are on boundaries of the logic (compare with the `suggest SYNC=` and
  the block starts of `./dev verify-leaf-lumps FN=<ADDR>`). A `loop_*_impossible` key must match a
  `loop <HEAD>: count proven` line in `build/work/verify_leaf/<ADDR>/integrate/result.txt`.
- `states.txt` (if any): each line names the branch it targets in a `#` comment. Directed lines never count for
  coverage, so they cannot hide a gap; a line with no purpose is a reading note, not a rejection.

## 3. Read the code (by eye)

Reject (step 5) a candidate that:

- has a `goto` per branch, flags computed after every store, a duplicated block, or per-arm cost arithmetic
  (`70 - 14 + 28`): it is a transliteration, grade C in review 0005 terms; B or better is required;
- defines a local constant for a RAM address, ROM table or field that `build/gen/names.h` names;
- writes data as literals: a run of literal stores or comparisons that reproduces a ROM table (the tool cannot
  tell a literal from an immediate; AGENTS.md rule 1);
- reads like it keys behaviour on one specific input value that is not a constant of the original
  (`tests/verify_leaf/open/value-trigger-wide-input` is the pattern);
- has a comment that explains what instead of why.

Also run, and expect no output:

```
grep -nE '#\s*(if|ifdef|ifndef|elif|pragma)|__|asm|extern|volatile' candidates/fn_<ADDR>/fn_<ADDR>.c
```

## 4. Accept: ship exactly the verified bytes

```
VERIFY_SEED_FILE=/tmp/<wave>-seed-1 ./dev hand-accept FN=<ADDR> STATES=200000
```

`tools/hand_accept.py` copies the candidate to a staging directory, verifies the staged copy, copies those
bytes to `src/game/hand/fn_<ADDR>/` with `accepted.txt` (hashes and the PASS line) and updates
`src/game/replacements.txt`. Its last line is `PASS: hand-accept FN=<ADDR>`. Then confirm the shipped file is
the verified file: `./dev hand-verify FN=<ADDR>` (verifies `src/game/hand/fn_<ADDR>/` in place) must PASS,
and the `source=` digest of its line must equal the one from step 1.

A candidate changed after an earlier acceptance is accepted again the same way; `hand-accept` replaces the
shipped copy.

## 5. Reject: send it back

Write `candidates/fn_<ADDR>/REJECTED.txt` with: the step that failed, the raw output (the `FAIL:` line and the
state dump, or the lines you object to with the rule they break), and nothing else. Do not edit the
candidate. A rejected candidate is not shipped and goes back to the next cluster task for that subsystem,
whose brief lists it under FUNCTIONS. Never re-run with another seed to make a rejection go away.

## 6. Commit

Commit, with explicit paths only: the accepted `src/game/hand/fn_<ADDR>/` directories,
`src/game/replacements.txt`, the accepted `candidates/fn_<ADDR>/` directories, the `REJECTED.txt` files,
the names database files `tools/names.py` changed (`db/names/*.txt`), and `logs/<NNNN>-<NAME>.log`. Never
`build/`, never the seed files.

The log holds, per candidate: the two hidden-seed last lines, the `hand-accept` and `hand-verify` last lines,
and the verdict with its reason. The commit message and the log end with

```
ACCEPT <cluster> accepted=<n> stubs=<n> rejected=<n> blocked=<n>
```

where `accepted` counts functions with logic, `stubs` lone-`rts` or `bra`-to-`rts` functions (counted apart:
they are not decompilation progress), `rejected` the candidates sent back, `blocked` the functions the worker
reported as not coverable. `./dev worklist-summary` before and after goes into the log.
