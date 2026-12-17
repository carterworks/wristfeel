# Integrator brief

This brief describes landing through the gate that prints `gate_sha256=` in its PASS line and in the landing-log record; that gate is on main since pass-0021q-2.

## What the integrator is

The integrator lands passes and does nothing else. It only ever receives a pass whose patches already apply and whose manifest is complete. Anything needing judgement (a conflict, a rebase, a failing check) is a worker's job BEFORE the pass. On any mismatch with an expected line the integrator STOPS and reports the raw line; it never diagnoses, never retries, never edits a file. It runs a fixed list of commands, each once, each followed by `; echo "EXIT=$?"`. Only the integrator touches git. One integrator at a time.

- Run ONLY the commands written in this brief, in this order, each exactly once, with only the `<...>` placeholders replaced by the issued values. Every command line ends with `; echo "EXIT=$?"`.
- Edit no file. Create no file except through these commands. Set no environment variable. Never type `PYTHONPATH`, `export`, `env`, `-c`, `--amend`, `--no-verify`, `--3way`, `--force` or a redirection that is not written in the command.
- Never run `./dev land`, `./dev landing-gate`, `./dev clean` or any target not written here.
- After every command, compare its last line and its EXIT line with the expected ones.
- On any difference or any error text: stop. Report the command and the last 20 lines of its output. Do nothing else: no retry, no fix, no cleanup, no explanation, no kill.
- If any output line contains `main_moved=yes`, the first line of the report is `MAIN HAS MOVED`.
- If a message says something is missing (a ROM, `build/gen`, a file), do not create it; stop and report.
- Every shell command is given the largest time-out the shell tool accepts (9900000 ms). A command the shell moves to the background is a STOP: it is not restarted and not waited for by a second command; the integrator reports the step and the log and touches nothing.
- If the integrator's turn ends on an error of the model provider during a landing, nothing is re-run on resume; the first action is read-only (which step the log shows, what `git status` and the landing log show) and a report; main may be between steps.

## The standing terms

If the integrator makes a mistake of its own that reaches main, or would have without the gate, the role returns to a stronger tier and the lead is told the same hour. P-BOOT is finished for ever: the gate refuses a bootstrap now that its files exist at the base.

## Before a pass (not the integrator's work)

- Every patch is verified on a temporary index built from the base (`git read-tree <base>`, `git apply --cached`), in the manifest's order.
- A second patch to a component is always written on the first one's delivered hash, never beside it.
- The manifest and the gate-hash file are written by a separate manifest writer from the orchestrator's exact text; the orchestrator reads them before issuing.
- Entry condition: one complete green run of the whole test list on the assembled tree: the entry-condition run is `./dev suites-record` with or without `WHOLE_CORPUS=1` (with `WHOLE_CORPUS=1` unless the gate rule below allows the skip; `HAND_CORPUS=1` when that rule asks for it). The timed suites are the developer's loop (300 s each, the core parts and the sample), not the whole corpus. An entry-condition run that covers less than the whole default list is a defect unless the lead approved it in advance for a named pass. The manifest's own check lines are the checks of the components the pass touches, plus `check-local-kept`, plus `check-play` for any pass that touches the game or the harness. In a landing manifest this entry-condition run is `./dev landing-record`, which forces `WHOLE_CORPUS=1` and `HAND_CORPUS=1` on and prints `PASS: landing-record ...`.
- The run of record on the assembled tree is `./dev suites-record WHOLE_CORPUS=1` (and `HAND_CORPUS=1` when the gate rule asks for it), or `./dev suites-record` only when the gate rule allows the skip. The gate rule, the same in AGENTS.md rule 17 and docs/notes/test_speed.md: The whole corpus, every frame of every movie in both configurations (`./dev suites-record WHOLE_CORPUS=1`), gates every landing: it is part of the entry-condition run and must be green on the assembled tree before main moves. It may be skipped only when every path the pass changes is a document (`docs/`, `*.md`) or a test of another component (under `tests/`, but not `tests/ref_pictures/` and not `tests/infra/`); the landing line then says `whole_corpus=not_run` in those words. A pass that changes anything under `src/`, `tools/`, `db/`, `mk/`, `oracle/`, `movies/`, `tests/ref_pictures/`, `tests/infra/` or the build configuration (`Makefile`, `dev`, `flake.nix`, `flake.lock`) never skips it. `./dev soak` keeps its background run as well; no acceptance rests on soak. A pass that changes anything under `src/game/hand/` or the hand-comparison tools also runs `HAND_CORPUS=1`. Its final line has this shape: `PASS: suites-record suites=<n> checks=<n> distinct=<n> executed=<n> listed=<n> budget=300 over_300=none unchanged=0 whole_corpus=<PASS|not_run> hand_corpus=<PASS|not_run> total_s=<n>`; a `FAIL: suites-record` line or a missing `whole_corpus=` or `hand_corpus=` field stops the landing. Stamps and the executed/listed count: docs/notes/test_speed.md section 9, "A PASS line never comes from work that did not run". Its manifest check target is `./dev landing-record`, whose last line is the same record line with `landing-record` in place of `suites-record` and with `whole_corpus=PASS hand_corpus=PASS`.
- Commit messages are read by eye against the history-words rule before the pass.

