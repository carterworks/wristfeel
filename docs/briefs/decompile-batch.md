# Worker brief: decompile a batch of leaf functions

You write readable C for each function in the list you were given. The leaf verifier decides whether your C is
right and the readability rules whether it reads well; you never decide either yourself. The integrator
re-verifies every function with a hidden seed at 200,000 states and reads the C, so a forced pass is found.

Read first, in this order: `AGENTS.md` (every rule binds you), then `docs/briefs/decompile-one-function.md`
sections 4 to 8: the contract of the C, the names, the readability bar with its two worked examples, what each
failure means, and when to stop. This brief replaces that brief's sections 1 to 3 and 9 and lifts its pilot
limits (size, loops, sync points, adding names).

## What you may touch and run

- Yours: `candidates/fn_<ADDR>/` of your own functions (`fn_<ADDR>.c`, `meta.txt`, `FAILED.txt`), lines added to
  `db/names/*.txt` through `tools/names.py` only, and `build/work/<WORKER>/` for scratch. Nothing else: other
  workers are in this checkout at the same time.
- Commands: `./dev verify-leaf ...`, `./dev verify-leaf-lumps ...`, `./dev -- python3 tools/names.py ...`,
  `./dev -- python3 tools/worklist.py show <ADDR>`, and reading files. No git. Never `./dev build`, `decomp`,
  `translate`, `clean`, `test*`, `check-*`, `hand-accept*`. Never install anything.
- Never write ROM bytes, tables or listings of the original anywhere (AGENTS rules 1 and 15): evidence is
  addresses and words.

## Per function

1. `mkdir candidates/fn_<ADDR>`. If it exists, or `src/game/hand/fn_<ADDR>/` exists, skip the function and say so.
2. `./dev verify-leaf-lumps FN=<ADDR> LABEL=<WORKER>-lumps`: every instruction with its base and extra cost, the
   loop heads, and a `suggest SYNC=` line.
3. Read the translated body to learn what the function reads, writes and computes:
   `grep -n "void fn_<ADDR>" build/gen/gen_*.c`, then open that file at that line. Never copy it.
4. Find what it is for: the `<- CALLER call` rows for `<ADDR>` in `build/analysis/callgraph.txt`, the callers'
   translated bodies, and `./dev -- python3 tools/worklist.py show <ADDR>`.
5. Names (`docs/notes/naming.md` has the conventions and the commands). Look first:
   `./dev -- python3 tools/names.py show <ADDR or RAM address>` and `grep` in `build/gen/names.h`. Use a name
   that exists; never rename or remove one. Add what is missing, each with evidence that names the addresses
   that show the meaning: the function itself (`add-func`, required when it has no name), RAM variables
   (`add-var`), structure fields (`add-field`). The tool serialises parallel workers and refuses what the static
   analysis does not support; if it refuses, read why, and if you cannot satisfy it leave the function
   (`FAILED.txt`) rather than work around it. A name says what the thing is for; when the evidence only shows
   what it does, name it for that (`..._no_op`, `..._clear`, `..._copy`), never a guess at a purpose.
   A structure's `<struct>_size` is derived from its last field, and some C steps through slots by it. Before
   adding a field at or past the current size, run `grep -rlw <struct>_size src/game/hand candidates`: if any
   file uses it, the field belongs to another structure (find it, or add a new one); if none does, the
   structure may grow. Work RAM that different code uses for different data gets an overlay name
   (`add-overlay`, `docs/notes/naming.md` section "Overlay names"), never a second meaning forced onto a
   variable.
   A ROM address stored as a value (a script, table or routine pointer written into an object) is a ROM
   symbol (`add-rom ADDR script|table|data ...`) used by its name, never a local `#define` of the number.
6. `candidates/fn_<ADDR>/meta.txt`: `name=<the function's name>` and `sync=<the suggest SYNC= list, exactly>`
   (empty when the suggestion is empty). Your C calls `SYNC(0x<addr>)` at each of those addresses and at the
   entry, nowhere else. Extra `meta.txt` lines (as in `candidates/fn_004E5E/meta.txt`) only when the verifier's
   own message asks for one.
7. `candidates/fn_<ADDR>/fn_<ADDR>.c`, to the contract and the readability bar.
8. `./dev verify-leaf FN=<ADDR> LABEL=<WORKER>-<n>`, attempt number `<n>` = 1, 2, ... in the foreground, one at
   a time. On `PASS` run it once more (a new random seed, a new `<n>`). On `FAIL` fix what the output says; after
   six failed attempts, or for any reason in section 8 of the one-function brief, write `FAILED.txt` with the
   last run's output (never the content of generated files) and go on to the next function.

A function that is one `rts`, or a branch to one, is `SYNC`, one `CHARGE`, `m68k_rts`: write it and move on; its
name still needs evidence (who reaches it).

## Return

One block per function, then the two closing lines, nothing after them:

```
<ADDR> <name> insns=<n> PASS attempts=<n> | FAILED <reason> | SKIPPED <reason>
  what it does, in one sentence, with the address that shows it
  names added: <kind name>, ... (or none)
...
files touched: <every path you created or changed>
PASS: decompile-batch <WORKER> passed=<n> failed=<n> skipped=<n>
```

The last line starts with `PASS:` when every function is PASS or has a `FAILED.txt` that says why; with `FAIL:`
when you stopped early.