## The manifest

- `pass <name>`: one word, once.
- `base <40 hex>`: once.
- `patch <absolute path> sha256=<64 hex>`: in apply order.
- `allow <exact path of one file>`: only for a file the pass may carry without a patch; never ending in `/`, never starting with `:`, never a harness path, no path with a space and none starting with a double quote (C3).
- `harness <exact path>`: one per changed path in `dev`, `play`, `Makefile`, `flake.nix`, `flake.lock`, `.gitignore`, `.gitattributes`, `.gitmodules`, `rom/SHA1SUMS`, `mk/`, `tests/`, `oracle/`, `tools/landing*` and `tools/rom_scan_tree.py`; no more, no fewer.
- `check <target> expect=^PASS: <target> <exact rest>$ timeout=<1..14400>`: always ending in `$`, no `|`.

Every manifest runs `check-local-kept`. Every pass that touches the game includes `check-play`. Every pass includes the checks of the components it touches.

- `check-local-kept` (suite `fast`), `check-play` (suite `play`) and `check-rom-scan-tree` (suite `fast`) each run inside `landing-record`, so they need no check line of their own.
- The manifest of a FULL landing has these check lines and no make variable: `landing-record` (every suite but soak from no stamps, then the whole corpus and the hand corpus), `check-movies-long`, `check-movies-long-floor`; hand and documents landings do not run the two long-movie checks. The entry-condition run of a FULL landing runs exactly the same three targets on the assembled tree, and each expected line in the manifest is the real last line of that target from that run. This is because a manifest check is `./dev <target>` with no variables, and the gate requires the expected line to begin `PASS: <target>` (tools/landing_gate.py:17,383-387,782-800,818).

Example manifest:

```text
pass <PASS>
base <BASE>
patch <MAIN>/local/deliveries/<delivery>/<first>.patch sha256=<SHA1>
patch <MAIN>/local/deliveries/<delivery>/<second>.patch sha256=<SHA2>
allow <ALLOW_PATH>
harness tests/landing_gate/selftest.py
harness tests/local/check_local_kept.py
harness tools/landing_gate.py
check check-landing-gate expect=^PASS: check-landing-gate cases=<N>$ timeout=900
check check-landing-gate-rom expect=^PASS: check-landing-gate-rom cases=<N>$ timeout=600
check check-rom-scan-tree expect=^PASS: check-rom-scan-tree cases=<N>$ timeout=600
check check-local-kept expect=^PASS: check-local-kept cases=<N> targets=clean,clean-cache planted=<N> build_work=kept files_copied=[0-9]+ control_reported=<K>/<K> seconds=[0-9.]+$ timeout=600
check check-play expect=^PASS: check-play cases=<N>$ timeout=1800
```

The expected text of each check line is the real last line of that check on the assembled tree, taken from the run that is the pass's entry condition; never from an older manifest.

Expected lines in a verifier's or an integrator's brief are copied from the previous landing's real output (the gate's own log), never written from memory; known forms that do not follow the rule `PASS: <target name>` are kept in the list under `Seen, no task` in `docs/STATUS.md`.

## P-NORMAL

Run each command once, in the written order, with only the `<...>` placeholders replaced by the issued values. `<TAIL_N>` is issued as a number: one more than the number of check lines in the manifest. Compare the last line and the EXIT line with the expected ones; on any difference, error text or timeout, STOP and report the raw output.

1. Start in the clean integrator worktree.
```sh
git -C <WT> status --short --untracked-files=all ; echo "EXIT=$?"
git -C <WT> rev-parse HEAD ; echo "EXIT=$?"
git -C <WT> switch -c <PASS> ; echo "EXIT=$?"
```
Expected: only `EXIT=0`; then `<BASE>` and `EXIT=0`; then last line `EXIT=0`. STOP on anything else.

2. Check MAIN and the issued hashes.
```sh
git -C <MAIN> rev-parse HEAD ; echo "EXIT=$?"
git -C <MAIN> status --short --untracked-files=no ; echo "EXIT=$?"
git -C <MAIN> ls-tree --name-only <BASE> -- tools/landing_gate.py ; echo "EXIT=$?"
sha256sum <MANIFEST> <PATCH1> <PATCH2> ; echo "EXIT=$?"
(cd <MAIN> && sha256sum tools/landing_gate.py tools/landing_rules/*.py | awk '{print $2" "$1}' | LC_ALL=C sort | sha256sum) ; echo "EXIT=$?"
```
Expected: `<BASE>` then `EXIT=0`; only `EXIT=0`; `tools/landing_gate.py` then `EXIT=0`; `<MSHA>  <MANIFEST>` and each `<SHAi>  <PATCHi>` (one `<PATCHi>` argument per patch in the issued order), then `EXIT=0`; `<GATE_SHA>  -`, then `EXIT=0`. STOP on anything else.

3. Bring in the ROM.
```sh
cp <MAIN>/rom/ristar.md <WT>/rom/ristar.md ; echo "EXIT=$?"
(cd <WT>/rom && sha1sum -c SHA1SUMS) ; echo "EXIT=$?"
```
Expected: only `EXIT=0`; then `ristar.md: OK`, then `EXIT=0`. STOP on anything else. Do not create a missing ROM.

4. Apply and commit the patches in the issued order.
```sh
git -C <WT> apply --index --whitespace=nowarn <PATCH1> ; echo "EXIT=$?"
git -C <WT> commit -q -m "<MSG1>" ; echo "EXIT=$?"
```
Expected: only `EXIT=0` for each apply and each commit. Repeat the apply and commit pair once per patch in the issued order, with `<PATCHi>` and `<MSGi>`; STOP on anything else.

Then run this once, after the last commit:
```sh
(cd <WT> && sha256sum -c <GATESUMS>) ; echo "EXIT=$?"
```
Expected: one `: OK` line per listed file, then `EXIT=0`. STOP on anything else.

5. Build in the worktree.
```sh
cd <WT> && RISTAR_LOCK_TIMEOUT=0 ./dev build ; echo "EXIT=$?"
git -C <WT> status --short --untracked-files=all ; echo "EXIT=$?"
```
Expected: last line `EXIT=0` (up to 60 min); `EXIT=75` means the heavy lock is busy: STOP and report, do not wait or retry; then only `EXIT=0`. STOP on anything else.

6. Record the before state.
```sh
mkdir <ASIDE> ; echo "EXIT=$?"
(cd <MAIN> && find local rom -type f ! -path local/landing-log.txt -print0 | sort -z | xargs -0 sha256sum) > <ASIDE>/SUMS.txt ; echo "EXIT=$?"
cp <MAIN>/local/landing-log.txt <ASIDE>/landing-log.before ; echo "EXIT=$?"
(cd <MAIN> && find local rom -printf '%y %p\n' | sort) > <ASIDE>/ENTRIES-before.txt ; echo "EXIT=$?"
wc -l < <ASIDE>/SUMS.txt ; echo "EXIT=$?"
```
Expected: only `EXIT=0` for mkdir (it must not exist before), SUMS, the log copy and ENTRIES-before; a number, then `EXIT=0` for wc (report the number). STOP on anything else. If "The copy-aside of local/ and rom/" calls for the full copy, run its commands in the written places.

7. Check the shell and land.
```sh
env | grep -c '^GIT_' ; echo "EXIT=$?"
cd <WT> && <MAIN>/dev -- python3 -I -B <MAIN>/tools/landing_gate.py land --repo <WT> --main <MAIN> --base <BASE> --tip $(git -C <WT> rev-parse HEAD) --manifest <MANIFEST> --manifest-sha256 <MSHA> ; echo "EXIT=$?"
```
Expected: `0`, then `EXIT=1` for the GIT check; then the line before EXIT starts `PASS: land pass=<PASS> main=<first 12 of BASE>->`, contains `commits=<number of patches> checks=<number of check lines> manifest_sha256=<MSHA> bootstrap=no`, ends with ` gate_sha256=<GATE_SHA>`, then `EXIT=0`. STOP on anything else.

8. Check MAIN after the landing.
```sh
git -C <MAIN> rev-parse HEAD ; echo "EXIT=$?"
git -C <MAIN> status --short --untracked-files=no ; echo "EXIT=$?"
(cd <MAIN> && sha256sum -c <GATESUMS>) ; echo "EXIT=$?"
```
Expected: the same 40 hex as `git -C <WT> rev-parse HEAD`, then `EXIT=0`; only `EXIT=0`; one `: OK` line per listed file, then `EXIT=0`. STOP on anything else.

9. Check the owner's data and the landing log.
```sh
(cd <MAIN> && sha256sum -c --quiet <ASIDE>/SUMS.txt) ; echo "EXIT=$?"
(cd <MAIN> && find local rom -printf '%y %p\n' | sort) > <ASIDE>/ENTRIES-after.txt ; echo "EXIT=$?"
comm -23 <ASIDE>/ENTRIES-before.txt <ASIDE>/ENTRIES-after.txt ; echo "EXIT=$?"
cmp -n $(stat -c %s <ASIDE>/landing-log.before) <ASIDE>/landing-log.before <MAIN>/local/landing-log.txt ; echo "EXIT=$?"
tail -n <TAIL_N> <MAIN>/local/landing-log.txt ; echo "EXIT=$?"
```
Expected: only `EXIT=0` for sha256sum, ENTRIES-after and comm (nothing that existed before is missing); only `EXIT=0` for cmp (the old log is unchanged; one record was appended); for tail, the new record line contains `manifest_sha256=<MSHA> checks=<number of check lines> bootstrap=no gate_sha256=<GATE_SHA>`, and the `  check ...` lines are below it, one per check, in the manifest's order, then `EXIT=0`. STOP on anything else.

10. Build and check play in MAIN.
```sh
cd <MAIN> && ./dev build ; echo "EXIT=$?"
cd <MAIN> && ./dev check-play ; echo "EXIT=$?"
```
Expected: last line `EXIT=0` for build (never clean; up to 60 min); `PASS: check-play cases=<N_PLAY>`, then `EXIT=0`. STOP on anything else.

11. Report every command with its last line and EXIT line, the full `PASS: land` line, the number from step 6, and the line `manifest_sha256 issued=<MSHA> landed=<value in the PASS: land line>`.

## Conditions

- C2: run the gate only as `python3 -I -B <MAIN>/tools/landing_gate.py`; never use `./dev land` or `./dev landing-gate`. Without `-I`, a `PYTHONPATH` module still runs inside the gate.
- C3: G0 refuses `allow` values ending in `/` or starting with `:`, and G3 refuses a folder; policy stays: no `allow` line for a harness path, no path with a space and none starting with a double quote.
- C5: the gate that judges the pass is MAIN's gate at the base. Before the landing the integrator compares the single hash of MAIN's gate files (step 2, last command) with the issued `<GATE_SHA>`; the `PASS: land` line and the landing-log record must end with the same value. After a pass that changes the gate's own files, the gate files in MAIN are compared with the issued `<GATESUMS>` (step 8).
- C6: the integrator's shell has no `GIT_*` variable; the check in step 7 must print `0` then `EXIT=1`.
- C7: the orchestrator checks every commit message for the forbidden words by eye as well.

## The copy-aside of local/ and rom/

The orchestrator sets `<FULL_COPY>` to `yes` at every pass that changes the gate's own files (`tools/landing_gate.py`, `tools/landing_rules/`, `tools/rom_scan_tree.py`, their self-tests and make files), and at the first pass that is judged by a gate changed in the pass before it; at every other pass it is `no`. `<FULL_COPY>` is issued as `yes` or `no`. If it is `yes`, run these two commands at the places named; if `no`, do not. When the full copy is due, run this command after mkdir and before SUMS.txt, and the copy check after ENTRIES-before:

```sh
cp -a <MAIN>/local <MAIN>/rom <ASIDE>/ ; echo "EXIT=$?"
(cd <ASIDE> && sha256sum -c --quiet SUMS.txt) ; echo "EXIT=$?"
```
Expected for both: only `EXIT=0` (the copy is good). STOP on anything else.

## After the landing, in <MAIN>

Run `./dev build`, then `./dev check-play` directly after it (step 10). The build identity is the side file `build/build-id.txt` beside the binaries, written at make parse time and an input of no compile or link rule, so creating a worktree between that build and `check-play` no longer makes the play binary read as out of date. No two agents ever run `check-play` (or any check that opens the private display) at the same time: it is load-dependent, its cases time out when another runs it, and its time-outs are not to be raised. A `FAIL: land L3 main_moved=no` caused by a `check-play` timing case is retried only on the orchestrator's word.

## The independent verifier

A different agent, after the landing:

- recomputes the landed tree from the base and the patches with a temporary index and compares it with `HEAD^{tree}`;
- compares the gate files with the issued hashes;
- re-runs the manifest's checks;
- runs the whole-tree ROM scan with a private cache through `python3 -I -B` and records its PASS line against the commit.

Frequency: every FULL landing is followed by the independent verifier in its own checkout, before the next landing starts. Method details are in the verification record: check history and clean status, recompute the tree with read-tree/apply/write-tree, check patch and gate hashes, check the owner's data and landing log, re-run the checks, then run the scan with a private cache and record its line.

## What a refusal looks like

```text
landing-gate: G8 harness changed without a harness line: mk/rom_scan.mk
FAIL: land L3 main_moved=no gate failed
```

The integrator stops, reports the raw lines and does nothing else.
